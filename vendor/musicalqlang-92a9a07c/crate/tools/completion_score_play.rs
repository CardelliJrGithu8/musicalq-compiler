#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod completion_controls;
#[allow(dead_code)]
mod completion_score;
#[allow(dead_code)]
#[path = "completion_target.rs"]
mod completion_target;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod score_store;
#[allow(dead_code)]
mod voice_router;
mod wave_store;

use completion_score::{Bank, Prepared};
use completion_target::{
    completion_lease::{Dispatch, Limits},
    AdmittedModule, Controls,
};
use musicalqlang::{
    accounting,
    backend::CompletionBackend,
    source_modules::{load_module, FilesystemProvider},
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all()))
        .map_err(|e| e.to_string())
}
fn read_input(path: &Path, maximum: usize) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err("sound input must be a bounded regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err("sound input exceeds byte bound".into());
    }
    Ok(bytes)
}
fn run(args: &[String]) -> Result<(), String> {
    if args.len() < 3 {
        return Err("usage: completion-score-play ENTRY.aud SCORE.audscore FRESH_DIRECTORY [--processor NAME] [--frames N] [--block N] [--sample-rate N] [--split-events] [--preset FILE --automation FILE]".into());
    }
    let mut entry = None;
    let mut frames = 96000;
    let mut block = 64;
    let mut rate = 48000;
    let mut split = false;
    let mut preset = None;
    let mut automation = None;
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 3;
    while index < args.len() {
        if !seen.insert(args[index].as_str()) {
            return Err("duplicate option".into());
        }
        if args[index] == "--split-events" {
            split = true;
            index += 1;
            continue;
        }
        let value = args.get(index + 1).ok_or("option needs a value")?;
        match args[index].as_str() {
            "--processor" => entry = Some(value.as_str()),
            "--frames" => frames = score_store::decimal(value, 1_000_000)? as u32,
            "--block" => block = score_store::decimal(value, 4096)? as usize,
            "--sample-rate" => rate = score_store::decimal(value, 192000)? as u32,
            "--preset" => preset = Some(value.as_str()),
            "--automation" => automation = Some(value.as_str()),
            _ => return Err("unknown option".into()),
        }
        index += 2;
    }
    if preset.is_some() != automation.is_some() {
        return Err("sound composition requires --preset and --automation together".into());
    }
    if !(8000..=192000).contains(&rate) {
        return Err("sample rate must be 8000..192000".into());
    }
    let output = PathBuf::from(&args[2]);
    if output.try_exists().map_err(|e| e.to_string())? {
        return Err("output namespace already exists".into());
    }
    let path = Path::new(&args[0]);
    let root = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let provider = FilesystemProvider::new(root).map_err(|e| e.to_string())?;
    let request = provider.entry_request(path).map_err(|e| e.to_string())?;
    let bundle = load_module(&provider, &request).map_err(|e| e.diagnostic())?;
    let compilation = bundle.compile(entry).map_err(|e| e.diagnostic())?;
    compilation
        .validate_dependencies()
        .map_err(|e| e.diagnostic())?;
    let flat = bundle.flattened(entry).map_err(|e| e.diagnostic())?;
    let program = compilation.program;
    let score = score_store::Score::load(Path::new(&args[1]))?;
    let sound_inputs = match (preset, automation) {
        (Some(p), Some(a)) => Some((
            read_input(Path::new(p), preset_store::MAX_BYTES)?,
            read_input(Path::new(a), automation_store::MAX_BYTES)?,
        )),
        _ => None,
    };
    let prepared = if let Some((p, a)) = &sound_inputs {
        let sound = completion_controls::Sound::prepare(
            &program,
            std::str::from_utf8(p).map_err(|e| e.to_string())?,
            std::str::from_utf8(a).map_err(|e| e.to_string())?,
        )?;
        Prepared::with_sound(&program, &score, frames, block, sound.preset, sound.records)?
    } else {
        Prepared::new(&program, &score, frames, block)?
    };
    let completion = program.completion.as_ref().unwrap();
    let controls = Controls::Indices(
        completion.on_parameter as u32,
        completion.off_parameter as u32,
    );
    let build = CompletionBackend {
        hoisted: true,
        events: true,
    }
    .build(&program, &output, "instrument", 3)?;
    write_new(&output.join("source.aud"), flat.as_bytes())?;
    if let Some((p, a)) = &sound_inputs {
        write_new(&output.join("sound.audpreset"), p)?;
        write_new(&output.join("sound.audautomation"), a)?;
    }
    write_new(
        &output.join("dependencies.json"),
        &compilation.dependencies.canonical_bytes(true)?,
    )?;
    let module = AdmittedModule::load(
        build.artifacts.library.as_ref().unwrap(),
        &program,
        &build.admission,
        controls,
    )?;
    let targets = (0..prepared.voices()).map(|_| module.target()).collect();
    let mut bank = Bank::new(
        prepared,
        targets,
        if split {
            Dispatch::Split
        } else {
            Dispatch::NativeEvents
        },
        Limits::default(),
    )
    .map_err(|e| format!("{e:?}"))?;
    if let Err(failure) = bank.restart(rate as f32) {
        write_new(
            &output.join("failure.txt"),
            format!("{failure:?}\n").as_bytes(),
        )?;
        return Err(format!("score prepare stopped: {failure:?}"));
    }
    let mut audio = vec![0.0; frames as usize];
    accounting::begin();
    let result = audio
        .chunks_mut(block)
        .try_for_each(|chunk| bank.process(chunk));
    let counts = accounting::end();
    if let Err(failure) = result {
        write_new(
            &output.join("failure.txt"),
            format!("{failure:?}\nallocations/frees {counts:?}\n").as_bytes(),
        )?;
        return Err(format!("score stopped: {failure:?}"));
    }
    if counts != (0, 0) {
        return Err(format!("processing allocated/freed: {counts:?}"));
    }
    let diagnostics = format!("frames={frames}\nrate={rate}\nallocations={}\nfrees={}\nautomation={}\nassignments={:?}\nretirements={:?}\n", counts.0, counts.1, bank.automation_count(), bank.assignments(), bank.retirements());
    write_new(&output.join("score-receipts.txt"), diagnostics.as_bytes())?;
    wave_store::write_new(&output.join("score.wav"), &audio, rate)?;
    println!("{frames} offline samples, {} instances, {} assignments, {} source-confirmed retirements; zero processing allocations/frees", score.voices(), bank.assignments().len(), bank.retirements().len());
    Ok(())
}
fn main() {
    if let Err(error) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
