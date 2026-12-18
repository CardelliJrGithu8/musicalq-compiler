use super::{bindings, block, fill, handoff_fault, open_artifacts, request_fill, required};
use crate::{
    accounting, command_options, command_options_with_flags, fail, fresh, integer,
    interpolation_bridge_store::is_digest,
    interpolation_checkpoint_store::Expected,
    interpolation_migration::{Plan, MAX_BYTES as MAX_PLAN_BYTES},
    interpolation_session_store::{self, Recipe},
    live_interpolation::{
        handoff::BoundLive,
        queue_store::{QueueCheckpoint, MAX_BYTES, MAX_QUEUE},
        Update,
    },
    quote, sha256, start_worker, stop_worker, Failure, Request, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{collections::BTreeMap, fs, path::Path};

const TAPE_HEADER: &str = "musicalq-live-packets 1\n";
const MAX_TAPE_BYTES: usize = 4 * 1024 * 1024;
const CAPTURE_HELP: &str = "live-interpolation-play queue-capture DLL RECIPE TAPE NEW.audlive --frame F --native-dir DIRECTORY --recipe-sha256 HASH --target-sha256 HASH --tape-sha256 HASH [--bridge-capsule FILE --bridge-sha256 HASH] [--callback-block B] [--queue-capacity N] [--save-paused] [--json]";
const CHECK_HELP: &str = "live-interpolation-play queue-check CHECKPOINT --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-sha256 HASH] [--json]";
const MIGRATE_HELP: &str = "live-interpolation-play queue-migrate CHECKPOINT NEW_RECIPE PLAN NEW.audlive --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-sha256 HASH] --new-recipe-sha256 HASH --new-target-sha256 HASH [--new-bridge-sha256 HASH] --plan-sha256 HASH [--json]\nMigrate saved state and the published packet queue. An explicit HI009 rate plan retimes the transport queue and starts a new device origin. Supply independently trusted recipe, DLL and capsule digests. No DLL is loaded.";
const MIGRATION_CHECK_HELP: &str = "live-interpolation-play queue-migration-check CHECKPOINT NEW_RECIPE PLAN --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-sha256 HASH] --new-recipe-sha256 HASH --new-target-sha256 HASH [--new-bridge-sha256 HASH] --plan-sha256 HASH [--json]\nValidate a saved queue migration and predict the resulting checkpoint SHA-256 without creating a file.";
const RESUME_HELP: &str = "live-interpolation-play queue-resume DLL CHECKPOINT NEW.wav --native-dir DIRECTORY --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-capsule FILE --bridge-sha256 HASH] [--device-frame U64] [--paused-frames N] [--callback-block B] [--json]";
const DEVICE_HELP: &str = "live-interpolation-play device-queue-resume DLL CHECKPOINT NEW.wav --native-dir DIRECTORY --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-capsule FILE --bridge-sha256 HASH] [--paused-frames N] [--callback-block B] [--json]";

pub(crate) fn help(command: &str) -> Option<&'static str> {
    match command {
        "queue-capture" => Some(CAPTURE_HELP),
        "queue-check" => Some(CHECK_HELP),
        "queue-migrate" => Some(MIGRATE_HELP),
        "queue-migration-check" => Some(MIGRATION_CHECK_HELP),
        "queue-resume" => Some(RESUME_HELP),
        "device-queue-resume" => Some(DEVICE_HELP),
        _ => None,
    }
}

pub(crate) fn run(command: &str, args: &[String], json: bool) -> Result<String, Failure> {
    let count = match command {
        "queue-capture" | "queue-migrate" => 4,
        "queue-check" => 1,
        _ => 3,
    };
    if args.len() < count || args[..count].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            format!("{command} requires {} positional arguments", count),
        ));
    }
    match command {
        "queue-capture" => capture(args, json),
        "queue-check" => check(args, json),
        "queue-migrate" | "queue-migration-check" => migrate(command, args, json),
        _ => resume(command, args, json),
    }
}

fn read_pinned(path: &str, maximum: usize, pin: &str, label: &str) -> Result<Vec<u8>, Failure> {
    if !is_digest(pin) {
        return Err(fail(
            "argument",
            format!("{label} pin requires canonical SHA-256"),
        ));
    }
    let bytes = interpolation_session_store::read_regular(Path::new(path), maximum)
        .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&bytes) != pin {
        return Err(fail("binding", format!("{label} digest differs")));
    }
    Ok(bytes)
}

fn timestamp(text: &str) -> Option<u64> {
    text.parse::<u64>()
        .ok()
        .filter(|value| value.to_string() == text)
}

fn tape(bytes: &[u8]) -> Result<Vec<Update>, Failure> {
    let text = std::str::from_utf8(bytes)
        .ok()
        .filter(|text| text.is_ascii() && text.ends_with('\n'))
        .and_then(|text| text.strip_prefix(TAPE_HEADER))
        .ok_or_else(|| fail("input", "expected ASCII LF live packet tape version 1"))?;
    let mut updates = Vec::new();
    for (line, text) in text.split_terminator('\n').enumerate() {
        let failure = || {
            fail(
                "input",
                format!("invalid live packet tape row {}", line + 2),
            )
        };
        let word = |value: &str| {
            if value == "-" {
                return Ok(None);
            }
            u32::from_str_radix(value, 16)
                .ok()
                .filter(|word| format!("{word:08x}") == value)
                .map(Some)
                .ok_or_else(failure)
        };
        let fields: Vec<_> = text.splitn(5, ' ').collect();
        let [frame, id, target, duration] = fields.as_slice() else {
            return Err(failure());
        };
        let frame = timestamp(frame).ok_or_else(failure)?;
        let id = timestamp(id)
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(failure)?;
        let target = word(target)?;
        let duration = word(duration)?;
        if (target.is_none() && duration.is_none())
            || updates
                .last()
                .is_some_and(|last: &Update| frame < last.frame)
        {
            return Err(failure());
        }
        updates.push(Update {
            frame,
            id,
            target,
            duration,
        });
    }
    Ok(updates)
}

fn create_namespace<'a>(
    output: &Path,
    extension: &str,
    opts: &BTreeMap<&str, &'a str>,
) -> Result<&'a Path, Failure> {
    if output.extension().and_then(|ext| ext.to_str()) != Some(extension) {
        return Err(fail(
            "input",
            format!("output requires a fresh .{extension} path"),
        ));
    }
    let native = Path::new(required(opts, "--native-dir")?);
    if fresh(output)? == fresh(native)? {
        return Err(fail("input", "native namespace and output must differ"));
    }
    fs::create_dir(native).map_err(|error| fail("setup", error.to_string()))?;
    Ok(native)
}

fn shape(recipe: &Recipe) -> Result<usize, Failure> {
    let channels = recipe.program().outputs.len();
    if recipe.program().inputs.len() > 1 || !(1..=2).contains(&channels) {
        return Err(fail(
            "binding",
            "queue playback requires zero or one zero-filled input and one or two outputs",
        ));
    }
    Ok(channels)
}

#[derive(Default)]
struct Progress {
    callbacks: u64,
    retired: u64,
    late: u64,
    deferred: u64,
}

struct Renderer {
    input_count: usize,
    channels: usize,
    block: usize,
    silence: Vec<f32>,
    scratch: [Vec<f32>; 2],
    progress: Progress,
}

impl Renderer {
    fn new(recipe: &Recipe, block: usize) -> Self {
        Self {
            input_count: recipe.program().inputs.len(),
            channels: recipe.program().outputs.len(),
            block,
            silence: vec![0.0; block],
            scratch: [vec![0.0; block], vec![0.0; block]],
            progress: Progress::default(),
        }
    }

    fn render(&mut self, live: &mut BoundLive<'_>, count: usize) -> Result<(), Failure> {
        let clock = live.clock();
        let ins = [&self.silence[..count]];
        let mut views: [&mut [f32]; 2] = Default::default();
        for (view, plane) in views.iter_mut().zip(&mut self.scratch) {
            *view = &mut plane[..count];
        }
        accounting::begin();
        let result = live.process_at(
            clock.device_frame,
            &ins[..self.input_count],
            &mut views[..self.channels],
        );
        let traffic = accounting::end();
        let stats =
            result.map_err(|error| handoff_fault("processing", format!("{error:?}"), live))?;
        if traffic != (0, 0) {
            return Err(handoff_fault(
                "processing",
                "live queue callback allocated or freed memory",
                live,
            ));
        }
        self.progress.retired += u64::from(stats.retired);
        self.progress.late += u64::from(stats.late_packets);
        self.progress.deferred += u64::from(stats.deferred);
        self.progress.callbacks += 1;
        Ok(())
    }

    fn advance(
        &mut self,
        live: &mut BoundLive<'_>,
        frames: usize,
        mut destination: Option<&mut Vec<f32>>,
        mut fill_to: impl FnMut(u64) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let mut remaining = frames;
        while remaining != 0 {
            let clock = live.clock();
            let count = remaining.min(self.block);
            if clock.playing {
                fill_to(clock.transport_frame + count as u64)?;
            }
            self.render(live, count)?;
            if let Some(output) = destination.as_deref_mut() {
                for frame in 0..count {
                    output.extend(
                        self.scratch[..self.channels]
                            .iter()
                            .map(|plane| plane[frame]),
                    );
                }
            }
            remaining -= count;
        }
        Ok(())
    }
}

fn publish(
    output: &Path,
    extension: &str,
    bytes: &[u8],
    live: &BoundLive<'_>,
) -> Result<(), Failure> {
    interpolation_session_store::write_new(output, extension, bytes).map_err(|error| {
        let mut failure = handoff_fault("publication", error.message, live);
        failure.partial = error.created;
        failure.created = error.created;
        failure
    })
}

fn capture(args: &[String], json: bool) -> Result<String, Failure> {
    let options = command_options_with_flags(
        args,
        4,
        &[
            "--frame",
            "--native-dir",
            "--recipe-sha256",
            "--target-sha256",
            "--tape-sha256",
            "--bridge-capsule",
            "--bridge-sha256",
            "--callback-block",
            "--queue-capacity",
        ],
        &["--save-paused"],
    )?;
    let (pins, capsule) = bindings(&options, "", "queue-capture")?;
    let bytes = read_pinned(
        &args[1],
        interpolation_session_store::MAX_BYTES,
        pins.recipe,
        "recipe",
    )?;
    let recipe = Recipe::parse(&bytes).map_err(|error| fail("binding", error.to_string()))?;
    shape(&recipe)?;
    let config = recipe.config();
    let frame = integer(required(&options, "--frame")?, config.total)?;
    let block = block(&options, "--callback-block", config.block)?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, MAX_QUEUE as u32))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }
    let tape_pin = required(&options, "--tape-sha256")?;
    let updates = tape(&read_pinned(
        &args[2],
        MAX_TAPE_BYTES,
        tape_pin,
        "packet tape",
    )?)?;
    let output = Path::new(&args[3]);
    let native = create_namespace(output, "audlive", &options)?;
    let opened = open_artifacts(&args[0], capsule, pins, bytes, &native.join("bridge"))?;
    let (producer, mut live) =
        BoundLive::prepare(opened.endpoint(), capacity).map_err(|error| fail("setup", error))?;
    let mut worker = start_worker(producer, 0, updates, 256)?;
    let mut renderer = Renderer::new(&recipe, block);
    renderer.advance(&mut live, frame as usize, None, |through| {
        fill(&worker, through).map(|_| ())
    })?;
    let progress = renderer.progress;
    let ready = request_fill(&worker, Request::FillAll)?;
    if stop_worker(&mut worker)? != ready.total {
        return Err(handoff_fault(
            "producer",
            "packet tape remainder exceeds queue capacity at the checkpoint",
            &live,
        ));
    }
    if options.contains_key("--save-paused") {
        live.set_playing(false)
            .map_err(|error| handoff_fault("processing", format!("{error:?}"), &live))?;
    }
    let saved = live
        .capture_queue()
        .map_err(|error| handoff_fault("checkpoint", error, &live))?;
    if progress.retired + saved.queued() as u64 != ready.total as u64 {
        return Err(handoff_fault(
            "checkpoint",
            "published and captured packet counts differ",
            &live,
        ));
    }
    let data = saved.encode();
    publish(output, "audlive", &data, &live)?;
    if !json {
        return Ok(format!(
            "saved {frame} live frames and {} queued packets to {}",
            saved.queued(),
            output.display()
        ));
    }
    Ok(format!(
        "{{\"schema\":\"{SCHEMA}\",\"operation\":\"queue-capture\",\"ok\":true,{},\"tape_sha256\":{},\"retired_packets\":{},\"callbacks\":{},\"output\":{}}}",
        checkpoint_fields(&saved, &data, pins), quote(tape_pin), progress.retired, progress.callbacks, quote(&output.to_string_lossy()),
    ))
}

fn parse_saved(
    path: &str,
    pin: &str,
    pins: Expected<'_>,
) -> Result<(Vec<u8>, QueueCheckpoint), Failure> {
    let bytes = read_pinned(path, MAX_BYTES, pin, "live checkpoint")?;
    let saved = QueueCheckpoint::parse(&bytes, pins).map_err(|error| fail("checkpoint", error))?;
    Ok((bytes, saved))
}

fn checkpoint_fields(saved: &QueueCheckpoint, bytes: &[u8], pins: Expected<'_>) -> String {
    let clock = saved.clock();
    let bridge = pins.bridge.map_or_else(|| "null".into(), quote);
    format!(
        concat!("\"checkpoint_sha256\":{},\"recipe_sha256\":{},\"target_sha256\":{},\"capsule_sha256\":{},",
        "\"saved_device_frame\":{},\"saved_transport_frame\":{},\"saved_generation\":{},\"saved_playing\":{},",
        "\"queued_packets\":{},\"queue_capacity\":{}"),
        quote(&sha256(bytes)), quote(pins.recipe), quote(pins.target), bridge,
        quote(&clock.device_frame.to_string()), clock.transport_frame, quote(&clock.generation.to_string()),
        clock.playing, saved.queued(), saved.capacity(),
    )
}

fn check(args: &[String], json: bool) -> Result<String, Failure> {
    let options = command_options(
        args,
        1,
        &[
            "--checkpoint-sha256",
            "--recipe-sha256",
            "--target-sha256",
            "--bridge-sha256",
        ],
    )?;
    let pins = Expected {
        recipe: required(&options, "--recipe-sha256")?,
        target: required(&options, "--target-sha256")?,
        bridge: options.get("--bridge-sha256").copied(),
    };
    let (bytes, saved) = parse_saved(&args[0], required(&options, "--checkpoint-sha256")?, pins)?;
    Ok(if json {
        format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"queue-check\",\"ok\":true,{},\"native_load_attempted\":false}}", checkpoint_fields(&saved, &bytes, pins))
    } else {
        format!(
            "checked live transport frame {} with {} queued packets",
            saved.clock().transport_frame,
            saved.queued()
        )
    })
}

fn migrate(command: &str, args: &[String], json: bool) -> Result<String, Failure> {
    let check = command == "queue-migration-check";
    let options = command_options(
        args,
        if check { 3 } else { 4 },
        &[
            "--checkpoint-sha256",
            "--recipe-sha256",
            "--target-sha256",
            "--bridge-sha256",
            "--new-recipe-sha256",
            "--new-target-sha256",
            "--new-bridge-sha256",
            "--plan-sha256",
        ],
    )?;
    let old = Expected {
        recipe: required(&options, "--recipe-sha256")?,
        target: required(&options, "--target-sha256")?,
        bridge: options.get("--bridge-sha256").copied(),
    };
    let new = Expected {
        recipe: required(&options, "--new-recipe-sha256")?,
        target: required(&options, "--new-target-sha256")?,
        bridge: options.get("--new-bridge-sha256").copied(),
    };
    let checkpoint_pin = required(&options, "--checkpoint-sha256")?;
    let (_, saved) = parse_saved(&args[0], checkpoint_pin, old)?;
    let recipe = read_pinned(
        &args[1],
        interpolation_session_store::MAX_BYTES,
        new.recipe,
        "destination recipe",
    )?;
    let plan_pin = required(&options, "--plan-sha256")?;
    let plan = Plan::parse(&read_pinned(
        &args[2],
        MAX_PLAN_BYTES,
        plan_pin,
        "migration plan",
    )?)
    .map_err(|error| fail("plan", error))?;
    let migrated = saved
        .migrate(recipe, new, &plan)
        .map_err(|error| fail("migration", error))?;
    let bytes = migrated.encode();
    let output = (!check).then(|| Path::new(&args[3]));
    if let Some(output) = output {
        interpolation_session_store::write_new(output, "audlive", &bytes).map_err(|error| {
            let mut failure = fail("publication", error.message);
            failure.partial = error.created;
            failure.created = error.created;
            failure
        })?;
    }
    Ok(if json {
        let rate_change = plan.rate_change().map_or_else(String::new, |(old, new)| {
            let source = saved.clock();
            let destination = migrated.clock();
            format!(
                ",\"sample_rate_change\":{{\"old_hz\":{old},\"new_hz\":{new},\"old_frame\":{},\"new_frame\":{},\"old_device_frame\":{},\"new_device_frame\":{}}}",
                source.transport_frame, destination.transport_frame,
                quote(&source.device_frame.to_string()), quote(&destination.device_frame.to_string()),
            )
        });
        let publication = if check {
            format!(
                ",\"published\":false,\"migration_plan_version\":{}",
                plan.version()
            )
        } else {
            String::new()
        };
        let path = output.map_or_else(|| "null".into(), |path| quote(&path.to_string_lossy()));
        format!(
            "{{\"schema\":\"{SCHEMA}\",\"operation\":\"{command}\",\"ok\":true,{},\"source_checkpoint_sha256\":{},\"migration_plan_sha256\":{},\"sample_rate\":{},\"output\":{path},\"native_load_attempted\":false,\"audio_processed\":false{rate_change}{publication}}}",
            checkpoint_fields(&migrated, &bytes, new), quote(checkpoint_pin), quote(plan_pin),
            migrated.recipe().config().rate,
        )
    } else {
        let frame = migrated.clock().transport_frame;
        let count = migrated.queued();
        match output {
            Some(output) => format!("migrated live transport frame {frame} with {count} queued packets to {}", output.display()),
            None => format!("checked live queue migration at transport frame {frame} with {count} queued packets. Predicted SHA-256 {}", sha256(&bytes)),
        }
    })
}

fn resume(command: &str, args: &[String], json: bool) -> Result<String, Failure> {
    let device = command == "device-queue-resume";
    if device && !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(fail("setup", "device queue resume requires Windows x64"));
    }
    let options = command_options(
        args,
        3,
        &[
            "--native-dir",
            "--checkpoint-sha256",
            "--recipe-sha256",
            "--target-sha256",
            "--bridge-capsule",
            "--bridge-sha256",
            "--device-frame",
            "--paused-frames",
            "--callback-block",
        ],
    )?;
    let (pins, capsule) = bindings(&options, "", command)?;
    let (bytes, saved) = parse_saved(&args[1], required(&options, "--checkpoint-sha256")?, pins)?;
    let config = saved.recipe().config();
    let channels = shape(saved.recipe())?;
    let clock = saved.clock();
    let block = block(&options, "--callback-block", config.block)?;
    let frames = u64::from(config.total) - clock.transport_frame;
    let paused = options
        .get("--paused-frames")
        .map_or(Ok(0), |value| integer(value, 1_000_000))?;
    if clock.playing && paused != 0 {
        return Err(fail(
            "argument",
            "paused frames require a saved paused owner",
        ));
    }
    if device && (options.contains_key("--device-frame") || channels != 2 || frames == 0) {
        return Err(fail("binding", "WASAPI queue resume requires a nonempty stereo suffix and starts its device clock at zero"));
    }
    let default_stamp = if device { 0 } else { clock.device_frame };
    let device_start = options
        .get("--device-frame")
        .map_or(Ok(default_stamp), |value| {
            timestamp(value).ok_or_else(|| fail("argument", "device frame must be canonical u64"))
        })?;
    device_start
        .checked_add(frames + u64::from(paused))
        .ok_or_else(|| fail("argument", "resumed device frame would overflow"))?;
    let output = Path::new(&args[2]);
    let native = create_namespace(output, "wav", &options)?;
    let opened = open_artifacts(
        &args[0],
        capsule,
        pins,
        saved.recipe_bytes().to_vec(),
        &native.join("bridge"),
    )?;
    let (producer, mut live) = BoundLive::resume_queue(opened.endpoint(), &saved, device_start)
        .map_err(|error| fail("restore", error))?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact((frames as usize + paused as usize) * channels)
        .map_err(|error| fail("setup", error.to_string()))?;
    let mut renderer = Renderer::new(saved.recipe(), block);
    let device_receipt = if device {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            samples.resize((frames as usize + paused as usize) * 2, 0.0);
            let primed = play_on_device(&mut live, &mut renderer, paused, &mut samples)?;
            format!(",\"primed_frames\":{primed},\"drained\":true")
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        unreachable!()
    } else {
        renderer.advance(&mut live, paused as usize, Some(&mut samples), |_| Ok(()))?;
        live.set_playing(true)
            .map_err(|error| handoff_fault("processing", format!("{error:?}"), &live))?;
        renderer.advance(&mut live, frames as usize, Some(&mut samples), |_| Ok(()))?;
        String::new()
    };
    let progress = renderer.progress;
    let terminal = live
        .capture_queue()
        .map_err(|error| handoff_fault("checkpoint", error, &live))?;
    if terminal.queued() != producer.queued_approx()
        || terminal.queued() as u64 + progress.retired != saved.queued() as u64
    {
        return Err(handoff_fault(
            "checkpoint",
            "resumed and remaining packet counts differ",
            &live,
        ));
    }
    let wav = encode_wav_channels(&samples, channels as u16, config.rate)
        .map_err(|error| handoff_fault("publication", error, &live))?;
    publish(output, "wav", &wav, &live)?;
    if !json {
        return Ok(format!(
            "resumed {frames} transport frames, retired {} packets and wrote {}",
            progress.retired,
            output.display()
        ));
    }
    let final_clock = terminal.clock();
    Ok(format!(
        concat!("{{\"schema\":\"{}\",\"operation\":\"{}\",\"ok\":true,{},",
        "\"device_start\":{},\"device_frame\":{},\"transport_frame\":{},\"generation\":{},",
        "\"frames\":{},\"paused_frames\":{},\"callbacks\":{},\"retired_packets\":{},\"pending_packets\":{},",
        "\"late_packets\":{},\"deferred_callbacks\":{},\"terminal_checkpoint_sha256\":{},",
        "\"prefix_frames_executed\":0,\"callback_allocations\":0,\"callback_frees\":0,\"output\":{},\"wav_sha256\":{}{}}}"),
        SCHEMA, command, checkpoint_fields(&saved, &bytes, pins), quote(&device_start.to_string()),
        quote(&final_clock.device_frame.to_string()), final_clock.transport_frame, quote(&final_clock.generation.to_string()),
        frames, paused, progress.callbacks, progress.retired, terminal.queued(),
        progress.late, progress.deferred, quote(&sha256(&terminal.encode())), quote(&output.to_string_lossy()),
        quote(&sha256(&wav)), device_receipt,
    ))
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn play_on_device(
    live: &mut BoundLive<'_>,
    renderer: &mut Renderer,
    paused: u32,
    samples: &mut [f32],
) -> Result<usize, Failure> {
    let device = crate::wasapi::Device::open().map_err(|error| fail("device", error))?;
    let rate = live.recipe().config().rate;
    if device.rate != rate {
        return Err(fail(
            "binding",
            format!(
                "live checkpoint requires {rate} Hz, endpoint is {} Hz",
                device.rate
            ),
        ));
    }
    let start = live.clock().transport_frame;
    let (report, result) = device.play_reported(
        samples,
        false,
        |_| {},
        |first, _, packet| {
            if live.clock().device_frame != first as u64 {
                return Err("queue playback device frontier differs".into());
            }
            let mut offset = 0;
            while offset * 2 < packet.len() {
                let position = first + offset;
                let hold = (paused as usize).saturating_sub(position);
                let mut count = (packet.len() / 2 - offset).min(renderer.block);
                if hold != 0 {
                    count = count.min(hold);
                } else if !live.clock().playing {
                    live.set_playing(true)
                        .map_err(|error| format!("queue playback unpause: {error:?}"))?;
                }
                renderer
                    .render(live, count)
                    .map_err(|error| error.message)?;
                for (frame, pair) in packet[2 * offset..2 * (offset + count)]
                    .chunks_exact_mut(2)
                    .enumerate()
                {
                    let (left, right) = (renderer.scratch[0][frame], renderer.scratch[1][frame]);
                    if !left.is_finite() || !right.is_finite() {
                        return Err("queue playback produced nonfinite audio".into());
                    }
                    pair.copy_from_slice(&[left, right]);
                }
                offset += count;
            }
            Ok(())
        },
    );
    let confirmed = report.submitted_frames as u64;
    let refusal = |reason| {
        let mut error = fail("device", reason);
        error.device = confirmed;
        error.transport = start + confirmed.saturating_sub(u64::from(paused));
        error.poison = live.is_poisoned();
        error
    };
    result.map_err(|error| refusal(error.to_string()))?;
    if report.submitted_frames * 2 != samples.len() || live.clock().device_frame != confirmed {
        return Err(refusal(
            "queue playback did not reach the confirmed endpoint frontier".into(),
        ));
    }
    Ok(report.primed_frames)
}
