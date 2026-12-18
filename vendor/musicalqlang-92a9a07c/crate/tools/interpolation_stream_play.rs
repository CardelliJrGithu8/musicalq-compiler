#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod checkpoint_library;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod interpolation_anchors;
#[allow(dead_code)]
mod interpolation_bridge_store;
#[allow(dead_code)]
mod interpolation_durations;
#[allow(dead_code)]
mod prepared_interpolation;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod streamed_interpolation;
mod wave_store;

use musicalqlang::{accounting, compile, host::Module, table_resource::sha256};
use prepared_interpolation::{Lowering, Policy, MAX_DURATION};
use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use streamed_interpolation::{Bridge, Config, Dispatch, Error, ProcessStats, Stream};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

const HELP:&str="interpolation-stream-play DLL SOURCE.aud FILE.audautomation NEW.wav --native-dir NEW_DIRECTORY [--ramp ID:N ...] [--bridge-capsule FILE --bridge-sha256 DIGEST] [--initial-preset FILE] [--duration-automation FILE] [--processor NAME] [--frames N] [--block N] [--sample-rate N] [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--split-events] [--system-only-processing] [--json]\nStream opt-in parameter interpolation through canonical native ControlRamp instances. Setup compiles selected bridges by default. Capsule mode requires a separately retained trusted factory digest and loads exact native bytes without LLVM. Callbacks use prepared memory and native modules. This bounded offline demonstration accepts zero or one audio input (zeros) and one output. The adapter also supports multichannel callers. Output and native namespace must be fresh. No audio-device, realtime, listening or compiler-free fresh-start claim.";

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
struct Failure {
    stage: &'static str,
    message: String,
    completed: u64,
    poisoned: bool,
    publication: bool,
}
fn fail(stage: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        stage,
        message: message.into(),
        completed: 0,
        poisoned: false,
        publication: false,
    }
}
fn number(value: &str, maximum: u32) -> Result<u32, Failure> {
    automation_store::decimal(value, maximum).map_err(|e| fail("input", e))
}
fn regular(path: &Path, maximum: usize) -> Result<Vec<u8>, Failure> {
    let file = File::open(path).map_err(|e| fail("input", e.to_string()))?;
    let meta = file.metadata().map_err(|e| fail("input", e.to_string()))?;
    if !meta.is_file() || meta.len() > maximum as u64 {
        return Err(fail(
            "input",
            "input must be a regular file within its format bound",
        ));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| fail("input", e.to_string()))?;
    if bytes.len() > maximum {
        return Err(fail("input", "input exceeds format bound"));
    }
    Ok(bytes)
}
fn fresh_key(path: &Path) -> Result<String, Failure> {
    match fs::symlink_metadata(path) {
        Ok(_) => return Err(fail("input", format!("{} already exists", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(fail("input", e.to_string())),
    };
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.contains(':'))
        .ok_or_else(|| fail("input", "fresh path needs a UTF-8 filename without colon"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| fail("input", e.to_string()))?;
    Ok(parent.join(name).to_string_lossy().to_lowercase())
}
struct RestorePath(Option<OsString>);
impl Drop for RestorePath {
    fn drop(&mut self) {
        if let Some(value) = &self.0 {
            env::set_var("PATH", value)
        } else {
            env::remove_var("PATH")
        }
    }
}

fn run(args: &[String]) -> Result<String, Failure> {
    if args.len() < 4 || args[..4].iter().any(|a| a.starts_with("--")) {
        return Err(fail(
            "input",
            "expected DLL SOURCE.aud FILE.audautomation NEW.wav",
        ));
    }
    let (mut directory, mut entry, mut frames, mut block, mut rate, mut lowering, mut opt) =
        (None, None, None, None, None, None, None);
    let (mut capsule_path, mut capsule_digest) = (None, None);
    let mut initial_preset = None;
    let mut duration_automation = None;
    let (mut split, mut system_only, mut json) = (false, false, false);
    let mut policies = Vec::new();
    let mut i = 4;
    while i < args.len() {
        match args[i].as_str() {
            "--json" if !json => {
                json = true;
                i += 1;
                continue;
            }
            "--split-events" if !split => {
                split = true;
                i += 1;
                continue;
            }
            "--system-only-processing" if !system_only => {
                system_only = true;
                i += 1;
                continue;
            }
            _ => (),
        }
        let value = args
            .get(i + 1)
            .ok_or_else(|| fail("input", "option needs a value"))?;
        match args[i].as_str() {
            "--native-dir" if directory.is_none() => directory = Some(PathBuf::from(value)),
            "--duration-automation" if duration_automation.is_none() => {
                duration_automation = Some(PathBuf::from(value))
            }
            "--initial-preset" if initial_preset.is_none() => {
                initial_preset = Some(PathBuf::from(value))
            }
            "--bridge-capsule" if capsule_path.is_none() => {
                capsule_path = Some(PathBuf::from(value))
            }
            "--bridge-sha256" if capsule_digest.is_none() => capsule_digest = Some(value.clone()),
            "--processor" if entry.is_none() => entry = Some(value.as_str()),
            "--frames" if frames.is_none() => frames = Some(number(value, 1_000_000)?),
            "--block" if block.is_none() => block = Some(number(value, 4096)?),
            "--sample-rate" if rate.is_none() => rate = Some(number(value, 192000)?),
            "--llvm-opt" if opt.is_none() => opt = Some(number(value, 3)? as u8),
            "--lowering" if lowering.is_none() => {
                lowering = Some(match value.as_str() {
                    "hoisted" => Lowering::Hoisted,
                    "per-frame" => Lowering::PerFrame,
                    _ => return Err(fail("input", "lowering must be hoisted or per-frame")),
                })
            }
            "--ramp" => {
                let (id, duration) = value
                    .split_once(':')
                    .ok_or_else(|| fail("input", "ramp needs ID:N"))?;
                policies.push(Policy {
                    id: number(id, i32::MAX as u32)?,
                    duration_frames: number(duration, MAX_DURATION)?,
                });
            }
            _ => {
                return Err(fail(
                    "input",
                    format!("unsupported or duplicate option {}", args[i]),
                ))
            }
        }
        i += 2;
    }
    if capsule_path.is_some() != capsule_digest.is_some() {
        return Err(fail(
            "input",
            "--bridge-capsule and --bridge-sha256 are a required pair",
        ));
    }
    if capsule_path.is_some() && (policies.is_empty() || lowering.is_some() || opt.is_some()) {
        return Err(fail("input", "capsule intake requires selected controls and cannot select build lowering/optimization"));
    }
    if capsule_digest
        .as_ref()
        .is_some_and(|value| !interpolation_bridge_store::is_digest(value))
    {
        return Err(fail(
            "input",
            "bridge digest must be a canonical independently retained SHA-256",
        ));
    }
    let rate = rate.unwrap_or(48000);
    let block = block.unwrap_or(64);
    let frames = frames.unwrap_or(rate);
    let opt = opt.unwrap_or(3);
    let lowering = lowering.unwrap_or(Lowering::Hoisted);
    if frames == 0 || block == 0 || !(8000..=192000).contains(&rate) || ![0, 3].contains(&opt) {
        return Err(fail("input", "invalid frames, rate, block or optimization"));
    }
    let directory = directory.ok_or_else(|| fail("input", "--native-dir is required"))?;
    let output = Path::new(&args[3]);
    if output.extension().and_then(|v| v.to_str()) != Some("wav") {
        return Err(fail("input", "fresh output needs .wav"));
    }
    let output_key = fresh_key(output)?;
    if fresh_key(&directory)? == output_key {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    for input in &args[..3] {
        if preset_store::same_file_identity(Path::new(input), output)
            .map_err(|e| fail("input", e))?
        {
            return Err(fail("input", "output would overwrite an input"));
        }
    }
    let source = regular(Path::new(&args[1]), 1_000_000)?;
    let text = std::str::from_utf8(&source).map_err(|e| fail("input", e.to_string()))?;
    let program = compile(text, entry).map_err(|e| fail("input", e.diagnostic(&args[1], text)))?;
    if program.inputs.len() > 1 || program.outputs.len() != 1 {
        return Err(fail(
            "input",
            "this WAV demonstration requires zero or one input and one output",
        ));
    }
    let preset_bytes = initial_preset
        .as_ref()
        .map(|path| regular(path, preset_store::MAX_BYTES))
        .transpose()?;
    let preset = preset_bytes
        .as_ref()
        .map(|bytes| {
            let text = std::str::from_utf8(bytes).map_err(|e| fail("input", e.to_string()))?;
            let preset = preset_store::Preset::parse(text).map_err(|e| fail("input", e))?;
            preset.resolve(&program).map_err(|e| fail("input", e))?;
            Ok::<_, Failure>(preset)
        })
        .transpose()?;
    let bytes = regular(Path::new(&args[2]), automation_store::MAX_BYTES)?;
    let timeline = automation_store::Timeline::parse(
        std::str::from_utf8(&bytes).map_err(|e| fail("input", e.to_string()))?,
    )
    .map_err(|e| fail("input", e))?;
    let records = timeline.resolve(&program).map_err(|e| fail("input", e))?;
    if records.iter().any(|r| r.0 >= frames as usize) {
        return Err(fail("input", "automation event outside render"));
    }
    let mut cursor =
        event_cursor::EventCursor::new(&records, program.params.len() as u32, block, 4096)
            .map_err(|e| fail("input", e))?;
    let ids = preset_store::parameter_ids(&program).map_err(|e| fail("input", e))?;
    let mut seen = std::collections::BTreeSet::new();
    if policies
        .iter()
        .any(|p| !ids.contains_key(&p.id) || !seen.insert(p.id))
    {
        return Err(fail("input", "unknown or duplicate stable policy ID"));
    }
    let duration_bytes = duration_automation
        .as_ref()
        .map(|path| regular(path, automation_store::MAX_BYTES))
        .transpose()?;
    let duration_records = if let Some(bytes) = &duration_bytes {
        let timeline = automation_store::Timeline::parse(
            std::str::from_utf8(bytes).map_err(|e| fail("input", e.to_string()))?,
        )
        .map_err(|e| fail("input", e))?;
        interpolation_durations::resolve(&program, &timeline, policies.iter().map(|p| p.id), frames)
            .map_err(|e| fail("input", e))?
    } else {
        Vec::new()
    };
    let mut duration_cursor =
        event_cursor::EventCursor::new(&duration_records, program.params.len() as u32, block, 4096)
            .map_err(|e| fail("input", e))?;
    let loaded_bridge = if let Some(path) = &capsule_path {
        Some(
            unsafe { Bridge::load_capsule(path, capsule_digest.as_deref().unwrap(), &directory) }
                .map_err(|e| fail("setup", e))?,
        )
    } else {
        None
    };
    let compiled_setup = !policies.is_empty() && loaded_bridge.is_none();
    let bridge_origin = if policies.is_empty() {
        "none"
    } else if loaded_bridge.is_some() {
        "capsule"
    } else {
        "compiled"
    };
    let target_hash = sha256(&fs::read(&args[0]).map_err(|e| fail("setup", e.to_string()))?);
    let module = unsafe { Module::load(Path::new(&args[0])) }.map_err(|e| fail("setup", e))?;
    let bridge = if policies.is_empty() {
        fs::create_dir(&directory).map_err(|e| fail("setup", e.to_string()))?;
        None
    } else if let Some(loaded) = loaded_bridge {
        Some(loaded)
    } else {
        Some(Bridge::build(&directory, lowering, opt).map_err(|e| fail("setup", e))?)
    };
    let pin = bridge.as_ref().map(Bridge::pin);
    let config = Config {
        sample_rate: rate,
        max_frames: block,
        dispatch: if split {
            Dispatch::Split
        } else {
            Dispatch::Native
        },
    };
    let mut stream = if let Some(preset) = &preset {
        Stream::from_preset(
            &module,
            &program,
            bridge.as_ref().zip(pin.as_ref()),
            &policies,
            config,
            preset,
        )
    } else {
        Stream::new(
            &module,
            &program,
            bridge.as_ref().zip(pin.as_ref()),
            &policies,
            config,
        )
    }
    .map_err(|e| fail("setup", e))?;
    let buffer_bytes = stream.prepared_buffer_bytes();
    let mut samples = vec![0.0; frames as usize];
    let input = vec![0.0; block as usize];
    let input_count = program.inputs.len();
    let restore = RestorePath(env::var_os("PATH"));
    if system_only {
        let windows =
            env::var_os("SystemRoot").ok_or_else(|| fail("setup", "SystemRoot missing"))?;
        let windows = PathBuf::from(windows);
        env::set_var(
            "PATH",
            env::join_paths([windows.join("System32"), windows])
                .map_err(|e| fail("setup", e.to_string()))?,
        );
    }
    let mut total = ProcessStats::default();
    let mut failure = None;
    let mut cursor_failed = false;
    accounting::begin();
    for output in samples.chunks_mut(block as usize) {
        let frames = output.len();
        let inputs = [&input[..frames]];
        let result = duration_cursor.process(frames as u32, |durations| {
            let target_result = cursor.process(frames as u32, |events| {
                match stream.process_with_durations(
                    &inputs[..input_count],
                    &mut [output],
                    events,
                    durations,
                ) {
                    Ok(stats) => {
                        total.frames += stats.frames;
                        total.ramp_calls += stats.ramp_calls;
                        total.ramp_frames += stats.ramp_frames;
                        total.target_calls += stats.target_calls;
                        total.setter_calls += stats.setter_calls;
                        total.dense_frames += stats.dense_frames;
                        0
                    }
                    Err(error) => {
                        failure = Some(error);
                        1
                    }
                }
            });
            if target_result.is_ok() {
                0
            } else {
                1
            }
        });
        if result.is_err() {
            cursor_failed = true;
            break;
        }
    }
    let (allocations, frees) = accounting::end();
    drop(restore);
    if cursor_failed || allocations != 0 || frees != 0 {
        let partial = if let Some(Error::Native {
            completed_frames, ..
        }) = failure
        {
            completed_frames
        } else {
            0
        };
        return Err(Failure {
            stage: "processing",
            message: format!(
                "stream failure {failure:?}; allocations={allocations}, frees={frees}"
            ),
            completed: cursor.position() + u64::from(partial),
            poisoned: stream.is_poisoned(),
            publication: false,
        });
    }
    wave_store::write_new(output, &samples, rate).map_err(|e| Failure {
        stage: "publication",
        message: e,
        completed: cursor.position(),
        poisoned: false,
        publication: true,
    })?;
    let wav = fs::read(output).map_err(|e| Failure {
        stage: "publication",
        message: e.to_string(),
        completed: cursor.position(),
        poisoned: false,
        publication: true,
    })?;
    if wav.len() != 56 + samples.len() * 4
        || wav[56..]
            .chunks_exact(4)
            .zip(&samples)
            .any(|(b, v)| u32::from_le_bytes(b.try_into().unwrap()) != v.to_bits())
    {
        return Err(Failure {
            stage: "publication",
            message: "WAV readback mismatch".into(),
            completed: cursor.position(),
            poisoned: false,
            publication: true,
        });
    }
    let bridge_json = pin.map_or(String::from("null"), |p| {
        format!(
            "{{\"ramp_sha256\":{},\"bridge_sha256\":{},\"image_sha256\":{}}}",
            quote(&p.ramp_sha256),
            quote(&p.bridge_sha256),
            quote(&p.image_sha256)
        )
    });
    let duration_path_json = duration_automation
        .as_ref()
        .map_or(String::from("null"), |p| quote(&p.to_string_lossy()));
    let duration_hash_json = duration_bytes
        .as_ref()
        .map_or(String::from("null"), |b| quote(&sha256(b)));
    let duration_input_records = duration_records.len();
    let duration_records_consumed = duration_input_records - duration_cursor.remaining();
    let duration_text = if duration_bytes.is_some() {
        "duration automation; "
    } else {
        ""
    };
    let anchor_origin = if preset.is_some() {
        "preset"
    } else {
        "source_defaults"
    };
    let preset_path_json = initial_preset
        .as_ref()
        .map_or(String::from("null"), |path| quote(&path.to_string_lossy()));
    let preset_hash_json = preset_bytes
        .as_ref()
        .map_or(String::from("null"), |bytes| quote(&sha256(bytes)));
    let origin_json = quote(bridge_origin);
    let capsule_json = capsule_digest
        .as_ref()
        .map_or(String::from("null"), |value| quote(value));
    if json {
        Ok(format!("{{\"schema\":\"musicalqlang.interpolation-stream-play/1\",\"ok\":true,\"duration_automation\":{duration_path_json},\"duration_automation_sha256\":{duration_hash_json},\"duration_input_records\":{duration_input_records},\"duration_records_consumed\":{duration_records_consumed},\"anchor_origin\":\"{anchor_origin}\",\"initial_preset\":{preset_path_json},\"initial_preset_sha256\":{preset_hash_json},\"setup_compiled_bridge\":{},\"compiler_used_during_processing\":false,\"system_only_processing_path\":{system_only},\"frames\":{},\"sample_rate\":{rate},\"block\":{block},\"selected_controls\":{},\"ramp_calls\":{},\"ramp_frames\":{},\"target_calls\":{},\"setter_calls\":{},\"dense_frames\":{},\"prepared_rust_buffer_bytes\":{buffer_bytes},\"processing_allocations\":{allocations},\"processing_frees\":{frees},\"poisoned\":false,\"target_image_sha256\":{},\"bridge_origin\":{origin_json},\"capsule_sha256\":{capsule_json},\"bridge\":{bridge_json},\"output\":{},\"wav_sha256\":{}}}",compiled_setup,cursor.position(),policies.len(),total.ramp_calls,total.ramp_frames,total.target_calls,total.setter_calls,total.dense_frames,quote(&target_hash),quote(&output.to_string_lossy()),quote(&sha256(&wav))))
    } else {
        let anchors = if preset.is_some() {
            "preset anchors; "
        } else {
            ""
        };
        Ok(format!("{duration_text}{anchors}streamed interpolation: {} frames, {} selected controls, {} ramp calls, {} target calls; processing allocations={allocations}, frees={frees}; setup compiled bridge={}; wrote {}",cursor.position(),policies.len(),total.ramp_calls,total.target_calls,compiled_setup,output.display()))
    }
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return;
    }
    let json = args.iter().any(|a| a == "--json");
    match run(&args) {
        Ok(result) => println!("{result}"),
        Err(e) => {
            if json {
                println!("{{\"schema\":\"musicalqlang.interpolation-stream-play/1\",\"ok\":false,\"stage\":{},\"message\":{},\"completed_frames\":{},\"poisoned\":{},\"publication_may_have_created_output\":{}}}",quote(e.stage),quote(&e.message),e.completed,e.poisoned,e.publication);
            } else {
                eprintln!("{}: {}", e.stage, e.message);
            }
            std::process::exit(1);
        }
    }
}
