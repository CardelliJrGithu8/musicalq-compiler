mod source_bundle;

use musicalqlang::source_modules::{load_module, FilesystemProvider};
use source_bundle::Bundle;
use std::io::Write;
use std::{env, path::Path};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("audiosource check ENTRY.aud --source-root ROOT [--processor NAME]\naudiosource bundle ENTRY.aud --source-root ROOT --out NEW.aud [--processor NAME]\naudiosource check SET.audset [--processor NAME]\naudiosource bundle SET.audset --out NEW.aud [--processor NAME]\nAssemble ordered local MusicalQLang source files; validate before exclusive output creation. Existing output files are never replaced.");
        return Ok(());
    }
    if args.len() < 2 || !matches!(args[0].as_str(), "check" | "bundle") {
        return Err("expected check|bundle and a .aud or .audset path".into());
    }
    let mut entry = None;
    let mut output = None;
    let mut source_root = None;
    let mut index = 2;
    while index < args.len() {
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{} needs a value", args[index]))?;
        match args[index].as_str() {
            "--processor" if entry.is_none() => entry = Some(value.as_str()),
            "--out" if args[0] == "bundle" && output.is_none() => output = Some(value.as_str()),
            "--source-root" if source_root.is_none() => source_root = Some(Path::new(value)),
            _ => return Err(format!("unsupported or duplicate option {}", args[index])),
        }
        index += 2;
    }
    if args[0] == "bundle" && output.is_none() {
        return Err("bundle requires --out NEW.aud".into());
    }
    let path = Path::new(&args[1]);
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("aud"))
    {
        let root = source_root.unwrap_or_else(|| {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        });
        let provider = FilesystemProvider::new(root).map_err(|e| e.to_string())?;
        let request = provider.entry_request(path).map_err(|e| e.to_string())?;
        let bundle = load_module(&provider, &request).map_err(|e| e.diagnostic())?;
        let compilation = bundle.compile(entry).map_err(|e| e.diagnostic())?;
        if let Some(output) = output {
            let source = bundle.flattened(entry).map_err(|e| e.diagnostic())?;
            source_bundle::write_source_new(Path::new(output), |file| {
                file.write_all(source.as_bytes())
                    .and_then(|_| file.sync_all())
            })?;
        }
        println!(
            "validated {}: {} source modules, entry {}, normalized graph {}{}",
            args[1],
            compilation.dependencies.units.len(),
            compilation.program.name,
            compilation.dependencies.normalized_graph_sha256,
            output
                .map(|p| format!("; wrote {p}; selected processor is last"))
                .unwrap_or_default()
        );
        return Ok(());
    }
    if source_root.is_some() {
        return Err("--source-root is only supported for .aud module entries".into());
    }
    let bundle = Bundle::load(path)?;
    let program = bundle.validate(entry)?;
    if let Some(output) = output {
        bundle.write_new(Path::new(output))?;
    }
    println!(
        "validated {}: {} files, {} assembled bytes, validation entry {}, {} parameters, {} state bytes{}",
        args[1],
        bundle.members.len(),
        bundle.source.len(),
        program.name,
        program.params.len(),
        program.state_bytes(),
        output.map(|p| format!("; wrote {p}; all definitions retained; select the same --processor when compiling a nondefault entry")).unwrap_or_default()
    );
    Ok(())
}
