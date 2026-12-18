mod audio_asset;
mod resource_play;
mod resource_session_commands;
#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod score_replay;
#[allow(dead_code)]
mod score_store;
#[allow(dead_code)]
mod session_controls;
#[allow(dead_code)]
mod session_replay;
#[allow(dead_code)]
mod session_store;
#[allow(dead_code)]
mod tail_score;
#[allow(dead_code)]
mod voice_router;
mod wave_store;
#[allow(dead_code)]
mod checkpoint_commands;
#[allow(dead_code)]
mod checkpoint_library;
#[allow(dead_code)]
mod checkpoint_replay;
#[allow(dead_code)]
mod checkpoint_state;
#[allow(dead_code)]
mod checkpoint_store;

use musicalqlang::{accounting, backend::EVENT_CAPACITY, host::Module};
use session_store::{Config, Session};
use std::{env, path::Path};
#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn output(path: &Path, extension: &str, inputs: &[&str]) -> Result<(), String> {
    for input in inputs {
        if preset_store::same_file_identity(Path::new(input), path)? {
            return Err("output would overwrite an input".into());
        }
    }
    session_store::fresh_path(path, extension)
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("audiosession capture SOURCE.aud SCORE.audscore --out NEW.audsession [--processor NAME] [--sample-rate N] [--frames TOTAL] [--start-frame START] [--end-frame END] [--block N] [--preset FILE.audpreset --automation FILE.audautomation]\naudiosession check SESSION.audsession\naudiosession source SESSION.audsession NEW.aud\naudiosession play DLL SESSION.audsession NEW.wav [--block N] [--split-events]\nSelf-contained offline four-voice score recipes. V1 replays source defaults; v2 embeds complete ordinary-control preset/automation, applied before score-owned note actions. Exact section bytes; no opaque checkpoint or native DLL. Defaults: 48000 Hz, two seconds, full interval, block 64. Build a trusted matching DLL from extracted source; layout checks do not authenticate code. Outputs must be fresh.");
        println!("audiosession checkpoint-capture DLL SESSION --frame F --out NEW.audcheckpoint [--block N] [--split-events] [--format json]\naudiosession checkpoint-check FILE [--format json]\naudiosession checkpoint-session FILE NEW.audsession [--format json]\naudiosession checkpoint-resume DLL FILE NEW.wav [--end-frame N] [--block N] [--format json]\nCheckpoint v1 preserves paired DSP/host state for the exact saved DLL bytes; no implicit migration or authenticated history.");
        return Ok(());
    }
    match args.first().map(String::as_str) {
        Some("capture") if args.len() >= 3 => {
            let mut entry = None;
            let mut out = None;
            let mut rate = None;
            let mut total = None;
            let mut start = None;
            let mut end = None;
            let mut block = None;
            let mut preset = None;
            let mut timeline = None;
            let mut i = 3;
            while i < args.len() {
                let value = args.get(i + 1).ok_or_else(|| format!("{} needs a value", args[i]))?;
                let n = |max| crate::score_store::decimal(value, max).map(|v| v as u32);
                match args[i].as_str() {
                    "--out" if out.is_none() => out = Some(value.as_str()),
                    "--processor" if entry.is_none() => entry = Some(value.as_str()),
                    "--preset" if preset.is_none() => preset = Some(value.as_str()),
                    "--automation" if timeline.is_none() => timeline = Some(value.as_str()),
                    "--sample-rate" if rate.is_none() => rate = Some(n(192000)?),
                    "--frames" if total.is_none() => total = Some(n(1_000_000)?),
                    "--start-frame" if start.is_none() => start = Some(n(1_000_000)?),
                    "--end-frame" if end.is_none() => end = Some(n(1_000_000)?),
                    "--block" if block.is_none() => block = Some(n(4096)?),
                    _ => return Err(format!("unsupported or duplicate option {}", args[i])),
                }
                i += 2;
            }
            let path = Path::new(out.ok_or("capture requires --out NEW.audsession")?);
            if preset.is_some() != timeline.is_some() { return Err("v2 capture requires --preset and --automation together".into()); }
            let mut inputs = vec![args[1].as_str(),args[2].as_str()];
            inputs.extend(preset);
            inputs.extend(timeline);
            output(path, "audsession", &inputs)?;
            let rate = rate.unwrap_or(48000);
            let total = total.unwrap_or(rate * 2);
            let config = Config { rate, total, start: start.unwrap_or(0), end: end.unwrap_or(total), block: block.unwrap_or(64) };
            let source = session_store::read_text(Path::new(&args[1]), session_store::MAX_SOURCE)?;
            let score = session_store::read_text(Path::new(&args[2]), score_store::MAX_BYTES)?;
            let session = match (preset,timeline) {
                (Some(p),Some(t)) => Session::capture_composed(source,score,session_store::read_text(Path::new(p),preset_store::MAX_BYTES)?,session_store::read_text(Path::new(t),automation_store::MAX_BYTES)?,entry,config)?,
                _ => Session::capture(source, score, entry, config)?,
            };
            session.write_new(path)?;
            println!("captured {}: processor {}, {} Hz, total {}, interval [{},{}), block {}; exact source/score bytes {}, {}", path.display(), session.entry(), rate, total, config.start, config.end, config.block, session.source().len(), session.score_text().len());
        }
        Some("check") if args.len() == 2 => {
            let session = Session::load(Path::new(&args[1]))?;
            println!("valid score-session recipe: processor {}, {:?}; native build/admission is separate", session.entry(), session.config());
        }
        Some("source") if args.len() == 3 => {
            let path = Path::new(&args[2]);
            output(path, "aud", &[&args[1]])?;
            let session = Session::load(Path::new(&args[1]))?;
            session.write_source_new(path)?;
            println!("extracted {} exact source bytes to {}", session.source().len(), path.display());
        }
        Some("play") if args.len() >= 4 => {
            let mut block = None;
            let mut split = false;
            let mut i = 4;
            while i < args.len() {
                match args[i].as_str() {
                    "--split-events" if !split => { split = true; i += 1; }
                    "--block" if block.is_none() => {
                        let value = args.get(i + 1).ok_or("--block needs a value")?;
                        block = Some(score_store::decimal(value, 4096)? as u32);
                        i += 2;
                    }
                    _ => return Err(format!("unsupported or duplicate option {}", args[i])),
                }
            }
            let path = Path::new(&args[3]);
            output(path, "wav", &[&args[1], &args[2]])?;
            let session = Session::load(Path::new(&args[2]))?;
            let config = session.config();
            let block = block.unwrap_or(config.block);
            if block == 0 { return Err("block must be 1..4096".into()); }
            let (program, score) = session.resolve()?;
            let module = unsafe { Module::load(Path::new(&args[1])) }?;
            let capacity = module.event_requirements().map_or(EVENT_CAPACITY as usize, |e| e.capacity as usize);
            let mut replay = session_replay::SessionReplay::prepare(&session, &program, &score, block as usize, capacity)?;
            let mut instance = module.instance(config.rate as f32, block)?;
            instance.check_identity(&program, Path::new(&args[1]))?;
            let split = split || module.event_requirements().is_none();
            let mut samples = vec![0.0; (config.end - config.start) as usize];
            accounting::begin();
            let mut status = replay.seek(&mut instance, config.start, split);
            if status.is_ok() {
                for output in samples.chunks_mut(block as usize) {
                    status = replay.process(&mut instance, output, split);
                    if status.is_err() { break; }
                }
            }
            let (allocations, frees) = accounting::end();
            status.map_err(|e| format!("session playback failed: {e:?}"))?;
            if (allocations, frees) != (0, 0) { return Err("session playback allocated or freed Rust memory".into()); }
            wave_store::write_new(path, &samples, config.rate)?;
            println!("session version {}, applied automation {}, event slots {}", session.version(),replay.automation_count(),replay.event_slots());
            for &(frame, handle) in replay.assignments() { println!("on {frame} {} {} {}", handle.voice, handle.id, handle.token); }
            for &(frame, handle) in replay.completions() { println!("retired {frame} {} {} {}", handle.voice, handle.id, handle.token); }
            println!("score session playback: {} frames, {} Hz, outer block {}, path {}; scheduling/processing Rust allocations={}, frees={}; exported [{},{}), discarded {}, next frame {}; wrote {}", samples.len(), config.rate, block, if split {"split"} else {"native"}, allocations, frees, config.start, config.end, config.start, replay.position(), path.display());
        }
        _ => return Err("expected capture SOURCE SCORE --out NEW | check SESSION | source SESSION NEW | play DLL SESSION NEW".into()),
    }
    Ok(())
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|command| checkpoint_commands::is_command(command)) {
        std::process::exit(checkpoint_commands::main(args));
    }
    let result = if args.first().is_some_and(|command| resource_session_commands::is_command(command)) {
        resource_session_commands::run(&args)
    } else {
        run()
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
