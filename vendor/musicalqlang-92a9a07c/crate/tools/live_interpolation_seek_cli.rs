use super::{bindings, block, drive, fill, handoff_fault, open_artifacts, required};
use crate::{
    accounting, command_options, fail, fresh, integer,
    interpolation_bridge_store::is_digest,
    interpolation_checkpoint_store::{self, Checkpoint},
    interpolation_session_store::{self, Recipe},
    live_interpolation::{
        handoff::{BoundLive, SeekInput},
        Producer,
    },
    quote, recipe_updates, sha256, start_worker, stop_worker,
    streamed_interpolation::Dispatch,
    Failure, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{fs, path::Path};

pub const HELP: &str = "live-interpolation-play seek DLL RECIPE NEW.wav --source-frame F --destination-frame F --native-dir DIRECTORY --recipe-sha256 HASH --target-sha256 HASH [--anchor FILE --anchor-sha256 HASH] [--bridge-capsule FILE --bridge-sha256 HASH] [--callback-block B] [--queue-capacity N] [--json]\nPlay to the source frame, seek within the pinned recipe, then play through its end. The mono WAV records both played segments.";

pub const DEVICE_HELP: &str = "live-interpolation-play device-seek DLL RECIPE NEW.wav --source-frame F --destination-frame F --native-dir DIRECTORY --recipe-sha256 HASH --target-sha256 HASH [--anchor FILE --anchor-sha256 HASH] [--bridge-capsule FILE --bridge-sha256 HASH] [--callback-block B] [--queue-capacity N] [--json]\nSeek during default Windows stereo endpoint playback after a confirmed source prefix. Replay prepares the destination before playback starts.";

pub(super) struct Seek<'a> {
    pub from: u32,
    pub to: u32,
    pub anchor: Option<&'a Checkpoint>,
    pub block: usize,
    pub capacity: usize,
}

pub(super) struct Playback {
    pub samples: Vec<f32>,
    pub source_callbacks: u64,
    pub destination_callbacks: u64,
    pub destination_packets: u64,
    pub canceled: u64,
    pub checkpoint: String,
    pub first_destination_submission: Option<usize>,
}

pub(crate) fn run(args: &[String], device: bool, json: bool) -> Result<String, Failure> {
    if args.len() < 3 || args[..3].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            "seek requires a DLL, recipe and fresh WAV",
        ));
    }
    let options = command_options(
        args,
        3,
        &[
            "--source-frame",
            "--destination-frame",
            "--native-dir",
            "--recipe-sha256",
            "--target-sha256",
            "--anchor",
            "--anchor-sha256",
            "--bridge-capsule",
            "--bridge-sha256",
            "--callback-block",
            "--queue-capacity",
        ],
    )?;
    let (pins, capsule) = bindings(&options, "", "seek")?;
    let bytes = interpolation_session_store::read_regular(
        Path::new(&args[1]),
        interpolation_session_store::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&bytes) != pins.recipe {
        return Err(fail("binding", "seek recipe digest differs"));
    }
    let recipe = Recipe::parse(&bytes).map_err(|error| fail("binding", error.to_string()))?;
    let channels = if device { 2 } else { 1 };
    if recipe.program().inputs.len() > 1 || recipe.program().outputs.len() != channels {
        return Err(fail(
            "binding",
            "seek requires zero or one zero-filled input and the selected mono or stereo output shape",
        ));
    }
    let config = recipe.config();
    let from = integer(required(&options, "--source-frame")?, config.total)?;
    let to = integer(required(&options, "--destination-frame")?, config.total)?;
    let anchor_pin = options.get("--anchor-sha256").copied();
    let anchor = match (options.get("--anchor"), anchor_pin) {
        (Some(path), Some(hash)) if is_digest(hash) => {
            let bytes = interpolation_session_store::read_regular(
                Path::new(path),
                interpolation_checkpoint_store::MAX_BYTES,
            )
            .map_err(|error| fail("input", error.to_string()))?;
            if sha256(&bytes) != hash {
                return Err(fail("binding", "seek checkpoint digest differs"));
            }
            let saved =
                Checkpoint::parse(&bytes, pins).map_err(|error| fail("checkpoint", error))?;
            if saved.frame() > to {
                return Err(fail(
                    "checkpoint",
                    "seek checkpoint is after the destination frame",
                ));
            }
            Some(saved)
        }
        (None, None) => None,
        _ => {
            return Err(fail(
                "argument",
                "seek requires a paired checkpoint file and canonical SHA-256",
            ))
        }
    };
    let block = block(&options, "--callback-block", config.block)?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }
    let output = Path::new(&args[2]);
    if output.extension().and_then(|value| value.to_str()) != Some("wav") {
        return Err(fail("input", "seek output requires a fresh .wav path"));
    }
    let native = Path::new(required(&options, "--native-dir")?);
    if fresh(output)? == fresh(native)? {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    fs::create_dir(native).map_err(|error| fail("setup", error.to_string()))?;
    let opened = open_artifacts(&args[0], capsule, pins, bytes, &native.join("bridge"))?;
    let (producer, mut live) =
        BoundLive::prepare(opened.endpoint(), capacity).map_err(|error| fail("setup", error))?;
    let seek = Seek {
        from,
        to,
        anchor: anchor.as_ref(),
        block,
        capacity,
    };
    let (playback, operation) = if device {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            (
                super::device::seek_device(&mut live, producer, seek)?,
                "device-seek",
            )
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        unreachable!("device seek is only dispatched on Windows x64")
    } else {
        (seek_headless(&mut live, producer, seek)?, "live-seek")
    };
    let terminal = live
        .capture()
        .map_err(|error| handoff_fault("checkpoint", error, &live))?;
    let wav = encode_wav_channels(&playback.samples, channels as u16, config.rate)
        .map_err(|error| handoff_fault("publication", error, &live))?;
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|error| {
        let mut result = handoff_fault("publication", error.message, &live);
        result.partial = error.created;
        result.created = error.created;
        result
    })?;
    let anchor_frame = anchor.as_ref().map_or(0, Checkpoint::frame);
    let replay = to - anchor_frame;
    let frames = playback.samples.len() / channels;
    if !json {
        return Ok(format!(
            "sought from transport frame {from} to {to} at device frame {from} after replaying {replay} frames and wrote {frames} frames to {}",
            output.display()
        ));
    }
    let clock = live.clock();
    let capsule_sha = pins.bridge.map_or_else(|| "null".into(), quote);
    let anchor_sha = anchor_pin.map_or_else(|| "null".into(), quote);
    let dispatch = if live.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    let device_receipt = playback
        .first_destination_submission
        .map_or_else(String::new, |end| {
            format!(",\"first_replacement_release_end\":{end},\"drained\":true")
        });
    Ok(format!(
        concat!("{{\"schema\":\"{}\",\"operation\":\"{}\",\"ok\":true,",
        "\"recipe_sha256\":{},\"target_sha256\":{},\"capsule_sha256\":{},",
        "\"source_frame\":{},\"destination_frame\":{},\"anchor_frame\":{},\"anchor_sha256\":{},\"replayed_frames\":{},",
        "\"activation_device_frame\":{},\"device_frame\":{},\"transport_frame\":{},\"generation\":{},",
        "\"source_pending_canceled\":{},\"source_callbacks\":{},\"destination_callbacks\":{},\"destination_packets\":{},",
        "\"checkpoint_sha256\":{},\"terminal_checkpoint_sha256\":{},\"sample_rate\":{},\"channels\":{},",
        "\"frames\":{},\"dispatch_used\":{},\"callback_allocations\":0,\"callback_frees\":0,",
        "\"output\":{},\"wav_sha256\":{}{}}}"),
        SCHEMA, operation, quote(pins.recipe), quote(pins.target), capsule_sha,
        from, to, anchor_frame, anchor_sha, replay, quote(&from.to_string()),
        quote(&clock.device_frame.to_string()), clock.transport_frame, clock.generation, playback.canceled,
        playback.source_callbacks, playback.destination_callbacks, playback.destination_packets, quote(&playback.checkpoint),
        quote(&sha256(&terminal.encode())), config.rate, channels, frames, quote(dispatch),
        quote(&output.to_string_lossy()), quote(&sha256(&wav)), device_receipt,
    ))
}

fn seek_headless(
    live: &mut BoundLive<'_>,
    producer: Producer,
    seek: Seek<'_>,
) -> Result<Playback, Failure> {
    let Seek {
        from,
        to,
        anchor,
        block,
        capacity,
    } = seek;
    let recipe = live.recipe();
    let end = u64::from(recipe.config().total);
    let records = recipe_updates(recipe, u64::from(to));
    let mut worker = start_worker(producer, 0, recipe_updates(recipe, 0), 256)?;
    let (mut samples, source_packets, source_callbacks) =
        drive(live, &worker, u64::from(from), block)?;
    let ready = fill(&worker, u64::MAX)?;
    let mut pending = Some(
        live.prepare_seek(to, anchor, SeekInput::Silence, capacity)
            .map_err(|error| handoff_fault("seek", error, live))?,
    );
    accounting::begin();
    let activation = live.commit_handoff(&mut pending);
    let traffic = accounting::end();
    let activation =
        activation.map_err(|error| handoff_fault("activation", format!("{error:?}"), live))?;
    if traffic != (0, 0)
        || source_packets + activation.canceled_visible != ready.published as u64
        || stop_worker(&mut worker)? != ready.published
    {
        return Err(handoff_fault(
            "activation",
            "seek activation or source packet accounting differs",
            live,
        ));
    }
    drop(activation.retired);
    let count = records.len() as u64;
    let mut worker = start_worker(
        activation.producer,
        activation.destination.generation,
        records,
        256,
    )?;
    let (suffix, destination_packets, destination_callbacks) = drive(live, &worker, end, block)?;
    if stop_worker(&mut worker)? as u64 != count || destination_packets != count {
        return Err(handoff_fault(
            "producer",
            "seek destination packet accounting differs",
            live,
        ));
    }
    samples.extend(suffix);
    Ok(Playback {
        samples,
        source_callbacks,
        destination_callbacks,
        destination_packets,
        canceled: activation.canceled_visible,
        checkpoint: activation.checkpoint_sha256,
        first_destination_submission: None,
    })
}
