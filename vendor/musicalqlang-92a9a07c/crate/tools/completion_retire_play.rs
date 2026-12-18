#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod checkpoint_library;
#[allow(dead_code)]
mod event_cursor;
#[allow(dead_code)]
mod interpolation_anchors;
#[allow(dead_code)]
mod interpolation_bridge_store;
#[allow(dead_code)]
mod interpolation_checkpoint_store;
#[allow(dead_code)]
mod interpolation_durations;
#[allow(dead_code)]
mod interpolation_migration;
#[allow(dead_code)]
mod interpolation_session;
#[allow(dead_code)]
mod interpolation_session_store;
#[allow(dead_code)]
mod prepared_interpolation;
#[allow(dead_code)]
mod preset_store;
#[allow(dead_code)]
mod streamed_interpolation;
#[allow(dead_code)]
mod wave_store;

fn quote(value: &str) -> String {
    let mut s = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if c < ' ' => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}
fn fresh(path: &Path) -> Result<String, Failure> {
    if path.exists() || fs::symlink_metadata(path).is_ok() {
        return Err(fail("input", format!("{} already exists", path.display())));
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.contains(':'))
        .ok_or_else(|| fail("input", "fresh UTF-8 name without colon required"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| fail("input", e.to_string()))?;
    Ok(parent.join(name).to_string_lossy().to_lowercase())
}

use musicalqlang::{
    accounting,
    backend::RetirementBackend,
    host::{Event, RetirementInstance},
    source_modules::{load_module, FilesystemProvider, SourceError},
    table_resource::sha256,
};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};
#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;
const SCHEMA: &str = "musicalqlang.completion-retirement/1";
const HELP:&str="completion-retire-play SOURCE.aud AUTOMATION.audautomation NEW.wav --native-dir NEW --on-token-bits HEX8 --off-token-bits HEX8 [--processor NAME] [--frames N] [--block N] [--sample-rate N] [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--split-events] [--json]\nExecute one explicitly matched completion request. Native processing stops after the first matching committed sample; the remaining WAV horizon is positive-zero padding. Pending automation is reported and remains unapplied. Defaults: 96000 frames, 64-frame native capacity, 48000 Hz, hoisted old exports, LLVM O3, native events. Native retirement executes per frame. Source/native artifacts, diagnostics and partial publications are retained in fresh paths. No device/MIDI/deadline/listening claim.";
struct Failure {
    stage: &'static str,
    message: String,
    location: String,
    processed: u32,
    consumed: usize,
    native_may_have_changed: bool,
    created: bool,
}
fn fail(stage: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        stage,
        message: message.into(),
        location: "null".into(),
        processed: 0,
        consumed: 0,
        native_may_have_changed: false,
        created: false,
    }
}
fn source_error(error: SourceError) -> Failure {
    let mut failure = fail("source", error.diagnostic());
    if let Some(location) = error.primary {
        failure.location=format!("{{\"module_id\":{},\"offset_encoding\":\"utf-8-bytes\",\"range\":{{\"start\":{},\"end\":{}}}}}",quote(&location.module_id),location.raw_span.start,location.raw_span.end);
    }
    failure
}
fn processing(
    error: impl std::fmt::Debug,
    processed: u32,
    consumed: usize,
    instance: &RetirementInstance<'_>,
) -> Failure {
    let mut failure = fail(
        "processing",
        format!("{error:?}; poisoned={}", instance.is_poisoned()),
    );
    failure.processed = processed;
    failure.consumed = consumed;
    failure.native_may_have_changed = true;
    failure
}
fn input(path: &Path, maximum: usize) -> Result<Vec<u8>, Failure> {
    let file = fs::File::open(path).map_err(|e| fail("input", e.to_string()))?;
    let metadata = file.metadata().map_err(|e| fail("input", e.to_string()))?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err(fail("input", "automation must be a bounded regular file"));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| fail("input", e.to_string()))?;
    if bytes.len() > maximum {
        return Err(fail("input", "automation exceeds its wire bound"));
    }
    Ok(bytes)
}
fn raw(value: &str) -> Result<u32, Failure> {
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(fail(
            "argument",
            "raw token requires eight hexadecimal digits",
        ));
    }
    u32::from_str_radix(value, 16).map_err(|e| fail("argument", e.to_string()))
}
fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if args.len() < 3 || args[..3].iter().any(|s| s.starts_with("--")) {
        return Err(fail(
            "argument",
            "source, automation and fresh WAV are required",
        ));
    }
    let mut options = BTreeMap::new();
    let (mut seen_json, mut split) = (false, false);
    let mut at = 3;
    while at < args.len() {
        let key = &args[at];
        if key == "--json" || key == "--split-events" {
            let seen = if key == "--json" {
                &mut seen_json
            } else {
                &mut split
            };
            if *seen {
                return Err(fail("argument", format!("duplicate {key}")));
            }
            *seen = true;
            at += 1;
            continue;
        }
        if ![
            "--native-dir",
            "--on-token-bits",
            "--off-token-bits",
            "--processor",
            "--frames",
            "--block",
            "--sample-rate",
            "--lowering",
            "--llvm-opt",
        ]
        .contains(&key.as_str())
        {
            return Err(fail("argument", format!("unknown option {key}")));
        }
        let value = args
            .get(at + 1)
            .filter(|s| !s.starts_with("--"))
            .ok_or_else(|| fail("argument", format!("{key} needs a value")))?;
        if options.insert(key.as_str(), value.as_str()).is_some() {
            return Err(fail("argument", format!("duplicate {key}")));
        }
        at += 2;
    }
    let required = |key: &str| {
        options
            .get(key)
            .copied()
            .ok_or_else(|| fail("argument", format!("{key} is required")))
    };
    let number = |key: &str, default: u32, max: u32| -> Result<u32, Failure> {
        options.get(key).map_or(Ok(default), |s| {
            automation_store::decimal(s, max).map_err(|e| fail("argument", e))
        })
    };
    let expected = [
        raw(required("--on-token-bits")?)?,
        raw(required("--off-token-bits")?)?,
    ];
    let directory = PathBuf::from(required("--native-dir")?);
    let frames = number("--frames", 96000, (u32::MAX - 48) / 4)?;
    let block = number("--block", 64, 4096)?;
    let rate = number("--sample-rate", 48000, 192000)?;
    if block == 0 || rate < 8000 {
        return Err(fail(
            "argument",
            "block must be 1..4096 and rate 8000..192000",
        ));
    }
    let opt = number("--llvm-opt", 3, 3)? as u8;
    if opt != 0 && opt != 3 {
        return Err(fail("argument", "LLVM optimization must be 0 or 3"));
    }
    let hoisted = match options.get("--lowering").copied().unwrap_or("hoisted") {
        "hoisted" => true,
        "per-frame" => false,
        _ => return Err(fail("argument", "lowering must be hoisted or per-frame")),
    };
    let output = Path::new(&args[2]);
    if output.extension().and_then(|s| s.to_str()) != Some("wav") {
        return Err(fail("input", "fresh output requires .wav"));
    }
    let output_key = fresh(output)?;
    if fresh(&directory)? == output_key {
        return Err(fail("input", "native namespace and output must differ"));
    }
    let source = Path::new(&args[0]);
    let root = source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let provider = FilesystemProvider::new(root).map_err(|e| fail("input", e.to_string()))?;
    let request = provider
        .entry_request(source)
        .map_err(|e| fail("input", e.to_string()))?;
    let bundle = load_module(&provider, &request).map_err(source_error)?;
    let entry = options.get("--processor").copied();
    let compilation = bundle.compile(entry).map_err(source_error)?;
    compilation.validate_dependencies().map_err(source_error)?;
    let flat = bundle.flattened(entry).map_err(source_error)?;
    let dependencies = compilation
        .dependencies
        .canonical_bytes(true)
        .map_err(|e| fail("source", e))?;
    let program = compilation.program;
    musicalqlang::backend::admit_completion(&program).map_err(|e| fail("source", e))?;
    let automation_bytes = input(Path::new(&args[1]), automation_store::MAX_BYTES)?;
    let automation_text =
        std::str::from_utf8(&automation_bytes).map_err(|e| fail("input", e.to_string()))?;
    let timeline =
        automation_store::Timeline::parse(automation_text).map_err(|e| fail("automation", e))?;
    let records = timeline
        .resolve(&program)
        .map_err(|e| fail("automation", e))?;
    if records.iter().any(|r| r.0 >= frames as usize) {
        return Err(fail(
            "automation",
            "every event must be strictly before the requested horizon",
        ));
    }
    if !split {
        let mut first = 0;
        for end in 0..records.len() {
            while records[end].0 - records[first].0 >= block as usize {
                first += 1;
            }
            if end - first + 1 > 4096 {
                return Err(fail(
                    "automation",
                    "a native callback window exceeds the 4096-event domain",
                ));
            }
        }
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(frames as usize)
        .map_err(|e| fail("setup", e.to_string()))?;
    samples.resize(frames as usize, 0.0);
    let mut scratch = if split {
        Vec::new()
    } else {
        vec![Event::default(); 4096]
    };
    let build = RetirementBackend {
        hoisted,
        events: !split,
    }
    .build(&program, &directory, "instrument", opt)
    .map_err(|e| fail("build", e))?;
    let image = build.artifacts.library.as_ref().unwrap();
    let image_hash = sha256(&fs::read(image).map_err(|e| fail("setup", e.to_string()))?);
    let metadata_hash = sha256(
        &fs::read(directory.join("instrument.metadata.json"))
            .map_err(|e| fail("setup", e.to_string()))?,
    );
    for (path, extension, bytes) in [
        (directory.join("source.aud"), "aud", flat.as_bytes()),
        (
            directory.join("automation.audautomation"),
            "audautomation",
            automation_bytes.as_slice(),
        ),
        (
            directory.join("dependencies.json"),
            "json",
            dependencies.as_slice(),
        ),
    ] {
        interpolation_session_store::write_new(&path, extension, bytes)
            .map_err(|e| fail("setup", e.message))?;
    }
    let module =
        unsafe { musicalqlang::host::RetirementModule::load(image, &program, &build.admission) }
            .map_err(|e| fail("setup", e))?;
    let mut instance = module
        .instance(rate as f32, block)
        .map_err(|e| fail("setup", e))?;
    let (mut position, mut cursor, mut calls, mut setters, mut allocations, mut frees) =
        (0usize, 0usize, 0u64, 0u64, 0u64, 0u64);
    let mut retired = false;
    if frames == 0 {
        accounting::begin();
        let value = instance.process_until_completion(&mut [], expected);
        let counts = accounting::end();
        allocations += counts.0;
        frees += counts.1;
        value.map_err(|e| processing(e, 0, 0, &instance))?;
        calls += 1;
    }
    while position < frames as usize {
        if split {
            while cursor < records.len() && records[cursor].0 == position {
                accounting::begin();
                let value = instance.set_param(records[cursor].1, records[cursor].2);
                let counts = accounting::end();
                allocations += counts.0;
                frees += counts.1;
                value.map_err(|e| processing(e, position as u32, cursor, &instance))?;
                cursor += 1;
                setters += 1;
            }
        }
        let mut end = (position + block as usize).min(frames as usize);
        if split {
            if let Some(record) = records.get(cursor) {
                end = end.min(record.0);
            }
        }
        let mut planned = cursor;
        if !split {
            while planned < records.len() && records[planned].0 < end {
                let record = records[planned];
                scratch[planned - cursor] = Event {
                    offset: (record.0 - position) as u32,
                    index: record.1,
                    value: record.2,
                };
                planned += 1;
            }
        }
        accounting::begin();
        let value = if split {
            instance.process_until_completion(&mut samples[position..end], expected)
        } else {
            instance.process_events_until_completion(
                &mut samples[position..end],
                &scratch[..planned - cursor],
                expected,
            )
        };
        let counts = accounting::end();
        allocations += counts.0;
        frees += counts.1;
        calls += 1;
        let result = value.map_err(|e| processing(e, position as u32, cursor, &instance))?;
        position += result.processed_frames as usize;
        if !split {
            cursor += result.consumed_events as usize;
        }
        if result.retired() {
            retired = true;
            break;
        }
    }
    let final_record = instance
        .read_completion()
        .map_err(|e| processing(e, position as u32, cursor, &instance))?
        .words();
    if allocations != 0 || frees != 0 {
        return Err(processing(
            "callback allocation/free observed",
            position as u32,
            cursor,
            &instance,
        ));
    }
    let data = wave_store::encode(&samples, rate)
        .map_err(|e| processing(e, position as u32, cursor, &instance))?;
    let wav_hash = sha256(&data);
    interpolation_session_store::write_new(output, "wav", &data).map_err(|e| {
        let mut failure = fail("publication", e.message);
        failure.processed = position as u32;
        failure.consumed = cursor;
        failure.native_may_have_changed = position > 0;
        failure.created = e.created;
        failure
    })?;
    let strategy = if split {
        "ordinary-split"
    } else {
        "native-events"
    };
    let boundary = if retired {
        position.to_string()
    } else {
        "null".into()
    };
    Ok(if json {
        format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"retire-play\",\"ok\":true,\"processor\":{},\"source_sha256\":{},\"dependencies_sha256\":{},\"automation_sha256\":{},\"target_image_sha256\":{},\"metadata_sha256\":{},\"expected_on_bits\":{},\"expected_off_bits\":{},\"sample_rate\":{rate},\"block\":{block},\"processing_strategy\":{},\"native_execution_policy\":\"per-frame\",\"requested_frames\":{frames},\"native_processed_frames\":{position},\"padded_zero_frames\":{},\"retired\":{retired},\"first_retired_boundary\":{boundary},\"automation_records\":{},\"consumed_events\":{cursor},\"pending_events\":{},\"native_calls\":{calls},\"setter_calls\":{setters},\"callback_allocations\":{allocations},\"callback_frees\":{frees},\"final_completion_words\":{:?},\"compiler_used_in_callback\":false,\"physical_device_verified\":false,\"midi_verified\":false,\"realtime_deadline_verified\":false,\"source_native_semantic_identity_proved\":false,\"output\":{},\"wav_sha256\":{}}}",quote(&program.name),quote(&sha256(flat.as_bytes())),quote(&sha256(&dependencies)),quote(&sha256(&automation_bytes)),quote(&image_hash),quote(&metadata_hash),expected[0],expected[1],quote(strategy),frames as usize-position,records.len(),records.len()-cursor,final_record,quote(&output.to_string_lossy()),quote(&wav_hash))
    } else {
        format!("completion request: {position}/{frames} native frames, retired={retired}, {} zero padding frames, {cursor}/{} automation records consumed, {calls} native calls, strategy={strategy}; callback allocations={allocations}, frees={frees}; wrote {}",frames as usize-position,records.len(),output.display())
    })
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return;
    }
    let json = args.iter().any(|s| s == "--json");
    match run(&args, json) {
        Ok(text) => println!("{text}"),
        Err(error) => {
            if json {
                println!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"retire-play\",\"ok\":false,\"error\":{{\"code\":{},\"stage\":{},\"message\":{},\"location\":{}}},\"native_processed_frames\":{},\"consumed_events\":{},\"native_state_may_have_changed\":{},\"publication_may_have_created_output\":{}}}",quote(&format!("V002_{}",error.stage.to_uppercase())),quote(error.stage),quote(&error.message),error.location,error.processed,error.consumed,error.native_may_have_changed,error.created);
            } else {
                eprintln!("{}: {}", error.stage, error.message);
            }
            std::process::exit(1);
        }
    }
}
