use musicalqcompiler::{
    artifact::Backend,
    cache::{self, Factory, Request},
    compile_file,
    llvm::{IntervalDivisions, Options},
    plan::DelayPolicy,
    Result,
};
use std::{env, fs, path::Path, time::Instant};

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [source, root, directory, pairs] = args.as_slice() else {
        return Err("usage: fixed-plan SOURCE ROOT FRESH-DIRECTORY PAIRS".into());
    };
    let (source, root, directory) = (Path::new(source), Path::new(root), Path::new(directory));
    let pairs: usize = pairs.to_str().and_then(|value| value.parse().ok())
        .filter(|&value| (1..=32).contains(&value))
        .ok_or("pairs must be in 1..=32")?;
    let delays = DelayPolicy::Ring;
    let text = fs::read_to_string(source).map_err(|error| error.to_string())?;
    let plan = compile_file(&text, None, source, Some(root), delays)?;
    plan.verify()?;
    fs::create_dir(directory).map_err(|error| error.to_string())?;
    let frozen = plan.dump();
    fs::write(directory.join("input.plan"), &frozen).map_err(|error| error.to_string())?;

    for pair in 0..pairs {
        let order = if pair % 2 == 0 {
            [Backend::Native, Backend::Llvm]
        } else {
            [Backend::Llvm, Backend::Native]
        };
        for backend in order {
            let out = directory.join(format!("{pair:02}-{}", backend.name()));
            let factory = if backend == Backend::Native && !plan.tables.is_empty() {
                Factory::Tables
            } else {
                Factory::for_plan(&plan, backend)
            };
            let request = Request::Internal {
                plan: &plan,
                delays,
                backend,
                opt: 3,
                options: Options::default(),
                divisions: IntervalDivisions::Legacy,
                factory,
            };
            let started = Instant::now();
            let (dll, object) = cache::dispatch(&request, &out)?;
            let elapsed = started.elapsed();
            if !dll.is_file() || !object.is_file() || plan.dump() != frozen {
                return Err("fixed Plan or artifact changed".into());
            }
            println!("{pair},{},{}", backend.name(), elapsed.as_nanos());
        }
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
