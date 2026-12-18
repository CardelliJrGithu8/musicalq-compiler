use super::{
    accounting, command_options, fail, fresh, integer, quote, recipe_updates, sha256, start_worker,
    stop_worker, Failure, Ready, Request, Worker, SCHEMA,
};
use crate::{
    checkpoint_library::PinnedModule,
    interpolation_bridge_store::is_digest,
    interpolation_checkpoint_store::Expected,
    interpolation_migration::{self, Plan},
    interpolation_session_store,
    live_interpolation::handoff::{BoundLive, Endpoint},
    streamed_interpolation::{Bridge, BridgePin, Dispatch},
    wave_store,
};
use std::{collections::BTreeMap, fs, path::Path};

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "live_interpolation_device_handoff.rs"]
pub(super) mod device;

#[cfg(all(windows, target_arch = "x86_64"))]
#[path = "live_interpolation_midi.rs"]
pub(super) mod midi;

#[path = "live_interpolation_resume_cli.rs"]
pub(super) mod resume;

#[path = "live_interpolation_seek_cli.rs"]
pub(super) mod seek;

#[path = "live_interpolation_queue_cli.rs"]
pub(super) mod queue;

pub const HELP: &str = "live-interpolation-play handoff OLD.dll OLD_RECIPE NEW.dll NEW_RECIPE PLAN NEW.wav --source-frame F --destination-device-frame F --native-dir DIRECTORY --old-recipe-sha256 HASH --old-target-sha256 HASH --new-recipe-sha256 HASH --new-target-sha256 HASH --plan-sha256 HASH [--old-bridge-capsule FILE --old-bridge-sha256 HASH] [--new-bridge-capsule FILE --new-bridge-sha256 HASH] [--source-block B] [--destination-block B] [--queue-capacity N] [--json]";

fn typed_state_receipt(plan: &Plan) -> String {
    let version = plan.version();
    if version < 4 {
        return String::new();
    }
    let (i32_to_f32, f32_to_i32) = plan.typed_state_counts();
    if i32_to_f32 == 0 && f32_to_i32 == 0 {
        return format!(",\"migration_plan_version\":{version}");
    }
    format!(",\"migration_plan_version\":{version},\"typed_state_conversions\":{{\"i32_to_f32\":{i32_to_f32},\"f32_to_i32\":{f32_to_i32}}}")
}

struct Input<'a> {
    dll: &'a str,
    recipe: &'a str,
    capsule: Option<&'a str>,
    pins: Expected<'a>,
}

fn required<'a>(options: &BTreeMap<&str, &'a str>, key: &str) -> Result<&'a str, Failure> {
    options
        .get(key)
        .copied()
        .ok_or_else(|| fail("argument", format!("{key} is required")))
}

fn input<'a>(
    options: &BTreeMap<&str, &'a str>,
    dll: &'a str,
    recipe: &'a str,
    label: &str,
) -> Result<Input<'a>, Failure> {
    let (pins, capsule) = bindings(options, label, label)?;
    Ok(Input { dll, recipe, capsule, pins })
}

fn bindings<'a>(
    options: &BTreeMap<&str, &'a str>,
    label: &str,
    operation: &str,
) -> Result<(Expected<'a>, Option<&'a str>), Failure> {
    let prefix = if label.is_empty() { String::new() } else { format!("{label}-") };
    let recipe_pin = required(options, &format!("--{prefix}recipe-sha256"))?;
    let target = required(options, &format!("--{prefix}target-sha256"))?;
    let capsule = options
        .get(format!("--{prefix}bridge-capsule").as_str())
        .copied();
    let bridge = options
        .get(format!("--{prefix}bridge-sha256").as_str())
        .copied();
    if capsule.is_some() != bridge.is_some()
        || [Some(recipe_pin), Some(target), bridge]
            .into_iter()
            .flatten()
            .any(|hash| !is_digest(hash))
    {
        return Err(fail(
            "argument",
            format!("{operation} requires exact recipe and DLL pins and paired capsule file and pin"),
        ));
    }
    Ok((
        Expected {
            recipe: recipe_pin,
            target,
            bridge,
        },
        capsule,
    ))
}

struct Opened<'a> {
    recipe: Vec<u8>,
    target: PinnedModule,
    bridge: Option<(Bridge, BridgePin)>,
    pins: Expected<'a>,
}

impl Opened<'_> {
    fn endpoint(&self) -> Endpoint<'_> {
        Endpoint {
            recipe_bytes: &self.recipe,
            pins: Expected {
                recipe: self.pins.recipe,
                target: self.pins.target,
                bridge: self.pins.bridge,
            },
            target: &self.target,
            bridge: self.bridge.as_ref().map(|(bridge, pin)| (bridge, pin)),
        }
    }
}

fn open<'a>(input: Input<'a>, native: &Path) -> Result<Opened<'a>, Failure> {
    let recipe = interpolation_session_store::read_regular(
        Path::new(input.recipe),
        interpolation_session_store::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&recipe) != input.pins.recipe {
        return Err(fail("binding", "handoff recipe digest differs"));
    }
    open_artifacts(input.dll, input.capsule, input.pins, recipe, native)
}

fn open_artifacts<'a>(
    dll: &str,
    capsule: Option<&str>,
    pins: Expected<'a>,
    recipe: Vec<u8>,
    native: &Path,
) -> Result<Opened<'a>, Failure> {
    let target = unsafe { PinnedModule::load_exact(Path::new(dll), pins.target) }
        .map_err(|error| fail("setup", error))?;
    let bridge = capsule
        .zip(pins.bridge)
        .map(|(file, pin)| {
            let loaded = unsafe { Bridge::load_capsule(Path::new(file), pin, native) }?;
            let selected = loaded.pin();
            Ok::<_, String>((loaded, selected))
        })
        .transpose()
        .map_err(|error| fail("setup", error))?;
    Ok(Opened {
        recipe,
        target,
        bridge,
        pins,
    })
}

fn handoff_fault(stage: &'static str, error: impl Into<String>, live: &BoundLive<'_>) -> Failure {
    let mut result = fail(stage, error);
    let clock = live.clock();
    result.device = clock.device_frame;
    result.transport = clock.transport_frame;
    result.poison = live.is_poisoned();
    result
}

fn fill(worker: &Worker, end: u64) -> Result<Ready, Failure> {
    request_fill(worker, Request::Fill(end))
}

fn request_fill(worker: &Worker, request: Request) -> Result<Ready, Failure> {
    worker
        .request
        .send(request)
        .map_err(|error| fail("producer", error.to_string()))?;
    worker
        .ready
        .recv()
        .map_err(|error| fail("producer", error.to_string()))
}

fn drive(
    live: &mut BoundLive<'_>,
    worker: &Worker,
    end: u64,
    block: usize,
) -> Result<(Vec<f32>, u64, u64), Failure> {
    let start = live.clock().transport_frame;
    let mut samples = vec![0.0; (end - start) as usize];
    let input = vec![0.0; block];
    let inputs_count = live.recipe().program().inputs.len();
    let mut retired = 0;
    let mut callbacks = 0;
    for output in samples.chunks_mut(block) {
        let clock = live.clock();
        fill(worker, clock.transport_frame + output.len() as u64)?;
        let inputs = [&input[..output.len()]];
        accounting::begin();
        let result = live.process_at(clock.device_frame, &inputs[..inputs_count], &mut [output]);
        let accounting = accounting::end();
        let stats = result
            .map_err(|error| handoff_fault("processing", format!("callback {error:?}"), live))?;
        if accounting != (0, 0) || stats.late_packets != 0 || stats.deferred {
            return Err(handoff_fault("processing", "handoff callback had allocator traffic or could not deliver its exact event window", live));
        }
        retired += u64::from(stats.retired);
        callbacks += 1;
    }
    Ok((samples, retired, callbacks))
}

fn block(options: &BTreeMap<&str, &str>, key: &str, capacity: u32) -> Result<usize, Failure> {
    let selected = options
        .get(key)
        .map_or(Ok(capacity), |value| integer(value, capacity))?;
    if selected == 0 {
        return Err(fail("argument", "callback block must be positive"));
    }
    Ok(selected as usize)
}

pub(super) fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args.len() < 6 || args[..6].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            "handoff requires both DLLs and recipes, a migration plan and a fresh WAV",
        ));
    }
    let options = command_options(
        args,
        6,
        &[
            "--source-frame",
            "--destination-device-frame",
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
    )?;
    let previous = input(&options, &args[0], &args[1], "old")?;
    let next = input(&options, &args[2], &args[3], "new")?;
    let plan_hash = required(&options, "--plan-sha256")?;
    let plan_bytes = interpolation_session_store::read_regular(
        Path::new(&args[4]),
        interpolation_migration::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if !is_digest(plan_hash) || sha256(&plan_bytes) != plan_hash {
        return Err(fail("binding", "handoff plan digest differs"));
    }
    let plan = Plan::parse(&plan_bytes).map_err(|error| fail("plan", error))?;
    let frame = u64::from(integer(required(&options, "--source-frame")?, u32::MAX)?);
    let input_stamp = required(&options, "--destination-device-frame")?;
    let device_start = input_stamp
        .parse::<u64>()
        .ok()
        .filter(|stamp| stamp.to_string() == input_stamp)
        .ok_or_else(|| fail("argument", "destination device frame must be canonical u64"))?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }

    let output = Path::new(&args[5]);
    if output.extension().and_then(|value| value.to_str()) != Some("wav") {
        return Err(fail("input", "fresh handoff output requires .wav"));
    }
    let output_key = fresh(output)?;
    let directory = Path::new(required(&options, "--native-dir")?);
    if fresh(directory)? == output_key {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    fs::create_dir(directory).map_err(|error| fail("setup", error.to_string()))?;
    let old = open(previous, &directory.join("old"))?;
    let new = open(next, &directory.join("new"))?;
    let (producer, mut live) =
        BoundLive::prepare(old.endpoint(), capacity).map_err(|error| fail("setup", error))?;
    let recipe = live.recipe();
    let source_config = recipe.config();
    if recipe.program().inputs.len() > 1
        || recipe.program().outputs.len() != 1
        || frame > u64::from(source_config.total)
    {
        return Err(fail("binding", "handoff WAV requires zero or one zero input, one output and a frame within the source horizon"));
    }
    let old_block = block(&options, "--source-block", source_config.block)?;
    let mut worker = start_worker(producer, 0, recipe_updates(recipe, 0), 256)?;
    let (prefix, source_retired, source_callbacks) = drive(&mut live, &worker, frame, old_block)?;
    let ready = fill(&worker, u64::MAX)?;
    let prepared = live
        .prepare_handoff(new.endpoint(), &plan, device_start, capacity)
        .map_err(|error| handoff_fault("migration", error, &live))?;
    let new_block = block(
        &options,
        "--destination-block",
        prepared.configured_max_frames(),
    )?;
    let mut candidate = Some(prepared);
    accounting::begin();
    let activation = live.commit_handoff(&mut candidate);
    let swap_counts = accounting::end();
    let activation =
        activation.map_err(|error| handoff_fault("activation", format!("{error:?}"), &live))?;
    if swap_counts != (0, 0)
        || activation.canceled_visible + source_retired != ready.published as u64
    {
        return Err(handoff_fault(
            "activation",
            "handoff allocation or source packet accounting differs",
            &live,
        ));
    }
    if stop_worker(&mut worker)? != ready.published {
        return Err(fail("producer", "old producer join count differs"));
    }
    drop(activation.retired);
    let first = live.clock();
    let config = live.recipe().config();
    let records = recipe_updates(live.recipe(), first.transport_frame);
    let record_count = records.len();
    let mut worker = start_worker(activation.producer, first.generation, records, 256)?;
    let (suffix, retired, callbacks) =
        drive(&mut live, &worker, u64::from(config.total), new_block)?;
    if stop_worker(&mut worker)? != record_count || retired != record_count as u64 {
        return Err(fail(
            "producer",
            "destination suffix publication and retirement counts differ",
        ));
    }
    live.capture()
        .map_err(|error| handoff_fault("processing", error, &live))?;
    let wav = wave_store::encode(&suffix, config.rate)
        .map_err(|error| handoff_fault("processing", error, &live))?;
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|error| {
        let mut result = handoff_fault("publication", error.message, &live);
        result.created = error.created;
        result.partial = error.created;
        result
    })?;
    let last = live.clock();
    let dispatch = if live.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    let origin = activation.source;
    let destination = activation.destination;
    let source_capsule = old.pins.bridge.map_or_else(|| "null".into(), quote);
    let destination_capsule = new.pins.bridge.map_or_else(|| "null".into(), quote);
    let prefix_bytes: Vec<u8> = prefix
        .iter()
        .flat_map(|sample| sample.to_bits().to_le_bytes())
        .collect();
    Ok(if json {
        let typed_state = typed_state_receipt(&plan);
        format!("{{\"schema\":\"{SCHEMA}\",\"ok\":true,\"operation\":\"live-handoff\",\"source_recipe_sha256\":{},\"destination_recipe_sha256\":{},\"source_target_sha256\":{},\"destination_target_sha256\":{},\"source_capsule_sha256\":{source_capsule},\"destination_capsule_sha256\":{destination_capsule},\"migration_plan_sha256\":{},\"checkpoint_sha256\":{},\"source_rate\":{},\"destination_rate\":{},\"source_device_frame\":{},\"source_transport_frame\":{},\"source_generation\":{},\"destination_device_start\":{},\"destination_transport_start\":{},\"generation\":{},\"device_frame\":{},\"transport_frame\":{},\"source_pending_canceled\":{},\"source_callbacks\":{source_callbacks},\"destination_callbacks\":{callbacks},\"destination_packets\":{retired},\"destination_dsp_prefix_frames\":0,\"swap_allocations\":0,\"swap_frees\":0,\"callback_allocations\":0,\"callback_frees\":0,\"producers_joined\":2,\"retired_owner_released\":true,\"dispatch_used\":{},\"source_pcm_sha256\":{},\"output\":{},\"wav_sha256\":{}{typed_state}}}",
            quote(old.pins.recipe),quote(new.pins.recipe),quote(old.target.sha256()),quote(new.target.sha256()),quote(plan_hash),quote(&activation.checkpoint_sha256),
            source_config.rate,config.rate,
            origin.device_frame,origin.transport_frame,origin.generation,destination.device_frame,destination.transport_frame,last.generation,last.device_frame,last.transport_frame,
            activation.canceled_visible,quote(dispatch),quote(&sha256(&prefix_bytes)),quote(&output.to_string_lossy()),quote(&sha256(&wav)))
    } else {
        format!("live handoff moved transport frame {} to {} in generation {} and rendered {} destination samples at {} Hz to {}",origin.transport_frame,destination.transport_frame,last.generation,suffix.len(),config.rate,output.display())
    })
}
