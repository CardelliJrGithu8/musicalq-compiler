mod live;
mod wasapi;

use super::{
    admit_candidate, audio_asset, checked_path, encode_fresh, fresh_output, json_string,
    parse_switch, preset_store, publish, read_hash, set_initial_parameters,
    validate_parameter_indices, zeros, PinnedModule, Timeline, DEVICE_SCHEMA,
};
use std::ffi::OsString;
use wasapi::Device;

const HELP: &str = "audiorender device --probe\naudiorender device --module TRUSTED.dll --module-sha256 DIGEST --replacement TRUSTED.dll --replacement-sha256 DIGEST --at-frame FRAME --out NEW.wav --sample-rate RATE --frames FRAMES --block BLOCK [--input DECODED.mqaudio] [--param INDEX:U32_BITS ...] [--json]\nPlay through the Windows default multimedia endpoint at its stereo float32 mix rate. Probe for the rate and priming size. FRAME must be at or beyond the priming size and below FRAMES. A prepared successor starts from reset while a refused candidate keeps the initial instance running. The WAV records the samples submitted to WASAPI.";

pub(super) fn execute(args: &[OsString]) -> Result<String, String> {
    if args == ["--help"] {
        return Ok(HELP.into());
    }
    if args == ["--probe"] || args == ["--probe", "--json"] {
        let device = Device::open()?;
        return Ok(format!(
            "{{\"schema\":\"{DEVICE_SCHEMA}\",\"status\":\"ok\",\"operation\":\"probe\",\"backend\":\"wasapi-shared-event\",\"sample_rate\":{},\"channels\":2,\"buffer_frames\":{}}}",
            device.rate, device.capacity
        ));
    }

    let (mut options, request) = parse_switch(args)?;
    options.module = checked_path(&options.module, false)?;
    options.input = options
        .input
        .as_ref()
        .map(|path| checked_path(path, false))
        .transpose()?;
    if let Some(input) = &options.input {
        if input == &options.module || preset_store::same_file_identity(input, &options.module)? {
            return Err("decoded input aliases the native module".into());
        }
    }
    let mut protected_paths = vec![options.module.as_path()];
    protected_paths.extend(options.input.as_deref());
    let output = fresh_output(&options.output, &protected_paths)?;
    let device = Device::open()?;
    if options.rate != device.rate {
        return Err(format!(
            "requested rate {} Hz does not match the default WASAPI mix rate {} Hz",
            options.rate, device.rate
        ));
    }
    if request.frame < device.capacity as usize {
        return Err(format!(
            "switch frame must be at or beyond the initial {}-frame device buffer",
            device.capacity
        ));
    }

    let asset = options
        .input
        .as_ref()
        .map(|path| audio_asset::read(path))
        .transpose()?;
    let initial = unsafe { PinnedModule::load_exact(&options.module, &request.initial_sha256) }?;
    let module = initial.module();
    let requirements = module.requirements();
    let shape = (
        requirements.input_count as usize,
        requirements.output_count as usize,
    );
    if shape.1 != 2 {
        return Err("the WASAPI preview requires two native output channels".into());
    }
    if let Some((asset, _)) = &asset {
        if shape.0 == 0
            || asset.channels as usize != shape.0
            || asset.sample_rate != options.rate
            || asset.frames != options.frames as u64
        {
            return Err("decoded input must match the module input channels, rate, and requested frame count".into());
        }
    }

    validate_parameter_indices(&options.parameters, requirements.parameter_count)?;
    let mut active = module.instance(options.rate as f32, options.block as u32)?;
    set_initial_parameters(&mut active, &options.parameters)?;
    let admitted = admit_candidate(&request, &options, shape);
    let (mut replacement, refusal) = match &admitted {
        Ok((path, owner)) => {
            protected_paths.push(path);
            match owner
                .module()
                .instance(options.rate as f32, options.block as u32)
            {
                Ok(instance) => (Some(instance), None),
                Err(reason) => (None, Some(("prepare", reason))),
            }
        }
        Err(reason) => (None, Some(("admit", reason.clone()))),
    };
    let mut timeline = Timeline::new(
        &options,
        shape,
        asset.as_ref().map(|(asset, _)| asset.samples.as_slice()),
    )?;
    let mut submitted = zeros(2 * options.frames)?;
    let report = device.play(
        &mut submitted,
        |_| {},
        |first, end, packet| {
            let split = if replacement.is_some() {
                end.min(request.frame)
            } else {
                end
            };
            if first < split {
                timeline.process_until(&mut active, split)?;
            }
            if let Some(replacement) = replacement.as_mut() {
                timeline.process_until(replacement, end)?;
            }
            let left = &timeline.channels[0][first..end];
            let right = &timeline.channels[1][first..end];
            for ((frame, &l), &r) in packet.chunks_exact_mut(2).zip(left).zip(right) {
                if !l.is_finite() || !r.is_finite() {
                    return Err(
                        "native preview produced a nonfinite sample before WASAPI submission"
                            .into(),
                    );
                }
                frame.copy_from_slice(&[l, r]);
            }
            Ok(())
        },
    )?;

    if let (Some(path), Some((_, expected))) = (&options.input, &asset) {
        if read_hash(path)? != *expected {
            return Err("decoded input changed during playback".into());
        }
    }
    let encoded = encode_fresh(output.parent().unwrap(), &submitted, 2, options.rate)?;
    fresh_output(&output, &protected_paths)?;
    let wav_hash = publish(&encoded, &output)?;
    let detail = if let Some((stage, reason)) = refusal {
        format!("\"status\":\"rejected\",\"state_policy\":\"continue\",\"stage\":\"{stage}\",\"reason\":{}", json_string(&reason))
    } else {
        format!(
            "\"status\":\"activated\",\"state_policy\":\"reset\",\"loaded_sha256\":{}",
            json_string(admitted.as_ref().unwrap().1.sha256())
        )
    };
    Ok(format!(
        concat!(
            "{{\"schema\":{},\"status\":\"ok\",\"operation\":\"device\",\"backend\":\"wasapi-shared-event\",",
            "\"sample_rate\":{},\"input_channels\":{},\"output_channels\":2,\"frames\":{},\"block\":{},",
            "\"primed_frames\":{},\"render_events\":{},\"event_writes\":{},\"submitted_frames\":{},\"drained\":true,",
            "\"module_sha256\":{},\"process_calls\":{},\"processing_allocations\":0,\"processing_frees\":0,",
            "\"replacement\":{{{},\"frame\":{},\"requested_sha256\":{}}},\"output\":{},\"wav_sha256\":{},\"encoded_wav\":{}}}"
        ),
        json_string(DEVICE_SCHEMA), device.rate, shape.0, options.frames, options.block,
        report.primed_frames, report.render_events, report.event_writes, report.submitted_frames,
        json_string(initial.sha256()), timeline.calls, detail, request.frame, json_string(&request.sha256),
        json_string(&output.to_string_lossy()), json_string(&wav_hash), json_string(&encoded.to_string_lossy())
    ))
}

pub(super) use live::execute as execute_live;
