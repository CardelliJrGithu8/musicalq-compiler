#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod preset_store;
mod wave_store;

use musicalqlang::{accounting, backend::EVENT_CAPACITY, compile, host::Module};
use std::{env, fs::File, io::Read, path::Path};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn number(raw: &str, maximum: u32) -> Result<u32, String> {
    let value = automation_store::decimal(raw, maximum)?;
    if value == 0 {
        Err("value must be positive".into())
    } else {
        Ok(value)
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("automation-play DLL SOURCE.aud FILE.audautomation NEW.wav [--processor NAME] [--sample-rate N] [--block N] [--frames N] [--split-events]\nPrepare bounded automation offline and replay an existing native module without building it. Defaults: 48000 Hz, 64-frame blocks, one second. Output must be fresh. Processing includes the cursor and reports Rust allocations/frees. This is offline playback, not an audio-device or plug-in host.");
        return Ok(());
    }
    if args.len() < 4 {
        return Err("expected DLL SOURCE.aud FILE.audautomation NEW.wav".into());
    }
    let mut entry = None;
    let mut rate = None;
    let mut block = None;
    let mut frames = None;
    let mut split = false;
    let mut i = 4;
    while i < args.len() {
        if args[i] == "--split-events" && !split {
            split = true;
            i += 1;
            continue;
        }
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("{} needs a value", args[i]))?;
        match args[i].as_str() {
            "--processor" if entry.is_none() => entry = Some(value.as_str()),
            "--sample-rate" if rate.is_none() => rate = Some(number(value, 192000)?),
            "--block" if block.is_none() => block = Some(number(value, 4096)?),
            "--frames" if frames.is_none() => frames = Some(number(value, 1000000)?),
            _ => return Err(format!("unsupported or duplicate option {}", args[i])),
        }
        i += 2;
    }
    let rate = rate.unwrap_or(48000);
    let block = block.unwrap_or(64);
    let frames = frames.unwrap_or(rate);
    if rate < 8000 {
        return Err("sample rate must be 8000..192000".into());
    }
    let output = Path::new(&args[3]);
    if output.extension().and_then(|s| s.to_str()) != Some("wav")
        || output
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err("fresh output needs .wav and a UTF-8 filename without colon".into());
    }
    for input in &args[..3] {
        if preset_store::same_file_identity(Path::new(input), output)? {
            return Err("WAV output would overwrite an input".into());
        }
    }
    if output.exists() {
        return Err("WAV output already exists; choose a fresh output".into());
    }
    let file = File::open(&args[1]).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > 1000000 {
        return Err("source must be a regular file within 1000000 bytes".into());
    }
    let mut bytes = Vec::new();
    file.take(1000001)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1000000 {
        return Err("source exceeds 1000000 bytes".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let program = compile(text, entry).map_err(|e| e.diagnostic(&args[1], text))?;
    let timeline = automation_store::Timeline::load(Path::new(&args[2]))?;
    let events = timeline.resolve(&program)?;
    if events.iter().any(|(f, _, _)| *f >= frames as usize) {
        return Err("automation event is outside the render".into());
    }
    let module = unsafe { Module::load(Path::new(&args[0])) }?;
    let capacity = module
        .event_requirements()
        .map_or(EVENT_CAPACITY as usize, |e| e.capacity as usize);
    let mut cursor = event_cursor::EventCursor::new(
        &events,
        module.requirements().parameter_count,
        block,
        capacity,
    )?;
    let mut instance = module.instance(rate as f32, block)?;
    instance.check_identity(&program, Path::new(&args[0]))?;
    let split = split || module.event_requirements().is_none();
    let mut samples = vec![0.0; frames as usize];
    let input = vec![0.0; block as usize];
    let slots = cursor.event_slots();
    accounting::begin();
    let mut status = Ok(());
    for output in samples.chunks_mut(block as usize) {
        status = cursor.process(output.len() as u32, |pending| {
            if pending.is_empty() {
                instance.process(Some(&input[..output.len()]), output)
            } else if split {
                instance.process_events_by_splitting(Some(&input[..output.len()]), output, pending)
            } else {
                instance.process_events(Some(&input[..output.len()]), output, pending)
            }
        });
        if status.is_err() {
            break;
        }
    }
    let (allocations, frees) = accounting::end();
    status.map_err(|e| format!("prepared playback failed: {e:?}"))?;
    if (allocations, frees) != (0, 0) {
        return Err("prepared playback allocated or freed Rust memory".into());
    }
    wave_store::write_new(output, &samples, rate)?;
    println!("prepared playback: {} frames, {} Hz, block {}, {} events, {} event slots, path {}; scheduling/processing Rust allocations={}, frees={}; wrote {}",cursor.position(),rate,block,events.len(),slots,if split {"split"} else {"native"},allocations,frees,output.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
