use crate::{checkpoint_library::PinnedModule, checkpoint_replay::PairedSession, checkpoint_store::Checkpoint, preset_store, session_store::{self, Session}, wave_store};
use musicalqlang::{accounting, table_resource::sha256};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

pub fn is_command(value: &str) -> bool {
    matches!(value, "checkpoint-capture" | "checkpoint-check" | "checkpoint-session" | "checkpoint-resume")
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            character if character < ' ' => out.push_str(&format!("\\u{:04x}", character as u32)),
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

struct Report { fields: BTreeMap<&'static str, String> }
impl Report {
    fn new(operation: &str) -> Self {
        let mut report = Self { fields: BTreeMap::new() };
        report.text("schema", "musicalqlang.checkpoint/1");
        report.text("language", "MusicalQLang");
        report.text("operation", operation);
        for key in ["truncated", "source_equivalence_verified", "artifact_authenticated", "migration_performed", "realtime_verified", "device_or_daw_verified", "cross_platform_verified", "checkpoint_written", "session_written", "wav_written", "native_image_verified"] { report.boolean(key, false); }
        report.number("native_audio_frames_processed", 0);
        report
    }
    fn text(&mut self, key: &'static str, value: &str) { self.fields.insert(key, quote(value)); }
    fn number(&mut self, key: &'static str, value: u64) { self.fields.insert(key, value.to_string()); }
    fn boolean(&mut self, key: &'static str, value: bool) { self.fields.insert(key, value.to_string()); }
    fn json(&self) -> String { format!("{{{}}}", self.fields.iter().map(|(key, value)| format!("{}:{value}", quote(key))).collect::<Vec<_>>().join(",")) }
}

struct Failure { stage: &'static str, message: String, frames: u32 }
fn failure(stage: &'static str, message: impl ToString) -> Failure { Failure { stage, message: message.to_string(), frames: 0 } }
fn at<T>(stage: &'static str, result: Result<T, String>) -> Result<T, Failure> { result.map_err(|message| failure(stage, message)) }
fn number(value: &str, maximum: u32) -> Result<u32, Failure> {
    crate::score_store::decimal(value, maximum as u64).map(|value| value as u32).map_err(|message| failure("usage", message))
}

fn fresh(path: &Path, extension: &str, inputs: &[&str]) -> Result<(), Failure> {
    for input in inputs {
        if at("output", preset_store::same_file_identity(Path::new(input), path))? {
            return Err(failure("output", "output would overwrite an input"));
        }
    }
    at("output", session_store::fresh_path(path, extension))
}

fn session_bytes(path: &Path) -> Result<Vec<u8>, Failure> {
    let file = File::open(path).map_err(|error| failure("input", error))?;
    if !file.metadata().map_err(|error| failure("input", error))?.is_file() {
        return Err(failure("input", "session input must be a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(session_store::MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| failure("input", error))?;
    if bytes.len() > session_store::MAX_BYTES { return Err(failure("input", "session exceeds its format domain")); }
    Ok(bytes)
}

fn common(report: &mut Report, checkpoint: &Checkpoint, session: &Session) {
    report.text("library_file_sha256", checkpoint.library_sha256());
    report.text("session_sha256", &sha256(checkpoint.session_bytes()));
    report.text("checkpoint_sha256", &sha256(&checkpoint.encode()));
    report.text("entry", session.entry());
    report.text("dispatch", if checkpoint.split() { "split" } else { "native" });
    report.number("session_version", session.version() as u64);
    report.number("sample_rate", session.config().rate as u64);
    report.number("frame", checkpoint.frame() as u64);
    report.number("total_frames", session.config().total as u64);
    report.number("maximum_frames", checkpoint.maximum() as u64);
    report.number("state_words", checkpoint.words().len() as u64);
    report.number("assignment_receipts", checkpoint.assignments().len() as u64);
    report.number("completion_receipts", checkpoint.completions().len() as u64);
    report.boolean("capture_restore_offline_allocating", true);
}

fn render(pair: &mut PairedSession<'_>, end: u32, block: usize) -> Result<Vec<f32>, Failure> {
    let start = pair.position();
    let mut samples = vec![0.0; (end - start) as usize];
    let mut result = Ok(());
    accounting::begin();
    for output in samples.chunks_mut(block) {
        result = pair.process(output);
        if result.is_err() { break; }
    }
    let counts = accounting::end();
    if let Err(error) = result {
        return Err(Failure { stage: "render", message: format!("checkpoint suffix failed: {error:?}"), frames: pair.position() - start });
    }
    if counts != (0, 0) {
        return Err(Failure { stage: "render", message: format!("checkpoint suffix allocated/freed Rust memory: {counts:?}"), frames: pair.position() - start });
    }
    Ok(samples)
}

fn execute(args: &[String], report: &mut Report) -> Result<(), Failure> {
    let command = args.first().map(String::as_str).unwrap_or("");
    match command {
        "checkpoint-capture" if args.len() >= 3 => {
            let (mut frame, mut out, mut block, mut split, mut format) = (None, None, None, false, false);
            let mut index = 3;
            while index < args.len() {
                let key = args[index].as_str();
                if key == "--split-events" && !split { split = true; index += 1; continue; }
                let value = args.get(index + 1).ok_or_else(|| failure("usage", format!("{key} needs a value")))?;
                match key {
                    "--frame" if frame.is_none() => frame = Some(number(value, 1_000_000)?),
                    "--out" if out.is_none() => out = Some(value.as_str()),
                    "--block" if block.is_none() => block = Some(number(value, 4096)?),
                    "--format" if !format && matches!(value.as_str(), "text" | "json") => format = true,
                    _ => return Err(failure("usage", format!("unsupported or duplicate option {key}"))),
                }
                index += 2;
            }
            let frame = frame.ok_or_else(|| failure("usage", "checkpoint-capture requires --frame F"))?;
            let output = out.ok_or_else(|| failure("usage", "checkpoint-capture requires --out NEW.audcheckpoint"))?;
            fresh(Path::new(output), "audcheckpoint", &[&args[1], &args[2]])?;
            let bytes = session_bytes(Path::new(&args[2]))?;
            let session = at("input", Session::parse(&bytes))?;
            let block = block.unwrap_or(session.config().block);
            if block == 0 || frame > session.config().total { return Err(failure("usage", "checkpoint frame/block is outside the recipe domain")); }
            let library = at("library", unsafe { PinnedModule::load(Path::new(&args[1]), None) })?;
            let mut pair = at("prepare", PairedSession::prepare(library.module(), &session, block as usize, split))?;
            accounting::begin();
            let result = pair.seek(frame);
            let counts = accounting::end();
            report.number("native_audio_frames_processed", pair.position() as u64);
            if let Err(error) = result { return Err(Failure { stage: "prefix", message: format!("checkpoint capture prefix failed: {error:?}"), frames: pair.position() }); }
            if counts != (0, 0) { return Err(Failure { stage: "prefix", message: format!("checkpoint capture prefix allocated/freed: {counts:?}"), frames: pair.position() }); }
            let checkpoint = at("capture", Checkpoint::capture(&library, bytes, &pair))?;
            at("output", checkpoint.write_new(Path::new(output)))?;
            common(report, &checkpoint, &session);
            report.number("native_audio_frames_processed", frame as u64);
            report.number("processing_rust_allocations", 0);
            report.number("processing_rust_frees", 0);
            report.boolean("checkpoint_written", true);
            report.boolean("native_image_verified", true);
        }
        "checkpoint-check" | "checkpoint-session" => {
            let required = if command == "checkpoint-check" { 2 } else { 3 };
            if args.len() != required && !(args.len() == required + 2 && args[required] == "--format" && matches!(args[required + 1].as_str(), "text" | "json")) {
                return Err(failure("usage", "expected checkpoint-check FILE or checkpoint-session FILE NEW.audsession, with optional --format json"));
            }
            if command == "checkpoint-session" { fresh(Path::new(&args[2]), "audsession", &[&args[1]])?; }
            let checkpoint = at("checkpoint", Checkpoint::load(Path::new(&args[1])))?;
            let session = at("checkpoint", checkpoint.validate())?;
            common(report, &checkpoint, &session);
            if command == "checkpoint-session" {
                at("output", checkpoint.write_session_new(Path::new(&args[2])))?;
                report.boolean("session_written", true);
            }
        }
        "checkpoint-resume" if args.len() >= 4 => {
            let (mut end, mut block, mut format) = (None, None, false);
            let mut index = 4;
            while index < args.len() {
                let key = args[index].as_str();
                let value = args.get(index + 1).ok_or_else(|| failure("usage", format!("{key} needs a value")))?;
                match key {
                    "--end-frame" if end.is_none() => end = Some(number(value, 1_000_000)?),
                    "--block" if block.is_none() => block = Some(number(value, 4096)?),
                    "--format" if !format && matches!(value.as_str(), "text" | "json") => format = true,
                    _ => return Err(failure("usage", format!("unsupported or duplicate option {key}"))),
                }
                index += 2;
            }
            fresh(Path::new(&args[3]), "wav", &[&args[1], &args[2]])?;
            let checkpoint = at("checkpoint", Checkpoint::load(Path::new(&args[2])))?;
            let session = at("checkpoint", checkpoint.validate())?;
            let end = end.unwrap_or(session.config().total);
            let block = block.unwrap_or(checkpoint.maximum());
            if end < checkpoint.frame() || end > session.config().total || block == 0 || block > checkpoint.maximum() { return Err(failure("usage", "checkpoint suffix range/block is outside its saved domain")); }
            let library = at("library", unsafe { PinnedModule::load(Path::new(&args[1]), Some(checkpoint.library_sha256())) })?;
            let mut pair = at("restore", checkpoint.restore(&library))?;
            let samples = render(&mut pair, end, block as usize)?;
            report.number("native_audio_frames_processed", samples.len() as u64);
            at("output", wave_store::write_new(Path::new(&args[3]), &samples, session.config().rate))?;
            common(report, &checkpoint, &session);
            report.number("end_frame", end as u64);
            report.number("next_frame", pair.position() as u64);
            report.number("native_audio_frames_processed", samples.len() as u64);
            report.number("dsp_prefix_frames_replayed", 0);
            report.number("processing_rust_allocations", 0);
            report.number("processing_rust_frees", 0);
            report.number("final_assignment_receipts", pair.assignments().len() as u64);
            report.number("final_completion_receipts", pair.completions().len() as u64);
            report.boolean("native_image_verified", true);
            report.boolean("runtime_state_restored", true);
            report.boolean("wav_written", true);
        }
        _ => return Err(failure("usage", "expected checkpoint-capture DLL SESSION --frame F --out NEW, checkpoint-check FILE, checkpoint-session FILE NEW, or checkpoint-resume DLL FILE NEW.wav")),
    }
    Ok(())
}

pub fn main(args: Vec<String>) -> i32 {
    let json = args.windows(2).any(|pair| pair[0] == "--format" && pair[1] == "json");
    let operation = args.first().map(String::as_str).unwrap_or("checkpoint");
    let mut report = Report::new(operation);
    match execute(&args, &mut report) {
        Ok(()) => {
            report.text("status", "ok"); report.text("stage", "complete"); report.boolean("success", true);
            let frames = report.fields["native_audio_frames_processed"].parse::<u64>().unwrap();
            report.boolean("native_audio_processing_occurred", frames > 0);
            if json { println!("{}", report.json()); }
            else { println!("{operation}: verified; native audio frames {frames}; checkpoint/recipe/output ownership preserved; exact-image state only, no semantic migration or source authentication"); }
            0
        }
        Err(error) => {
            report.text("status", "error"); report.text("stage", error.stage); report.text("message", &error.message); report.boolean("success", false);
            let frames = report.fields["native_audio_frames_processed"].parse::<u64>().unwrap().max(error.frames as u64);
            report.number("native_audio_frames_processed", frames); report.boolean("native_audio_processing_occurred", frames > 0);
            if json { println!("{}", report.json()); } else { eprintln!("{operation} {}: {}", error.stage, error.message); }
            1
        }
    }
}
