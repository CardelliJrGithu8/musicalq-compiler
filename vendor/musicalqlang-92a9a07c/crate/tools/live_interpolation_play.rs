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

#[path = "live_interpolation_handoff_cli.rs"]
mod handoff_cli;
#[cfg(all(windows, target_arch = "x86_64"))]
#[allow(dead_code)]
#[path = "audio_device/wasapi.rs"]
mod wasapi;
#[cfg(all(windows, target_arch = "x86_64"))]
mod winmm_midi_input;
#[allow(dead_code)]
mod live_interpolation;

use checkpoint_library::PinnedModule;
use interpolation_session_store::Recipe;
use live_interpolation::{Live, Producer, PublishError, Update};
use musicalqlang::{accounting, table_resource::sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};
use streamed_interpolation::{Bridge, Dispatch, ProcessStats};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;
const SCHEMA: &str = "musicalqlang.live-interpolation/1";
const HELP:&str="live-interpolation-play DLL RECIPE NEW.wav --native-dir NEW_DIRECTORY --recipe-sha256 DIGEST --target-sha256 DIGEST [--bridge-capsule FILE --bridge-sha256 DIGEST] [--queue-capacity N] [--producer-batch N] [--callback-block B] [--paused-callbacks N] [--json]\nRun a real producer thread through the owned live native callback adapter. This headless driver coordinates readiness outside callbacks; it is not a physical device or realtime deadline test. Late records clamp to callback start; queue backpressure is explicit. Selected controls require an independently trusted factory capsule. Exact expected recipe/target bindings must be a trusted matching pair. Outputs/native namespaces must be fresh; partial files are retained.";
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
struct Failure {
    stage: &'static str,
    message: String,
    device: u64,
    transport: u64,
    poison: bool,
    partial: bool,
    created: bool,
    activation_frame: Option<usize>,
    first_replacement_release: Option<usize>,
    device_recovery: Option<String>,
    rate_handoff: Option<String>,
}
fn fail(stage: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        stage,
        message: message.into(),
        device: 0,
        transport: 0,
        poison: false,
        partial: false,
        created: false,
        activation_frame: None,
        first_replacement_release: None,
        device_recovery: None,
        rate_handoff: None,
    }
}
fn frame_field(frame: Option<usize>) -> String {
    frame.map_or_else(|| "null".into(), |value| value.to_string())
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
fn integer(value: &str, max: u32) -> Result<u32, Failure> {
    automation_store::decimal(value, max).map_err(|e| fail("argument", e))
}
enum Request {
    Fill(u64),
    FillAll,
    Stop,
}
#[derive(Clone, Copy)]
struct Ready {
    published: usize,
    total: usize,
}
struct Worker {
    request: mpsc::Sender<Request>,
    ready: mpsc::Receiver<Ready>,
    thread: Option<thread::JoinHandle<Result<usize, String>>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.request.send(Request::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn producer_worker(
    mut producer: Producer,
    generation: u64,
    records: Vec<Update>,
    batch: usize,
    requests: mpsc::Receiver<Request>,
    ready: mpsc::Sender<Ready>,
) -> Result<usize, String> {
    let mut cursor = 0;
    while let Ok(request) = requests.recv() {
        let limit = match request {
            Request::Stop => break,
            Request::Fill(end) => records.partition_point(|r| r.frame < end),
            Request::FillAll => records.len(),
        };
        while cursor < limit {
            let mut count = batch.min(limit - cursor).min(producer.capacity());
            loop {
                match producer.publish(generation, &records[cursor..cursor + count]) {
                    Ok(_) => {
                        cursor += count;
                        break;
                    }
                    Err(PublishError::Full { available }) if available != 0 => {
                        count = count.min(available)
                    }
                    Err(PublishError::Full { .. }) => {
                        count = 0;
                        break;
                    }
                    Err(PublishError::ClockBusy) => thread::yield_now(),
                    Err(e) => return Err(format!("producer refused {e:?}")),
                }
            }
            if count == 0 {
                break;
            }
        }
        if ready
            .send(Ready { published: cursor, total: records.len() })
            .is_err()
        {
            break;
        }
    }
    Ok(cursor)
}

fn start_worker(
    producer: Producer,
    generation: u64,
    records: Vec<Update>,
    batch: usize,
) -> Result<Worker, Failure> {
    let (request_tx, request_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("musicalq-live-producer".into())
        .spawn(move || producer_worker(producer, generation, records, batch, request_rx, ready_tx))
        .map_err(|e| fail("setup", e.to_string()))?;
    Ok(Worker {
        request: request_tx,
        ready: ready_rx,
        thread: Some(worker),
    })
}

fn stop_worker(worker: &mut Worker) -> Result<usize, Failure> {
    worker
        .request
        .send(Request::Stop)
        .map_err(|e| fail("producer", e.to_string()))?;
    worker
        .thread
        .take()
        .unwrap()
        .join()
        .map_err(|_| fail("producer", "producer thread panicked"))?
        .map_err(|e| fail("producer", e))
}

fn recipe_updates(recipe: &Recipe, first: u64) -> Vec<Update> {
    let mut records: Vec<_> = recipe
        .targets()
        .records()
        .iter()
        .filter(|&&(frame, _, _)| u64::from(frame) >= first)
        .map(|&(f, id, w)| Update {
            frame: u64::from(f),
            id,
            target: Some(w),
            duration: None,
        })
        .collect();
    if let Some(durations) = recipe.durations() {
        records.extend(
            durations
                .records()
                .iter()
                .filter(|&&(frame, _, _)| u64::from(frame) >= first)
                .map(|&(f, id, w)| Update {
                    frame: u64::from(f),
                    id,
                    target: None,
                    duration: Some(w),
                }),
        );
    }
    records.sort_by_key(|u| u.frame);
    records
}
fn processing(error: impl Into<String>, live: &Live<'_>) -> Failure {
    let mut f = fail("processing", error);
    let c = live.clock();
    f.device = c.device_frame;
    f.transport = c.transport_frame;
    f.poison = live.is_poisoned();
    f.partial = true;
    f
}
fn command_options<'a>(
    args: &'a [String],
    at: usize,
    allowed: &[&str],
) -> Result<BTreeMap<&'a str, &'a str>, Failure> {
    command_options_with_flags(args, at, allowed, &[])
}

fn command_options_with_flags<'a>(
    args: &'a [String],
    mut at: usize,
    allowed: &[&str],
    switches: &[&str],
) -> Result<BTreeMap<&'a str, &'a str>, Failure> {
    let mut options = BTreeMap::new();
    let mut json_seen = false;
    while at < args.len() {
        let key = &args[at];
        if key == "--json" {
            if json_seen {
                return Err(fail("argument", "duplicate --json"));
            }
            json_seen = true;
            at += 1;
            continue;
        }
        if switches.contains(&key.as_str()) {
            if options.insert(key.as_str(), "").is_some() {
                return Err(fail("argument", format!("duplicate {key}")));
            }
            at += 1;
            continue;
        }
        if !allowed.contains(&key.as_str()) {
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
    Ok(options)
}

fn run(args: &[String], json: bool) -> Result<String, Failure> {
    if let Some(command @ ("queue-capture" | "queue-check" | "queue-migrate" | "queue-migration-check" | "queue-resume" | "device-queue-resume")) =
        args.first().map(String::as_str)
    {
        return handoff_cli::queue::run(command, &args[1..], json);
    }
    if args.first().is_some_and(|argument| argument == "seek") {
        return handoff_cli::seek::run(&args[1..], false, json);
    }
    if args.first().is_some_and(|argument| argument == "device-seek") {
        #[cfg(all(windows, target_arch = "x86_64"))]
        return handoff_cli::seek::run(&args[1..], true, json);
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        return Err(fail("setup", "device seek requires Windows x64"));
    }
    if args.first().is_some_and(|argument| argument == "resume") {
        return handoff_cli::resume::run(&args[1..], false, json);
    }
    if args.first().is_some_and(|argument| argument == "device-resume") {
        #[cfg(all(windows, target_arch = "x86_64"))]
        return handoff_cli::resume::run(&args[1..], true, json);
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        return Err(fail("setup", "device resume requires Windows x64"));
    }
    if args.first().is_some_and(|argument| argument == "device-rate-handoff") {
        #[cfg(all(windows, target_arch = "x86_64"))]
        return handoff_cli::device::rate::run(&args[1..], json);
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        return Err(fail("setup", "device rate handoff requires Windows x64"));
    }
    if args.first().is_some_and(|argument| argument == "midi") {
        #[cfg(all(windows, target_arch = "x86_64"))]
        return handoff_cli::midi::run(&args[1..], json);
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        return Err(fail("setup", "MIDI device playback requires Windows x64"));
    }
    if args.first().is_some_and(|argument| argument == "handoff") {
        return handoff_cli::run(&args[1..], json);
    }
    if args.first().is_some_and(|argument| argument == "device-handoff") {
        #[cfg(all(windows, target_arch = "x86_64"))]
        return handoff_cli::device::run(&args[1..], json);
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        return Err(fail("setup", "device handoff requires Windows x64"));
    }
    if args.len() < 3 || args[..3].iter().any(|s| s.starts_with("--")) {
        return Err(fail("argument", "DLL, recipe and fresh WAV are required"));
    }
    let options = command_options(
        args,
        3,
        &[
            "--native-dir",
            "--recipe-sha256",
            "--target-sha256",
            "--bridge-capsule",
            "--bridge-sha256",
            "--queue-capacity",
            "--producer-batch",
            "--callback-block",
            "--paused-callbacks",
        ],
    )?;
    let required = |key: &str| {
        options
            .get(key)
            .copied()
            .ok_or_else(|| fail("argument", format!("{key} is required")))
    };
    let recipe_pin = required("--recipe-sha256")?;
    let target_pin = required("--target-sha256")?;
    let capsule_pin = options.get("--bridge-sha256").copied();
    for digest in [Some(recipe_pin), Some(target_pin), capsule_pin]
        .into_iter()
        .flatten()
    {
        if !interpolation_bridge_store::is_digest(digest) {
            return Err(fail(
                "argument",
                "expected canonical independently retained SHA-256",
            ));
        }
    }
    let bytes = interpolation_session_store::read_regular(
        Path::new(&args[1]),
        interpolation_session_store::MAX_BYTES,
    )
    .map_err(|e| fail("input", e.to_string()))?;
    if sha256(&bytes) != recipe_pin {
        return Err(fail("binding", "trusted recipe pin differs"));
    }
    let recipe = Recipe::parse(&bytes).map_err(|e| fail("recipe", e.to_string()))?;
    let c = recipe.config();
    if recipe.program().inputs.len() > 1 || recipe.program().outputs.len() != 1 {
        return Err(fail(
            "binding",
            "headless WAV driver requires zero or one zero input and one output",
        ));
    }
    let capsule = options.get("--bridge-capsule").copied();
    let selected = !recipe.policies().is_empty();
    if selected != capsule.is_some() || selected != capsule_pin.is_some() {
        return Err(fail("argument","selected controls require an explicit trusted capsule/digest pair; unselected controls exclude it"));
    }
    let number = |key: &str, default: u32, max: u32| {
        options.get(key).map_or(Ok(default), |s| integer(s, max))
    };
    let capacity = number("--queue-capacity", 8192, 32768)? as usize;
    let batch = number("--producer-batch", 256, 8192)? as usize;
    let block = number("--callback-block", c.block, c.block)? as usize;
    let paused = number("--paused-callbacks", 0, u32::MAX)?;
    if capacity == 0 || batch == 0 || block == 0 {
        return Err(fail("argument", "queue, batch and block must be positive"));
    }
    let silence = u64::from(paused)
        .checked_mul(block as u64)
        .ok_or_else(|| fail("argument", "paused output length overflow"))?;
    let frames = silence
        .checked_add(u64::from(c.total))
        .filter(|n| {
            n.checked_mul(4)
                .is_some_and(|bytes| bytes <= u64::from(u32::MAX) - 48)
        })
        .ok_or_else(|| fail("argument", "WAV length exceeds its RIFF domain"))?
        as usize;
    let output = Path::new(&args[2]);
    if output.extension().and_then(|s| s.to_str()) != Some("wav") {
        return Err(fail("input", "fresh output requires .wav"));
    }
    let output_key = fresh(output)?;
    let directory = PathBuf::from(required("--native-dir")?);
    if fresh(&directory)? == output_key {
        return Err(fail("input", "native namespace and WAV must differ"));
    }
    for input in [Some(args[0].as_str()), Some(args[1].as_str()), capsule]
        .into_iter()
        .flatten()
    {
        if preset_store::same_file_identity(Path::new(input), output)
            .map_err(|e| fail("input", e))?
        {
            return Err(fail("input", "WAV aliases an input"));
        }
    }
    let target = unsafe { PinnedModule::load(Path::new(&args[0]), Some(target_pin)) }
        .map_err(|e| fail("setup", e))?;
    let bridge = if let Some(path) = capsule {
        Some(
            unsafe { Bridge::load_capsule(Path::new(path), capsule_pin.unwrap(), &directory) }
                .map_err(|e| fail("setup", e))?,
        )
    } else {
        fs::create_dir(&directory).map_err(|e| fail("setup", e.to_string()))?;
        None
    };
    let pin = bridge.as_ref().map(Bridge::pin);
    let (producer, mut live) = live_interpolation::prepare(
        target.module(),
        recipe.program(),
        bridge.as_ref().zip(pin.as_ref()),
        recipe.policies(),
        c.stream(),
        recipe.preset(),
        capacity,
    )
    .map_err(|e| fail("setup", e))?;
    let records = recipe_updates(&recipe, 0);
    let record_count = records.len();
    let mut worker = start_worker(producer, 0, records, batch)?;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(frames)
        .map_err(|e| fail("setup", e.to_string()))?;
    samples.resize(frames, 0.0);
    let input = vec![0.0; block];
    let mut allocations = 0;
    let mut frees = 0;
    let mut retired = 0u64;
    let mut target_events = 0u64;
    let mut duration_events = 0u64;
    let mut late = 0u64;
    let mut late_planes = 0u64;
    let mut deferred = 0u64;
    let mut callbacks = 0u64;
    let mut native = ProcessStats::default();
    live.set_playing(false)
        .map_err(|e| processing(format!("pause {e:?}"), &live))?;
    for index in 0..paused as usize {
        let output = &mut samples[index * block..(index + 1) * block];
        let inputs = [&input[..]];
        accounting::begin();
        let result = live.process_at(
            live.clock().device_frame,
            &inputs[..recipe.program().inputs.len()],
            &mut [output],
        );
        let counts = accounting::end();
        allocations += counts.0;
        frees += counts.1;
        result.map_err(|e| processing(format!("paused callback {e:?}"), &live))?;
        callbacks += 1;
    }
    live.set_playing(true)
        .map_err(|e| processing(format!("play {e:?}"), &live))?;
    let mut published = 0;
    while live.clock().transport_frame < u64::from(c.total) {
        let position = live.clock().transport_frame as usize;
        let n = block.min(c.total as usize - position);
        worker
            .request
            .send(Request::Fill((position + n) as u64))
            .map_err(|e| fail("producer", e.to_string()))?;
        let ready = worker
            .ready
            .recv()
            .map_err(|e| fail("producer", e.to_string()))?;
        assert_eq!(ready.total, record_count);
        published = ready.published;
        let output = &mut samples[silence as usize + position..silence as usize + position + n];
        let inputs = [&input[..n]];
        accounting::begin();
        let result = live.process_at(
            live.clock().device_frame,
            &inputs[..recipe.program().inputs.len()],
            &mut [output],
        );
        let counts = accounting::end();
        allocations += counts.0;
        frees += counts.1;
        let stats = result.map_err(|e| processing(format!("active callback {e:?}"), &live))?;
        retired += u64::from(stats.retired);
        target_events += u64::from(stats.target_events);
        duration_events += u64::from(stats.duration_events);
        late += u64::from(stats.late_packets);
        late_planes += u64::from(stats.late_planes);
        deferred += u64::from(stats.deferred);
        callbacks += 1;
        native.frames += stats.native.frames;
        native.ramp_calls += stats.native.ramp_calls;
        native.ramp_frames += stats.native.ramp_frames;
        native.target_calls += stats.native.target_calls;
        native.setter_calls += stats.native.setter_calls;
        native.dense_frames += stats.native.dense_frames;
    }
    let joined = stop_worker(&mut worker)?;
    if joined != record_count || published != record_count || retired != record_count as u64 {
        return Err(processing(format!("timeline ended with unpublished or queued records: total={record_count}, published={joined}, retired={retired}"),&live));
    }
    if allocations != 0 || frees != 0 {
        return Err(processing(
            format!("callback allocations={allocations}, frees={frees}"),
            &live,
        ));
    }
    let wav = wave_store::encode(&samples, c.rate).map_err(|e| processing(e, &live))?;
    let wav_hash = sha256(&wav);
    interpolation_session_store::write_new(output, "wav", &wav).map_err(|e| {
        let mut f = processing(e.message, &live);
        f.stage = "publication";
        f.created = e.created;
        f.partial = e.created;
        f
    })?;
    let clock = live.clock();
    let dispatch = if live.dispatch() == Dispatch::Native {
        "native"
    } else {
        "split"
    };
    Ok(if json {
        format!("{{\"schema\":\"{SCHEMA}\",\"ok\":true,\"operation\":\"live-play\",\"recipe_sha256\":{},\"target_image_sha256\":{},\"capsule_sha256\":{},\"delivery_mode\":\"coordinated_headless\",\"producer_thread\":true,\"producer_joined\":true,\"device_frame\":{},\"transport_frame\":{},\"generation\":{},\"playing\":true,\"dispatch_used\":{},\"queue_capacity\":{},\"producer_batch\":{},\"callback_block\":{},\"callbacks\":{},\"paused_callbacks\":{},\"records_published\":{},\"records_retired\":{},\"target_records_applied\":{},\"duration_records_applied\":{},\"late_packets\":{},\"late_planes\":{},\"deferred_callbacks\":{},\"callback_allocations\":{},\"callback_frees\":{},\"native_frames\":{},\"ramp_calls\":{},\"ramp_frames\":{},\"target_calls\":{},\"setter_calls\":{},\"dense_frames\":{},\"compiler_used_in_callback\":false,\"physical_device_verified\":false,\"midi_decoder_verified\":false,\"realtime_deadline_verified\":false,\"source_native_semantic_identity_proved\":false,\"output\":{},\"wav_sha256\":{}}}",quote(recipe_pin),quote(target.sha256()),capsule_pin.map_or("null".into(),quote),clock.device_frame,clock.transport_frame,clock.generation,quote(dispatch),capacity,batch,block,callbacks,paused,joined,retired,target_events,duration_events,late,late_planes,deferred,allocations,frees,native.frames,native.ramp_calls,native.ramp_frames,native.target_calls,native.setter_calls,native.dense_frames,quote(&output.to_string_lossy()),quote(&wav_hash))
    } else {
        format!("live headless playback: {} transport frames, {} device frames, {callbacks} callbacks, {retired} retired records, dispatch={dispatch}; callback allocations={allocations}, frees={frees}; producer joined; wrote {}",clock.transport_frame,clock.device_frame,output.display())
    })
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}\nUse queue-migration-check --help to preview a saved queue migration without creating a file.");
        return;
    }
    if let [command, available] = args.as_slice() {
        if available == "--help" {
            if let Some(help) = handoff_cli::queue::help(command) {
                println!("{help}");
                return;
            }
        }
    }
    if args == ["handoff", "--help"] {
        println!("{}", handoff_cli::HELP);
        return;
    }
    if args == ["resume", "--help"] {
        println!("{}", handoff_cli::resume::HELP);
        return;
    }
    if args == ["seek", "--help"] {
        println!("{}", handoff_cli::seek::HELP);
        return;
    }
    if args == ["device-seek", "--help"] {
        println!("{}", handoff_cli::seek::DEVICE_HELP);
        return;
    }
    if args == ["device-resume", "--help"] {
        println!("{}", handoff_cli::resume::DEVICE_HELP);
        return;
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    if args == ["device-handoff", "--help"] {
        println!("{}", handoff_cli::device::HELP);
        return;
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    if args == ["device-rate-handoff", "--help"] {
        println!("{}", handoff_cli::device::rate::HELP);
        return;
    }
    let json = args.iter().any(|s| s == "--json");
    let operation = match args[0].as_str() {
        "midi" => "midi",
        "handoff" => "live-handoff",
        "resume" => "live-resume",
        "seek" => "live-seek",
        "device-seek" => "device-seek",
        "queue-capture" => "queue-capture",
        "queue-check" => "queue-check",
        "queue-migrate" => "queue-migrate",
        "queue-migration-check" => "queue-migration-check",
        "queue-resume" => "queue-resume",
        "device-queue-resume" => "device-queue-resume",
        "device-resume" => "device-resume",
        "device-handoff" => "device-handoff",
        "device-rate-handoff" => "device-rate-handoff",
        _ => "live-play",
    };
    match run(&args, json) {
        Ok(text) => println!("{text}"),
        Err(e) => {
            if json {
                let handoff = if operation == "device-handoff" {
                    let recovery = if args.iter().any(|arg| arg == "--recover-device") {
                        format!(",\"recovery\":{}", e.device_recovery.as_deref().unwrap_or("null"))
                    } else {
                        String::new()
                    };
                    format!(",\"activation_frame\":{},\"first_replacement_release_end\":{}{recovery}", frame_field(e.activation_frame), frame_field(e.first_replacement_release))
                } else if operation == "device-rate-handoff" {
                    format!(",\"rate_handoff\":{}", e.rate_handoff.as_deref().unwrap_or("null"))
                } else if operation == "device-seek" {
                    format!(",\"activation_frame\":{},\"first_replacement_release_end\":{}", frame_field(e.activation_frame), frame_field(e.first_replacement_release))
                } else {
                    String::new()
                };
                let device_frame = if matches!(operation, "live-resume" | "device-resume" | "live-seek" | "device-seek" | "queue-capture" | "queue-check" | "queue-migrate" | "queue-migration-check" | "queue-resume" | "device-queue-resume") {
                    quote(&e.device.to_string())
                } else {
                    e.device.to_string()
                };
                println!("{{\"schema\":\"{SCHEMA}\",\"operation\":\"{operation}\",\"ok\":false,\"error\":{{\"code\":{},\"stage\":{},\"message\":{}}},\"device_frame\":{},\"transport_frame\":{},\"poisoned\":{},\"output_may_be_partial\":{},\"publication_may_have_created_output\":{}{handoff}}}",quote(&format!("HI010_{}",e.stage.to_uppercase())),quote(e.stage),quote(&e.message),device_frame,e.transport,e.poison,e.partial,e.created);
            } else {
                eprintln!("{}: {}", e.stage, e.message);
            }
            std::process::exit(1);
        }
    }
}
