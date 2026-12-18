#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod interpolation_anchors;
#[allow(dead_code)]
mod interpolation_durations;
#[allow(dead_code)]
mod prepared_interpolation;
#[allow(dead_code)]
mod preset_store;

use musicalqlang::{compile, table_resource::sha256};
use prepared_interpolation::{Config, Error, Lowering, Plan, Policy, Stage, MAX_DURATION};
use std::{
    env, fs,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const HELP: &str = "automation-interpolate SOURCE.aud INPUT.audautomation NEW.audautomation --native-dir NEW_DIRECTORY --frames N --ramp ID:N [--ramp ID:N ...] [--initial-preset FILE] [--duration-automation FILE] [--processor NAME] [--sample-rate N] [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--json]\nPrepare opt-in control interpolation offline using the canonical native ControlRamp. Selected controls start from source defaults unless an explicit complete initial preset is supplied. Output is a fresh ordinary v1 automation file; replay uses the existing automation player without compilation. Native artifacts are retained in a fresh namespace. Playback event capacity, target-DLL semantic identity, realtime and audible quality are not established by preparation.";

fn json_string(value: &str) -> String {
    let mut result = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c < ' ' => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

fn input(message: impl Into<String>) -> Error {
    Error::new(Stage::Input, message)
}

fn number(text: &str, maximum: u32) -> Result<u32, Error> {
    automation_store::decimal(text, maximum).map_err(input)
}

fn regular(path: &Path, maximum: usize) -> Result<Vec<u8>, Error> {
    let file = File::open(path).map_err(|e| input(format!("{}: {e}", path.display())))?;
    let metadata = file.metadata().map_err(|e| input(e.to_string()))?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err(input(format!(
            "{} must be a regular file within {maximum} bytes",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| input(e.to_string()))?;
    if bytes.len() > maximum {
        return Err(input(format!("{} exceeds {maximum} bytes", path.display())));
    }
    Ok(bytes)
}

fn fresh(path: &Path) -> Result<(), Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(input(format!(
            "{} already exists; choose a fresh path",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(input(format!(
            "{}: cannot verify fresh path: {e}",
            path.display()
        ))),
    }
}

fn destination_key(path: &Path) -> Result<String, Error> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.contains(':'))
        .ok_or_else(|| input("fresh destinations need a UTF-8 filename without colon"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(input(format!(
            "destination parent {} must exist",
            parent.display()
        )));
    }
    let parent = fs::canonicalize(parent).map_err(|e| input(e.to_string()))?;
    Ok(parent.join(name).to_string_lossy().to_lowercase())
}

fn run(args: &[String], json: bool) -> Result<String, Error> {
    if args.len() < 3 || args[..3].iter().any(|s| s.starts_with("--")) {
        return Err(input(
            "expected SOURCE.aud INPUT.audautomation NEW.audautomation",
        ));
    }
    let mut native_dir = None;
    let mut initial_preset = None;
    let mut duration_automation = None;
    let mut frames = None;
    let mut rate = None;
    let mut lowering = None;
    let mut level = None;
    let mut processor = None;
    let mut policies = Vec::new();
    let mut seen_json = false;
    let mut at = 3;
    while at < args.len() {
        if args[at] == "--json" && !seen_json {
            seen_json = true;
            at += 1;
            continue;
        }
        let value = args
            .get(at + 1)
            .ok_or_else(|| input(format!("{} needs a value", args[at])))?;
        match args[at].as_str() {
            "--native-dir" if native_dir.is_none() => native_dir = Some(PathBuf::from(value)),
            "--duration-automation" if duration_automation.is_none() => {
                duration_automation = Some(PathBuf::from(value))
            }
            "--initial-preset" if initial_preset.is_none() => {
                initial_preset = Some(PathBuf::from(value))
            }
            "--frames" if frames.is_none() => frames = Some(number(value, 1_000_000)?),
            "--sample-rate" if rate.is_none() => rate = Some(number(value, 192000)?),
            "--llvm-opt" if level.is_none() => level = Some(number(value, 3)? as u8),
            "--processor" if processor.is_none() => processor = Some(value.as_str()),
            "--lowering" if lowering.is_none() => {
                lowering = Some(match value.as_str() {
                    "hoisted" => Lowering::Hoisted,
                    "per-frame" => Lowering::PerFrame,
                    _ => return Err(input("lowering must be hoisted or per-frame")),
                })
            }
            "--ramp" => {
                let (id, duration) = value
                    .split_once(':')
                    .ok_or_else(|| input("ramp requires ID:N"))?;
                policies.push(Policy {
                    id: number(id, i32::MAX as u32)?,
                    duration_frames: number(duration, MAX_DURATION)?,
                });
            }
            _ => {
                return Err(input(format!(
                    "unsupported or duplicate option {}",
                    args[at]
                )))
            }
        }
        at += 2;
    }
    let config = Config {
        frames: frames.ok_or_else(|| input("--frames is required"))?,
        sample_rate: rate.unwrap_or(48000),
        prepare_block: 4096,
        lowering: lowering.unwrap_or(Lowering::Hoisted),
        llvm_opt: level.unwrap_or(3),
    };
    let native_dir = native_dir.ok_or_else(|| input("--native-dir is required"))?;
    let output = Path::new(&args[2]);
    if output.extension().and_then(|s| s.to_str()) != Some("audautomation") {
        return Err(input("fresh output needs .audautomation"));
    }
    for path in &args[..2] {
        if preset_store::same_file_identity(Path::new(path), output).map_err(input)? {
            return Err(input("automation output would overwrite an input"));
        }
    }
    fresh(output)?;
    fresh(&native_dir)?;
    if destination_key(output)? == destination_key(&native_dir)? {
        return Err(input("native namespace cannot be the automation output"));
    }
    let source = regular(Path::new(&args[0]), 1_000_000)?;
    let source_text = std::str::from_utf8(&source).map_err(|e| input(e.to_string()))?;
    let program =
        compile(source_text, processor).map_err(|e| input(e.diagnostic(&args[0], source_text)))?;
    let original = regular(Path::new(&args[1]), automation_store::MAX_BYTES)?;
    let timeline = automation_store::Timeline::parse(
        std::str::from_utf8(&original).map_err(|e| input(e.to_string()))?,
    )
    .map_err(input)?;
    let preset_bytes = initial_preset
        .as_ref()
        .map(|path| regular(path, preset_store::MAX_BYTES))
        .transpose()?;
    let preset = preset_bytes
        .as_ref()
        .map(|bytes| {
            let text = std::str::from_utf8(bytes).map_err(|e| input(e.to_string()))?;
            let preset = preset_store::Preset::parse(text).map_err(input)?;
            preset.resolve(&program).map_err(input)?;
            Ok::<_, Error>(preset)
        })
        .transpose()?;
    let duration_bytes = duration_automation
        .as_ref()
        .map(|path| regular(path, automation_store::MAX_BYTES))
        .transpose()?;
    let duration_timeline = duration_bytes
        .as_ref()
        .map(|bytes| {
            automation_store::Timeline::parse(
                std::str::from_utf8(bytes).map_err(|e| input(e.to_string()))?,
            )
            .map_err(input)
        })
        .transpose()?;
    let plan = if let Some(preset) = &preset {
        Plan::from_preset(&program, &timeline, &policies, config, preset)?
    } else {
        Plan::new(&program, &timeline, &policies, config)?
    };
    let plan = if let Some(durations) = &duration_timeline {
        plan.with_durations(durations)?
    } else {
        plan
    };
    let duration_path_json = duration_automation
        .as_ref()
        .map_or(String::from("null"), |p| json_string(&p.to_string_lossy()));
    let duration_hash_json = duration_bytes
        .as_ref()
        .map_or(String::from("null"), |b| json_string(&sha256(b)));
    let duration_input_records = duration_timeline.as_ref().map_or(0, |t| t.records().len());
    let duration_text = if duration_timeline.is_some() {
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
        .map_or(String::from("null"), |path| {
            json_string(&path.to_string_lossy())
        });
    let preset_hash_json = preset_bytes
        .as_ref()
        .map_or(String::from("null"), |bytes| json_string(&sha256(bytes)));
    let anchor_text = if preset.is_some() {
        "preset anchors"
    } else {
        "source-default anchors"
    };
    let executable = env::current_exe().map_err(|e| input(e.to_string()))?;
    let executable_hash = sha256(&fs::read(&executable).map_err(|e| input(e.to_string()))?);
    let prepared = plan.prepare(&native_dir)?;
    let text = prepared.timeline.encode();
    let output_hash = sha256(text.as_bytes());
    let artifact = &prepared.artifacts;
    let native_identity = |path: &Path| {
        fs::read(path)
            .map(|bytes| sha256(&bytes))
            .map_err(|e| Error::new(Stage::Native, e.to_string()))
    };
    let raw_ir_hash = native_identity(&artifact.ir)?;
    let optimized_ir_hash = native_identity(&artifact.optimized_ir)?;
    let assembly_hash = native_identity(&artifact.assembly)?;
    let audit_hash = native_identity(&native_dir.join("interpolation.audit.json"))?;
    let metadata_hash = native_identity(&native_dir.join("interpolation.metadata.json"))?;
    let selected = prepared
        .policies
        .iter()
        .map(|p| {
            format!(
                "{{\"stable_id\":{},\"duration_frames\":{}}}",
                p.id, p.duration_frames
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let fallbacks = artifact
        .fallback
        .iter()
        .map(|s| json_string(s))
        .collect::<Vec<_>>()
        .join(",");
    let receipt = format!("{{\"schema\":\"musicalqlang.interpolation-prepare/1\",\"success\":true,\"status\":\"prepared\",\"duration_automation\":{duration_path_json},\"duration_automation_sha256\":{duration_hash_json},\"duration_input_records\":{duration_input_records},\"anchor_origin\":\"{anchor_origin}\",\"initial_preset\":{preset_path_json},\"initial_preset_sha256\":{preset_hash_json},\"source\":{},\"source_sha256\":{},\"input\":{},\"input_sha256\":{},\"output\":{},\"output_sha256\":{},\"tool_executable_sha256\":{},\"frames\":{},\"sample_rate\":{},\"preparation_block\":{},\"input_records\":{},\"output_records\":{},\"policies\":[{selected}],\"native\":{{\"directory\":{},\"dll_sha256\":{},\"canonical_ramp_sha256\":{},\"bridge_sha256\":{},\"assembled_source_sha256\":{},\"lowering\":{},\"llvm_opt\":{},\"maximum_stack_bytes\":{},\"event_extension\":{},\"fallback\":[{fallbacks}],\"raw_ir_sha256\":{},\"optimized_ir_sha256\":{},\"assembly_sha256\":{},\"audit_sha256\":{},\"metadata_sha256\":{}}},\"scope\":{{\"native_preparation_executed\":true,\"target_dsp_executed\":false,\"playback_event_capacity_validated\":false,\"target_dll_semantic_identity_proved\":false,\"realtime_qualified\":false,\"audible_quality_verified\":false}}}}", json_string(&args[0]),json_string(&sha256(&source)),json_string(&args[1]),json_string(&sha256(&original)),json_string(&args[2]),json_string(&output_hash),json_string(&executable_hash),config.frames,config.sample_rate,prepared.config.prepare_block,timeline.records().len(),prepared.timeline.records().len(),json_string(&native_dir.to_string_lossy()),json_string(&prepared.native_dll_sha256),json_string(&prepared.canonical_ramp_sha256),json_string(&prepared.bridge_sha256),json_string(&prepared.assembled_source_sha256),json_string(artifact.lowering),config.llvm_opt,artifact.maximum_stack_bytes,artifact.event_extension,json_string(&raw_ir_hash),json_string(&optimized_ir_hash),json_string(&assembly_hash),json_string(&audit_hash),json_string(&metadata_hash));
    prepared
        .timeline
        .write_new(output)
        .map_err(|e| Error::new(Stage::Publication, e))?;
    let actual = fs::read(output).map_err(|e| {
        Error::new(
            Stage::Publication,
            format!("output was created but readback failed: {e}"),
        )
    })?;
    if actual != text.as_bytes() {
        return Err(Error::new(
            Stage::Publication,
            "output was created but exact readback differs",
        ));
    }
    if json {
        Ok(receipt)
    } else {
        Ok(format!("{duration_text}prepared interpolation: {} frames, {} selected controls, {} -> {} records; {anchor_text}; wrote {}; native artifacts {}; playback capacity and realtime behavior remain separate",config.frames,prepared.policies.len(),timeline.records().len(),prepared.timeline.records().len(),output.display(),native_dir.display()))
    }
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return;
    }
    let json = args.iter().any(|arg| arg == "--json");
    match run(&args, json) {
        Ok(report) => println!("{report}"),
        Err(error) => {
            if json {
                println!("{{\"schema\":\"musicalqlang.interpolation-prepare/1\",\"success\":false,\"status\":\"error\",\"error\":{{\"code\":{},\"stage\":{},\"message\":{},\"publication_may_have_created_output\":{}}}}}",json_string(error.stage.code()),json_string(error.stage.name()),json_string(&error.message),error.stage==Stage::Publication);
            } else {
                eprintln!("{error}");
            }
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_quotes_controls_and_preserves_valid_unicode() {
        assert_eq!(
            super::json_string("a\"b\\\n\r\t\u{0008}曲"),
            "\"a\\\"b\\\\\\u000a\\u000d\\u0009\\u0008曲\""
        );
    }
}
