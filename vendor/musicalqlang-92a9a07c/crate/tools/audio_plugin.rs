#[allow(dead_code)]
mod parameter_map;
#[allow(dead_code)]
mod plugin_contract;
#[allow(dead_code)]
mod preset_store;

use musicalqlang::source_modules::{load_module, FilesystemProvider};
use plugin_contract::{Contract, Error, Report};
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const USAGE: &str = "audioplugin check CONTRACT.audplugin --source SOURCE.aud --dll MODULE.dll --metadata MODULE.metadata.json [--source-root ROOT] [--processor NAME] [--json]\nRead-only internal conformance preflight; no DLL execution, adapter admission, registered product or VST3/DAW qualification.";

struct Options {
    contract: PathBuf,
    source: PathBuf,
    image: PathBuf,
    metadata: PathBuf,
    source_root: Option<PathBuf>,
    processor: Option<String>,
}

fn arguments(args: &[OsString]) -> Result<Options, Error> {
    let error = |message| Error::new("VP001_USAGE", "arguments", message);
    if args.len() > 15 || args.iter().map(|argument| argument.len()).sum::<usize>() > 16_384 {
        return Err(error("argument count or length exceeds the command domain"));
    }
    let args = args
        .iter()
        .map(|argument| {
            argument
                .to_str()
                .ok_or_else(|| error("arguments must be valid Unicode"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if args.len() < 2 || args[0] != "check" {
        return Err(error("expected check CONTRACT.audplugin"));
    }
    let mut source = None;
    let mut image = None;
    let mut metadata = None;
    let mut source_root = None;
    let mut processor = None;
    let mut json = false;
    let mut index = 2;
    while index < args.len() {
        let flag = args[index];
        if flag == "--json" {
            if json {
                return Err(error("duplicate --json"));
            }
            json = true;
            index += 1;
            continue;
        }
        let value = args
            .get(index + 1)
            .copied()
            .filter(|value| !value.starts_with("--"))
            .ok_or_else(|| error("option needs a value"))?;
        match flag {
            "--source" if source.is_none() => source = Some(PathBuf::from(value)),
            "--dll" if image.is_none() => image = Some(PathBuf::from(value)),
            "--metadata" if metadata.is_none() => metadata = Some(PathBuf::from(value)),
            "--source-root" if source_root.is_none() => source_root = Some(PathBuf::from(value)),
            "--processor" if processor.is_none() => processor = Some(value.to_string()),
            _ => return Err(error("unknown or duplicate option")),
        }
        index += 2;
    }
    let contract = PathBuf::from(args[1]);
    if contract
        .extension()
        .and_then(|extension| extension.to_str())
        != Some("audplugin")
    {
        return Err(error("contract needs the .audplugin extension"));
    }
    Ok(Options {
        contract,
        source: source.ok_or_else(|| error("--source is required"))?,
        image: image.ok_or_else(|| error("--dll is required"))?,
        metadata: metadata.ok_or_else(|| error("--metadata is required"))?,
        source_root,
        processor,
    })
}

fn read_regular(path: &Path, maximum: usize, label: &'static str) -> Result<Vec<u8>, Error> {
    let fail = |message| Error::new("VP001_INPUT", label, message);
    let file =
        File::open(path).map_err(|_| fail("cannot open the requested regular input file"))?;
    let metadata = file
        .metadata()
        .map_err(|_| fail("cannot inspect input file metadata"))?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err(fail(
            "input is not a regular file within the supported byte domain",
        ));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail("cannot read the complete input"))?;
    if bytes.len() > maximum {
        return Err(fail("input grew beyond its supported byte domain"));
    }
    Ok(bytes)
}

fn execute(options: Options) -> Result<Report, Error> {
    let bytes = read_regular(&options.contract, plugin_contract::MAX_BYTES, "contract")?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| Error::new("VP001_FORMAT", "contract", "contract is not UTF-8"))?;
    let contract = Contract::parse(text)?;
    let source = options.source.canonicalize().map_err(|_| {
        Error::new(
            "VP001_SOURCE",
            "source",
            "cannot resolve selected source path",
        )
    })?;
    let source_root = options.source_root.unwrap_or_else(|| {
        source
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    });
    let provider = FilesystemProvider::new(&source_root)
        .map_err(|_| Error::new("VP001_SOURCE", "source", "cannot open source root"))?;
    let entry = provider.entry_request(&source).map_err(|_| {
        Error::new(
            "VP001_SOURCE",
            "source",
            "selected source must resolve inside source root",
        )
    })?;
    let compilation = load_module(&provider, &entry)
        .and_then(|bundle| bundle.compile(options.processor.as_deref()))
        .map_err(|_| Error::new("VP001_SOURCE", "source", "source compilation failed; use audioc check with the same source/root/processor for source diagnostics"))?;
    let image = read_regular(&options.image, plugin_contract::MAX_IMAGE_BYTES, "native")?;
    let metadata = read_regular(
        &options.metadata,
        plugin_contract::MAX_METADATA_BYTES,
        "metadata",
    )?;
    plugin_contract::check(&contract, &compilation, &image, &metadata)
}

const PROFILED_USAGE: &str = "audioplugin check CONTRACT.audplugin --source SOURCE.aud --dll MODULE.dll --metadata MODULE.metadata.json --llvm-ir MODULE.ll --audit MODULE.audit.json [--source-root ROOT] [--processor NAME] [--json]\nRead-only version-2 internal profile consistency; no DLL execution, adapter admission, registered product or VST3/DAW qualification.";

struct ProfiledOptions {
    common: Options,
    llvm_ir: PathBuf,
    audit: PathBuf,
}

fn declares_profiled(args: &[OsString]) -> bool {
    if args.len() < 2 || args[0] != "check" { return false; }
    let path = Path::new(&args[1]);
    if path.extension().and_then(|value| value.to_str()) != Some("audplugin")
        || !std::fs::metadata(path).is_ok_and(|value| value.is_file())
    { return false; }
    let Ok(file) = File::open(path) else { return false; };
    let mut prefix = Vec::new();
    if file.take(32).read_to_end(&mut prefix).is_err() { return false; }
    let first = prefix.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
    first.strip_suffix(b"\r").unwrap_or(first) == b"musicalq-plugin 2"
}

fn profiled_arguments(args: &[OsString]) -> Result<ProfiledOptions, Error> {
    let error = |message| Error::new("VP002D_USAGE", "arguments", message);
    if args.len() > 19 || args.iter().map(|argument| argument.len()).sum::<usize>() > 16_384 {
        return Err(error("argument count or length exceeds the command domain"));
    }
    let mut common = Vec::new();
    let mut llvm_ir = None;
    let mut audit = None;
    let mut at = 0;
    while at < args.len() {
        let field = match args[at].to_str() { Some("--llvm-ir") => Some(&mut llvm_ir), Some("--audit") => Some(&mut audit), _ => None };
        if let Some(field) = field {
            if field.is_some() { return Err(error("duplicate profiled artifact option")); }
            let value = args.get(at + 1).and_then(|value| value.to_str()).filter(|value| !value.starts_with("--"))
                .ok_or_else(|| error("profiled artifact option needs a Unicode path value"))?;
            *field = Some(PathBuf::from(value));
            at += 2;
        } else {
            common.push(args[at].clone());
            at += 1;
        }
    }
    let common = arguments(&common)?;
    Ok(ProfiledOptions { common, llvm_ir: llvm_ir.ok_or_else(|| error("--llvm-ir is required for version 2"))?, audit: audit.ok_or_else(|| error("--audit is required for version 2"))? })
}

fn execute_profiled(options: ProfiledOptions) -> Result<plugin_contract::ProfiledReport, Error> {
    let bytes = read_regular(&options.common.contract, plugin_contract::MAX_BYTES, "contract")?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::new("VP002D_FORMAT", "contract", "contract is not UTF-8"))?;
    let contract = plugin_contract::ProfiledContract::parse(text)?;
    let source = options.common.source.canonicalize().map_err(|_| Error::new("VP002D_SOURCE", "source", "cannot resolve selected source path"))?;
    let source_root = options.common.source_root.unwrap_or_else(|| source.parent().unwrap_or_else(|| Path::new(".")).to_path_buf());
    let provider = FilesystemProvider::new(&source_root).map_err(|_| Error::new("VP002D_SOURCE", "source", "cannot open source root"))?;
    let entry = provider.entry_request(&source).map_err(|_| Error::new("VP002D_SOURCE", "source", "selected source must resolve inside source root"))?;
    let compilation = load_module(&provider, &entry).and_then(|bundle| bundle.compile(options.common.processor.as_deref()))
        .map_err(|_| Error::new("VP002D_SOURCE", "source", "source compilation failed; use audioc check with the same source/root/processor for source diagnostics"))?;
    let image = read_regular(&options.common.image, plugin_contract::MAX_IMAGE_BYTES, "native")?;
    let metadata = read_regular(&options.common.metadata, plugin_contract::MAX_METADATA_BYTES, "metadata")?;
    let llvm_ir = read_regular(&options.llvm_ir, plugin_contract::MAX_LLVM_IR_BYTES, "llvm-ir")?;
    let audit = read_regular(&options.audit, plugin_contract::MAX_AUDIT_BYTES, "audit")?;
    plugin_contract::check_profiled(&contract, &compilation, &image, &metadata, &llvm_ir, &audit)
}

fn profiled_main(args: &[OsString], json: bool) {
    let result = profiled_arguments(args).and_then(execute_profiled);
    let (stdout, stderr, code) = match result {
        Ok(report) => (if json { report.json() } else { report.text() }, String::new(), 0),
        Err(error) if json => (plugin_contract::profiled_error_json(&error), String::new(), 1),
        Err(error) => (String::new(), format!("{error}\n{PROFILED_USAGE}\n"), 1),
    };
    if std::io::stdout().lock().write_all(stdout.as_bytes()).is_err() || std::io::stderr().lock().write_all(stderr.as_bytes()).is_err() {
        std::process::exit(1);
    }
    std::process::exit(code);
}

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--help" || args.is_empty() {
        println!("{USAGE}");
        return;
    }
    let json = args.iter().any(|argument| argument == "--json");
    if declares_profiled(&args) { profiled_main(&args, json); }
    let result = arguments(&args).and_then(execute);
    let (stdout, stderr, code) = match result {
        Ok(report) => (
            if json { report.json() } else { report.text() },
            String::new(),
            0,
        ),
        Err(error) if json => (error.json(), String::new(), 1),
        Err(error) => (String::new(), format!("{error}\n{USAGE}\n"), 1),
    };
    if std::io::stdout()
        .lock()
        .write_all(stdout.as_bytes())
        .is_err()
        || std::io::stderr()
            .lock()
            .write_all(stderr.as_bytes())
            .is_err()
    {
        std::process::exit(1);
    }
    std::process::exit(code);
}
