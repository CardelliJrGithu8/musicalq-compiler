#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod score_replay;
#[allow(dead_code)]
mod score_store;
#[allow(dead_code)]
mod tail_score;
#[allow(dead_code)]
mod voice_router;
mod wave_store;

use musicalqlang::{accounting, backend::EVENT_CAPACITY, compile, host::Module};
use std::{env, fs::File, io::Read, path::Path};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn number(raw: &str, maximum: u32) -> Result<u32, String> {
    let value = score_store::decimal(raw, maximum as u64)? as u32;
    if value == 0 {
        Err("value must be positive".into())
    } else {
        Ok(value)
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("tail-score-play DLL SOURCE.aud SCORE.audscore NEW.wav [--processor NAME] [--sample-rate N] [--block N] [--frames TOTAL] [--start-frame START] [--end-frame END] [--split-events]\nRoute bounded on/off scores with source-reported tail retirement after every native sample. Export [START,END) after replaying [0,START) from source defaults. TOTAL bounds the whole score. Defaults: 48000 Hz, 64-frame blocks, two seconds, full interval. Supports exactly four voices. Output must be fresh. Replay and processing report Rust allocations/frees. This is offline playback, not an audio-device or plug-in host.");
        return Ok(());
    }
    if args.len() < 4 {
        return Err("expected DLL SOURCE.aud SCORE.audscore NEW.wav".into());
    }
    let mut entry = None;
    let mut rate = None;
    let mut block = None;
    let mut frames = None;
    let mut start = None;
    let mut end = None;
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
            "--start-frame" if start.is_none() => {
                start = Some(score_store::decimal(value, 1000000)? as u32)
            }
            "--end-frame" if end.is_none() => end = Some(number(value, 1000000)?),
            _ => return Err(format!("unsupported or duplicate option {}", args[i])),
        }
        i += 2;
    }
    let rate = rate.unwrap_or(48000);
    let block = block.unwrap_or(64);
    let frames = frames.unwrap_or(rate * 2);
    let start = start.unwrap_or(0);
    let end = end.unwrap_or(frames);
    if start >= end || end > frames {
        return Err("range must satisfy 0 <= START < END <= TOTAL".into());
    }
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
    let score = score_store::Score::load(Path::new(&args[2]))?;
    if score.voices() != 4 {
        return Err("tail-score-play supports exactly four voices".into());
    }
    if score.actions().iter().any(|(f, _)| *f >= frames) {
        return Err("score action is outside the render".into());
    }
    let module = unsafe { Module::load(Path::new(&args[0])) }?;
    let capacity = module
        .event_requirements()
        .map_or(EVENT_CAPACITY as usize, |e| e.capacity as usize);
    let mut prepared = score_replay::ScoreReplay::<4>::prepare(
        &score,
        &program,
        frames,
        rate as f32,
        block as usize,
        capacity,
    )?;
    let mut instance = module.instance(rate as f32, block)?;
    instance.check_identity(&program, Path::new(&args[0]))?;
    let split = split || module.event_requirements().is_none();
    let mut samples = vec![0.0; (end - start) as usize];
    accounting::begin();
    let mut status = prepared.seek(&mut instance, start, split);
    if status.is_ok() {
        for output in samples.chunks_mut(block as usize) {
            status = prepared.process(&mut instance, output, split);
            if status.is_err() {
                break;
            }
        }
    }
    let (allocations, frees) = accounting::end();
    status.map_err(|e| format!("tail playback failed: {e:?}"))?;
    if (allocations, frees) != (0, 0) {
        return Err("tail playback allocated or freed Rust memory".into());
    }
    wave_store::write_new(output, &samples, rate)?;
    for &(frame, handle) in prepared.assignments() {
        println!("on {frame} {} {} {}", handle.voice, handle.id, handle.token);
    }
    for &(frame, handle) in prepared.completions() {
        println!(
            "retired {frame} {} {} {}",
            handle.voice, handle.id, handle.token
        );
    }
    println!("tail score playback: {} frames, {} Hz, outer block {}, {} on assignments, {} source completions, {} event slots, path {}; scheduling/processing Rust allocations={}, frees={}; exported [{},{}), discarded {}, next frame {}; wrote {}",samples.len(),rate,block,prepared.assignments().len(),prepared.completions().len(),prepared.event_slots(),if split {"split"} else {"native"},allocations,frees,start,end,start,prepared.position(),output.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
