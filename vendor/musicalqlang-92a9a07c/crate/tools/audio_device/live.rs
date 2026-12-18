mod buffer;

use super::wasapi::{Device, RecoveryPolicy, RecoveryReport, StreamProgress};
use crate::{
    admit_candidate, audio_asset, checked_path, decimal, encode_fresh, fresh_output, is_sha256,
    json_string, options, preset_store, publish, read_hash, set_initial_parameters,
    validate_parameter_indices, zeros, Options, PinnedModule, SwitchRequest, LIVE_DEVICE_SCHEMA,
};
use buffer::{Buffer, Failure};
use std::{
    cell::Cell,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const HELP: &str = "audiorender device-live --module TRUSTED.dll --module-sha256 DIGEST --exchange NEW_DIRECTORY --at-frame FRAME --out NEW.wav --sample-rate RATE --frames FRAMES --block BLOCK [--input DECODED.mqaudio] [--param INDEX:U32_BITS ...] [--recover-device] [--json]\nStart the original DSP on the default WASAPI endpoint. After exchange/started.json appears, stage the exact new DLL as candidate.dll and publish candidate.ready with the start token and lowercase SHA-256 on separate LF-terminated lines. A refused or late candidate keeps the original running. With --recover-device, one endpoint invalidation can reopen a compatible default endpoint at the first unsubmitted frame.";

struct Request {
    initial_sha256: String,
    exchange: PathBuf,
    frame: usize,
    recover_device: bool,
}

fn parse(args: &[OsString]) -> Result<(Options, Request), String> {
    let mut common = Vec::new();
    let mut initial_sha256 = None;
    let mut exchange = None;
    let mut frame = None;
    let mut recover_device = false;
    let mut remaining = args.iter();
    while let Some(flag) = remaining.next() {
        if flag == "--json" {
            common.push(flag.clone());
            continue;
        }
        if flag == "--recover-device" {
            if recover_device {
                return Err("duplicate option --recover-device".into());
            }
            recover_device = true;
            continue;
        }
        let value = remaining
            .next()
            .ok_or_else(|| format!("missing value for {}", flag.to_string_lossy()))?;
        match flag.to_str() {
            Some("--module-sha256") if initial_sha256.is_none() => {
                initial_sha256 = Some(
                    value
                        .to_str()
                        .filter(|s| is_sha256(s))
                        .ok_or("expected 64 lowercase hexadecimal characters")?
                        .to_owned(),
                );
            }
            Some("--exchange") if exchange.is_none() => exchange = Some(PathBuf::from(value)),
            Some("--at-frame") if frame.is_none() => {
                frame = Some(decimal(value, "switch frame", 600 * 192000)? as usize)
            }
            Some("--module-sha256" | "--exchange" | "--at-frame") => {
                return Err(format!("duplicate option {}", flag.to_string_lossy()))
            }
            _ => common.extend([flag.clone(), value.clone()]),
        }
    }
    let options = options(&common)?;
    let request = Request {
        initial_sha256: initial_sha256.ok_or("--module-sha256 is required")?,
        exchange: exchange.ok_or("--exchange is required")?,
        frame: frame.ok_or("--at-frame is required")?,
        recover_device,
    };
    if request.frame == 0 || request.frame >= options.frames {
        return Err("switch frame must be greater than zero and below the total frames".into());
    }
    Ok((options, request))
}

struct Control {
    cut: usize,
    primed: usize,
    frontier: AtomicUsize,
    started: AtomicBool,
    retire_initial: AtomicBool,
    missed: AtomicBool,
    stop: AtomicBool,
    shape: OnceLock<(usize, usize)>,
}

impl Control {
    fn new(cut: usize, primed: usize) -> Self {
        Self {
            cut,
            primed,
            frontier: AtomicUsize::new(0),
            started: AtomicBool::new(false),
            retire_initial: AtomicBool::new(false),
            missed: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            shape: OnceLock::new(),
        }
    }
}

fn claim_exchange(path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.contains(':'))
        .ok_or("exchange requires a valid new directory name")?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let path = checked_path(parent, true)?.join(name);
    fs::create_dir(&path)
        .map_err(|error| format!("cannot claim a fresh device exchange: {error}"))?;
    checked_path(&path, true)
}

fn initial_worker(
    control: &Control,
    buffer: &Buffer,
    options: &Options,
    request: &Request,
    asset: Option<&audio_asset::Asset>,
) -> Result<usize, String> {
    let result = (|| {
        let owner = unsafe { PinnedModule::load_exact(&options.module, &request.initial_sha256)? };
        let module = owner.module();
        let requirements = module.requirements();
        let inputs = requirements.input_count as usize;
        if requirements.output_count != 2 {
            return Err("the live device preview requires two native output channels".into());
        }
        if let Some(asset) = asset {
            if inputs == 0
                || asset.channels as usize != inputs
                || asset.sample_rate != options.rate
                || asset.frames != options.frames as u64
            {
                return Err("decoded input must match the initial module's input shape, rate, and frame count".into());
            }
        }
        validate_parameter_indices(&options.parameters, requirements.parameter_count)?;
        let mut instance = module.instance(options.rate as f32, options.block as u32)?;
        set_initial_parameters(&mut instance, &options.parameters)?;
        let _ = control.shape.set((inputs, 2));
        buffer.produce(
            control,
            options,
            &mut instance,
            asset.map(|asset| asset.samples.as_slice()),
            false,
        )
    })();
    if let Err(reason) = &result {
        let _ = buffer.failure.set(Failure {
            stage: "initial",
            reason: String::clone(reason),
        });
    }
    result.map(|()| control.frontier.load(Ordering::Acquire))
}

#[derive(Default)]
struct CandidateReceipt {
    sha256: Option<String>,
    published_at: Option<usize>,
    admit_ns: Option<u64>,
    prepare_ns: Option<u64>,
}

fn ns(since: Instant) -> u64 {
    since.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn wait_for_start(control: &Control) -> bool {
    while !control.stop.load(Ordering::Acquire) {
        if control.started.load(Ordering::Acquire) {
            return true;
        }
        thread::sleep(Duration::from_millis(1));
    }
    false
}

fn start_record(
    exchange: &Path,
    control: &Control,
    options: &Options,
    request: &Request,
) -> Result<String, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let token = format!("{}-{timestamp}", std::process::id());
    let record = format!(
        "{{\"schema\":\"musicalqlang.audio-render-device-started/1\",\"token\":\"{token}\",\"primed_frames\":{},\"submitted_observed_at_frame\":{},\"sample_rate\":{},\"frames\":{},\"switch_frame\":{},\"initial_sha256\":{}}}\n",
        control.primed, control.frontier.load(Ordering::Acquire), options.rate, options.frames, request.frame, json_string(&request.initial_sha256),
    );
    let staging = exchange.join("started.stage");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)
        .map_err(|error| error.to_string())?;
    file.write_all(record.as_bytes())
        .map_err(|error| error.to_string())?;
    drop(file);
    fs::rename(&staging, exchange.join("started.json")).map_err(|error| error.to_string())?;
    Ok(token)
}

fn read_publication(path: &Path, token: &str) -> Result<String, String> {
    let checked = checked_path(path, false)?;
    let mut text = String::new();
    File::open(checked)
        .map_err(|error| error.to_string())?
        .take(128)
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    let mut lines = text.split_terminator('\n');
    if !text.ends_with('\n') || lines.next() != Some(token) {
        return Err("publication does not match the device start token".into());
    }
    let sha256 = lines
        .next()
        .filter(|sha256| is_sha256(sha256))
        .ok_or("invalid published SHA-256")?;
    if lines.next().is_some() || text.len() != token.len() + 66 {
        return Err("publication has unexpected trailing data".into());
    }
    Ok(sha256.to_owned())
}

fn candidate_worker(
    control: &Control,
    buffer: &Buffer,
    options: &Options,
    request: &Request,
    asset: Option<&[f32]>,
) -> CandidateReceipt {
    let mut receipt = CandidateReceipt::default();
    if !wait_for_start(control) {
        return receipt;
    }
    let mut stage = "exchange";
    let result: Result<(), String> = (|| {
        let token = start_record(&request.exchange, control, options, request)?;
        let ready = request.exchange.join("candidate.ready");
        loop {
            if control.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            match fs::symlink_metadata(&ready) {
                Ok(_) => break,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    thread::sleep(Duration::from_millis(1))
                }
                Err(error) => return Err(error.to_string()),
            }
        }
        receipt.published_at = Some(control.frontier.load(Ordering::Acquire));
        let sha256 = read_publication(&ready, &token)?;
        receipt.sha256 = Some(sha256.clone());
        if control.missed.load(Ordering::Acquire) {
            return Ok(());
        }

        stage = "admit";
        let switch = SwitchRequest {
            initial_sha256: request.initial_sha256.clone(),
            path: request.exchange.join("candidate.dll"),
            sha256,
            frame: request.frame,
        };
        let timer = Instant::now();
        let owner = admit_candidate(&switch, options, *control.shape.get().unwrap());
        receipt.admit_ns = Some(ns(timer));
        let (_, owner) = owner?;
        stage = "prepare";
        let timer = Instant::now();
        let instance = owner
            .module()
            .instance(options.rate as f32, options.block as u32);
        receipt.prepare_ns = Some(ns(timer));
        let mut instance = instance?;
        stage = "dsp";
        buffer.produce(control, options, &mut instance, asset, true)
    })();
    if let Err(reason) = result {
        let _ = buffer.failure.set(Failure { stage, reason });
    }
    receipt
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Pending,
    Initial,
    Replacement,
}

fn save_recovery(
    exchange: &Path,
    record: RecoveryReport,
    error: Option<&str>,
) -> Result<String, String> {
    let number =
        |value: Option<usize>| value.map_or_else(|| "null".into(), |number| number.to_string());
    let diagnostic = error.map_or_else(|| "null".into(), json_string);
    let text = format!(
        concat!(
        "{{\"schema\":\"musicalqlang.audio-render-device-recovery/1\",\"status\":{},",
        "\"failed_operation\":{},\"hresult\":{},\"resume_frame\":{},\"previous_buffer_frames\":{},",
        "\"reopened_buffer_frames\":{},\"resumed_prime_frames\":{},\"error\":{}}}"
    ),
        json_string(record.status),
        json_string(record.failure.operation),
        json_string(&format!("0x{:08x}", record.failure.code)),
        record.resume_frame,
        record.previous_capacity,
        number(record.reopened_capacity.map(|value| value as usize)),
        number(record.resumed_prime_frames),
        diagnostic
    );
    let path = exchange.join("recovery.json");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    writeln!(file, "{text}").map_err(|error| error.to_string())?;
    Ok(text)
}

fn await_buffer(
    buffer: &Buffer,
    frame: usize,
    deadline: Instant,
    diagnostic: &str,
) -> Result<(), String> {
    while buffer.ready() < frame {
        if let Some(failure) = buffer.failure.get() {
            return Err(failure.reason.clone());
        }
        if Instant::now() >= deadline {
            return Err(diagnostic.into());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

pub(crate) fn execute(args: &[OsString]) -> Result<String, String> {
    if args == ["--help"] {
        return Ok(HELP.into());
    }
    let (mut options, mut request) = parse(args)?;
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
    let protected = [Some(options.module.as_path()), options.input.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let output = fresh_output(&options.output, &protected)?;
    let device = Device::open()?;
    let primed = device.capacity as usize;
    if options.rate != device.rate || request.frame < primed {
        return Err(format!(
            "preview requires the endpoint rate {} Hz and a cut of at least {primed} frames",
            device.rate
        ));
    }
    let asset = options
        .input
        .as_ref()
        .map(|path| audio_asset::read(path))
        .transpose()?;
    let asset_view = asset.as_ref().map(|(asset, _)| asset);
    request.exchange = claim_exchange(&request.exchange)?;

    let lookahead = (options.rate as usize / 4).max(4 * primed);
    let initial = Buffer::new(0, lookahead)?;
    let replacement = Buffer::new(request.frame, lookahead)?;
    let mut submitted = zeros(2 * options.frames)?;
    let control = Control::new(request.frame, primed);
    let selection = Cell::new(Selection::Pending);
    let selected_ready = Cell::new(0);
    let refusal_at_cut = Cell::new(None);
    let mut recovery = None;
    let playback = thread::scope(|scope| {
        let initial_job =
            scope.spawn(|| initial_worker(&control, &initial, &options, &request, asset_view));
        let candidate_job = scope.spawn(|| {
            candidate_worker(
                &control,
                &replacement,
                &options,
                &request,
                asset_view.map(|asset| asset.samples.as_slice()),
            )
        });
        let report = (|| {
            let deadline = Instant::now() + Duration::from_secs(5);
            let prefill = options.frames.min(lookahead);
            await_buffer(
                &initial,
                prefill,
                deadline,
                "initial DSP worker did not prime the lookahead",
            )?;
            let progress = |event| {
                let frame = match event {
                    StreamProgress::Started(frame) | StreamProgress::Submitted(frame) => frame,
                };
                control.frontier.store(frame, Ordering::Release);
                if selection.get() == Selection::Replacement && frame > request.frame {
                    control.retire_initial.store(true, Ordering::Release);
                }
                if matches!(event, StreamProgress::Started(_)) {
                    control.started.store(true, Ordering::Release);
                }
            };
            let fill = |first: usize, end: usize, packet: &mut [f32]| {
                if end > request.frame && selection.get() == Selection::Pending {
                    let ready = replacement.ready();
                    let need = end.max(options.frames.min(request.frame + 2 * primed));
                    let failure = replacement.failure.get();
                    if ready >= need && failure.is_none() {
                        selection.set(Selection::Replacement);
                        selected_ready.set(ready);
                    } else {
                        selection.set(Selection::Initial);
                        refusal_at_cut.set(failure);
                        control.missed.store(true, Ordering::Release);
                    }
                }
                if selection.get() == Selection::Replacement {
                    let split = request.frame.clamp(first, end);
                    let words = 2 * (split - first);
                    if words > 0 {
                        initial.copy(first, split, &mut packet[..words])?;
                    }
                    replacement.copy(split, end, &mut packet[words..])
                } else {
                    initial.copy(first, end, packet)
                }
            };
            if request.recover_device {
                let prepare_resume = |first, end| {
                    let deadline = Instant::now() + Duration::from_secs(5);
                    let diagnostic = "DSP worker did not prime the reopened endpoint";
                    let split = if selection.get() == Selection::Replacement {
                        request.frame.clamp(first, end)
                    } else {
                        end
                    };
                    if first < split {
                        await_buffer(&initial, split, deadline, diagnostic)?;
                    }
                    if split < end {
                        await_buffer(&replacement, end, deadline, diagnostic)?;
                    }
                    Ok(())
                };
                device.play_recovering(
                    &mut submitted,
                    RecoveryPolicy::Lookahead(lookahead),
                    &mut recovery,
                    prepare_resume,
                    progress,
                    fill,
                )
            } else {
                device.play(&mut submitted, progress, fill)
            }
        })();
        control.stop.store(true, Ordering::Release);
        let retired_at = initial_job
            .join()
            .map_err(|_| "initial DSP worker panicked")?;
        let candidate = candidate_job
            .join()
            .map_err(|_| "candidate DSP worker panicked")?;
        Ok::<_, String>((report?, retired_at?, candidate))
    });
    let recovery_json = recovery
        .map(|record| {
            save_recovery(
                &request.exchange,
                record,
                playback.as_ref().err().map(String::as_str),
            )
        })
        .transpose()?;
    let (report, retired_at, candidate) = playback?;
    if let (Some(path), Some((_, expected))) = (&options.input, &asset) {
        if read_hash(path)? != *expected {
            return Err("decoded input changed during live playback".into());
        }
    }
    let encoded = encode_fresh(output.parent().unwrap(), &submitted, 2, options.rate)?;
    fresh_output(&output, &protected)?;
    let wav_hash = publish(&encoded, &output)?;
    let (status, stage, reason) = if selection.get() == Selection::Replacement {
        (
            "activated",
            "selected",
            "replacement reset at the requested frame",
        )
    } else if let Some(failure) = refusal_at_cut.get() {
        ("rejected", failure.stage, failure.reason.as_str())
    } else {
        (
            "rejected",
            "frontier",
            "no candidate was ready for the requested frame",
        )
    };
    let number =
        |value: Option<u64>| value.map_or_else(|| "null".into(), |number| number.to_string());
    let recovery_field = if request.recover_device {
        format!(
            ",\"recovery\":{}",
            recovery_json.as_deref().unwrap_or("null")
        )
    } else {
        String::new()
    };
    Ok(format!(concat!(
        "{{\"schema\":{},\"status\":\"ok\",\"operation\":\"device-live\",\"backend\":\"wasapi-shared-event\",",
        "\"frames\":{},\"sample_rate\":{},\"block\":{},\"input_channels\":{},\"output_channels\":2,\"module_sha256\":{},",
        "\"primed_frames\":{},\"lookahead_frames\":{lookahead},\"render_events\":{},\"event_writes\":{},\"submitted_frames\":{},\"drained\":true,",
        "\"initial_owner_released_at_submitted_frame\":{retired_at},\"replacement\":{{\"status\":\"{status}\",\"stage\":\"{stage}\",\"reason\":{},",
        "\"frame\":{},\"sha256\":{},\"published_observed_at_frame\":{},\"admit_ns\":{},\"prepare_ns\":{},\"ready_at_selection\":{}}},",
        "\"output\":{},\"wav_sha256\":{},\"encoded_wav\":{}{recovery_field}}}"
    ),
        json_string(LIVE_DEVICE_SCHEMA), options.frames, options.rate, options.block, control.shape.get().unwrap().0,
        json_string(&request.initial_sha256), report.primed_frames, report.render_events, report.event_writes, report.submitted_frames,
        json_string(reason), request.frame, candidate.sha256.as_deref().map_or_else(|| "null".into(), json_string),
        number(candidate.published_at.map(|at| at as u64)), number(candidate.admit_ns), number(candidate.prepare_ns), selected_ready.get(),
        json_string(&output.to_string_lossy()), json_string(&wav_hash), json_string(&encoded.to_string_lossy()),
        lookahead = lookahead, retired_at = retired_at, status = status, stage = stage, recovery_field = recovery_field,
    ))
}

#[cfg(test)]
mod tests;
