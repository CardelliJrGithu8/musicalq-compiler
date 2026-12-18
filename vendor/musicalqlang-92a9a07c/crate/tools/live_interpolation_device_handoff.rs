use super::{block, input, open, required, seek::{Playback, Seek}, typed_state_receipt, Opened, Plan};
use crate::{
    accounting, command_options_with_flags, fail, frame_field, fresh, integer,
    interpolation_migration,
    interpolation_session_store::{self, Recipe},
    live_interpolation::{
        handoff::{BoundLive, Retired, SeekInput},
        Producer, Update,
    },
    quote, recipe_updates, sha256,
    wasapi::{Device, RecoveryPolicy, RecoveryReport, StreamProgress},
    Failure, SCHEMA,
};
use musicalqlang::host::encode_wav_channels;
use std::{cell::Cell, fs, path::Path, time::Instant};

#[cfg(test)]
#[path = "live_interpolation_device_handoff_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "live_interpolation_typed_handoff_tests.rs"]
mod typed_tests;

#[cfg(test)]
#[path = "live_interpolation_resume_tests.rs"]
mod resume_tests;

#[path = "live_interpolation_device_rate.rs"]
pub(crate) mod rate;

pub const HELP: &str = "live-interpolation-play device-handoff OLD.dll OLD_RECIPE NEW.dll NEW_RECIPE PLAN NEW.wav --source-frame F --native-dir DIRECTORY --old-recipe-sha256 HASH --old-target-sha256 HASH --new-recipe-sha256 HASH --new-target-sha256 HASH --plan-sha256 HASH [--old-bridge-capsule FILE --old-bridge-sha256 HASH] [--new-bridge-capsule FILE --new-bridge-sha256 HASH] [--source-block B] [--destination-block B] [--queue-capacity N] [--recover-device] [--json]\nPlay pinned same-rate stereo recipes on the Windows default multimedia endpoint. Attempt checkpoint migration at the confirmed source submission boundary. A refused replacement continues the original recipe. Output is the interleaved stream submitted and drained by WASAPI. Recovery can reopen a compatible endpoint once at the first unconfirmed frame.";

struct Schedule {
    producer: Producer,
    updates: Vec<Update>,
    at: usize,
    block: usize,
    callbacks: usize,
}

impl Schedule {
    fn new(producer: Producer, updates: Vec<Update>, block: usize) -> Self {
        Self {
            producer,
            updates,
            at: 0,
            block,
            callbacks: 0,
        }
    }

    fn render(
        &mut self,
        live: &mut BoundLive<'_>,
        first: usize,
        packet: &mut [f32],
        scratch: &mut Scratch,
    ) -> Result<(), String> {
        if live.clock().device_frame != first as u64 {
            return Err("live DSP clock differs from the submitted packet start".into());
        }
        let input_count = live.recipe().program().inputs.len();
        for output in packet.chunks_mut(2 * self.block) {
            let clock = live.clock();
            let count = output.len() / 2;
            let stop = clock.transport_frame + count as u64;
            let through = self.updates.partition_point(|update| update.frame < stop);
            let updates = &self.updates[self.at..through];
            if !updates.is_empty() {
                self.producer
                    .publish(clock.generation, updates)
                    .map_err(|error| {
                        format!("producer at frame {}: {error:?}", clock.transport_frame)
                    })?;
            }
            let left = &mut scratch.left[..count];
            let right = &mut scratch.right[..count];
            let inputs = [&scratch.input[..count]];
            accounting::begin();
            let status = live.process_at(
                clock.device_frame,
                &inputs[..input_count],
                &mut [left, right],
            );
            let traffic = accounting::end();
            let stats = status.map_err(|error| {
                format!(
                    "native callback at frame {}: {error:?}",
                    clock.transport_frame
                )
            })?;
            if traffic != (0, 0)
                || stats.late_packets != 0
                || stats.deferred
                || stats.retired as usize != updates.len()
            {
                return Err("WASAPI DSP allocation or event delivery differs".into());
            }
            for ((pair, &left), &right) in output
                .chunks_exact_mut(2)
                .zip(left.iter())
                .zip(right.iter())
            {
                if !left.is_finite() || !right.is_finite() {
                    return Err("native callback produced a nonfinite stereo frame".into());
                }
                pair.copy_from_slice(&[left, right]);
            }
            self.at = through;
            self.callbacks += 1;
        }
        Ok(())
    }
}

pub(super) fn resume_device(
    producer: Producer,
    live: &mut BoundLive<'_>,
    block: usize,
    updates: Vec<Update>,
) -> Result<(Vec<f32>, usize, usize), Failure> {
    let clock = live.clock();
    let config = live.recipe().config();
    let device = Device::open().map_err(|error| fail("device", error))?;
    if device.rate != config.rate {
        return Err(fail("binding", format!("checkpoint requires {} Hz, default endpoint is {} Hz", config.rate, device.rate)));
    }
    let mut schedule = Schedule::new(producer, updates, block);
    let mut scratch = Scratch {
        left: vec![0.0; block],
        right: vec![0.0; block],
        input: vec![0.0; block],
    };
    let words = 2 * (u64::from(config.total) - clock.transport_frame) as usize;
    let mut samples = Vec::new();
    samples.try_reserve_exact(words).map_err(|error| fail("setup", error.to_string()))?;
    samples.resize(words, 0.0);
    let (report, result) = device.play_reported(&mut samples, false, |_| {}, |first, _, packet| {
        schedule.render(live, first, packet, &mut scratch)
    });
    let confirmed = report.submitted_frames as u64;
    let failure = |reason| {
        let mut error = fail("device", reason);
        error.device = confirmed;
        error.transport = clock.transport_frame + confirmed;
        error.poison = live.is_poisoned();
        error
    };
    result.map_err(|error| failure(error.to_string()))?;
    if report.submitted_frames * 2 != samples.len()
        || live.clock().device_frame != confirmed
        || schedule.at != schedule.updates.len()
    {
        return Err(failure("WASAPI and resumed DSP frontiers differ".into()));
    }
    Ok((samples, schedule.callbacks, report.primed_frames))
}

pub(super) fn seek_device(
    live: &mut BoundLive<'_>,
    producer: Producer,
    seek: Seek<'_>,
) -> Result<Playback, Failure> {
    let Seek { from, to, anchor, block, capacity } = seek;
    let config = live.recipe().config();
    let device = Device::open().map_err(|error| fail("device", error))?;
    if device.rate != config.rate || from < device.capacity || to == config.total {
        return Err(fail(
            "binding",
            format!(
                "device seek requires {} Hz, a source frame at or beyond {} priming frames and a nonempty destination; endpoint is {} Hz",
                config.rate, device.capacity, device.rate,
            ),
        ));
    }
    let cut = from as usize;
    let mut pending = Some(live.stage_seek(to, anchor, SeekInput::Silence, capacity)
        .map_err(|error| fail("seek", error))?);
    let source_updates = recipe_updates(live.recipe(), 0);
    let mut destination_updates = Some(recipe_updates(live.recipe(), u64::from(to)));
    let mut schedule = Schedule::new(producer, source_updates, block);
    let mut scratch = Scratch { left: vec![0.0; block], right: vec![0.0; block], input: vec![0.0; block] };
    let frames = cut + (config.total - to) as usize;
    let mut samples = vec![0.0; 2 * frames];
    let confirmed = Cell::new(0);
    let first_release = Cell::new(None);
    let mut activation = None;
    let playback = device.play_at_cut(
        &mut samples,
        cut,
        |progress| {
            let frame = match progress {
                StreamProgress::Started(frame) | StreamProgress::Submitted(frame) => frame,
            };
            confirmed.set(frame);
            if frame > cut && first_release.get().is_none() {
                first_release.set(Some(frame));
            }
        },
        |first, _, packet| {
            if first != confirmed.get() {
                return Err("seek packet must start at the confirmed device frontier".into());
            }
            if first == cut {
                let staged = pending.take().ok_or("seek candidate already consumed")?;
                let updates = destination_updates.take().ok_or("seek destination schedule already consumed")?;
                accounting::begin();
                let result = (|| {
                    let mut candidate = Some(live.bind_seek(staged)?);
                    live.commit_handoff(&mut candidate).map_err(|error| format!("seek activation refused: {error:?}"))
                })();
                let traffic = accounting::end();
                let swap = result?;
                if traffic != (0, 0) || swap.destination.device_frame != u64::from(from)
                    || swap.destination.transport_frame != u64::from(to)
                {
                    return Err("seek activation allocation or clock differs".into());
                }
                let source = std::mem::replace(&mut schedule, Schedule::new(swap.producer, updates, block));
                activation = Some((source, swap.retired, swap.checkpoint_sha256, swap.canceled_visible));
            }
            schedule.render(live, first, packet, &mut scratch)
        },
    );
    let failure = |reason| {
        let mut error = fail("device", reason);
        let submitted = confirmed.get() as u64;
        error.device = submitted;
        error.transport = if submitted <= u64::from(from) {
            submitted
        } else {
            u64::from(to) + submitted - u64::from(from)
        };
        error.activation_frame = activation.as_ref().map(|_| cut);
        error.first_replacement_release = first_release.get();
        error.poison = live.is_poisoned();
        error
    };
    let report = playback.map_err(failure)?;
    if report.submitted_frames != frames || confirmed.get() != frames
        || live.clock().device_frame != frames as u64
        || live.clock().transport_frame != u64::from(config.total)
        || schedule.at != schedule.updates.len() || first_release.get().is_none()
    {
        return Err(failure("seek DSP and WASAPI frontiers differ".into()));
    }
    let (source, _retired, checkpoint, canceled) =
        activation.ok_or_else(|| fail("device", "seek activation receipt is missing"))?;
    Ok(Playback {
        samples,
        source_callbacks: source.callbacks as u64,
        destination_callbacks: schedule.callbacks as u64,
        destination_packets: schedule.at as u64,
        canceled,
        checkpoint,
        first_destination_submission: first_release.get(),
    })
}

struct Scratch {
    left: Vec<f32>,
    right: Vec<f32>,
    input: Vec<f32>,
}

struct Candidate<'a> {
    endpoint: &'a Opened<'a>,
    plan: Plan,
    updates: Vec<Update>,
    block: usize,
    typed_state: String,
}

struct Activated<'a> {
    _source: Retired<'a>,
    source_schedule: Schedule,
    checkpoint: String,
    canceled: u64,
    typed_state: String,
}

fn recovery_json(record: &RecoveryReport, rendered_at_loss: usize, confirmed: usize) -> String {
    let cached_confirmed = confirmed
        .min(rendered_at_loss)
        .saturating_sub(record.resume_frame);
    format!(
        concat!(
            "{{\"status\":{},\"failed_operation\":{},\"hresult\":{},\"resume_frame\":{},",
            "\"rendered_frame_at_loss\":{},\"cached_frames_confirmed\":{},",
            "\"previous_buffer_frames\":{},\"reopened_rate\":{},",
            "\"reopened_buffer_frames\":{},\"resumed_prime_frames\":{}}}"
        ),
        quote(record.status),
        quote(record.failure.operation),
        quote(&format!("0x{:08x}", record.failure.code)),
        record.resume_frame,
        rendered_at_loss,
        cached_confirmed,
        record.previous_capacity,
        frame_field(record.reopened_rate.map(|value| value as usize)),
        frame_field(record.reopened_capacity.map(|value| value as usize)),
        frame_field(record.resumed_prime_frames)
    )
}

fn candidate<'a>(
    endpoint: &'a Opened<'a>,
    args: &[String],
    options: &std::collections::BTreeMap<&str, &str>,
    rate: u32,
    frames: u32,
    cut: u64,
    input_count: usize,
) -> Result<Candidate<'a>, Failure> {
    let recipe =
        Recipe::parse(&endpoint.recipe).map_err(|error| fail("binding", error.to_string()))?;
    let config = recipe.config();
    if config.rate != rate
        || config.total < frames
        || recipe.program().inputs.len() != input_count
        || recipe.program().outputs.len() != 2
    {
        return Err(fail(
            "binding",
            "destination must cover the same stereo device stream, input shape and mix rate",
        ));
    }
    let bytes = interpolation_session_store::read_regular(
        Path::new(&args[4]),
        interpolation_migration::MAX_BYTES,
    )
    .map_err(|error| fail("input", error.to_string()))?;
    if sha256(&bytes) != required(options, "--plan-sha256")? {
        return Err(fail("binding", "device handoff plan digest differs"));
    }
    let plan = Plan::parse(&bytes).map_err(|error| fail("plan", error))?;
    Ok(Candidate {
        typed_state: typed_state_receipt(&plan),
        endpoint,
        plan,
        updates: recipe_updates(&recipe, cut),
        block: block(options, "--destination-block", config.block)?,
    })
}

pub(crate) fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args.len() < 6 || args[..6].iter().any(|arg| arg.starts_with("--")) {
        return Err(fail(
            "argument",
            "device handoff requires both DLLs and recipes, a migration plan and a fresh WAV",
        ));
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
        &["--recover-device"],
    )?;
    let recover = options.contains_key("--recover-device");
    let old_input = input(&options, &args[0], &args[1], "old")?;
    let new_input = input(&options, &args[2], &args[3], "new")?;
    let requested_recipe = new_input.pins.recipe;
    let requested_target = new_input.pins.target;
    let requested_capsule = new_input.pins.bridge;
    let plan_hash = required(&options, "--plan-sha256")?;
    let capacity = options
        .get("--queue-capacity")
        .map_or(Ok(8192), |value| integer(value, 32768))? as usize;
    if capacity == 0 {
        return Err(fail("argument", "queue capacity must be positive"));
    }
    let cut = integer(required(&options, "--source-frame")?, u32::MAX)? as usize;
    let output = Path::new(&args[5]);
    if output.extension().and_then(|value| value.to_str()) != Some("wav") {
        return Err(fail("input", "fresh device output requires .wav"));
    }
    let directory = Path::new(required(&options, "--native-dir")?);
    if fresh(output)? == fresh(directory)? {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    fs::create_dir(directory).map_err(|error| fail("setup", error.to_string()))?;
    let device = Device::open().map_err(|error| fail("setup", error))?;
    let old = open(old_input, &directory.join("old"))?;
    let new = open(new_input, &directory.join("new"));
    let (producer, mut live) =
        BoundLive::prepare(old.endpoint(), capacity).map_err(|error| fail("setup", error))?;
    let source = live.recipe();
    let config = source.config();
    let inputs = source.program().inputs.len();
    if config.rate != device.rate
        || inputs > 1
        || source.program().outputs.len() != 2
        || cut < device.capacity as usize
        || cut >= config.total as usize
    {
        return Err(fail(
            "binding",
            format!(
                "source requires {} Hz, zero or one input and two outputs, with a cut in {}..{}",
                device.rate, device.capacity, config.total
            ),
        ));
    }

    let source_block = block(&options, "--source-block", config.block)?;
    let mut active = Schedule::new(producer, recipe_updates(source, 0), source_block);
    let candidate = match &new {
        Ok(endpoint) => candidate(
            endpoint,
            args,
            &options,
            device.rate,
            config.total,
            cut as u64,
            inputs,
        ),
        Err(error) => Err(fail(error.stage, &error.message)),
    };
    let (mut pending, mut refusal) = match candidate {
        Ok(candidate) => (Some(candidate), None),
        Err(error) => (None, Some(error)),
    };

    let max_block = pending
        .as_ref()
        .map_or(source_block, |candidate| source_block.max(candidate.block));
    let mut scratch = Scratch {
        left: vec![0.0; max_block],
        right: vec![0.0; max_block],
        input: vec![0.0; max_block],
    };
    let mut samples = Vec::new();
    let words = config.total as usize * 2;
    samples
        .try_reserve_exact(words)
        .map_err(|error| fail("setup", error.to_string()))?;
    samples.resize(words, 0.0);
    let confirmed = Cell::new(0);
    let rendered = Cell::new(0);
    let replay = Cell::new(None);
    let first_replacement_release = Cell::new(None);
    let mut activated = None;
    let mut prepare_ns = None;
    let rate = device.rate;
    let progress = |progress| {
        let frame = match progress {
            StreamProgress::Started(frame) | StreamProgress::Submitted(frame) => frame,
        };
        confirmed.set(frame);
        if frame > cut && first_replacement_release.get().is_none() {
            first_replacement_release.set(Some(frame));
        }
    };
    let fill = |first: usize, end: usize, packet: &mut [f32]| {
        let through = rendered.get();
        if first != confirmed.get()
            || first > through
            || (first < cut && end > cut)
            || (first < through
                && !replay
                    .get()
                    .is_some_and(|(resume, cached_end)| first >= resume && through <= cached_end))
        {
            return Err("WASAPI packet and rendered frontiers differ".into());
        }
        if end <= through {
            return Ok(());
        }
        if first == cut && through == cut {
            if confirmed.get() != cut || live.clock().device_frame != cut as u64 {
                return Err("WASAPI did not confirm the full source prefix".into());
            }
            if let Some(candidate) = pending.take() {
                let start = Instant::now();
                let preparation = live.prepare_handoff(
                    candidate.endpoint.endpoint(),
                    &candidate.plan,
                    cut as u64,
                    capacity,
                );
                prepare_ns = Some(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                match preparation {
                    Ok(prepared) => {
                        let mut slot = Some(prepared);
                        accounting::begin();
                        let swap = live.commit_handoff(&mut slot);
                        let traffic = accounting::end();
                        let swap = swap
                            .map_err(|error| format!("device handoff commit refused: {error:?}"))?;
                        if traffic != (0, 0)
                            || swap.destination.device_frame != cut as u64
                            || swap.destination.transport_frame != cut as u64
                        {
                            return Err("device swap allocation or clock differs".into());
                        }
                        let source_schedule = std::mem::replace(
                            &mut active,
                            Schedule::new(swap.producer, candidate.updates, candidate.block),
                        );
                        activated = Some(Activated {
                            _source: swap.retired,
                            source_schedule,
                            checkpoint: swap.checkpoint_sha256,
                            canceled: swap.canceled_visible,
                            typed_state: candidate.typed_state,
                        });
                    }
                    Err(reason) => refusal = Some(fail("migration", reason)),
                }
            }
        }
        active.render(
            &mut live,
            through,
            &mut packet[2 * (through - first)..],
            &mut scratch,
        )?;
        rendered.set(end);
        Ok(())
    };
    let mut recovery = None;
    let playback = if recover {
        device.play_recovering(
            &mut samples,
            RecoveryPolicy::StatefulCut(cut),
            &mut recovery,
            |first, _| {
                let through = rendered.get();
                if first != confirmed.get() || first > through {
                    return Err("cannot restore the confirmed stateful packet frontier".into());
                }
                replay.set(Some((first, through)));
                Ok(())
            },
            progress,
            fill,
        )
    } else {
        device.play_at_cut(&mut samples, cut, progress, fill)
    };
    let recovery = recovery.as_ref().map(|record| {
        let through = replay.get().map_or(rendered.get(), |(_, through)| through);
        recovery_json(record, through, confirmed.get())
    });
    let activation_frame = activated.as_ref().map(|_| cut);
    let first_release_frame = activation_frame.and(first_replacement_release.get());
    let receipt = |mut error: Failure| {
        error.device = confirmed.get() as u64;
        error.transport = error.device;
        error.activation_frame = activation_frame;
        error.first_replacement_release = first_release_frame;
        error.device_recovery.clone_from(&recovery);
        error
    };
    let report = playback.map_err(|error| receipt(fail("device", error)))?;

    if confirmed.get() != config.total as usize
        || live.clock().device_frame != u64::from(config.total)
    {
        return Err(receipt(fail(
            "device",
            "final DSP and WASAPI frontiers differ",
        )));
    }
    if activation_frame.is_some() != first_release_frame.is_some()
        || (activated.is_none() && refusal.is_none())
    {
        return Err(receipt(fail(
            "device",
            "activated owner or confirmed replacement packet is missing",
        )));
    }
    let final_checkpoint = live
        .capture()
        .map_err(|error| receipt(fail("processing", error)))?;
    let wav = encode_wav_channels(&samples, 2, rate)
        .map_err(|error| receipt(fail("publication", error)))?;
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|error| {
        let mut result = fail("publication", error.message);
        result.partial = error.created;
        result.created = error.created;
        receipt(result)
    })?;
    let final_hash = sha256(&final_checkpoint.encode());
    let wav_hash = sha256(&wav);
    let clock = live.clock();
    if !json {
        let decision = if activated.is_some() {
            "migrated"
        } else {
            "continued from the source owner"
        };
        return Ok(format!(
            "WASAPI {decision} at frame {cut} and drained {} stereo frames at {} Hz to {}",
            report.submitted_frames,
            rate,
            output.display()
        ));
    }
    let source_calls = activated
        .as_ref()
        .map_or(active.callbacks, |owner| owner.source_schedule.callbacks);
    let target_calls = activated.as_ref().map_or(0, |_| active.callbacks);
    let first_release = frame_field(first_release_frame);
    let activation = frame_field(activation_frame);
    let (status, stage, reason, migrated, canceled) = match (&activated, refusal) {
        (Some(owner), _) => (
            "activated",
            "commit",
            "verified checkpoint imported".into(),
            quote(&owner.checkpoint),
            owner.canceled,
        ),
        (None, Some(error)) => (
            "continued-source",
            error.stage,
            error.message,
            "null".into(),
            0,
        ),
        (None, None) => return Err(receipt(fail("device", "candidate decision absent"))),
    };
    let prepare = prepare_ns.map_or_else(|| "null".into(), |nanoseconds| nanoseconds.to_string());
    let old_capsule = old.pins.bridge.map_or_else(|| "null".into(), quote);
    let new_capsule = requested_capsule.map_or_else(|| "null".into(), quote);
    let recovery_field = if recover {
        format!(",\"recovery\":{}", recovery.as_deref().unwrap_or("null"))
    } else {
        String::new()
    };
    let typed_state = activated.as_ref().map_or("", |owner| owner.typed_state.as_str());
    Ok(format!(
        "{{\"schema\":\"{SCHEMA}\",\"ok\":true,\"operation\":\"device-handoff\",\"backend\":\"wasapi-shared-event\",\"status\":{},\"stage\":{},\"reason\":{},\"source_target_sha256\":{},\"requested_target_sha256\":{},\"source_recipe_sha256\":{},\"requested_recipe_sha256\":{},\"source_capsule_sha256\":{old_capsule},\"requested_capsule_sha256\":{new_capsule},\"plan_sha256\":{},\"sample_rate\":{},\"channels\":2,\"cut\":{cut},\"primed_frames\":{},\"render_events\":{},\"event_writes\":{},\"submitted_frames\":{},\"drained\":true,\"device_frame\":{},\"transport_frame\":{},\"generation\":{},\"activation_frame\":{activation},\"first_replacement_release_end\":{first_release},\"migrated_checkpoint_sha256\":{migrated},\"terminal_checkpoint_sha256\":{},\"prepare_ns\":{prepare},\"source_pending_canceled\":{canceled},\"source_callbacks\":{source_calls},\"replacement_callbacks\":{target_calls},\"processing_allocations\":0,\"processing_frees\":0,\"swap_allocations\":0,\"swap_frees\":0,\"output\":{},\"wav_sha256\":{}{recovery_field}{typed_state}}}",
        quote(status), quote(stage), quote(&reason), quote(old.target.sha256()), quote(requested_target),
        quote(old.pins.recipe), quote(requested_recipe), quote(plan_hash),
        rate, report.primed_frames, report.render_events, report.event_writes, report.submitted_frames,
        clock.device_frame, clock.transport_frame, clock.generation, quote(&final_hash),
        quote(&output.to_string_lossy()), quote(&wav_hash)
    ))
}
