#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod checkpoint_library;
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

use musicalqlang::table_resource::sha256;
use prepared_interpolation::Lowering;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use streamed_interpolation::Bridge;

const HELP:&str="interpolation-bridge NEW.audramp --native-dir NEW_DIRECTORY [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--json]\nBuild the canonical native streamed ControlRamp bridge and publish a fresh exact-image capsule. Retain its complete SHA-256 receipt separately for later explicitly trusted capsule loading. Source/image hashes are not authentication. Native artifacts are retained; existing files are preserved.";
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
    publication: bool,
}
fn failure(stage: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        stage,
        message: message.into(),
        publication: stage == "publication",
    }
}
fn fresh_key(path: &Path) -> Result<String, Failure> {
    match fs::symlink_metadata(path) {
        Ok(_) => return Err(failure("input", "destination already exists")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(failure("input", e.to_string())),
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.contains(':'))
        .ok_or_else(|| {
            failure(
                "input",
                "fresh destination needs a UTF-8 name without colon",
            )
        })?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| failure("input", e.to_string()))?;
    Ok(parent.join(name).to_string_lossy().to_lowercase())
}
fn run(args: &[String]) -> Result<String, Failure> {
    let output = args
        .first()
        .filter(|v| !v.starts_with("--"))
        .ok_or_else(|| failure("input", "expected a fresh .audramp output"))?;
    let output = Path::new(output);
    if output.extension().and_then(|s| s.to_str()) != Some("audramp") {
        return Err(failure("input", "fresh output needs .audramp"));
    }
    let (mut directory, mut lowering, mut opt, mut json) = (None, None, None, false);
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--json" && !json {
            json = true;
            i += 1;
            continue;
        }
        let value = args
            .get(i + 1)
            .ok_or_else(|| failure("input", "option needs a value"))?;
        match args[i].as_str() {
            "--native-dir" if directory.is_none() => directory = Some(PathBuf::from(value)),
            "--lowering" if lowering.is_none() => {
                lowering = Some(match value.as_str() {
                    "hoisted" => Lowering::Hoisted,
                    "per-frame" => Lowering::PerFrame,
                    _ => return Err(failure("input", "lowering must be hoisted or per-frame")),
                })
            }
            "--llvm-opt" if opt.is_none() => {
                opt = Some(match value.as_str() {
                    "0" => 0,
                    "3" => 3,
                    _ => return Err(failure("input", "LLVM optimization must be 0 or 3")),
                })
            }
            _ => return Err(failure("input", "unsupported or duplicate option")),
        }
        i += 2;
    }
    let directory = directory.ok_or_else(|| failure("input", "--native-dir is required"))?;
    if fresh_key(output)? == fresh_key(&directory)? {
        return Err(failure("input", "native namespace and capsule must differ"));
    }
    let bridge = Bridge::build(
        &directory,
        lowering.unwrap_or(Lowering::Hoisted),
        opt.unwrap_or(3),
    )
    .map_err(|e| failure("setup", e))?;
    let digest = bridge
        .publish_capsule(output)
        .map_err(|e| failure("publication", e))?;
    let pin = bridge.pin();
    let artifacts = bridge.artifacts.as_ref().unwrap();
    let metadata = directory.join("streamed-interpolation.metadata.json");
    let audit = directory.join("streamed-interpolation.audit.json");
    let metadata_hash =
        sha256(&fs::read(metadata).map_err(|e| failure("publication", e.to_string()))?);
    let audit_hash = sha256(&fs::read(audit).map_err(|e| failure("publication", e.to_string()))?);
    if json {
        Ok(format!("{{\"schema\":\"musicalqlang.interpolation-bridge/1\",\"ok\":true,\"capsule\":{},\"capsule_sha256\":{},\"ramp_sha256\":{},\"bridge_sha256\":{},\"image_sha256\":{},\"actual_lowering\":{},\"audit_sha256\":{},\"metadata_sha256\":{},\"native_setup_compiled\":true,\"target_processed\":false}}",quote(&output.to_string_lossy()),quote(&digest),quote(&pin.ramp_sha256),quote(&pin.bridge_sha256),quote(&pin.image_sha256),quote(&artifacts.lowering),quote(&audit_hash),quote(&metadata_hash)))
    } else {
        Ok(format!("canonical streamed bridge capsule: {}; SHA-256 {digest}; native artifacts retained in {}",output.display(),directory.display()))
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
        Ok(value) => println!("{value}"),
        Err(error) => {
            if json {
                println!("{{\"schema\":\"musicalqlang.interpolation-bridge/1\",\"ok\":false,\"stage\":{},\"message\":{},\"publication_may_have_created_output\":{}}}",quote(error.stage),quote(&error.message),error.publication);
            } else {
                eprintln!("{}: {}", error.stage, error.message);
            }
            std::process::exit(1);
        }
    }
}
