use super::{bindings, block, drive, handoff_fault, open_artifacts, required};
use crate::{
    command_options, fail, fresh, integer,
    interpolation_bridge_store::is_digest,
    interpolation_checkpoint_store::{self, Checkpoint, Expected},
    interpolation_session_store,
    live_interpolation::handoff::BoundLive,
    quote, recipe_updates, sha256, start_worker, stop_worker,
    streamed_interpolation::Dispatch,
    Failure, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{fs, path::Path};

pub const HELP: &str = "live-interpolation-play resume DLL CHECKPOINT NEW.wav --native-dir DIRECTORY --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-capsule FILE --bridge-sha256 HASH] [--device-frame U64] [--callback-block B] [--queue-capacity N] [--json]\nRestore a pinned live owner at the saved transport frame and render the remaining mono suffix.";
pub const DEVICE_HELP: &str = "live-interpolation-play device-resume DLL CHECKPOINT NEW.wav --native-dir DIRECTORY --checkpoint-sha256 HASH --recipe-sha256 HASH --target-sha256 HASH [--bridge-capsule FILE --bridge-sha256 HASH] [--callback-block B] [--queue-capacity N] [--json]\nRestore a pinned live owner and play the remaining stereo suffix at the default Windows endpoint mix rate.";

pub(crate) fn run(args: &[String], device: bool, json: bool) -> Result<String, Failure> {
    if args.len() < 3 || args[..3].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            "resume requires a DLL, checkpoint and fresh WAV",
        ));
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
            "--callback-block",
            "--queue-capacity",
            "--device-frame",
        ],
    )?;
    if device && options.contains_key("--device-frame") {
        return Err(fail(
            "argument",
            "the WASAPI device clock always starts at zero",
        ));
    }
    let device_start = options.get("--device-frame").map_or(Ok(0), |value| {
        value
            .parse::<u64>()
            .ok()
            .filter(|stamp| stamp.to_string() == *value)
            .ok_or_else(|| fail("argument", "device frame must be canonical u64"))
    })?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }
    let (pins, capsule) = bindings(&options, "", "resume")?;
    let checkpoint_pin = required(&options, "--checkpoint-sha256")?;
    if !is_digest(checkpoint_pin) {
        return Err(fail(
            "argument",
            "checkpoint pin must be a canonical SHA-256",
        ));
    }
    let bytes = interpolation_session_store::read_regular(
        Path::new(&args[1]),
        interpolation_checkpoint_store::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&bytes) != checkpoint_pin {
        return Err(fail("binding", "live checkpoint file digest differs"));
    }
    let checkpoint = Checkpoint::parse(
        &bytes,
        Expected {
            recipe: pins.recipe,
            target: pins.target,
            bridge: pins.bridge,
        },
    )
    .map_err(|error| fail("checkpoint", error))?;
    let recipe = checkpoint.recipe();
    let config = recipe.config();
    let start = u64::from(checkpoint.frame());
    let frames = config.total - checkpoint.frame();
    let channels = if device { 2 } else { 1 };
    if recipe.program().inputs.len() > 1
        || recipe.program().outputs.len() != channels
        || (device && frames == 0)
    {
        return Err(fail(
            "binding",
            if device {
                "device resume requires zero or one zero input and a nonempty stereo suffix"
            } else {
                "headless resume requires zero or one zero input and one output"
            },
        ));
    }
    let block = block(&options, "--callback-block", config.block)?;
    let output = Path::new(&args[2]);
    if output.extension().and_then(|value| value.to_str()) != Some("wav") {
        return Err(fail("input", "resume output requires a fresh .wav path"));
    }
    let native = Path::new(required(&options, "--native-dir")?);
    if fresh(output)? == fresh(native)? {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    fs::create_dir(native).map_err(|error| fail("setup", error.to_string()))?;
    let opened = open_artifacts(
        &args[0],
        capsule,
        pins,
        checkpoint.recipe_bytes().to_vec(),
        &native.join("bridge"),
    )?;
    let (producer, mut live) =
        BoundLive::resume(opened.endpoint(), &checkpoint, device_start, capacity)
            .map_err(|error| fail("restore", error))?;
    let records = recipe_updates(recipe, start);
    let packets = records.len() as u64;
    let (samples, callbacks, primed): (Vec<f32>, u64, Option<usize>) = if device {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            let (samples, callbacks, primed) =
                super::device::resume_device(producer, &mut live, block, records)?;
            (samples, callbacks as u64, Some(primed))
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        unreachable!("device resume is only dispatched on Windows x64")
    } else {
        let mut worker = start_worker(producer, 0, records, 256)?;
        let (samples, retired, callbacks) =
            drive(&mut live, &worker, u64::from(config.total), block)?;
        if stop_worker(&mut worker)? as u64 != packets || retired != packets {
            return Err(handoff_fault(
                "producer",
                "resumed producer history differs",
                &live,
            ));
        }
        (samples, callbacks, None)
    };
    let terminal = live
        .capture()
        .map_err(|error| handoff_fault("checkpoint", error, &live))?;
    let wav = encode_wav_channels(&samples, channels as u16, config.rate)
        .map_err(|error| handoff_fault("publication", error, &live))?;
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|error| {
        let mut result = handoff_fault("publication", error.message, &live);
        result.partial = error.created;
        result.created = error.created;
        result
    })?;
    if !json {
        return Ok(format!("resumed transport frame {start} at device frame {device_start} and wrote {frames} frames to {}", output.display()));
    }
    let (operation, backend) = if device {
        ("device-resume", "wasapi-shared-event")
    } else {
        ("live-resume", "headless")
    };
    let device_field = primed.map_or_else(String::new, |frames| {
        format!(",\"primed_frames\":{frames},\"drained\":true")
    });
    let clock = live.clock();
    let capsule_sha = opened.pins.bridge.map_or_else(|| "null".into(), quote);
    let dispatch = if live.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    Ok(format!(
        concat!("{{\"schema\":\"{}\",\"operation\":\"{}\",\"ok\":true,\"backend\":\"{}\",",
        "\"checkpoint_sha256\":{},\"recipe_sha256\":{},\"target_sha256\":{},\"capsule_sha256\":{},",
        "\"terminal_checkpoint_sha256\":{},\"sample_rate\":{},\"channels\":{},\"imported_frame\":{},",
        "\"device_start\":{},\"device_frame\":{},\"transport_frame\":{},\"generation\":{},",
        "\"frames\":{},\"dispatch_used\":{},\"callbacks\":{},\"packets\":{},\"prefix_frames_executed\":0,",
        "\"processing_allocations\":0,\"processing_frees\":0,\"output\":{},\"wav_sha256\":{}{}}}"),
        SCHEMA, operation, backend, quote(checkpoint_pin), quote(opened.pins.recipe), quote(opened.pins.target), capsule_sha,
        quote(&sha256(&terminal.encode())), config.rate, channels, start, quote(&device_start.to_string()), quote(&clock.device_frame.to_string()),
        clock.transport_frame, clock.generation, frames, quote(dispatch), callbacks, packets,
        quote(&output.to_string_lossy()), quote(&sha256(&wav)), device_field,
    ))
}
