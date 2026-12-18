#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod completion_controls;
#[allow(dead_code)]
mod completion_replay;
#[allow(dead_code)]
mod completion_score;
#[allow(dead_code)]
mod completion_session_store;
#[allow(dead_code)]
#[path = "completion_target.rs"]
mod completion_target;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod passage_rebind;
#[allow(dead_code)]
mod passage_store;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod score_store;
#[allow(dead_code)]
mod voice_router;
mod wave_store;

use completion_replay::Replay;
use completion_session_store::{read_text, Config, Session};
use completion_target::{
    completion_lease::{Dispatch, Limits},
    AdmittedModule, Controls,
};
use musicalqlang::{accounting, backend::CompletionBackend, source_modules::FilesystemProvider};
use std::{collections::BTreeSet, fs, io::Write, path::Path};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result {
        let cleanup = fs::remove_file(path);
        return Err(format!("write failed: {e}; cleanup: {cleanup:?}"));
    }
    Ok(())
}
fn render(
    session: &Session,
    output: &Path,
    block: usize,
    split: bool,
    range: Option<(u32, u32)>,
    selection: Option<(&passage_store::Selection, &[u8])>,
) -> Result<(), String> {
    let (program, score, prepared) = session.resolve(Some(block))?;
    let config = session.config();
    if let Some((selected, bytes)) = selection {
        write_new(&output.join("recipe.audcsession"), bytes)?;
        selected.write_new(&output.join("passage.audpassage"))?;
    } else {
        write_new(&output.join("recipe.audcsession"), &session.encode())?;
    }
    session.source_new(&output.join("source.aud"))?;
    write_new(
        &output.join("score.audscore"),
        session.score_text().as_bytes(),
    )?;
    write_new(&output.join("sources.bin"), session.archive())?;
    if let Some((p, a)) = session.sound() {
        write_new(&output.join("sound.audpreset"), p.as_bytes())?;
        write_new(&output.join("sound.audautomation"), a.as_bytes())?;
    }
    let build = CompletionBackend {
        hoisted: true,
        events: true,
    }
    .build(&program, &output.join("native"), "instrument", 3)?;
    let completion = program.completion.as_ref().unwrap();
    let module = AdmittedModule::load(
        build.artifacts.library.as_ref().unwrap(),
        &program,
        &build.admission,
        Controls::Indices(
            completion.on_parameter as u32,
            completion.off_parameter as u32,
        ),
    )?;
    let targets = (0..prepared.voices()).map(|_| module.target()).collect();
    let mut replay = Replay::new(
        prepared,
        targets,
        config.rate as f32,
        if split {
            Dispatch::Split
        } else {
            Dispatch::NativeEvents
        },
        Limits::default(),
    )
    .map_err(|e| format!("{e:?}"))?;
    let (start, end) = range.unwrap_or((0, config.frames));
    let mut audio = vec![0.0; (end - start) as usize];
    accounting::begin();
    let result = replay.seek(start).and_then(|_| {
        audio
            .chunks_mut(block)
            .try_for_each(|chunk| replay.process(chunk))
    });
    let counts = accounting::end();
    result.map_err(|e| format!("score stopped: {e:?}; allocations/frees={counts:?}"))?;
    if counts != (0, 0) {
        return Err(format!("processing allocated/freed: {counts:?}"));
    }
    let bank = replay.bank();
    let assignments: Vec<_> = bank
        .assignments()
        .iter()
        .map(|a| {
            [
                a.frame as u64,
                a.id,
                a.voice as u64,
                a.handle.token() as u64,
            ]
        })
        .collect();
    let retirements: Vec<_> = bank
        .retirements()
        .iter()
        .map(|r| {
            let mut row = vec![
                r.frame as u64,
                r.id,
                r.voice as u64,
                r.handle.token() as u64,
            ];
            row.extend(r.words.iter().map(|w| *w as u64));
            row
        })
        .collect();
    let range_fields = if range.is_some() {
        format!(",\"total_frames\":{},\"start_frame\":{start},\"end_frame\":{end},\"next_frame\":{},\"prefix_frames\":{}", config.frames, replay.position(), replay.discarded())
    } else {
        String::new()
    };
    let receipt = format!("{{\"version\":1,\"entry\":\"{}\",\"frames\":{},\"rate\":{},\"block\":{},\"dispatch\":\"{}\",\"voices\":{},\"automation\":{},\"allocations\":{},\"frees\":{},\"assignments\":{:?},\"retirements\":{:?}{}}}\n",
        session.entry(), end - start, config.rate, block, if split { "split" } else { "events" },
        score.voices(), bank.automation_count(), counts.0, counts.1, assignments, retirements, range_fields);
    write_new(&output.join("score-receipts.json"), receipt.as_bytes())?;
    wave_store::write_new(&output.join("score.wav"), &audio, config.rate)?;
    if range.is_some() {
        println!("exported [{start},{end}), {} samples; {} discarded prefix samples, next absolute frame {}; zero seek/processing allocations/frees", end-start, replay.discarded(), replay.position());
    } else {
        println!("{} offline samples, {} instances, {} assignments, {} source-confirmed retirements; zero processing allocations/frees", config.frames, score.voices(), assignments.len(), retirements.len());
    }
    Ok(())
}
fn run(args: &[String]) -> Result<(), String> {
    let usage = "usage: completion-session capture ENTRY.aud SCORE.audscore NEW.audcsession [--processor QUALIFIED] [--frames N] [--sample-rate N] [--block N] [--split-events] [--preset FILE --automation FILE] | check SESSION | source SESSION NEW.aud | select SESSION NEW.audpassage --start-frame START --end-frame END | inspect SESSION SELECTION | play SESSION FRESH_DIRECTORY [--block N] [--split-events] [--start-frame START --end-frame END | --selection FILE]";
    let command = args.first().ok_or(usage)?.as_str();
    if command == "rebind" {
        return passage_rebind::execute(&args[1..], &mut std::io::stdout().lock());
    }
    if command == "inspect" && args.len() == 3 {
        let bytes = completion_session_store::read_bytes(
            Path::new(&args[1]),
            completion_session_store::MAX_BYTES,
        )?;
        let selected = passage_store::Selection::load(Path::new(&args[2]))?;
        let session = selected.resolve(&bytes)?;
        let config = session.config();
        let (start, end) = selected.bounds();
        println!("{{\"version\":1,\"binding\":\"exact-session-bytes\",\"session_sha256\":\"{}\",\"session_bytes\":{},\"session_version\":1,\"selection_version\":1,\"entry\":\"{}\",\"total_frames\":{},\"start_frame\":{start},\"end_frame\":{end},\"selected_frames\":{},\"rate\":{},\"block\":{},\"dispatch\":\"{}\",\"sound_controls\":{}}}",
            musicalqlang::table_resource::sha256(&bytes), bytes.len(), session.entry(), config.frames,
            end - start, config.rate, config.block, if config.split { "split" } else { "events" }, session.sound().is_some());
        return Ok(());
    }
    if command == "check" && args.len() == 2 {
        let session = Session::load(Path::new(&args[1]))?;
        println!(
            "valid completion session: {}, {} frames",
            session.entry(),
            session.config().frames
        );
        return Ok(());
    }
    if command == "source" && args.len() == 3 {
        return Session::load(Path::new(&args[1]))?.source_new(Path::new(&args[2]));
    }
    let first_option = match command {
        "capture" if args.len() >= 4 => 4,
        "play" if args.len() >= 3 => 3,
        "select" if args.len() >= 3 => 3,
        _ => return Err(usage.into()),
    };
    let mut config = Config {
        rate: 48000,
        frames: 96000,
        block: 64,
        split: false,
    };
    let mut processor = None;
    let mut preset = None;
    let mut automation = None;
    let mut block = None;
    let mut start = None;
    let mut end = None;
    let mut selection_path = None;
    let mut seen = BTreeSet::new();
    let mut i = first_option;
    while i < args.len() {
        let key = args[i].as_str();
        if !seen.insert(key) {
            return Err("duplicate option".into());
        }
        if key == "--split-events" && command != "select" {
            config.split = true;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).ok_or("option requires a value")?;
        if key == "--block" && command != "select" {
            config.block = score_store::decimal(value, 4096)? as usize;
            block = Some(config.block);
        } else if matches!(command, "play" | "select")
            && matches!(key, "--start-frame" | "--end-frame")
        {
            let frame = score_store::decimal(value, 1_000_000)? as u32;
            if key == "--start-frame" {
                start = Some(frame);
            } else {
                end = Some(frame);
            }
        } else if command == "play" && key == "--selection" {
            selection_path = Some(value.as_str());
        } else if command == "capture" {
            match key {
                "--processor" => processor = Some(value.as_str()),
                "--sample-rate" => config.rate = score_store::decimal(value, 192000)? as u32,
                "--frames" => config.frames = score_store::decimal(value, 1_000_000)? as u32,
                "--preset" => preset = Some(value.as_str()),
                "--automation" => automation = Some(value.as_str()),
                _ => return Err("unknown capture option".into()),
            }
        } else {
            return Err("play allows only block, split and paired range overrides".into());
        }
        i += 2;
    }
    if command == "select" {
        let (start, end) = start
            .zip(end)
            .ok_or("select requires both start/end frame options")?;
        let bytes = completion_session_store::read_bytes(
            Path::new(&args[1]),
            completion_session_store::MAX_BYTES,
        )?;
        passage_store::Selection::capture(&bytes, start, end)?.write_new(Path::new(&args[2]))?;
        println!("saved passage [{start},{end})");
        Ok(())
    } else if command == "capture" {
        config.validate()?;
        if preset.is_some() != automation.is_some() {
            return Err("preset and automation must be provided together".into());
        }
        let path = Path::new(&args[1]);
        let root = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let provider = FilesystemProvider::new(root).map_err(|e| e.to_string())?;
        let request = provider.entry_request(path).map_err(|e| e.to_string())?;
        let score = read_text(Path::new(&args[2]), score_store::MAX_BYTES)?;
        let sound = match (preset, automation) {
            (Some(p), Some(a)) => Some((
                read_text(Path::new(p), preset_store::MAX_BYTES)?,
                read_text(Path::new(a), automation_store::MAX_BYTES)?,
            )),
            _ => None,
        };
        let session = Session::capture(&provider, &request, processor, score, sound, config)?;
        session.write_new(Path::new(&args[3]))?;
        println!("captured completion session: {}", session.entry());
        Ok(())
    } else {
        if selection_path.is_some() && (start.is_some() || end.is_some()) {
            return Err("selection and explicit range options cannot be combined".into());
        }
        let bound = match selection_path {
            Some(path) => {
                let bytes = completion_session_store::read_bytes(
                    Path::new(&args[1]),
                    completion_session_store::MAX_BYTES,
                )?;
                let selected = passage_store::Selection::load(Path::new(path))?;
                let session = selected.resolve(&bytes)?;
                Some((session, selected, bytes))
            }
            None => None,
        };
        let session = match &bound {
            Some((session, _, _)) => session.clone(),
            None => Session::load(Path::new(&args[1]))?,
        };
        let actual_block = block.unwrap_or(session.config().block);
        let split = session.config().split || config.split;
        let range = if let Some((_, selected, _)) = &bound {
            Some(selected.bounds())
        } else {
            match (start, end) {
                (None, None) => None,
                (Some(s), Some(e)) if s < e && e <= session.config().frames => Some((s, e)),
                _ => return Err("play range requires paired 0 <= START < END <= TOTAL".into()),
            }
        };
        session.resolve(Some(actual_block))?;
        let output = Path::new(&args[2]);
        if output
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
        {
            return Err("fresh output directory needs a UTF-8 filename without colon".into());
        }
        fs::create_dir(output).map_err(|e| format!("cannot claim fresh output directory: {e}"))?;
        let selection = bound
            .as_ref()
            .map(|(_, selected, bytes)| (selected, bytes.as_slice()));
        if let Err(e) = render(&session, output, actual_block, split, range, selection) {
            let receipt = write_new(&output.join("failure.txt"), format!("{e}\n").as_bytes());
            return Err(format!("{e}; failure receipt: {receipt:?}"));
        }
        Ok(())
    }
}
fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
