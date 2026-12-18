#[allow(dead_code)]
mod build_receipt;
#[allow(dead_code)]
mod checkpoint_library;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod score_store;
#[allow(dead_code)]
mod voice_router;
mod wave_store;

use musicalqlang::{
    accounting, backend::EVENT_CAPACITY, compile, host::Module,
    ir::{Program, MAX_CHANNELS},
    source_modules::{load_module, FilesystemProvider},
};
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

fn source_program(
    path: &Path,
    root: Option<&Path>,
    entry: Option<&str>,
    output: &Path,
    receipt: Option<&build_receipt::BuildReceipt>,
) -> Result<Program, String> {
    if let Some(root) = root {
        let provider = FilesystemProvider::new(root).map_err(|e| e.to_string())?;
        let request = provider.entry_request(path).map_err(|e| e.to_string())?;
        let bundle = load_module(&provider, &request).map_err(|e| e.diagnostic())?;
        let compiled = bundle.compile(entry).map_err(|e| e.diagnostic())?;
        for unit in &compiled.dependencies.units {
            if preset_store::same_file_identity(&root.join(&unit.id), output)? {
                return Err("WAV output would overwrite a source dependency".into());
            }
        }
        if let Some(receipt) = receipt {
            if compiled.dependencies.raw_graph_sha256 != receipt.source_graph_sha256 {
                return Err("source graph SHA-256 differs from build receipt".into());
            }
            let mut built_program = compiled.program.clone();
            if receipt.dce {
                built_program.eliminate_dead().map_err(|error| error.to_string())?;
            }
            if build_receipt::program_sha256(&built_program) != receipt.program_sha256 {
                return Err("typed Program SHA-256 differs from build receipt".into());
            }
        }
        return Ok(compiled.program);
    }

    let file = File::open(path).map_err(|e| e.to_string())?;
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
    compile(text, entry).map_err(|e| e.diagnostic(&path.display().to_string(), text))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("score-play DLL SOURCE.aud SCORE.audscore NEW.wav [--source-root ROOT] [--processor NAME] [--sample-rate N] [--block N] [--frames N] [--split-events]\nPrepare bounded automation offline and replay an existing native module without building it. Defaults: 48000 Hz, 64-frame blocks, two seconds. Supports exactly four score voices. Writes a fresh float32 WAV in source output order. Processing includes the cursor and reports Rust allocations/frees. This is offline playback, not an audio-device or plug-in host.");
        return Ok(());
    }
    if args.len() < 4 {
        return Err("expected DLL SOURCE.aud SCORE.audscore NEW.wav".into());
    }
    let mut entry = None;
    let mut source_root = None;
    let mut rate = None;
    let mut block = None;
    let mut frames = None;
    let mut split = false;
    let mut receipt_path = None;
    let mut receipt_digest = None;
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
            "--source-root" if source_root.is_none() => source_root = Some(Path::new(value)),
            "--sample-rate" if rate.is_none() => rate = Some(number(value, 192000)?),
            "--block" if block.is_none() => block = Some(number(value, 4096)?),
            "--frames" if frames.is_none() => frames = Some(number(value, 1000000)?),
            "--build-receipt" if receipt_path.is_none() => receipt_path = Some(Path::new(value)),
            "--build-receipt-sha256" if receipt_digest.is_none() => receipt_digest = Some(value.as_str()),
            _ => return Err(format!("unsupported or duplicate option {}", args[i])),
        }
        i += 2;
    }
    let rate = rate.unwrap_or(48000);
    let block = block.unwrap_or(64);
    let frames = frames.unwrap_or(rate * 2);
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
    for input in args[..3].iter().map(Path::new).chain(receipt_path) {
        if preset_store::same_file_identity(input, output)? {
            return Err("WAV output would overwrite an input".into());
        }
    }
    if output.exists() {
        return Err("WAV output already exists; choose a fresh output".into());
    }
    let source = Path::new(&args[1]);
    let receipt = match (receipt_path, receipt_digest) {
        (None, None) => None,
        (Some(path), Some(digest)) => {
            if !source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("aud")) {
                return Err("verified score playback requires a .aud source".into());
            }
            source_root.get_or_insert_with(|| {
                source.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."))
            });
            Some(build_receipt::BuildReceipt::load(path, digest)?)
        }
        _ => return Err("--build-receipt and --build-receipt-sha256 must be supplied together".into()),
    };
    let program = source_program(source, source_root, entry, output, receipt.as_ref())?;
    let score = score_store::Score::load(Path::new(&args[2]))?;
    if score.voices() != 4 {
        return Err("score-play supports exactly four voices".into());
    }
    if score.actions().iter().any(|(f, _)| *f >= frames) {
        return Err("score action is outside the render".into());
    }
    let library = Path::new(&args[0]);
    let held;
    let legacy;
    let module = if let Some(receipt) = &receipt {
        held = unsafe { checkpoint_library::PinnedModule::load_for_build(library, &receipt.dll_sha256, receipt.profile) }?;
        let module = held.module();
        if module.event_requirements().is_some() != receipt.event_extension {
            return Err("DLL event capability differs from build receipt".into());
        }
        module
    } else {
        legacy = unsafe { Module::load(library) }?;
        &legacy
    };
    let capacity = module
        .event_requirements()
        .map_or(EVENT_CAPACITY as usize, |e| e.capacity as usize);
    let mut prepared = score.prepare::<4>(&program, block, capacity)?;
    let events = prepared.cursor.remaining();
    let mut instance = module.instance(rate as f32, block)?;
    instance.check_identity(&program, library)?;
    let split = split || module.event_requirements().is_none();
    let (inputs, outputs) = instance.channels();
    let mut planes = vec![vec![0.0; frames as usize]; outputs];
    let silence = vec![0.0; block as usize];
    let slots = prepared.cursor.event_slots();
    accounting::begin();
    let mut status = Ok(());
    for start in (0..frames as usize).step_by(block as usize) {
        let end = (start + block as usize).min(frames as usize);
        let source = [&silence[..end - start]; MAX_CHANNELS];
        let mut target: [&mut [f32]; MAX_CHANNELS] = Default::default();
        for (view, plane) in target.iter_mut().zip(&mut planes) {
            *view = &mut plane[start..end];
        }
        let source = &source[..inputs];
        let target = &mut target[..outputs];
        status = prepared.cursor.process((end - start) as u32, |pending| {
            if pending.is_empty() {
                instance.process_channels(source, target)
            } else if split {
                instance.process_channels_events_by_splitting(source, target, pending)
            } else {
                instance.process_channels_events(source, target, pending)
            }
        });
        if status.is_err() {
            break;
        }
    }
    let (allocations, frees) = accounting::end();
    status.map_err(|e| format!("prepared score playback failed: {e:?}"))?;
    if (allocations, frees) != (0, 0) {
        return Err("prepared score playback allocated or freed Rust memory".into());
    }
    if outputs == 1 {
        wave_store::write_new(output, &planes[0], rate)?;
    } else {
        let samples = (0..frames as usize)
            .flat_map(|frame| planes.iter().map(move |plane| plane[frame]))
            .collect::<Vec<_>>();
        wave_store::write_new_channels(output, &samples, outputs as u16, rate)?;
    }
    println!("prepared score playback: {} frames, {} Hz, block {}, {} events, {} event slots, path {}; scheduling/processing Rust allocations={}, frees={}; wrote {}",prepared.cursor.position(),rate,block,events,slots,if split {"split"} else {"native"},allocations,frees,output.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
