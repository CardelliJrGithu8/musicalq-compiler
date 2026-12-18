use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile, host::{ExecutionMode, Instance}, reference::{equivalent, Evaluator}, Result, LANGUAGE_REVISION};
use std::{ffi::c_void, fmt::Write, fs, hint::black_box, path::{Path, PathBuf}, process::Command, time::{Instant, SystemTime, UNIX_EPOCH}};

const RATE: f32 = 48000.0;
const SHAPES: [(usize, usize); 4] = [(7, 512), (63, 256), (127, 128), (4096, 16)];

#[link(name = "kernel32")]
extern "system" {
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
    fn GetActiveProcessorGroupCount() -> u16;
    fn GetCurrentProcessorNumber() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetCurrentThread() -> *mut c_void;
    fn GetProcessAffinityMask(process: *mut c_void, process_mask: *mut usize, system_mask: *mut usize) -> i32;
    fn SetThreadAffinityMask(thread: *mut c_void, mask: usize) -> usize;
    fn GetLastError() -> u32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AffinityMode { Pinned, Ambient }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope { Full, NativeOrder }
struct Config { pairs: usize, rounds: usize, warmup: usize, affinity: AffinityMode, scope: Scope, cpu: Option<u32>, directory: PathBuf }
struct AffinityGuard {
    thread: *mut c_void, original: Option<usize>, selected_cpu: Option<u32>, selected_mask: Option<usize>,
    process_mask: usize, system_mask: usize, original_record: Option<usize>, restored_mask: Option<usize>,
}
struct Measurement { start_tick: i64, end_tick: i64, ticks: u64, start_cpu: u32, end_cpu: u32 }
struct Sample { round: usize, pair: usize, first_a: bool, a: Measurement, b: Measurement }
struct Preflight { output: Vec<f32>, state: Vec<u32>, checked_frames: usize }

fn windows_error(operation: &str) -> String { format!("{operation}: Windows error {}", unsafe { GetLastError() }) }

impl AffinityGuard {
    fn prepare(cfg: &Config) -> Result<Self> {
        if unsafe { GetActiveProcessorGroupCount() } != 1 { return Err("C004 requires exactly one active processor group".into()); }
        let mut process_mask = 0usize;
        let mut system_mask = 0usize;
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process_mask, &mut system_mask) } == 0 {
            return Err(windows_error("GetProcessAffinityMask"));
        }
        if process_mask == 0 || process_mask & !system_mask != 0 { return Err("invalid process/system affinity masks".into()); }
        let thread = unsafe { GetCurrentThread() };
        let mut result = Self { thread, original: None, selected_cpu: None, selected_mask: None,
            process_mask, system_mask, original_record: None, restored_mask: None };
        if cfg.affinity == AffinityMode::Pinned {
            let cpu = cfg.cpu.unwrap_or_else(|| unsafe { GetCurrentProcessorNumber() });
            if cpu >= usize::BITS || process_mask & (1usize << cpu) == 0 { return Err("selected CPU is outside the process's allowed mask".into()); }
            let mask = 1usize << cpu;
            let original = unsafe { SetThreadAffinityMask(thread, mask) };
            if original == 0 { return Err(windows_error("SetThreadAffinityMask(pin)")); }
            result.original = Some(original);
            result.original_record = Some(original);
            result.selected_cpu = Some(cpu);
            result.selected_mask = Some(mask);
            std::thread::yield_now();
            result.check_cpu(unsafe { GetCurrentProcessorNumber() })?;
        }
        Ok(result)
    }

    fn check_cpu(&self, actual: u32) -> Result<()> {
        if self.selected_cpu.is_some_and(|expected| expected != actual) { return Err("pinned benchmark thread ran on a different CPU".into()); }
        Ok(())
    }

    fn restore(&mut self) -> Result<()> {
        if let Some(original) = self.original {
            let previous = unsafe { SetThreadAffinityMask(self.thread, original) };
            if previous == 0 { return Err(windows_error("SetThreadAffinityMask(restore)")); }
            let readback = unsafe { SetThreadAffinityMask(self.thread, original) };
            if readback == 0 { return Err(windows_error("SetThreadAffinityMask(restore readback)")); }
            if Some(previous) != self.selected_mask || readback != original { return Err("thread affinity changed unexpectedly or restore readback failed".into()); }
            self.restored_mask = Some(readback);
            self.original = None;
        }
        Ok(())
    }

    fn json(&self) -> String {
        let mask = |value: Option<usize>| value.map_or_else(|| "null".into(), |v| quoted(&format!("0x{v:016x}")));
        let cpu = self.selected_cpu.map_or_else(|| "null".into(), |v| v.to_string());
        format!("{{\"policy\":{},\"active_processor_groups\":1,\"selected_group\":{},\"selected_processor\":{cpu},\"selected_thread_mask\":{},\"original_thread_mask\":{},\"restored_thread_mask_readback\":{},\"process_mask\":{},\"system_mask\":{},\"restore_status\":{}}}",
            quoted(if self.selected_cpu.is_some() { "pinned benchmark thread only" } else { "ambient; no thread affinity change" }),
            if self.selected_cpu.is_some() { "0" } else { "null" }, mask(self.selected_mask), mask(self.original_record), mask(self.restored_mask),
            mask(Some(self.process_mask)), mask(Some(self.system_mask)), quoted(if self.selected_cpu.is_some() { "restored and checked" } else { "unchanged" }))
    }
}

impl Drop for AffinityGuard {
    fn drop(&mut self) { if let Some(original) = self.original { unsafe { SetThreadAffinityMask(self.thread, original); } } }
}

fn config() -> Result<Config> {
    let mut cfg = Config { pairs: 64, rounds: 3, warmup: 32, affinity: AffinityMode::Pinned, scope: Scope::Full, cpu: None,
        directory: Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C004/full-pinned") };
    let mut explicit_directory = false;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("missing value after {flag}"))?;
        match flag.as_str() {
            "--pairs" => cfg.pairs = value.parse().map_err(|_| "invalid --pairs")?,
            "--rounds" => cfg.rounds = value.parse().map_err(|_| "invalid --rounds")?,
            "--warmup" => cfg.warmup = value.parse().map_err(|_| "invalid --warmup")?,
            "--cpu" => cfg.cpu = Some(value.parse().map_err(|_| "invalid --cpu")?),
            "--affinity" => cfg.affinity = match value.as_str() { "pinned" => AffinityMode::Pinned, "ambient" => AffinityMode::Ambient, _ => return Err("--affinity pinned|ambient".into()) },
            "--scope" => cfg.scope = match value.as_str() { "full" => Scope::Full, "native-order" => Scope::NativeOrder, _ => return Err("--scope full|native-order".into()) },
            "--out" => { cfg.directory = PathBuf::from(value); explicit_directory = true; }
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    if !(16..=256).contains(&cfg.pairs) || !(1..=5).contains(&cfg.rounds) || !(1..=128).contains(&cfg.warmup) { return Err("bounds: --pairs 16..256, --rounds 1..5, --warmup 1..128".into()); }
    if cfg.affinity == AffinityMode::Ambient && cfg.cpu.is_some() { return Err("--cpu requires --affinity pinned".into()); }
    if !explicit_directory {
        cfg.directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C004").join(format!("{}-{}",
            if cfg.scope == Scope::Full { "full" } else { "native-order" }, if cfg.affinity == AffinityMode::Pinned { "pinned" } else { "ambient" }));
    }
    Ok(cfg)
}

fn counter() -> Result<i64> {
    let mut value = 0;
    if unsafe { QueryPerformanceCounter(&mut value) } == 0 { return Err(windows_error("QueryPerformanceCounter")); }
    Ok(value)
}

fn elapsed_ticks(start: i64, end: i64) -> Result<u64> {
    u64::try_from(end.checked_sub(start).ok_or("QPC difference overflow")?).map_err(|_| "QPC went backwards".into())
}

fn quoted(value: &str) -> String {
    let mut text = String::from("\"");
    for ch in value.chars() {
        match ch { '"' => text.push_str("\\\""), '\\' => text.push_str("\\\\"), '\n' => text.push_str("\\n"), '\r' => text.push_str("\\r"), '\t' => text.push_str("\\t"),
            ch if ch < ' ' => write!(text, "\\u{:04x}", ch as u32).unwrap(), _ => text.push(ch) }
    }
    text.push('"'); text
}

fn identity(bytes: &[u8]) -> String {
    format!("{:016x}", bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100000001b3)))
}

fn version(executable: &Path) -> Result<String> {
    let result = Command::new(executable).arg("--version").output().map_err(|e| e.to_string())?;
    if !result.status.success() { return Err(format!("version query failed: {}", executable.display())); }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn summary(mut values: Vec<f64>) -> String {
    if values.is_empty() { return "null".into(); }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let median = if n % 2 == 0 { (values[n / 2 - 1] + values[n / 2]) / 2.0 } else { values[n / 2] };
    let percentile = |p: usize| values[(n * p).div_ceil(100).saturating_sub(1)];
    format!("{{\"count\":{n},\"median\":{median:.6},\"p95\":{:.6},\"p99\":{:.6},\"max\":{:.6}}}", percentile(95), percentile(99), values[n - 1])
}

fn instance(artifact: &Artifact, mode: ExecutionMode) -> Result<Instance> {
    let mut result = unsafe { Instance::load_prepared(&artifact.dll, &artifact.plan, RATE, 4096)? };
    result.set_execution_mode(mode); Ok(result)
}

fn input(artifact: &Artifact, frames: usize) -> Vec<f32> {
    if !artifact.plan.has_input { return Vec::new(); }
    let mut seed = 0x839e_5731u32;
    (0..frames).map(|_| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); ((seed >> 8) as f32 / 16777216.0) * 2.0 - 1.0 }).collect()
}

fn preflight(artifact: &Artifact, input: &[f32], frames: usize, batch: usize, decay: bool) -> Result<Preflight> {
    let mut tick = instance(artifact, ExecutionMode::Tick)?;
    let mut block = instance(artifact, ExecutionMode::Block)?;
    let mut model = Evaluator::new(&artifact.plan);
    let mut out_tick = vec![0.0; frames]; let mut out_block = vec![0.0; frames];
    for callback in 0..batch {
        tick.process(input, &mut out_tick).map_err(|e| e.to_string())?;
        block.process(input, &mut out_block).map_err(|e| e.to_string())?;
        for frame in 0..frames {
            let expected = model.tick(&artifact.plan, if artifact.plan.has_input { input[frame] } else { 0.0 }, RATE);
            if !equivalent(out_tick[frame], expected) || !equivalent(out_block[frame], expected) { return Err(format!("preflight output mismatch at callback {callback}, frame {frame}")); }
            if decay && (!expected.is_normal() || model.state().iter().any(|value| !value.is_normal())) { return Err("decay became nonnormal within the full batch horizon".into()); }
        }
        for ((a, b), expected) in tick.state().iter().zip(block.state()).zip(model.state()) {
            if !equivalent(f32::from_bits(*a), *expected) || !equivalent(f32::from_bits(*b), *expected) { return Err("preflight state mismatch".into()); }
        }
    }
    Ok(Preflight { output: out_tick, state: model.state().iter().map(|value| value.to_bits()).collect(), checked_frames: frames * batch })
}

fn check_final(module: &Instance, output: &[f32], expected: &Preflight) -> Result<()> {
    if output.len() != expected.output.len() || module.state().len() != expected.state.len()
        || output.iter().zip(&expected.output).any(|(a, b)| !equivalent(*a, *b))
        || module.state().iter().zip(&expected.state).any(|(a, b)| !equivalent(f32::from_bits(*a), f32::from_bits(*b))) {
        return Err("batch final output/state changed from the verified horizon".into());
    }
    Ok(())
}

fn untimed_arm(module: &mut Instance, input: &[f32], output: &mut [f32], batch: usize, expected: &Preflight) -> Result<()> {
    module.reset();
    for _ in 0..batch { module.process(input, output).map_err(|e| e.to_string())?; }
    check_final(module, output, expected)
}

fn timed_arm(module: &mut Instance, input: &[f32], output: &mut [f32], batch: usize, affinity: &AffinityGuard, expected: &Preflight) -> Result<Measurement> {
    module.reset();
    let start_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(start_cpu)?;
    let start_tick = counter()?;
    for _ in 0..batch { module.process(black_box(input), black_box(&mut *output)).map_err(|e| e.to_string())?; }
    let end_tick = counter()?;
    let end_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(end_cpu)?;
    let ticks = elapsed_ticks(start_tick, end_tick)?;
    check_final(module, output, expected)?;
    black_box((output, module.state()));
    Ok(Measurement { start_tick, end_tick, ticks, start_cpu, end_cpu })
}

fn measurement_json(value: &Measurement) -> String {
    format!("{{\"start_tick\":{},\"end_tick\":{},\"batch_ticks\":{},\"start_cpu\":{},\"end_cpu\":{}}}", value.start_tick, value.end_tick, value.ticks, value.start_cpu, value.end_cpu)
}

fn comparison(artifact: &Artifact, input: &[f32], frames: usize, batch: usize, modes: (ExecutionMode, ExecutionMode), name: &str,
    cfg: &Config, frequency: i64, affinity: &AffinityGuard, expected: &Preflight) -> Result<String> {
    let mut a = instance(artifact, modes.0)?; let mut b = instance(artifact, modes.1)?;
    let mut out_a = vec![0.0; frames]; let mut out_b = vec![0.0; frames];
    let mut records = Vec::with_capacity(cfg.pairs * cfg.rounds);
    for round in 0..cfg.rounds {
        for pair in 0..cfg.warmup {
            if (pair + round) % 2 == 0 { untimed_arm(&mut a, input, &mut out_a, batch, expected)?; untimed_arm(&mut b, input, &mut out_b, batch, expected)?; }
            else { untimed_arm(&mut b, input, &mut out_b, batch, expected)?; untimed_arm(&mut a, input, &mut out_a, batch, expected)?; }
        }
        for pair in 0..cfg.pairs {
            let first_a = (pair + round) % 2 == 0;
            let (a_result, b_result) = if first_a {
                (timed_arm(&mut a, input, &mut out_a, batch, affinity, expected)?, timed_arm(&mut b, input, &mut out_b, batch, affinity, expected)?)
            } else {
                let b_result = timed_arm(&mut b, input, &mut out_b, batch, affinity, expected)?;
                (timed_arm(&mut a, input, &mut out_a, batch, affinity, expected)?, b_result)
            };
            records.push(Sample { round, pair, first_a, a: a_result, b: b_result });
        }
    }
    let mode_name = |mode| if mode == ExecutionMode::Tick { "tick" } else { "block" };
    let average_ns = |ticks: u64| ticks as f64 * 1.0e9 / frequency as f64 / batch as f64;
    let mut text = format!("{{\"name\":{},\"arm_a\":{},\"arm_b\":{},\"a_batch_ticks\":{},\"b_batch_ticks\":{},\"a_batch_average_callback_ns\":{},\"b_batch_average_callback_ns\":{},\"paired_b_over_a\":{},\"zero_a_batch_count\":{},\"zero_b_batch_count\":{},\"endpoint_cpu_changes\":{},\"samples\":[",
        quoted(name), quoted(mode_name(modes.0)), quoted(mode_name(modes.1)), summary(records.iter().map(|v| v.a.ticks as f64).collect()), summary(records.iter().map(|v| v.b.ticks as f64).collect()),
        summary(records.iter().map(|v| average_ns(v.a.ticks)).collect()), summary(records.iter().map(|v| average_ns(v.b.ticks)).collect()),
        summary(records.iter().filter(|v| v.a.ticks != 0).map(|v| v.b.ticks as f64 / v.a.ticks as f64).collect()),
        records.iter().filter(|v| v.a.ticks == 0).count(), records.iter().filter(|v| v.b.ticks == 0).count(),
        records.iter().map(|v| (v.a.start_cpu != v.a.end_cpu) as usize + (v.b.start_cpu != v.b.end_cpu) as usize).sum::<usize>());
    for (i, value) in records.iter().enumerate() {
        if i != 0 { text.push(','); }
        write!(text, "{{\"round\":{},\"pair\":{},\"first\":\"{}\",\"a\":{},\"b\":{}}}", value.round, value.pair, if value.first_a { "a" } else { "b" }, measurement_json(&value.a), measurement_json(&value.b)).unwrap();
    }
    text.push_str("]}"); Ok(text)
}

fn run() -> Result<()> {
    let cfg = config()?;
    if cfg.directory.join("results.json").try_exists().map_err(|e| e.to_string())? { return Err("results.json already exists; choose a fresh --out directory to preserve the raw snapshot".into()); }
    fs::create_dir_all(&cfg.directory).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let unix_seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let rustc = version(Path::new("rustc"))?; let clang = version(&artifact::tool("clang"))?;
    let mut frequency = 0i64;
    if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 { return Err(windows_error("QueryPerformanceFrequency")); }
    if frequency <= 0 { return Err("invalid QPC frequency".into()); }
    let mut prepared = Vec::new();
    for (name, source) in [("gain", include_str!("gain.aud")), ("decay", include_str!("decay.aud")), ("recurrence", include_str!("recurrence.aud"))] {
        if cfg.scope == Scope::NativeOrder && name == "gain" { continue; }
        let plan = compile(source, None)?;
        for backend in [Backend::Native, Backend::Llvm] {
            if cfg.scope == Scope::NativeOrder && backend != Backend::Native { continue; }
            prepared.push((name, source, artifact::build(&plan, backend, &cfg.directory.join(name).join(backend.name()), 3)?));
        }
    }
    let mut affinity = AffinityGuard::prepare(&cfg)?;
    let mut clock_controls = Vec::with_capacity(1024);
    for _ in 0..1024 { let a = counter()?; let b = counter()?; clock_controls.push(elapsed_ticks(a, b)?); }
    let shapes: &[(usize, usize)] = if cfg.scope == Scope::Full { &SHAPES } else { &[(4096, 16)] };
    let mut cases = String::new(); let mut case_count = 0; let mut verified_frames = 0;
    for (name, source, artifact) in &prepared {
        let dll_bytes = fs::read(&artifact.dll).map_err(|e| e.to_string())?;
        for &(frames, batch) in shapes {
            let input = input(artifact, frames);
            let expected = preflight(artifact, &input, frames, batch, *name == "decay")?;
            verified_frames += expected.checked_frames;
            println!("{name} {} {frames} frames × {batch} callbacks: {} outputs/state horizon verified; CPU {:?}", artifact.backend.name(), expected.checked_frames, affinity.selected_cpu);
            if case_count != 0 { cases.push_str(",\n"); } case_count += 1;
            write!(cases, "{{\"workload\":{},\"backend\":{},\"llvm_opt\":3,\"frames\":{frames},\"callbacks_per_batch\":{batch},\"horizon_frames\":{},\"verified_output_frames_per_arm\":{},\"decay_all_horizon_values_normal\":{},\"source_fnv1a64\":{},\"input_fnv1a64\":{},\"dll\":{},\"dll_fnv1a64\":{},\"expected_final_state_bits\":[",
                quoted(name), quoted(artifact.backend.name()), frames * batch, expected.checked_frames, if *name == "decay" { "true" } else { "null" }, quoted(&identity(source.as_bytes())),
                quoted(&identity(&input.iter().flat_map(|v| v.to_bits().to_le_bytes()).collect::<Vec<_>>())), quoted(&artifact.dll.display().to_string()), quoted(&identity(&dll_bytes))).unwrap();
            for (i, bits) in expected.state.iter().enumerate() { if i != 0 { cases.push(','); } cases.push_str(&quoted(&format!("0x{bits:08x}"))); }
            cases.push_str("],\"comparisons\":[");
            for (i, (a, b, label)) in [(ExecutionMode::Tick, ExecutionMode::Block, "tick-block"), (ExecutionMode::Tick, ExecutionMode::Tick, "tick-tick-control"), (ExecutionMode::Block, ExecutionMode::Block, "block-block-control")].into_iter().enumerate() {
                if i != 0 { cases.push(','); }
                cases.push_str(&comparison(artifact, &input, frames, batch, (a, b), label, &cfg, frequency, &affinity, &expected)?);
            }
            cases.push_str("]}");
        }
    }
    affinity.restore()?;
    let mut text = format!("{{\n\"schema\":1,\"method_revision\":2,\"experiment\":\"C004 batched checked callbacks\",\"started_unix_seconds\":{unix_seconds},\"compiler\":\"musicalqcompiler-{}\",\"language_revision\":{},\"rustc_version\":{},\"clang_version\":{},\"scope\":{},\"os\":{},\"arch\":{},\"processor_identifier\":{},\"logical_processors_env\":{},\"qpc_frequency_hz\":{frequency},\"timer\":\"raw QueryPerformanceCounter batch start/end; no overhead subtraction\",\"sample_rate_hz\":48000,\"numerical_policy\":\"strict-f32-ftz-daz-0x9fc0\",\"pairs_per_round\":{},\"rounds\":{},\"warmup_pairs_per_round\":{},\"reset_policy\":\"one state reset outside clock immediately before each arm's continuous batch; default parameters unchanged\",\"events_per_callback\":0,\"percentiles\":\"median averages middle two; p95/p99 nearest rank; derived values are batch averages, not individual callback tails\",\"thread_priority\":\"unchanged\",\"power_policy\":\"unchanged\",\"affinity\":{},\"empty_clock_ticks_summary\":{},\"empty_clock_ticks\":[",
        env!("CARGO_PKG_VERSION"), quoted(LANGUAGE_REVISION), quoted(&rustc), quoted(&clang), quoted(if cfg.scope == Scope::Full { "full" } else { "native-order" }), quoted(std::env::consts::OS), quoted(std::env::consts::ARCH),
        quoted(&std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unavailable".into())), quoted(&std::env::var("NUMBER_OF_PROCESSORS").unwrap_or_else(|_| "unavailable".into())),
        cfg.pairs, cfg.rounds, cfg.warmup, affinity.json(), summary(clock_controls.iter().map(|value| *value as f64).collect()));
    for (i, value) in clock_controls.iter().enumerate() { if i != 0 { text.push(','); } write!(text, "{value}").unwrap(); }
    write!(text, "],\"identity_hash\":\"FNV-1a-64 noncryptographic; no cryptographic identity claimed\",\"cases\":[\n{cases}\n],\"case_count\":{case_count},\"verified_output_frames_per_arm_total\":{verified_frames},\"run_elapsed_seconds\":{:.6}}}\n", started.elapsed().as_secs_f64()).unwrap();
    let result = cfg.directory.join("results.json"); fs::write(&result, text).map_err(|e| e.to_string())?;
    println!("Saved raw batch timing: {}; wall {:.3} s; thread affinity restored/unchanged", result.display(), started.elapsed().as_secs_f64());
    Ok(())
}

fn main() { if let Err(error) = run() { eprintln!("C004 benchmark rejected: {error}"); std::process::exit(1); } }
