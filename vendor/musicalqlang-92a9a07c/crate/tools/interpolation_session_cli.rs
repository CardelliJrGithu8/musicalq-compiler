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

use checkpoint_library::PinnedModule;
use interpolation_session::Session;
use interpolation_session_store::{Config, Kind, Recipe};
use musicalqlang::{accounting, table_resource::sha256};
use prepared_interpolation::{Lowering, Policy, MAX_DURATION};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
use streamed_interpolation::{Bridge, Dispatch, Error as StreamError, ProcessStats};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;
const SCHEMA: &str = "musicalqlang.interpolation-session/1";
const HELP:&str="interpolation-session create SOURCE TARGETS NEW.audinterpolation --frames F [--ramp ID:N ...] [--duration-automation FILE] [--initial-preset FILE] [--processor NAME] [--sample-rate R] [--block B] [--split-events] [--json]\ninterpolation-session check FILE [--json]\ninterpolation-session source FILE NEW.aud [--json]\ninterpolation-session play DLL FILE NEW.wav --native-dir NEW_DIRECTORY [--bridge-capsule FILE --bridge-sha256 DIGEST] [--target-sha256 DIGEST] [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--system-only-processing] [--json]\ninterpolation-session checkpoint-capture DLL RECIPE NEW.audicheckpoint --frame F --native-dir NEW --recipe-sha256 DIGEST --target-sha256 DIGEST [--bridge-capsule FILE --bridge-sha256 DIGEST] [--block B] [--json]\ninterpolation-session checkpoint-check FILE --recipe-sha256 DIGEST --target-sha256 DIGEST [--bridge-sha256 DIGEST] [--json]\ninterpolation-session checkpoint-resume DLL FILE NEW.wav --native-dir NEW --recipe-sha256 DIGEST --target-sha256 DIGEST [--bridge-capsule FILE --bridge-sha256 DIGEST] [--end-frame END] [--block B] [--json]\ninterpolation-session migration-layout RECIPE --recipe-sha256 DIGEST [--detector-operands] [--json]\ninterpolation-session checkpoint-migrate OLD_CHECKPOINT NEW_RECIPE PLAN NEW.audicheckpoint --recipe-sha256 OLD --target-sha256 OLD [--bridge-sha256 OLD] --new-recipe-sha256 NEW --new-target-sha256 NEW [--new-bridge-sha256 NEW] --plan-sha256 DIGEST [--check-detector-operands] [--json]\ninterpolation-session capabilities [--json]\nSave exact standalone source/control/configuration recipes. Check performs no native loading, LLVM or audio execution. Play renders the stored full timeline with zero/one zero input and one finite WAV output. Trusted exact target bytes and independently retained factory capsule digests remain caller responsibilities. Recipes save startup configuration. Exact-image native persistence uses checkpoint-capture/checkpoint-check/checkpoint-resume with independently trusted recipe/target/capsule pins. Outputs and native namespaces must be fresh.";

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
struct Failure {
    stage: &'static str,
    message: String,
    committed: u64,
    prefix: u32,
    poisoned: bool,
    publication: bool,
    partial: bool,
    range: Option<(usize, usize)>,
    source_hash: Option<String>,
}
fn fail(stage: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        stage,
        message: message.into(),
        committed: 0,
        prefix: 0,
        poisoned: false,
        publication: false,
        partial: false,
        range: None,
        source_hash: None,
    }
}
impl From<interpolation_session_store::Error> for Failure {
    fn from(e: interpolation_session_store::Error) -> Self {
        let stage = match e.kind {
            Kind::Input => "input",
            Kind::Format => "recipe",
            Kind::Source => "source",
            Kind::Binding => "binding",
        };
        let mut f = fail(stage, e.message);
        f.range = e.source_range;
        f.source_hash = e.source_sha256;
        f
    }
}
fn number(text: &str, maximum: u32) -> Result<u32, Failure> {
    automation_store::decimal(text, maximum).map_err(|e| fail("argument", e))
}
struct Options {
    values: BTreeMap<String, String>,
    flags: BTreeSet<String>,
    ramps: Vec<Policy>,
}
fn options(
    args: &[String],
    positionals: usize,
    values: &[&str],
    flags: &[&str],
) -> Result<Options, Failure> {
    if args.len() < positionals + 1 || args[1..positionals + 1].iter().any(|s| s.starts_with("--"))
    {
        return Err(fail("argument", "missing positional arguments"));
    }
    let mut result = Options {
        values: BTreeMap::new(),
        flags: BTreeSet::new(),
        ramps: Vec::new(),
    };
    let mut at = positionals + 1;
    while at < args.len() {
        let key = &args[at];
        if key == "--json" || flags.contains(&key.as_str()) {
            if !result.flags.insert(key.clone()) {
                return Err(fail("argument", format!("duplicate option {key}")));
            }
            at += 1;
            continue;
        }
        if !values.contains(&key.as_str()) {
            return Err(fail("argument", format!("unsupported option {key}")));
        }
        let value = args
            .get(at + 1)
            .ok_or_else(|| fail("argument", format!("{key} needs a value")))?;
        if key == "--ramp" {
            let (id, n) = value
                .split_once(':')
                .ok_or_else(|| fail("argument", "ramp requires ID:N"))?;
            result.ramps.push(Policy {
                id: number(id, i32::MAX as u32)?,
                duration_frames: number(n, MAX_DURATION)?,
            });
        } else if result.values.insert(key.clone(), value.clone()).is_some() {
            return Err(fail("argument", format!("duplicate option {key}")));
        }
        at += 2;
    }
    Ok(result)
}
impl Options {
    fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }
    fn flag(&self, key: &str) -> bool {
        self.flags.contains(key)
    }
    fn num(&self, key: &str, default: u32, maximum: u32) -> Result<u32, Failure> {
        self.get(key).map_or(Ok(default), |s| number(s, maximum))
    }
}
fn input_text(path: &str, maximum: usize) -> Result<String, Failure> {
    let bytes = interpolation_session_store::read_regular(Path::new(path), maximum)?;
    String::from_utf8(bytes).map_err(|e| fail("input", e.to_string()))
}
fn recipe_input(path: &str) -> Result<(Recipe, String), Failure> {
    let bytes = interpolation_session_store::read_regular(
        Path::new(path),
        interpolation_session_store::MAX_BYTES,
    )?;
    let hash = sha256(&bytes);
    Ok((Recipe::parse(&bytes)?, hash))
}
fn nullable(value: Option<&str>) -> String {
    value.map_or("null".into(), quote)
}
fn digest(text: Option<&str>) -> String {
    text.map_or("null".into(), |s| quote(&sha256(s.as_bytes())))
}
fn descriptor(recipe: &Recipe, hash: &str) -> String {
    let c = recipe.config();
    let policies = recipe
        .policies()
        .iter()
        .map(|p| {
            format!(
                "{{\"stable_id\":{},\"duration_frames\":{}}}",
                p.id, p.duration_frames
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"sha256\":{},\"version\":1,\"processor\":{},\"source_sha256\":{},\"targets_sha256\":{},\"durations_sha256\":{},\"initial_preset_sha256\":{},\"frames\":{},\"sample_rate\":{},\"block\":{},\"dispatch\":{},\"inputs\":{},\"outputs\":{},\"target_records\":{},\"duration_records\":{},\"policies\":[{}]}}",quote(hash),quote(recipe.entry()),quote(&sha256(recipe.source().as_bytes())),quote(&sha256(recipe.targets_text().as_bytes())),digest(recipe.durations_text()),digest(recipe.preset_text()),c.total,c.rate,c.block,quote(c.dispatch_name()),recipe.program().inputs.len(),recipe.program().outputs.len(),recipe.targets().records().len(),recipe.durations().map_or(0,|t|t.records().len()),policies)
}
fn fresh_key(path: &Path) -> Result<String, Failure> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            return Err(fail(
                "input",
                format!("{} already exists; choose a fresh path", path.display()),
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(fail("input", e.to_string())),
    };
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.contains(':'))
        .ok_or_else(|| fail("input", "fresh path needs a UTF-8 filename without colon"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| fail("input", e.to_string()))?;
    Ok(parent.join(name).to_string_lossy().to_lowercase())
}
fn fresh_output(path: &Path, extension: &str, inputs: &[&str]) -> Result<String, Failure> {
    if path.extension().and_then(|s| s.to_str()) != Some(extension) {
        return Err(fail("input", format!("fresh output requires .{extension}")));
    }
    let key = fresh_key(path)?;
    for input in inputs {
        if preset_store::same_file_identity(Path::new(input), path).map_err(|e| fail("input", e))? {
            return Err(fail("input", "output aliases an input"));
        }
    }
    Ok(key)
}
fn publish(path: &Path, extension: &str, bytes: &[u8], frames: u64) -> Result<(), Failure> {
    interpolation_session_store::write_new(path, extension, bytes).map_err(|e| {
        let mut f = fail("publication", e.message);
        f.publication = e.created;
        f.partial = e.created;
        f.committed = frames;
        f
    })
}
struct RestorePath(Option<OsString>);
impl Drop for RestorePath {
    fn drop(&mut self) {
        if let Some(value) = &self.0 {
            env::set_var("PATH", value)
        } else {
            env::remove_var("PATH")
        }
    }
}

fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let operation = args.first().map(String::as_str).unwrap_or("help");
    if matches!(operation, "checkpoint-migrate" | "checkpoint-migration-check" | "migration-layout") {
        return migration_run(args, json);
    }
    if operation.starts_with("checkpoint-") {
        return checkpoint_run(args, json);
    }
    if operation == "capabilities" {
        options(args, 0, &[], &[])?;
        return Ok(if json {
            format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"capabilities\",\"ok\":true,\"recipe_version\":1,\"commands\":[\"create\",\"check\",\"source\",\"play\",\"capabilities\",\"checkpoint-capture\",\"checkpoint-check\",\"checkpoint-resume\",\"migration-layout\",\"checkpoint-migrate\",\"checkpoint-migration-check\"],\"saved_sections\":[\"processor\",\"source\",\"targets\",\"durations\",\"preset\",\"policies\",\"configuration\"],\"native_state_persistence\":true,\"checkpoint_version\":1,\"checkpoint_migration\":true,\"migration_plan_version\":1,\"migration_plan_versions\":[1,2,3,4,5],\"json_stdout\":\"one_object\",\"render_inputs\":\"zero_or_one_zero_input\",\"render_outputs\":1}}")
        } else {
            HELP.into()
        });
    }
    if operation == "create" {
        let o = options(
            args,
            3,
            &[
                "--frames",
                "--ramp",
                "--duration-automation",
                "--initial-preset",
                "--processor",
                "--sample-rate",
                "--block",
            ],
            &["--split-events"],
        )?;
        let output = Path::new(&args[3]);
        let mut inputs = vec![args[1].as_str(), args[2].as_str()];
        for key in ["--duration-automation", "--initial-preset"] {
            if let Some(p) = o.get(key) {
                inputs.push(p);
            }
        }
        fresh_output(output, "audinterpolation", &inputs)?;
        let source = input_text(&args[1], interpolation_session_store::MAX_SOURCE)?;
        let targets = input_text(&args[2], automation_store::MAX_BYTES)?;
        let durations = o
            .get("--duration-automation")
            .map(|p| input_text(p, automation_store::MAX_BYTES))
            .transpose()?;
        let preset = o
            .get("--initial-preset")
            .map(|p| input_text(p, preset_store::MAX_BYTES))
            .transpose()?;
        let config = Config {
            rate: o.num("--sample-rate", 48000, 192000)?,
            block: o.num("--block", 64, 4096)?,
            total: number(
                o.get("--frames")
                    .ok_or_else(|| fail("argument", "--frames is required"))?,
                1_000_000,
            )?,
            dispatch: if o.flag("--split-events") {
                Dispatch::Split
            } else {
                Dispatch::Native
            },
        };
        let recipe = Recipe::capture(
            source,
            targets,
            durations,
            preset,
            o.get("--processor"),
            config,
            o.ramps.clone(),
        )?;
        let bytes = recipe.encode();
        let hash = sha256(&bytes);
        publish(output, "audinterpolation", &bytes, 0)?;
        return Ok(if json {
            format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"create\",\"ok\":true,\"recipe\":{},\"output\":{},\"output_sha256\":{},\"native_load_attempted\":false,\"llvm_used\":false,\"audio_processed\":false}}",descriptor(&recipe,&hash),quote(&output.to_string_lossy()),quote(&hash))
        } else {
            format!("created interpolation recipe: {} frames, {} selected controls; wrote {}; no native loading or audio processing",config.total,recipe.policies().len(),output.display())
        });
    }
    if operation == "check" || operation == "source" {
        options(args, if operation == "check" { 1 } else { 2 }, &[], &[])?;
        let (recipe, hash) = recipe_input(&args[1])?;
        let extra = if operation == "source" {
            let output = Path::new(&args[2]);
            fresh_output(output, "aud", &[&args[1]])?;
            publish(output, "aud", recipe.source().as_bytes(), 0)?;
            format!(
                ",\"output\":{},\"output_sha256\":{}",
                quote(&output.to_string_lossy()),
                quote(&sha256(recipe.source().as_bytes()))
            )
        } else {
            String::new()
        };
        return Ok(if json {
            format!("{{\"schema\":\"{SCHEMA}\",\"operation\":{},\"ok\":true,\"recipe\":{},\"native_load_attempted\":false,\"llvm_used\":false,\"audio_processed\":false{extra}}}",quote(operation),descriptor(&recipe,&hash))
        } else {
            format!("{} interpolation recipe: {} frames, {} selected controls; no native loading or audio processing{}",if operation=="source"{"extracted source from"}else{"checked"},recipe.config().total,recipe.policies().len(),if operation=="source"{format!("; wrote {}",args[2])}else{String::new()})
        });
    }
    if operation != "play" {
        return Err(fail(
            "argument",
            "expected create, check, source, play or capabilities",
        ));
    }
    let o = options(
        args,
        3,
        &[
            "--native-dir",
            "--bridge-capsule",
            "--bridge-sha256",
            "--target-sha256",
            "--lowering",
            "--llvm-opt",
        ],
        &["--system-only-processing"],
    )?;
    let (recipe, hash) = recipe_input(&args[2])?;
    let c = recipe.config();
    if recipe.program().inputs.len() > 1 || recipe.program().outputs.len() != 1 {
        return Err(fail(
            "binding",
            "WAV playback requires zero or one input and one output",
        ));
    }
    let capsule = o.get("--bridge-capsule");
    let capsule_hash = o.get("--bridge-sha256");
    if capsule.is_some() != capsule_hash.is_some() {
        return Err(fail(
            "argument",
            "bridge capsule and independently retained digest are a required pair",
        ));
    }
    if capsule.is_some()
        && (recipe.policies().is_empty()
            || o.get("--lowering").is_some()
            || o.get("--llvm-opt").is_some())
    {
        return Err(fail(
            "argument",
            "capsule mode requires selected policies and excludes build options",
        ));
    }
    for value in [capsule_hash, o.get("--target-sha256")]
        .into_iter()
        .flatten()
    {
        if !interpolation_bridge_store::is_digest(value) {
            return Err(fail(
                "argument",
                "expected a canonical independently retained SHA-256",
            ));
        }
    }
    let lowering = match o.get("--lowering").unwrap_or("hoisted") {
        "hoisted" => Lowering::Hoisted,
        "per-frame" => Lowering::PerFrame,
        _ => return Err(fail("argument", "lowering must be hoisted or per-frame")),
    };
    let opt = o.num("--llvm-opt", 3, 3)? as u8;
    if ![0, 3].contains(&opt) {
        return Err(fail("argument", "LLVM optimization must be 0 or 3"));
    }
    let directory = PathBuf::from(
        o.get("--native-dir")
            .ok_or_else(|| fail("argument", "--native-dir is required"))?,
    );
    let output = Path::new(&args[3]);
    let mut inputs = vec![args[1].as_str(), args[2].as_str()];
    if let Some(p) = capsule {
        inputs.push(p);
    }
    let out_key = fresh_output(output, "wav", &inputs)?;
    if fresh_key(&directory)? == out_key {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    let pinned = unsafe { PinnedModule::load(Path::new(&args[1]), o.get("--target-sha256")) }
        .map_err(|e| fail("setup", e))?;
    let bridge = if recipe.policies().is_empty() {
        fs::create_dir(&directory).map_err(|e| fail("setup", e.to_string()))?;
        None
    } else if let Some(path) = capsule {
        Some(
            unsafe { Bridge::load_capsule(Path::new(path), capsule_hash.unwrap(), &directory) }
                .map_err(|e| fail("setup", e))?,
        )
    } else {
        Some(Bridge::build(&directory, lowering, opt).map_err(|e| fail("setup", e))?)
    };
    let pin = bridge.as_ref().map(Bridge::pin);
    let origin = if bridge.is_none() {
        "none"
    } else if capsule.is_some() {
        "capsule"
    } else {
        "compiled"
    };
    let compiled = bridge.is_some() && capsule.is_none();
    let mut session = Session::prepare(
        pinned.module(),
        recipe.program(),
        bridge.as_ref().zip(pin.as_ref()),
        recipe.policies(),
        c.stream(),
        recipe.preset(),
        recipe.targets(),
        recipe.durations(),
        c.total,
    )
    .map_err(|e| fail("setup", e))?;
    let used = if session.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    let mut samples = vec![0.0; c.total as usize];
    let input = vec![0.0; c.block as usize];
    let input_count = recipe.program().inputs.len();
    let restore = RestorePath(env::var_os("PATH"));
    if o.flag("--system-only-processing") {
        let windows = PathBuf::from(
            env::var_os("SystemRoot").ok_or_else(|| fail("setup", "SystemRoot missing"))?,
        );
        env::set_var(
            "PATH",
            env::join_paths([windows.join("System32"), windows])
                .map_err(|e| fail("setup", e.to_string()))?,
        );
    }
    let mut total = ProcessStats::default();
    let mut failure = None;
    accounting::begin();
    for output in samples.chunks_mut(c.block as usize) {
        let inputs = [&input[..output.len()]];
        match session.process(&inputs[..input_count], &mut [output]) {
            Ok(s) => {
                total.frames += s.frames;
                total.ramp_calls += s.ramp_calls;
                total.ramp_frames += s.ramp_frames;
                total.target_calls += s.target_calls;
                total.setter_calls += s.setter_calls;
                total.dense_frames += s.dense_frames;
            }
            Err(e) => {
                failure = Some(e);
                break;
            }
        }
    }
    let (allocations, frees) = accounting::end();
    drop(restore);
    if failure.is_some() || allocations != 0 || frees != 0 {
        let mut f = fail(
            "processing",
            format!("session failure {failure:?}; allocations={allocations}, frees={frees}"),
        );
        f.committed = session.position();
        f.poisoned = session.is_poisoned();
        f.partial = true;
        if let Some(interpolation_session::Error::Stream(StreamError::Native {
            completed_frames,
            ..
        })) = failure
        {
            f.prefix = completed_frames;
        }
        return Err(f);
    }
    let wav = wave_store::encode(&samples, c.rate).map_err(|e| {
        let mut f = fail("publication", e);
        f.committed = session.position();
        f
    })?;
    let wav_hash = sha256(&wav);
    publish(output, "wav", &wav, session.position())?;
    let prepared_stream_buffer_bytes = session.prepared_stream_buffer_bytes();
    let (target_event_slots, duration_event_slots) = session.cursor_event_slots();
    let duration_consumed =
        recipe.durations().map_or(0, |t| t.records().len()) - session.remaining_durations();
    let bridge_json = pin.as_ref().map_or("null".into(), |p| {
        format!(
            "{{\"ramp_sha256\":{},\"bridge_sha256\":{},\"image_sha256\":{}}}",
            quote(&p.ramp_sha256),
            quote(&p.bridge_sha256),
            quote(&p.image_sha256)
        )
    });
    Ok(if json {
        format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"play\",\"ok\":true,\"recipe\":{},\"frames\":{},\"duration_records_consumed\":{},\"dispatch_requested\":{},\"dispatch_used\":{},\"bridge_origin\":{},\"setup_compiled_bridge\":{},\"compiler_used_during_processing\":false,\"system_only_processing_path\":{},\"target_image_sha256\":{},\"target_expected_sha256\":{},\"capsule_sha256\":{},\"bridge\":{},\"prepared_stream_buffer_bytes\":{prepared_stream_buffer_bytes},\"target_event_slots\":{target_event_slots},\"duration_event_slots\":{duration_event_slots},\"processing_allocations\":{},\"processing_frees\":{},\"ramp_calls\":{},\"ramp_frames\":{},\"target_calls\":{},\"setter_calls\":{},\"dense_frames\":{},\"poisoned\":false,\"source_native_semantic_identity_proved\":false,\"native_state_persisted\":false,\"output\":{},\"wav_sha256\":{}}}",descriptor(&recipe,&hash),session.position(),duration_consumed,quote(c.dispatch_name()),quote(used),quote(origin),compiled,o.flag("--system-only-processing"),quote(pinned.sha256()),nullable(o.get("--target-sha256")),nullable(capsule_hash),bridge_json,allocations,frees,total.ramp_calls,total.ramp_frames,total.target_calls,total.setter_calls,total.dense_frames,quote(&output.to_string_lossy()),quote(&wav_hash))
    } else {
        format!("played saved interpolation recipe: {} frames, {} selected controls, dispatch={used}, bridge={origin}; processing allocations={allocations}, frees={frees}; wrote {}",session.position(),recipe.policies().len(),output.display())
    })
}
fn checkpoint_run(args: &[String], json: bool) -> Result<String, Failure> {
    use interpolation_checkpoint_store::{Checkpoint, Expected};
    let operation = args[0].as_str();
    if ![
        "checkpoint-capture",
        "checkpoint-check",
        "checkpoint-resume",
    ]
    .contains(&operation)
    {
        return Err(fail("argument", "unknown checkpoint operation"));
    }
    let check = operation == "checkpoint-check";
    let capture = operation == "checkpoint-capture";
    let mut values = vec!["--recipe-sha256", "--target-sha256", "--bridge-sha256"];
    if !check {
        values.extend(["--native-dir", "--bridge-capsule", "--block"]);
    }
    if capture {
        values.push("--frame");
    }
    if !check && !capture {
        values.push("--end-frame");
    }
    let o = options(args, if check { 1 } else { 3 }, &values, &[])?;
    let recipe_pin = o
        .get("--recipe-sha256")
        .ok_or_else(|| fail("argument", "--recipe-sha256 is required"))?;
    let target_pin = o
        .get("--target-sha256")
        .ok_or_else(|| fail("argument", "--target-sha256 is required"))?;
    let bridge_pin = o.get("--bridge-sha256");
    for pin in [Some(recipe_pin), Some(target_pin), bridge_pin]
        .into_iter()
        .flatten()
    {
        if !interpolation_bridge_store::is_digest(pin) {
            return Err(fail(
                "argument",
                "expected canonical independently retained SHA-256",
            ));
        }
    }
    let expected = || Expected {
        recipe: recipe_pin,
        target: target_pin,
        bridge: bridge_pin,
    };
    let file = &args[if check { 1 } else { 2 }];
    let bytes = interpolation_session_store::read_regular(
        Path::new(file),
        if capture {
            interpolation_session_store::MAX_BYTES
        } else {
            interpolation_checkpoint_store::MAX_BYTES
        },
    )?;
    let checkpoint = if capture {
        None
    } else {
        Some(Checkpoint::parse(&bytes, expected()).map_err(|e| fail("checkpoint", e))?)
    };
    if check {
        let saved = checkpoint.as_ref().unwrap();
        return Ok(if json {
            format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"checkpoint-check\",\"ok\":true,\"checkpoint_sha256\":{},\"recipe_sha256\":{},\"target_image_sha256\":{},\"capsule_sha256\":{},\"saved_frame\":{},\"native_load_attempted\":false,\"llvm_used\":false,\"audio_processed\":false,\"native_state_persistence\":true,\"historical_reachability_proved\":false,\"source_native_semantic_identity_proved\":false,\"author_authentication_proved\":false}}",quote(&sha256(&bytes)),quote(saved.recipe_sha256()),quote(saved.target_sha256()),nullable(saved.bridge_sha256()),saved.frame())
        } else {
            format!("checked interpolation checkpoint at frame {}; trusted exact bindings match; no native loading or audio processing", saved.frame())
        });
    }
    let captured_recipe = if capture {
        if sha256(&bytes) != recipe_pin {
            return Err(fail("binding", "trusted recipe pin differs"));
        }
        Some(Recipe::parse(&bytes)?)
    } else {
        None
    };
    let recipe = captured_recipe
        .as_ref()
        .unwrap_or_else(|| checkpoint.as_ref().unwrap().recipe());
    let c = recipe.config();
    let selected = !recipe.policies().is_empty();
    let capsule = o.get("--bridge-capsule");
    if selected != bridge_pin.is_some() || selected != capsule.is_some() {
        return Err(fail("argument", "selected checkpoint operations require a trusted capsule/digest pair; unselected operations exclude it"));
    }
    let outputs = recipe.program().outputs.len();
    let stereo_capture = capture && outputs == 2;
    if recipe.program().inputs.len() > 1 || (outputs != 1 && !stereo_capture) {
        let shape = if capture {
            "checkpoint capture requires zero or one zero input and one or two outputs"
        } else {
            "checkpoint CLI requires zero or one zero input and one output"
        };
        return Err(fail("binding", shape));
    }
    let saved_frame = checkpoint.as_ref().map_or(0, Checkpoint::frame);
    let end = if capture {
        number(
            o.get("--frame")
                .ok_or_else(|| fail("argument", "--frame is required"))?,
            c.total,
        )?
    } else {
        o.num("--end-frame", c.total, c.total)?
    };
    if end < saved_frame {
        return Err(fail("argument", "end frame precedes checkpoint"));
    }
    let block = o.num("--block", c.block, c.block)?;
    if block == 0 {
        return Err(fail(
            "argument",
            "block must be positive within stored capacity",
        ));
    }
    let directory = PathBuf::from(
        o.get("--native-dir")
            .ok_or_else(|| fail("argument", "--native-dir is required"))?,
    );
    let output = Path::new(&args[3]);
    let mut inputs = vec![args[1].as_str(), file.as_str()];
    if let Some(path) = capsule {
        inputs.push(path);
    }
    let extension = if capture { "audicheckpoint" } else { "wav" };
    if fresh_output(output, extension, &inputs)? == fresh_key(&directory)? {
        return Err(fail("input", "native namespace and output must differ"));
    }
    let pinned = unsafe { PinnedModule::load(Path::new(&args[1]), Some(target_pin)) }
        .map_err(|e| fail("setup", e))?;
    let bridge = if let Some(path) = capsule {
        Some(
            unsafe { Bridge::load_capsule(Path::new(path), bridge_pin.unwrap(), &directory) }
                .map_err(|e| fail("setup", e))?,
        )
    } else {
        fs::create_dir(&directory).map_err(|e| fail("setup", e.to_string()))?;
        None
    };
    let pin = bridge.as_ref().map(Bridge::pin);
    let mut session = if let Some(saved) = &checkpoint {
        unsafe { saved.resume(pinned.module(), bridge.as_ref().zip(pin.as_ref())) }
            .map_err(|e| fail("checkpoint", e))?
    } else {
        Session::prepare(
            pinned.module(),
            recipe.program(),
            bridge.as_ref().zip(pin.as_ref()),
            recipe.policies(),
            c.stream(),
            recipe.preset(),
            recipe.targets(),
            recipe.durations(),
            c.total,
        )
        .map_err(|e| fail("setup", e))?
    };
    let imported_frame = session.position();
    let target_before = session.remaining_targets();
    let duration_before = session.remaining_durations();
    let frames = (end - saved_frame) as usize;
    let block = block as usize;
    let mut samples = vec![0.0; if capture { 0 } else { frames }];
    let mut capture_left = vec![0.0; if capture { block } else { 0 }];
    let mut capture_right = vec![0.0; if stereo_capture { block } else { 0 }];
    let input = vec![0.0; block];
    let mut stats = ProcessStats::default();
    let mut error = None;
    accounting::begin();
    for from in (0..frames).step_by(block) {
        let count = block.min(frames - from);
        let inputs = [&input[..count]];
        let inputs = &inputs[..recipe.program().inputs.len()];
        let left = if capture { &mut capture_left[..count] } else { &mut samples[from..from + count] };
        let result = if stereo_capture {
            session.process(inputs, &mut [left, &mut capture_right[..count]])
        } else {
            session.process(inputs, &mut [left])
        };
        match result {
            Ok(s) => {
                stats.frames += s.frames;
                stats.ramp_calls += s.ramp_calls;
                stats.ramp_frames += s.ramp_frames;
                stats.target_calls += s.target_calls;
                stats.setter_calls += s.setter_calls;
                stats.dense_frames += s.dense_frames;
            }
            Err(e) => {
                error = Some(e);
                break;
            }
        }
    }
    let (allocations, frees) = accounting::end();
    if error.is_some() || allocations != 0 || frees != 0 {
        let mut f = fail(
            "processing",
            format!(
                "checkpoint session failure {error:?}; allocations={allocations}, frees={frees}"
            ),
        );
        f.committed = session.position();
        f.poisoned = session.is_poisoned();
        f.partial = true;
        if let Some(interpolation_session::Error::Stream(StreamError::Native {
            completed_frames,
            ..
        })) = error
        {
            f.prefix = completed_frames;
        }
        return Err(f);
    }
    let published = if capture {
        unsafe { Checkpoint::capture(&bytes, &session, expected()) }
            .map_err(|e| fail("checkpoint", e))?
            .encode()
    } else {
        wave_store::encode(&samples, c.rate).map_err(|e| {
            let mut f = fail("publication", e);
            f.committed = session.position();
            f
        })?
    };
    publish(output, extension, &published, session.position())?;
    let used = if session.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    Ok(if json {
        format!("{{\"schema\":\"{SCHEMA}\",\"operation\":{},\"ok\":true,\"recipe_sha256\":{},\"recipe_expected_sha256\":{},\"target_image_sha256\":{},\"target_expected_sha256\":{},\"capsule_sha256\":{},\"checkpoint_sha256\":{},\"output\":{},\"output_sha256\":{},\"saved_frame\":{},\"imported_frame\":{},\"final_frame\":{},\"frames_rendered\":{},\"prefix_frames_executed\":{},\"target_prefix_frames_during_import\":0,\"dispatch_used\":{},\"target_records_consumed\":{},\"duration_records_consumed\":{},\"processing_allocations\":{},\"processing_frees\":{},\"ramp_calls\":{},\"ramp_frames\":{},\"target_calls\":{},\"setter_calls\":{},\"dense_frames\":{},\"poisoned\":false,\"setup_compiled_bridge\":false,\"compiler_used_during_processing\":false,\"native_state_persistence\":true,\"source_native_semantic_identity_proved\":false,\"historical_reachability_proved\":false,\"author_authentication_proved\":false}}",quote(operation),quote(recipe_pin),quote(recipe_pin),quote(pinned.sha256()),quote(target_pin),nullable(bridge_pin),quote(&if capture { sha256(&published) } else { sha256(&bytes) }),quote(&output.to_string_lossy()),quote(&sha256(&published)),if capture { end } else { saved_frame },imported_frame,session.position(),if capture { 0 } else { stats.frames },if capture { stats.frames } else { 0 },quote(used),target_before-session.remaining_targets(),duration_before-session.remaining_durations(),allocations,frees,stats.ramp_calls,stats.ramp_frames,stats.target_calls,stats.setter_calls,stats.dense_frames)
    } else {
        format!("{} interpolation checkpoint: frame {} to {}, dispatch={used}; processing allocations={allocations}, frees={frees}; wrote {}",if capture { "captured" } else { "resumed" },imported_frame,session.position(),output.display())
    })
}

fn migration_run(args: &[String], json: bool) -> Result<String, Failure> {
    use interpolation_checkpoint_store::{Checkpoint, Expected};
    use interpolation_migration::Plan;
    let operation = args[0].as_str();
    if operation == "migration-layout" {
        let o = options(args, 1, &["--recipe-sha256"], &["--detector-operands"])?;
        let expected = o
            .get("--recipe-sha256")
            .ok_or_else(|| fail("argument", "--recipe-sha256 is required"))?;
        if !interpolation_bridge_store::is_digest(expected) {
            return Err(fail(
                "argument",
                "expected canonical independently retained recipe SHA-256",
            ));
        }
        let (recipe, hash) = recipe_input(&args[1])?;
        if hash != expected {
            return Err(fail("binding", "trusted layout recipe pin differs"));
        }
        let layout = if o.flag("--detector-operands") {
            interpolation_migration::layout_with_detector_details(&recipe, true)
        } else {
            interpolation_migration::layout(&recipe)
        }.map_err(|e| fail("migration", e))?;
        return Ok(if json {
            format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"migration-layout\",\"ok\":true,\"recipe_sha256\":{},\"layout\":{},\"native_load_attempted\":false,\"llvm_used\":false,\"audio_processed\":false}}",quote(&hash),layout)
        } else {
            format!("migration layout for recipe {hash}: {layout}; no native loading or audio processing")
        });
    }
    let check = operation == "checkpoint-migration-check";
    let o = options(
        args,
        if check { 3 } else { 4 },
        &[
            "--checkpoint-sha256",
            "--recipe-sha256",
            "--target-sha256",
            "--bridge-sha256",
            "--new-recipe-sha256",
            "--new-target-sha256",
            "--new-bridge-sha256",
            "--plan-sha256",
        ],
        &["--check-detector-operands"],
    )?;
    let check_detectors = o.flag("--check-detector-operands");
    for key in [
        "--recipe-sha256",
        "--target-sha256",
        "--new-recipe-sha256",
        "--new-target-sha256",
        "--plan-sha256",
    ] {
        let value = o
            .get(key)
            .ok_or_else(|| fail("argument", format!("{key} is required")))?;
        if !interpolation_bridge_store::is_digest(value) {
            return Err(fail(
                "argument",
                format!("{key} requires a canonical independently retained SHA-256"),
            ));
        }
    }
    if check && o.get("--checkpoint-sha256").is_none() {
        return Err(fail("argument", "--checkpoint-sha256 is required"));
    }
    for key in ["--bridge-sha256", "--new-bridge-sha256", "--checkpoint-sha256"] {
        if o.get(key)
            .is_some_and(|v| !interpolation_bridge_store::is_digest(v))
        {
            return Err(fail(
                "argument",
                format!("{key} requires a canonical independently retained SHA-256"),
            ));
        }
    }
    let output = (!check).then(|| Path::new(&args[4]));
    if let Some(output) = output {
        fresh_output(output, "audicheckpoint", &[&args[1], &args[2], &args[3]])?;
    }
    let old_bytes = interpolation_session_store::read_regular(
        Path::new(&args[1]),
        interpolation_checkpoint_store::MAX_BYTES,
    )?;
    let checkpoint_hash = sha256(&old_bytes);
    if o.get("--checkpoint-sha256")
        .is_some_and(|pin| pin != checkpoint_hash)
    {
        return Err(fail("binding", "trusted source checkpoint pin differs"));
    }
    let new_bytes = interpolation_session_store::read_regular(
        Path::new(&args[2]),
        interpolation_session_store::MAX_BYTES,
    )?;
    let plan_bytes = interpolation_session_store::read_regular(
        Path::new(&args[3]),
        interpolation_migration::MAX_BYTES,
    )?;
    if sha256(&plan_bytes) != o.get("--plan-sha256").unwrap()
        || sha256(&new_bytes) != o.get("--new-recipe-sha256").unwrap()
    {
        return Err(fail(
            "binding",
            "trusted new recipe or migration plan pin differs",
        ));
    }
    let old = Checkpoint::parse(
        &old_bytes,
        Expected {
            recipe: o.get("--recipe-sha256").unwrap(),
            target: o.get("--target-sha256").unwrap(),
            bridge: o.get("--bridge-sha256"),
        },
    )
    .map_err(|e| fail("checkpoint", e))?;
    let plan = Plan::parse(&plan_bytes).map_err(|e| fail("plan", e))?;
    let migrated = unsafe {
        interpolation_migration::migrate_with_detector_check(
            &old,
            &new_bytes,
            &plan,
            Expected {
                recipe: o.get("--new-recipe-sha256").unwrap(),
                target: o.get("--new-target-sha256").unwrap(),
                bridge: o.get("--new-bridge-sha256"),
            },
            check_detectors,
        )
    }
    .map_err(|e| fail("migration", e))?;
    let bytes = migrated.encode();
    if let Some(output) = output {
        publish(output, "audicheckpoint", &bytes, u64::from(migrated.frame()))?;
    }
    let counts = plan
        .counts()
        .iter()
        .map(|(key, n)| format!("{}:{n}", quote(key)))
        .collect::<Vec<_>>()
        .join(",");
    Ok(if json {
        let block_change = plan
            .block_change()
            .map(|(old, new)| format!(",\"native_block_change\":{{\"old\":{old},\"new\":{new}}}"))
            .unwrap_or_default();
        let rate_change = plan
            .rate_change()
            .map(|(old_rate, new_rate)| {
                format!(",\"sample_rate_change\":{{\"old_hz\":{old_rate},\"new_hz\":{new_rate},\"old_frame\":{},\"new_frame\":{}}}", old.frame(), migrated.frame())
            })
            .unwrap_or_default();
        let publication = if check {
            format!(",\"published\":false,\"migration_plan_version\":{}", plan.version())
        } else {
            String::new()
        };
        let path = output.map_or_else(|| "null".into(), |path| quote(&path.to_string_lossy()));
        let detector_check = if check_detectors { ",\"detector_operands_checked\":true" } else { "" };
        format!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"{operation}\",\"ok\":true,\"old_checkpoint_sha256\":{},\"old_recipe_sha256\":{},\"old_target_sha256\":{},\"old_capsule_sha256\":{},\"new_recipe_sha256\":{},\"new_target_sha256\":{},\"new_capsule_sha256\":{},\"migration_plan_sha256\":{},\"output\":{path},\"output_sha256\":{},\"frame\":{},\"dispatch_used\":{},\"dispositions\":{{{counts}}},\"native_load_attempted\":false,\"llvm_used\":false,\"audio_processed\":false,\"target_prefix_frames\":0,\"native_state_migrated\":true,\"source_native_semantic_identity_proved\":false,\"semantic_equivalence_proved\":false,\"historical_reachability_proved\":false,\"author_authentication_proved\":false{block_change}{rate_change}{publication}{detector_check}}}",quote(&checkpoint_hash),quote(old.recipe_sha256()),quote(old.target_sha256()),nullable(old.bridge_sha256()),quote(migrated.recipe_sha256()),quote(migrated.target_sha256()),nullable(migrated.bridge_sha256()),quote(&sha256(&plan_bytes)),quote(&sha256(&bytes)),migrated.frame(),quote(if migrated.dispatch()==Dispatch::Native{"native"}else{"split"}))
    } else {
        let block_change = plan
            .block_change()
            .map(|(old, new)| format!(" (native block {old} to {new})"))
            .unwrap_or_default();
        let rate_change = plan
            .rate_change()
            .map(|(old_rate, new_rate)| format!(" (sample rate {old_rate} to {new_rate} Hz, prior frame {})", old.frame()))
            .unwrap_or_default();
        let frame = migrated.frame();
        let actions = plan.counts().values().sum::<usize>();
        let detector_check = if check_detectors { "; checked mapped detector operands" } else { "" };
        match output {
            Some(output) => format!("migrated interpolation checkpoint at frame {frame} with {actions} explicit dispositions{block_change}{rate_change}{detector_check}; no native loading or target DSP prefix; wrote {}", output.display()),
            None => format!("checked interpolation checkpoint migration at frame {frame} with {actions} explicit dispositions{block_change}{rate_change}{detector_check}. Predicted SHA-256 {}", sha256(&bytes)),
        }
    })
}

const MIGRATION_CHECK_HELP: &str = "interpolation-session checkpoint-migration-check OLD_CHECKPOINT NEW_RECIPE PLAN --checkpoint-sha256 DIGEST --recipe-sha256 OLD --target-sha256 OLD [--bridge-sha256 OLD] --new-recipe-sha256 NEW --new-target-sha256 NEW [--new-bridge-sha256 NEW] --plan-sha256 DIGEST [--check-detector-operands] [--json]\nValidate a migration and predict the output digest without creating a file. Pass the same --checkpoint-sha256 to checkpoint-migrate to bind publication to the checked bytes.";

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}\n{MIGRATION_CHECK_HELP}");
        return;
    }
    if args == ["checkpoint-migration-check", "--help"] {
        println!("{MIGRATION_CHECK_HELP}");
        return;
    }
    let json = args.iter().any(|s| s == "--json");
    match run(&args, json) {
        Ok(text) => println!("{text}"),
        Err(error) => {
            if json {
                let range = error.range.map_or("null".into(), |(start, end)| {
                    format!("{{\"start_byte\":{start},\"end_byte\":{end}}}")
                });
                let operation = args.first().map_or("unknown", String::as_str);
                let code = format!(
                    "{}_{}",
                    if matches!(operation, "checkpoint-migrate" | "checkpoint-migration-check" | "migration-layout") {
                        "HI009"
                    } else if operation.starts_with("checkpoint-") {
                        "HI008"
                    } else {
                        "HI007"
                    },
                    error.stage.to_uppercase()
                );
                println!("{{\"schema\":\"{SCHEMA}\",\"operation\":{},\"ok\":false,\"error\":{{\"code\":{},\"stage\":{},\"message\":{},\"source_range\":{},\"source_sha256\":{}}},\"committed_frames\":{},\"native_prefix_frames\":{},\"completed_frames\":{},\"poisoned\":{},\"output_may_be_partial\":{},\"publication_may_have_created_output\":{}}}",quote(operation),quote(&code),quote(error.stage),quote(&error.message),range,nullable(error.source_hash.as_deref()),error.committed,error.prefix,error.committed+u64::from(error.prefix),error.poisoned,error.partial,error.publication);
            } else {
                eprintln!("{}: {}", error.stage, error.message);
            }
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_strings_keep_unicode_and_escape_control_bytes() {
        assert_eq!(super::quote("琴\"\\\n"), "\"琴\\\"\\\\\\u000a\"");
    }
}
