use super::{Schedule, Scratch};
use crate::{
    accounting, command_options_with_flags, fail, fresh,
    handoff_cli::{block, input, open, required, typed_state_receipt, Plan},
    integer, interpolation_migration,
    interpolation_session_store::{self, Recipe},
    live_interpolation::handoff::{BoundLive, Endpoint},
    quote, recipe_updates, sha256,
    wasapi::{Device, EndpointError, StreamError, StreamProgress, StreamReport},
    Failure, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{fs, path::Path};

#[cfg(test)]
#[path = "live_interpolation_device_rate_tests.rs"]
mod tests;

pub const HELP: &str = "live-interpolation-play device-rate-handoff OLD.dll OLD_RECIPE NEW.dll NEW_RECIPE PLAN NEW_DIRECTORY --source-frame F --native-dir DIRECTORY --old-recipe-sha256 HASH --old-target-sha256 HASH --new-recipe-sha256 HASH --new-target-sha256 HASH --plan-sha256 HASH [--old-bridge-capsule FILE --old-bridge-sha256 HASH] [--new-bridge-capsule FILE --new-bridge-sha256 HASH] [--source-block B] [--destination-block B] [--queue-capacity N] [--recover-rate-change] [--json]\nDrain and close the source WASAPI client, then open a new client for the migrated recipe at its own rate. With --recover-rate-change, one early source invalidation can migrate from the confirmed submission frontier. Requires an exact version 3 or 4 rate plan. The output directory holds separate source and destination WAVs.";

struct Confirmations(Vec<u64>);

impl Confirmations {
    fn new(max_frame: u32) -> Result<Self, Failure> {
        let words = max_frame as usize / 64 + 1;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(words)
            .map_err(|error| fail("setup", error.to_string()))?;
        entries.resize(words, 0);
        Ok(Self(entries))
    }

    fn mark(&mut self, end: usize) {
        self.0[end / 64] |= 1 << (end % 64);
    }

    fn ends(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .copied()
            .enumerate()
            .flat_map(|(word, mut bits)| {
                std::iter::from_fn(move || {
                    if bits == 0 {
                        return None;
                    }
                    let offset = bits.trailing_zeros();
                    bits &= bits - 1;
                    Some(64 * word + offset as usize)
                })
            })
    }
}

struct Recovery {
    fault: EndpointError,
    rendered_at_loss: u64,
    replayed_frames: usize,
}

#[derive(Default)]
struct Progress {
    source_confirmed: usize,
    source_closed: bool,
    destination_opened: bool,
    destination_start: Option<u64>,
    destination_confirmed: usize,
    recovery: Option<Recovery>,
}

impl Progress {
    fn recovery_json(&self) -> String {
        self.recovery.as_ref().map_or_else(String::new, |recovery| format!(
            ",\"recovery\":{{\"failed_operation\":{},\"hresult\":{},\"source_client_closed\":true,\"confirmed_source_frame\":{},\"rendered_source_frame\":{},\"replayed_source_frames\":{}}}",
            quote(recovery.fault.operation), quote(&format!("0x{:08x}", recovery.fault.code)),
            self.source_confirmed, recovery.rendered_at_loss, recovery.replayed_frames,
        ))
    }

    fn error(&self, stage: &'static str, reason: impl Into<String>) -> Failure {
        let mut result = fail(stage, reason);
        if let Some(start) = self.destination_start {
            result.device = self.destination_confirmed as u64;
            result.transport = start + result.device;
        } else {
            result.device = self.source_confirmed as u64;
            result.transport = result.device;
        }
        let start = self
            .destination_start
            .map_or_else(|| "null".into(), |frame| frame.to_string());
        result.rate_handoff = Some(format!(
            "{{\"source_confirmed_frames\":{},\"source_drained_and_closed\":{},\"destination_client_opened\":{},\"destination_transport_start\":{start},\"destination_confirmed_frames\":{}{}}}",
            self.source_confirmed, self.source_closed, self.destination_opened, self.destination_confirmed, self.recovery_json()
        ));
        result
    }
}

struct Played {
    report: StreamReport,
    rate: u32,
    mix_rate: u32,
    capacity: u32,
    drained: bool,
}

fn play(
    device: Device,
    live: &mut BoundLive<'_>,
    schedule: &mut Schedule,
    scratch: &mut Scratch,
    samples: &mut [f32],
    mut confirmations: Option<&mut Confirmations>,
) -> (Played, Result<(), StreamError>) {
    let (report, mut result) = device.play_reported(
        samples,
        confirmations.is_some(),
        |progress| {
            if let Some(log) = &mut confirmations {
                log.mark(match progress {
                    StreamProgress::Started(frame) | StreamProgress::Submitted(frame) => frame,
                });
            }
        },
        |first, _, packet| schedule.render(live, first, packet, scratch),
    );
    if result.is_ok()
        && (report.submitted_frames != samples.len() / 2
            || live.clock().device_frame != report.submitted_frames as u64)
    {
        result = Err("WASAPI and DSP segment frontiers differ".into());
    }
    (
        Played {
            report,
            rate: device.rate,
            mix_rate: device.mix_rate,
            capacity: device.capacity,
            drained: result.is_ok(),
        },
        result,
    )
}

fn replay_confirmed<'a>(
    endpoint: Endpoint<'a>,
    capacity: usize,
    block: usize,
    packet_capacity: u32,
    scratch: &mut Scratch,
    log: &Confirmations,
    accepted: &[f32],
) -> Result<BoundLive<'a>, String> {
    let (producer, mut owner) = BoundLive::prepare(endpoint, capacity)?;
    let mut schedule = Schedule::new(producer, recipe_updates(owner.recipe(), 0), block);
    let mut packet = samples(packet_capacity)?;
    let mut first = 0;
    for end in log.ends() {
        let prefix = accepted
            .get(2 * first..2 * end)
            .ok_or("confirmed packet exceeds the accepted prefix")?;
        let output = packet
            .get_mut(..prefix.len())
            .ok_or("confirmed packet exceeds the old client capacity")?;
        schedule.render(&mut owner, first, output, scratch)?;
        if !output
            .iter()
            .zip(prefix)
            .all(|(a, b)| a.to_bits() == b.to_bits())
        {
            return Err(format!(
                "confirmed source PCM replay differs in frames {first}..{end}"
            ));
        }
        first = end;
    }
    if first != accepted.len() / 2 || owner.clock().device_frame != first as u64 {
        return Err("confirmed packet replay did not reach the accepted frame".into());
    }
    Ok(owner)
}

fn samples(frames: u32) -> Result<Vec<f32>, String> {
    let words = frames as usize * 2;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(words)
        .map_err(|error| error.to_string())?;
    samples.resize(words, 0.0);
    Ok(samples)
}

fn segment_json(
    played: &Played,
    start: u64,
    end: u64,
    callbacks: usize,
    path: &Path,
    bytes: &[u8],
) -> String {
    format!(
        "{{\"client_rate\":{},\"endpoint_mix_rate\":{},\"system_rate_conversion\":{},\"buffer_frames\":{},\"primed_frames\":{},\"submitted_frames\":{},\"transport_start\":{start},\"transport_end\":{end},\"render_events\":{},\"native_callbacks\":{callbacks},\"drained_and_closed\":{},\"output\":{},\"wav_sha256\":{}}}",
        played.rate, played.mix_rate, played.rate != played.mix_rate, played.capacity, played.report.primed_frames,
        played.report.submitted_frames, played.report.render_events, played.drained, quote(&path.to_string_lossy()), quote(&sha256(bytes))
    )
}

pub(crate) fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args.len() < 6 || args[..6].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail("argument", "device rate handoff requires two DLLs and recipes, a migration plan and a fresh output directory"));
    }
    let options = command_options_with_flags(
        args,
        6,
        &[
            "--source-frame",
            "--native-dir",
            "--old-recipe-sha256",
            "--old-target-sha256",
            "--new-recipe-sha256",
            "--new-target-sha256",
            "--plan-sha256",
            "--old-bridge-capsule",
            "--old-bridge-sha256",
            "--new-bridge-capsule",
            "--new-bridge-sha256",
            "--source-block",
            "--destination-block",
            "--queue-capacity",
        ],
        &["--recover-rate-change"],
    )?;
    let previous = input(&options, &args[0], &args[1], "old")?;
    let next = input(&options, &args[2], &args[3], "new")?;
    let plan_sha = required(&options, "--plan-sha256")?;
    let plan_bytes = interpolation_session_store::read_regular(
        Path::new(&args[4]),
        interpolation_migration::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&plan_bytes) != plan_sha {
        return Err(fail("binding", "device rate handoff plan digest differs"));
    }
    let plan = Plan::parse(&plan_bytes).map_err(|error| fail("plan", error))?;
    let cut = integer(required(&options, "--source-frame")?, u32::MAX)?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }
    let output = Path::new(&args[5]);
    let native = Path::new(required(&options, "--native-dir")?);
    if fresh(output)? == fresh(native)? {
        return Err(fail("input", "native and output directories must differ"));
    }
    fs::create_dir(native).map_err(|error| fail("setup", error.to_string()))?;
    let old = open(previous, &native.join("old"))?;
    let new = open(next, &native.join("new"))?;
    let (producer, mut live) =
        BoundLive::prepare(old.endpoint(), capacity).map_err(|error| fail("setup", error))?;
    let source_recipe = live.recipe();
    let target_recipe =
        Recipe::parse(&new.recipe).map_err(|error| fail("setup", error.to_string()))?;
    let source_config = source_recipe.config();
    let target_config = target_recipe.config();
    let inputs = source_recipe.program().inputs.len();
    if plan.rate_change() != Some((source_config.rate, target_config.rate))
        || source_config.rate == target_config.rate
    {
        return Err(fail(
            "binding",
            match plan.version() {
                5 => "version 5 delay resize requires a same-rate handoff",
                4 => "version 4 plan must name the exact distinct recipe rates",
                _ => "version 3 plan must name the exact distinct recipe rates",
            },
        ));
    }
    if cut == 0
        || cut >= source_config.total
        || inputs > 1
        || target_recipe.program().inputs.len() != inputs
        || source_recipe.program().outputs.len() != 2
        || target_recipe.program().outputs.len() != 2
    {
        return Err(fail(
            "binding",
            "rate handoff requires matching stereo recipes and a cut inside the source recipe",
        ));
    }
    let source_block = block(&options, "--source-block", source_config.block)?;
    let target_block = block(&options, "--destination-block", target_config.block)?;
    let max_block = source_block.max(target_block);
    let mut scratch = Scratch {
        left: vec![0.0; max_block],
        right: vec![0.0; max_block],
        input: vec![0.0; max_block],
    };
    let mut source = Schedule::new(producer, recipe_updates(source_recipe, 0), source_block);
    let mut source_samples = samples(cut).map_err(|error| fail("setup", error))?;
    let recover = options.contains_key("--recover-rate-change");
    let mut log = recover.then(|| Confirmations::new(cut)).transpose()?;
    let mut progress = Progress::default();
    let source_client = Device::open_at_rate(source_config.rate)
        .map_err(|error| progress.error("source-device", error))?;
    let (played_source, source_result) = play(
        source_client,
        &mut live,
        &mut source,
        &mut scratch,
        &mut source_samples,
        log.as_mut(),
    );
    progress.source_confirmed = played_source.report.submitted_frames;
    let source_callbacks = source.callbacks;
    drop(source);
    match source_result {
        Ok(()) => progress.source_closed = true,
        Err(error) => {
            let confirmed = progress.source_confirmed;
            let (Some(log), Some(fault)) = (log.as_ref(), error.invalidation()) else {
                return Err(progress.error("source-device", error.to_string()));
            };
            if confirmed == 0 || confirmed >= cut as usize {
                return Err(progress.error("source-device", error.to_string()));
            }
            let rendered = live.clock().device_frame;
            progress.recovery = Some(Recovery {
                fault,
                rendered_at_loss: rendered,
                replayed_frames: 0,
            });
            if rendered < confirmed as u64 {
                return Err(progress.error("source-reconcile", "DSP is behind the confirmed frame"));
            }
            source_samples.truncate(2 * confirmed);
            if rendered != confirmed as u64 {
                live = replay_confirmed(
                    old.endpoint(),
                    capacity,
                    source_block,
                    played_source.capacity,
                    &mut scratch,
                    log,
                    &source_samples,
                )
                .map_err(|error| progress.error("source-reconcile", error))?;
                progress.recovery.as_mut().unwrap().replayed_frames = confirmed;
            }
        }
    }
    let boundary = progress.source_confirmed as u64;
    let source_checkpoint_sha = sha256(
        &live
            .capture()
            .map_err(|error| progress.error("source-checkpoint", error))?
            .encode(),
    );
    let prepared = live
        .prepare_handoff(new.endpoint(), &plan, 0, capacity)
        .map_err(|error| progress.error("migration", error))?;
    let target_start = prepared.clock().transport_frame;
    let target_frames = u32::try_from(
        u64::from(target_config.total)
            .checked_sub(target_start)
            .filter(|&frames| frames != 0)
            .ok_or_else(|| {
                progress.error("migration", "destination migration has no playable suffix")
            })?,
    )
    .map_err(|error| progress.error("migration", error.to_string()))?;
    let mut destination_samples =
        samples(target_frames).map_err(|error| progress.error("destination-buffer", error))?;
    let destination_client = Device::open_at_rate(target_config.rate)
        .map_err(|error| progress.error("destination-device", error))?;
    progress.destination_opened = true;
    let mut slot = Some(prepared);
    accounting::begin();
    let swap = live.commit_handoff(&mut slot);
    let traffic = accounting::end();
    let swap = swap.map_err(|error| progress.error("activation", format!("{error:?}")))?;
    progress.destination_start = Some(swap.destination.transport_frame);
    if traffic != (0, 0)
        || swap.source.device_frame != boundary
        || swap.destination.device_frame != 0
        || swap.destination.transport_frame != target_start
    {
        return Err(progress.error("activation", "handoff allocation or clock differs"));
    }
    let mut destination = Schedule::new(
        swap.producer,
        recipe_updates(live.recipe(), target_start),
        target_block,
    );
    let (played_destination, destination_result) = play(
        destination_client,
        &mut live,
        &mut destination,
        &mut scratch,
        &mut destination_samples,
        None,
    );
    progress.destination_confirmed = played_destination.report.submitted_frames;
    destination_result.map_err(|error| progress.error("destination-device", error.to_string()))?;
    let terminal = live
        .capture()
        .map_err(|error| progress.error("destination-checkpoint", error))?;
    let terminal_sha = sha256(&terminal.encode());
    let source_wav = encode_wav_channels(&source_samples, 2, played_source.rate)
        .map_err(|error| progress.error("publication", error))?;
    let destination_wav = encode_wav_channels(&destination_samples, 2, played_destination.rate)
        .map_err(|error| progress.error("publication", error))?;
    fs::create_dir(output).map_err(|error| progress.error("publication", error.to_string()))?;
    let source_path = output.join("source.wav");
    let destination_path = output.join("destination.wav");
    for (path, bytes) in [
        (&source_path, &source_wav),
        (&destination_path, &destination_wav),
    ] {
        interpolation_session_store::write_new(path, "wav", bytes).map_err(|error| {
            let mut result = progress.error("publication", error.message);
            result.created = true;
            result.partial = true;
            result
        })?;
    }
    if !json {
        let source_status = if progress.source_closed {
            "drained"
        } else {
            "confirmed an interrupted source at"
        };
        return Ok(format!(
            "WASAPI {source_status} frame {boundary} at {} Hz and reopened at {} Hz for transport frame {target_start}. Wrote the two stereo submissions to {}.",
            played_source.rate, played_destination.rate, output.display()
        ));
    }
    let source_segment = segment_json(
        &played_source,
        0,
        boundary,
        source_callbacks,
        &source_path,
        &source_wav,
    );
    let destination_segment = segment_json(
        &played_destination,
        target_start,
        live.clock().transport_frame,
        destination.callbacks,
        &destination_path,
        &destination_wav,
    );
    let source_capsule = old.pins.bridge.map_or_else(|| "null".into(), quote);
    let destination_capsule = new.pins.bridge.map_or_else(|| "null".into(), quote);
    let recovery = if recover && progress.recovery.is_none() {
        ",\"recovery\":null".into()
    } else {
        progress.recovery_json()
    };
    let typed_state = typed_state_receipt(&plan);
    Ok(format!(
        "{{\"schema\":\"{SCHEMA}\",\"operation\":\"device-rate-handoff\",\"ok\":true,\"backend\":\"wasapi-shared-event\",\"source\":{source_segment},\"destination\":{destination_segment},\"generation\":{},\"source_recipe_sha256\":{},\"destination_recipe_sha256\":{},\"source_target_sha256\":{},\"destination_target_sha256\":{},\"source_capsule_sha256\":{source_capsule},\"destination_capsule_sha256\":{destination_capsule},\"plan_sha256\":{},\"source_checkpoint_sha256\":{},\"migrated_checkpoint_sha256\":{},\"terminal_checkpoint_sha256\":{},\"processing_allocations\":0,\"processing_frees\":0,\"swap_allocations\":0,\"swap_frees\":0{recovery}{typed_state}}}",
        live.clock().generation, quote(old.pins.recipe), quote(new.pins.recipe), quote(old.pins.target),
        quote(new.pins.target), quote(plan_sha), quote(&source_checkpoint_sha), quote(&swap.checkpoint_sha256), quote(&terminal_sha)
    ))
}
