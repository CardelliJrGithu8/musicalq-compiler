use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile, host::{ExecutionMode, Instance}, module, plan::{Arithmetic, Instruction, Plan}, reference::Evaluator, Result, LANGUAGE_REVISION};
use std::{ffi::{c_void, OsString}, fmt::Write, fs, hint::black_box, os::windows::ffi::{OsStrExt, OsStringExt}, path::{Path, PathBuf}, process::Command, time::{Instant, SystemTime, UNIX_EPOCH}};

const RATE: f32 = 48000.0;
const ROUNDS: usize = 2;
const PAIRS: usize = 32;
const WARMUP: usize = 16;
const SHAPES: [(ExecutionMode, usize, usize); 3] = [(ExecutionMode::Block, 127, 128), (ExecutionMode::Block, 4096, 16), (ExecutionMode::Tick, 4096, 16)];
const BACKENDS: [Backend; 3] = [Backend::Native, Backend::NativeAllocated, Backend::Llvm];
const SOURCES: [(&str, &str); 5] = [("gain", include_str!("gain.aud")), ("decay", include_str!("decay.aud")), ("recurrence", include_str!("recurrence.aud")), ("pressure", include_str!("pressure.aud")), ("held-out", include_str!("../docs/development/C005/held-out.aud"))];
const COMPARISONS: [(&str, usize, usize); 5] = [("scratch-allocated", 0, 1), ("scratch-llvm", 0, 2), ("scratch-control", 0, 0), ("allocated-control", 1, 1), ("llvm-control", 2, 2)];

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
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetModuleFileNameW(module: *mut c_void, path: *mut u16, size: u32) -> u32;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

struct Config { reverse: bool, cpu: Option<u32>, directory: PathBuf }
struct AffinityGuard { thread: *mut c_void, original: Option<usize>, selected_cpu: u32, selected_mask: usize, original_record: usize, restored_mask: Option<usize>, process_mask: usize, system_mask: usize }
struct Symbols { module: *mut c_void, dll: PathBuf, tick: usize, process: usize, query: usize }
struct Prepared { name: &'static str, source: &'static str, source_path: PathBuf, descriptor_path: PathBuf, descriptor_identity: String, artifacts: Vec<Option<Artifact>>, symbols: Vec<Option<Symbols>>, instances: Vec<Vec<Option<Instance>>> }
struct Measurement { start_tick: i64, end_tick: i64, ticks: u64, start_cpu: u32, end_cpu: u32 }
struct Arm { backend: usize, slot: usize, context: usize, parameters: usize, input: usize, input_slice: usize, output: usize, measurement: Measurement }
struct Sample { sequence: usize, round: usize, pair: usize, first_a: bool, comparison_order_index: usize, a: Arm, b: Arm }
struct Preflight { output: Vec<f32>, states: Vec<Vec<u32>>, frames: usize, calls: usize }

fn windows_error(operation: &str) -> String { format!("{operation}: Windows error {}", unsafe { GetLastError() }) }
fn mode_name(mode: ExecutionMode) -> &'static str { if mode == ExecutionMode::Tick { "tick" } else { "block" } }
fn pointer(value: usize) -> String { format!("0x{value:016x}") }
fn alignment(value: usize) -> String { format!("{{\"mod16\":{},\"mod64\":{},\"mod4096\":{}}}", value % 16, value % 64, value % 4096) }

fn quoted(value: &str) -> String {
    let mut text = String::from("\"");
    for ch in value.chars() {
        match ch { '"' => text.push_str("\\\""), '\\' => text.push_str("\\\\"), '\n' => text.push_str("\\n"), '\r' => text.push_str("\\r"), '\t' => text.push_str("\\t"),
            ch if ch < ' ' => write!(text, "\\u{:04x}", ch as u32).unwrap(), _ => text.push(ch) }
    }
    text.push('"'); text
}

fn identity(bytes: &[u8]) -> String { format!("{:016x}", bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100000001b3))) }
fn sample_bytes(values: &[f32]) -> Vec<u8> { values.iter().flat_map(|value| value.to_bits().to_le_bytes()).collect() }
fn bit_json(values: &[u32]) -> String { format!("[{}]", values.iter().map(|bits| quoted(&format!("0x{bits:08x}"))).collect::<Vec<_>>().join(",")) }
fn checked_wall(started: Instant) -> Result<()> { if started.elapsed().as_secs_f64() > 300.0 { Err("declared 300-second run wall bound exceeded".into()) } else { Ok(()) } }

fn config() -> Result<Config> {
    let mut cfg = Config { reverse: false, cpu: None, directory: Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C006/forward-1") };
    let mut args = std::env::args().skip(1);
    let mut seen = std::collections::HashSet::new();
    while let Some(flag) = args.next() {
        if !seen.insert(flag.clone()) { return Err(format!("duplicate flag {flag}")); }
        let value = args.next().ok_or_else(|| format!("missing value after {flag}"))?;
        match flag.as_str() {
            "--layout" => cfg.reverse = match value.as_str() { "forward" => false, "reverse" => true, _ => return Err("--layout forward|reverse".into()) },
            "--cpu" => cfg.cpu = Some(value.parse().map_err(|_| "invalid --cpu")?),
            "--out" => cfg.directory = PathBuf::from(value),
            _ => return Err(format!("unknown flag {flag}; only --layout, --cpu and --out are allowed")),
        }
    }
    Ok(cfg)
}

impl AffinityGuard {
    fn prepare(cfg: &Config) -> Result<Self> {
        if unsafe { GetActiveProcessorGroupCount() } != 1 { return Err("C006 requires exactly one active processor group".into()); }
        let mut process_mask = 0usize; let mut system_mask = 0usize;
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process_mask, &mut system_mask) } == 0 { return Err(windows_error("GetProcessAffinityMask")); }
        if process_mask == 0 || process_mask & !system_mask != 0 { return Err("invalid process/system affinity masks".into()); }
        let selected_cpu = cfg.cpu.unwrap_or_else(|| unsafe { GetCurrentProcessorNumber() });
        if selected_cpu >= usize::BITS || process_mask & (1usize << selected_cpu) == 0 { return Err("selected CPU is outside the process's allowed mask".into()); }
        let thread = unsafe { GetCurrentThread() }; let selected_mask = 1usize << selected_cpu;
        let original = unsafe { SetThreadAffinityMask(thread, selected_mask) };
        if original == 0 { return Err(windows_error("SetThreadAffinityMask(pin)")); }
        let guard = Self { thread, original: Some(original), selected_cpu, selected_mask, original_record: original, restored_mask: None, process_mask, system_mask };
        std::thread::yield_now(); guard.check_cpu(unsafe { GetCurrentProcessorNumber() })?;
        Ok(guard)
    }
    fn check_cpu(&self, actual: u32) -> Result<()> { if actual != self.selected_cpu { Err("pinned benchmark thread ran on a different CPU".into()) } else { Ok(()) } }
    fn restore(&mut self) -> Result<()> {
        if let Some(original) = self.original {
            let previous = unsafe { SetThreadAffinityMask(self.thread, original) };
            if previous == 0 { return Err(windows_error("SetThreadAffinityMask(restore)")); }
            let readback = unsafe { SetThreadAffinityMask(self.thread, original) };
            if readback == 0 { return Err(windows_error("SetThreadAffinityMask(restore readback)")); }
            if previous != self.selected_mask || readback != original { return Err("thread affinity changed unexpectedly or restore readback failed".into()); }
            self.restored_mask = Some(readback); self.original = None;
        }
        Ok(())
    }
    fn json(&self) -> String {
        format!("{{\"policy\":\"pinned benchmark thread only\",\"active_processor_groups\":1,\"selected_group\":0,\"selected_processor\":{},\"selected_thread_mask\":{},\"original_thread_mask\":{},\"restored_thread_mask_readback\":{},\"process_mask\":{},\"system_mask\":{},\"restore_status\":\"restored and checked\"}}",
            self.selected_cpu, quoted(&pointer(self.selected_mask)), quoted(&pointer(self.original_record)),
            self.restored_mask.map_or_else(|| "null".into(), |mask| quoted(&pointer(mask))), quoted(&pointer(self.process_mask)), quoted(&pointer(self.system_mask)))
    }
}
impl Drop for AffinityGuard { fn drop(&mut self) { if let Some(original) = self.original { unsafe { SetThreadAffinityMask(self.thread, original); } } } }

impl Symbols {
    fn load(dll: &Path) -> Result<Self> {
        let dll = fs::canonicalize(dll).map_err(|error| error.to_string())?;
        let wide = dll.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() { return Err(windows_error("LoadLibraryW(address inspection)")); }
        let mut owned = Self { module, dll, tick: 0, process: 0, query: 0 };
        let mut loaded_path = vec![0u16; 32768];
        let length = unsafe { GetModuleFileNameW(module, loaded_path.as_mut_ptr(), loaded_path.len() as u32) } as usize;
        if length == 0 || length >= loaded_path.len() { return Err(windows_error("GetModuleFileNameW(address inspection)")); }
        let actual = fs::canonicalize(PathBuf::from(OsString::from_wide(&loaded_path[..length]))).map_err(|error| error.to_string())?;
        if actual != owned.dll { return Err("loaded module canonical path differs from the exact requested artifact".into()); }
        for (name, destination) in [(b"mq_tick_v1\0".as_slice(), &mut owned.tick), (b"mq_process_v1\0".as_slice(), &mut owned.process), (b"mq_query_v1\0".as_slice(), &mut owned.query)] {
            let value = unsafe { GetProcAddress(module, name.as_ptr().cast()) } as usize;
            if value == 0 || value.checked_sub(module as usize).is_none() { return Err("missing or invalid module export for address inspection".into()); }
            *destination = value;
        }
        Ok(owned)
    }
    fn entry(&self, mode: ExecutionMode) -> usize { if mode == ExecutionMode::Tick { self.tick } else { self.process } }
    fn rva(&self, address: usize) -> usize { address - self.module as usize }
}
impl Drop for Symbols { fn drop(&mut self) { unsafe { FreeLibrary(self.module); } } }

impl Prepared {
    fn new(name: &'static str, source: &'static str, directory: &Path, plan: &Plan) -> Result<Self> {
        let source_path = directory.join(format!("{name}.aud")); let descriptor_path = directory.join("plan.descriptor.bin");
        let descriptor = module::descriptor(plan)?;
        fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        fs::write(&source_path, source).map_err(|error| error.to_string())?;
        fs::write(&descriptor_path, &descriptor).map_err(|error| error.to_string())?;
        Ok(Self { name, source, source_path: fs::canonicalize(source_path).map_err(|error| error.to_string())?,
            descriptor_path: fs::canonicalize(descriptor_path).map_err(|error| error.to_string())?, descriptor_identity: identity(&descriptor),
            artifacts: (0..3).map(|_| None).collect(), symbols: (0..3).map(|_| None).collect(),
            instances: (0..3).map(|_| (0..2).map(|_| None).collect()).collect() })
    }
    fn instance_mut(&mut self, backend: usize, slot: usize) -> &mut Instance { self.instances[backend][slot].as_mut().unwrap() }
    fn symbols(&self, backend: usize) -> &Symbols { self.symbols[backend].as_ref().unwrap() }
    fn plan(&self) -> &Plan { &self.artifacts[0].as_ref().unwrap().plan }
}

fn counter() -> Result<i64> {
    let mut value = 0;
    if unsafe { QueryPerformanceCounter(&mut value) } == 0 { return Err(windows_error("QueryPerformanceCounter")); }
    Ok(value)
}
fn elapsed_ticks(start: i64, end: i64) -> Result<u64> { u64::try_from(end.checked_sub(start).ok_or("QPC difference overflow")?).map_err(|_| "QPC went backwards".into()) }
fn clock_sample(affinity: &AffinityGuard) -> Result<Measurement> {
    let start_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(start_cpu)?;
    let start_tick = counter()?; let end_tick = counter()?;
    let end_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(end_cpu)?;
    Ok(Measurement { start_tick, end_tick, ticks: elapsed_ticks(start_tick, end_tick)?, start_cpu, end_cpu })
}
fn measurement_json(value: &Measurement) -> String { format!("{{\"start_tick\":{},\"end_tick\":{},\"batch_ticks\":{},\"start_cpu\":{},\"end_cpu\":{}}}", value.start_tick, value.end_tick, value.ticks, value.start_cpu, value.end_cpu) }
fn version(executable: &Path) -> Result<String> {
    let result = Command::new(executable).arg("--version").output().map_err(|error| error.to_string())?;
    if !result.status.success() { return Err(format!("version query failed: {}", executable.display())); }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}
fn summary(mut values: Vec<f64>) -> String {
    if values.is_empty() { return "null".into(); }
    values.sort_by(f64::total_cmp); let n = values.len();
    let median = if n % 2 == 0 { (values[n / 2 - 1] + values[n / 2]) / 2.0 } else { values[n / 2] };
    let percentile = |p: usize| values[(n * p).div_ceil(100).saturating_sub(1)];
    format!("{{\"count\":{n},\"median\":{median:.6},\"p95\":{:.6},\"p99\":{:.6},\"max\":{:.6}}}", percentile(95), percentile(99), values[n - 1])
}

fn input(has_input: bool, frames: usize) -> Vec<f32> {
    if !has_input { return Vec::new(); }
    let mut seed = 0x839e_5731u32;
    (0..frames).map(|_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let value = ((seed >> 8) as f32 / 16777216.0) * 2.0 - 1.0;
        if value == 0.0 { 1.0 / 16777216.0 } else { value }
    }).collect()
}

fn reference_horizon(plan: &Plan, input: &[f32], frames: usize, calls: usize, decay: bool) -> Result<Preflight> {
    if decay && (plan.values.len() != 3 || plan.state_initial.len() != 1 || plan.parameter_initial.len() != 1
        || !matches!(plan.values[0].instruction, Instruction::State(0))
        || !matches!(plan.values[1].instruction, Instruction::Parameter(0))
        || !matches!(plan.values[2].instruction, Instruction::Binary(Arithmetic::Mul, 0, 1))
        || plan.output != 0 || plan.writes != [(0, 2)]) {
        return Err("decay's declared three-value normality witness changed".into());
    }
    if input.iter().any(|value| !value.is_finite() || *value == 0.0) { return Err("declared input must be finite and nonzero".into()); }
    if plan.state_initial.iter().chain(&plan.parameter_initial).any(|bits| !f32::from_bits(*bits).is_finite()) { return Err("nonfinite initial state/parameter".into()); }
    if decay && plan.state_initial.iter().chain(&plan.parameter_initial).any(|bits| !f32::from_bits(*bits).is_normal()) { return Err("decay has a nonnormal initial value".into()); }
    let mut model = Evaluator::new(plan);
    let mut output = Vec::with_capacity(frames * calls); let mut states = Vec::with_capacity(calls);
    for _ in 0..calls {
        for frame in 0..frames {
            let value = model.tick(plan, if plan.has_input { input[frame] } else { 0.0 }, RATE);
            if !value.is_finite() || model.state().iter().any(|state| !state.is_finite()) { return Err("reference output/state became nonfinite within the full horizon".into()); }
            if decay && (!value.is_normal() || model.state().iter().any(|state| !state.is_normal())) { return Err("a decay Plan value became nonnormal within the full horizon".into()); }
            output.push(value);
        }
        states.push(model.state().iter().map(|value| value.to_bits()).collect());
    }
    Ok(Preflight { output, states, frames, calls })
}

fn check_callback(instance: &Instance, output: &[f32], expected: &Preflight, callback: usize, decay: bool) -> Result<()> {
    let reference = &expected.output[callback * expected.frames..(callback + 1) * expected.frames];
    let state = &expected.states[callback];
    if output.len() != reference.len() || instance.state().len() != state.len()
        || output.iter().zip(reference).any(|(a, b)| !a.is_finite() || a.to_bits() != b.to_bits())
        || instance.state().iter().zip(state).any(|(a, b)| !f32::from_bits(*a).is_finite() || a != b) {
        return Err(format!("full-horizon output/state mismatch at callback {callback}"));
    }
    if decay && (output.iter().any(|value| !value.is_normal()) || instance.state().iter().any(|bits| !f32::from_bits(*bits).is_normal())) { return Err("generated decay output/state became nonnormal".into()); }
    Ok(())
}

fn preflight(prepared: &mut Prepared, input: &[f32], output: &mut [f32], expected: &Preflight, started: Instant) -> Result<()> {
    let decay = prepared.name == "decay";
    for backend in 0..3 {
        for slot in 0..2 {
            for mode in [ExecutionMode::Tick, ExecutionMode::Block] {
                checked_wall(started)?;
                let instance = prepared.instance_mut(backend, slot);
                instance.set_execution_mode(mode); instance.reset();
                for callback in 0..expected.calls {
                    instance.process(input, &mut *output).map_err(|error| error.to_string())?;
                    check_callback(instance, output, expected, callback, decay)?;
                }
            }
        }
    }
    Ok(())
}

fn untimed_arm(instance: &mut Instance, input: &[f32], output: &mut [f32], expected: &Preflight, decay: bool) -> Result<()> {
    instance.reset();
    for _ in 0..expected.calls { instance.process(input, &mut *output).map_err(|error| error.to_string())?; }
    check_callback(instance, output, expected, expected.calls - 1, decay)
}

fn timed_arm(instance: &mut Instance, backend: usize, slot: usize, has_input: bool, input: &[f32], output: &mut [f32], expected: &Preflight, decay: bool, affinity: &AffinityGuard) -> Result<Arm> {
    instance.reset();
    let context = instance.state().as_ptr() as usize; let parameters = instance.parameters().as_ptr() as usize;
    let input_slice = input.as_ptr() as usize; let input_pointer = if has_input { input_slice } else { 0 }; let output_pointer = output.as_ptr() as usize;
    let start_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(start_cpu)?;
    let start_tick = counter()?;
    for _ in 0..expected.calls { instance.process(black_box(input), black_box(&mut *output)).map_err(|error| error.to_string())?; }
    let end_tick = counter()?;
    let end_cpu = unsafe { GetCurrentProcessorNumber() }; affinity.check_cpu(end_cpu)?;
    let ticks = elapsed_ticks(start_tick, end_tick)?;
    check_callback(instance, output, expected, expected.calls - 1, decay)?;
    black_box((&*output, instance.state()));
    Ok(Arm { backend, slot, context, parameters, input: input_pointer, input_slice, output: output_pointer,
        measurement: Measurement { start_tick, end_tick, ticks, start_cpu, end_cpu } })
}

fn arm_json(arm: &Arm, prepared: &Prepared, mode: ExecutionMode) -> String {
    let symbols = prepared.symbols(arm.backend);
    format!("{{\"backend\":{},\"context_slot\":{},\"context_pointer\":{},\"parameters_pointer\":{},\"module_base\":{},\"tick_pointer\":{},\"process_pointer\":{},\"query_pointer\":{},\"entry_pointer\":{},\"entry_rva\":{},\"input_pointer\":{},\"input_slice_pointer\":{},\"output_pointer\":{},\"start_tick\":{},\"end_tick\":{},\"batch_ticks\":{},\"start_cpu\":{},\"end_cpu\":{}}}",
        quoted(BACKENDS[arm.backend].name()), arm.slot, quoted(&pointer(arm.context)), quoted(&pointer(arm.parameters)), quoted(&pointer(symbols.module as usize)),
        quoted(&pointer(symbols.tick)), quoted(&pointer(symbols.process)), quoted(&pointer(symbols.query)), quoted(&pointer(symbols.entry(mode))), quoted(&pointer(symbols.rva(symbols.entry(mode)))),
        quoted(&pointer(arm.input)), quoted(&pointer(arm.input_slice)), quoted(&pointer(arm.output)), arm.measurement.start_tick, arm.measurement.end_tick, arm.measurement.ticks, arm.measurement.start_cpu, arm.measurement.end_cpu)
}

fn comparison_json(index: usize, records: &[Sample], prepared: &Prepared, mode: ExecutionMode, calls: usize, frequency: i64) -> String {
    let (name, backend_a, backend_b) = COMPARISONS[index];
    let average_ns = |ticks: u64| ticks as f64 * 1.0e9 / frequency as f64 / calls as f64;
    let mut text = format!("{{\"name\":{},\"arm_a\":{},\"arm_b\":{},\"a_batch_ticks\":{},\"b_batch_ticks\":{},\"a_batch_average_callback_ns\":{},\"b_batch_average_callback_ns\":{},\"paired_b_over_a\":{},\"zero_a_batch_count\":{},\"zero_b_batch_count\":{},\"endpoint_cpu_changes\":{},\"samples\":[",
        quoted(name), quoted(BACKENDS[backend_a].name()), quoted(BACKENDS[backend_b].name()), summary(records.iter().map(|value| value.a.measurement.ticks as f64).collect()), summary(records.iter().map(|value| value.b.measurement.ticks as f64).collect()),
        summary(records.iter().map(|value| average_ns(value.a.measurement.ticks)).collect()), summary(records.iter().map(|value| average_ns(value.b.measurement.ticks)).collect()),
        summary(records.iter().filter(|value| value.a.measurement.ticks != 0).map(|value| value.b.measurement.ticks as f64 / value.a.measurement.ticks as f64).collect()),
        records.iter().filter(|value| value.a.measurement.ticks == 0).count(), records.iter().filter(|value| value.b.measurement.ticks == 0).count(),
        records.iter().map(|value| usize::from(value.a.measurement.start_cpu != value.a.measurement.end_cpu) + usize::from(value.b.measurement.start_cpu != value.b.measurement.end_cpu)).sum::<usize>());
    for (i, value) in records.iter().enumerate() {
        if i != 0 { text.push(','); }
        write!(text, "{{\"sequence\":{},\"round\":{},\"pair\":{},\"first\":\"{}\",\"comparison_order_index\":{},\"a\":{},\"b\":{}}}", value.sequence, value.round, value.pair, if value.first_a { "a" } else { "b" }, value.comparison_order_index,
            arm_json(&value.a, prepared, mode), arm_json(&value.b, prepared, mode)).unwrap();
    }
    text.push_str("]}"); text
}

fn measure_case(prepared: &mut Prepared, input: &[f32], output: &mut [f32], expected: &Preflight, mode: ExecutionMode, frequency: i64, affinity: &AffinityGuard, started: Instant, sequence: &mut usize, directory: &Path) -> Result<String> {
    let mut records = (0..5).map(|_| Vec::with_capacity(ROUNDS * PAIRS)).collect::<Vec<Vec<Sample>>>();
    let decay = prepared.name == "decay"; let has_input = prepared.plan().has_input;
    for backend in 0..3 { for slot in 0..2 { prepared.instance_mut(backend, slot).set_execution_mode(mode); } }
    let outcome = (|| -> Result<()> {
        for round in 0..ROUNDS {
            let slot_a = round; let slot_b = 1 - round;
            for comparison_order_index in 0..5 {
                let comparison_index = if round % 2 == 0 { comparison_order_index } else { 4 - comparison_order_index };
                let (_, backend_a, backend_b) = COMPARISONS[comparison_index];
                for pair in 0..WARMUP {
                    checked_wall(started)?;
                    if (pair + round) % 2 == 0 {
                        untimed_arm(prepared.instance_mut(backend_a, slot_a), input, &mut *output, expected, decay)?;
                        untimed_arm(prepared.instance_mut(backend_b, slot_b), input, &mut *output, expected, decay)?;
                    } else {
                        untimed_arm(prepared.instance_mut(backend_b, slot_b), input, &mut *output, expected, decay)?;
                        untimed_arm(prepared.instance_mut(backend_a, slot_a), input, &mut *output, expected, decay)?;
                    }
                }
                for pair in 0..PAIRS {
                    checked_wall(started)?;
                    let first_a = (pair + round) % 2 == 0;
                    let (a, b) = if first_a {
                        (timed_arm(prepared.instance_mut(backend_a, slot_a), backend_a, slot_a, has_input, input, &mut *output, expected, decay, affinity)?,
                         timed_arm(prepared.instance_mut(backend_b, slot_b), backend_b, slot_b, has_input, input, &mut *output, expected, decay, affinity)?)
                    } else {
                        let b = timed_arm(prepared.instance_mut(backend_b, slot_b), backend_b, slot_b, has_input, input, &mut *output, expected, decay, affinity)?;
                        (timed_arm(prepared.instance_mut(backend_a, slot_a), backend_a, slot_a, has_input, input, &mut *output, expected, decay, affinity)?, b)
                    };
                    records[comparison_index].push(Sample { sequence: *sequence, round, pair, first_a, comparison_order_index, a, b }); *sequence += 1;
                }
            }
        }
        Ok(())
    })();
    let comparisons = records.iter().enumerate().map(|(index, samples)| comparison_json(index, samples, prepared, mode, expected.calls, frequency)).collect::<Vec<_>>().join(",");
    let attempt = format!("{{\"complete\":{},\"error\":{},\"comparisons\":[{comparisons}]}}\n", outcome.is_ok(), outcome.as_ref().err().map_or_else(|| "null".into(), |error| quoted(error)));
    fs::write(directory.join("pair-record.json"), attempt).map_err(|error| error.to_string())?;
    outcome?;
    Ok(comparisons)
}

fn construct(cfg: &Config, started: Instant) -> Result<(Vec<Prepared>, String)> {
    let mut prepared = (0..5).map(|_| None).collect::<Vec<Option<Prepared>>>();
    let mut order = (0..5).collect::<Vec<_>>(); if cfg.reverse { order.reverse(); }
    let mut construction = Vec::with_capacity(30); let mut construction_index = 0;
    for workload in order {
        checked_wall(started)?;
        let (name, source) = SOURCES[workload]; let plan = compile(source, None)?;
        let directory = cfg.directory.join(name);
        let mut item = Prepared::new(name, source, &directory, &plan)?;
        let mut backends = (0..3).collect::<Vec<_>>(); if cfg.reverse { backends.reverse(); }
        for backend in backends {
            checked_wall(started)?;
            let artifact = artifact::build(&plan, BACKENDS[backend], &directory.join(BACKENDS[backend].name()), 3)?;
            let symbols = Symbols::load(&artifact.dll)?;
            let mut slots = (0..2).collect::<Vec<_>>(); if cfg.reverse { slots.reverse(); }
            for slot in slots {
                let instance = unsafe { Instance::load_prepared(&artifact.dll, &artifact.plan, RATE, 4096)? };
                construction.push(format!("{{\"construction_index\":{construction_index},\"workload\":{},\"backend\":{},\"slot\":{slot},\"dll\":{},\"module_base\":{},\"context_pointer\":{},\"parameters_pointer\":{},\"tick_pointer\":{},\"process_pointer\":{},\"query_pointer\":{}}}",
                    quoted(name), quoted(BACKENDS[backend].name()), quoted(&symbols.dll.display().to_string()), quoted(&pointer(symbols.module as usize)),
                    quoted(&pointer(instance.state().as_ptr() as usize)), quoted(&pointer(instance.parameters().as_ptr() as usize)), quoted(&pointer(symbols.tick)), quoted(&pointer(symbols.process)), quoted(&pointer(symbols.query))));
                construction_index += 1; item.instances[backend][slot] = Some(instance);
            }
            item.artifacts[backend] = Some(artifact); item.symbols[backend] = Some(symbols);
        }
        prepared[workload] = Some(item);
    }
    Ok((prepared.into_iter().map(Option::unwrap).collect(), construction.join(",")))
}

fn modules_json(prepared: &Prepared) -> Result<String> {
    let expected_descriptor = module::descriptor(prepared.plan())?;
    let mut modules = Vec::with_capacity(3);
    for (backend, strategy) in BACKENDS.iter().enumerate() {
        let symbols = prepared.symbols(backend); let artifact = prepared.artifacts[backend].as_ref().unwrap();
        let dll_bytes = fs::read(&artifact.dll).map_err(|error| error.to_string())?;
        let descriptor = fs::read(artifact.dll.with_extension("descriptor.bin")).map_err(|error| error.to_string())?;
        if descriptor != expected_descriptor { return Err("backend artifacts do not share the exact Plan descriptor".into()); }
        let contexts = (0..2).map(|slot| {
            let instance = prepared.instances[backend][slot].as_ref().unwrap();
            let context = instance.state().as_ptr() as usize; let parameters = instance.parameters().as_ptr() as usize;
            format!("{{\"slot\":{slot},\"context_pointer\":{},\"parameters_pointer\":{},\"context_alignment\":{},\"parameters_alignment\":{}}}", quoted(&pointer(context)), quoted(&pointer(parameters)), alignment(context), alignment(parameters))
        }).collect::<Vec<_>>().join(",");
        modules.push(format!("{{\"backend\":{},\"dll\":{},\"dll_fnv1a64\":{},\"descriptor_fnv1a64\":{},\"module_base\":{},\"tick_pointer\":{},\"tick_rva\":{},\"process_pointer\":{},\"process_rva\":{},\"query_pointer\":{},\"query_rva\":{},\"module_alignment\":{},\"tick_alignment\":{},\"process_alignment\":{},\"query_alignment\":{},\"context_words\":{},\"state_words\":{},\"parameter_words\":{},\"contexts\":[{contexts}]}}",
            quoted(strategy.name()), quoted(&symbols.dll.display().to_string()), quoted(&identity(&dll_bytes)), quoted(&identity(&descriptor)), quoted(&pointer(symbols.module as usize)),
            quoted(&pointer(symbols.tick)), quoted(&pointer(symbols.rva(symbols.tick))), quoted(&pointer(symbols.process)), quoted(&pointer(symbols.rva(symbols.process))), quoted(&pointer(symbols.query)), quoted(&pointer(symbols.rva(symbols.query))),
            alignment(symbols.module as usize), alignment(symbols.tick), alignment(symbols.process), alignment(symbols.query), prepared.plan().context_words(), prepared.plan().state_initial.len(), prepared.plan().parameter_initial.len()));
    }
    Ok(modules.join(","))
}

fn run() -> Result<()> {
    let cfg = config()?;
    if cfg.directory.try_exists().map_err(|error| error.to_string())? { return Err("run directory already exists; preserve completed or failed attempts and use a fresh declared --out".into()); }
    fs::create_dir_all(&cfg.directory).map_err(|error| error.to_string())?;
    let started = Instant::now();
    let unix_seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_secs();
    let rustc = version(Path::new("rustc"))?; let clang = version(&artifact::tool("clang"))?;
    let mut frequency = 0i64;
    if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 { return Err(windows_error("QueryPerformanceFrequency")); }
    if frequency <= 0 { return Err("invalid QPC frequency".into()); }
    let (mut prepared, construction) = construct(&cfg, started)?;
    let mut affinity = AffinityGuard::prepare(&cfg)?;
    let mut clock_controls = Vec::with_capacity(1024);
    for _ in 0..1024 { clock_controls.push(clock_sample(&affinity)?); }
    let mut cases = Vec::with_capacity(15); let mut verified_frames = 0usize; let mut timed_frames = 0usize; let mut warmup_frames = 0usize; let mut sequence = 0usize;
    for item in &mut prepared {
        for (mode, frames, calls) in SHAPES {
            checked_wall(started)?;
            let case_id = format!("{}-{}-{frames}", item.name, mode_name(mode));
            let directory = cfg.directory.join("cases").join(&case_id); fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
            let has_input = item.plan().has_input; let input = input(has_input, frames); let mut output = vec![0.0; frames];
            let input_slice_pointer = input.as_ptr() as usize; let input_pointer = if has_input { input_slice_pointer } else { 0 }; let output_pointer = output.as_ptr() as usize;
            let input_bytes = sample_bytes(&input); let input_path = directory.join("input.bin"); fs::write(&input_path, &input_bytes).map_err(|error| error.to_string())?;
            let expected = reference_horizon(item.plan(), &input, frames, calls, item.name == "decay")?;
            let reference_output_path = directory.join("reference-output.bin"); let reference_states_path = directory.join("reference-states.json");
            fs::write(&reference_output_path, sample_bytes(&expected.output)).map_err(|error| error.to_string())?;
            fs::write(&reference_states_path, format!("[{}]\n", expected.states.iter().map(|state| bit_json(state)).collect::<Vec<_>>().join(","))).map_err(|error| error.to_string())?;
            preflight(item, &input, &mut output, &expected, started)?;
            println!("{case_id}: {} outputs per path, 12 backend/mode/context paths verified; CPU {}", frames * calls, affinity.selected_cpu);
            let modules = modules_json(item)?;
            let comparisons = measure_case(item, &input, &mut output, &expected, mode, frequency, &affinity, started, &mut sequence, &directory)?;
            verified_frames += 12 * frames * calls; timed_frames += 2 * ROUNDS * PAIRS * COMPARISONS.len() * frames * calls; warmup_frames += 2 * ROUNDS * WARMUP * COMPARISONS.len() * frames * calls;
            let last_output = &expected.output[(calls - 1) * frames..];
            let text = format!("{{\"case_id\":{},\"workload\":{},\"kernel\":{},\"frames\":{frames},\"callbacks_per_batch\":{calls},\"horizon_frames\":{},\"has_input\":{has_input},\"source_path\":{},\"source_fnv1a64\":{},\"plan_descriptor_path\":{},\"plan_descriptor_fnv1a64\":{},\"input_path\":{},\"input_fnv1a64\":{},\"input_pointer\":{},\"input_slice_pointer\":{},\"output_pointer\":{},\"input_alignment\":{},\"output_alignment\":{},\"verified_output_frames_per_path\":{},\"preflight_paths\":12,\"preflight_modes\":[\"tick\",\"block\"],\"preflight_context_slots\":[0,1],\"all_horizon_outputs_states_finite\":true,\"decay_all_horizon_values_normal\":{},\"expected_final_state_bits\":{},\"expected_last_output_fnv1a64\":{},\"reference_output_path\":{},\"reference_states_path\":{},\"backend_modules\":[{modules}],\"comparisons\":[{comparisons}]}}",
                quoted(&case_id), quoted(item.name), quoted(mode_name(mode)), frames * calls, quoted(&item.source_path.display().to_string()), quoted(&identity(item.source.as_bytes())), quoted(&item.descriptor_path.display().to_string()), quoted(&item.descriptor_identity),
                quoted(&fs::canonicalize(input_path).map_err(|error| error.to_string())?.display().to_string()), quoted(&identity(&input_bytes)), quoted(&pointer(input_pointer)), quoted(&pointer(input_slice_pointer)), quoted(&pointer(output_pointer)), alignment(input_pointer), alignment(output_pointer), frames * calls,
                if item.name == "decay" { "true" } else { "null" }, bit_json(&expected.states[calls - 1]), quoted(&identity(&sample_bytes(last_output))),
                quoted(&fs::canonicalize(reference_output_path).map_err(|error| error.to_string())?.display().to_string()), quoted(&fs::canonicalize(reference_states_path).map_err(|error| error.to_string())?.display().to_string()));
            fs::write(directory.join("case.json"), &text).map_err(|error| error.to_string())?; cases.push(text);
        }
    }
    if cases.len() != 15 || sequence != 4800 || timed_frames != 471_449_600 || warmup_frames != 235_724_800 { return Err("declared case/pair/frame budget invariant failed".into()); }
    checked_wall(started)?; affinity.restore()?;
    let empty_ticks = clock_controls.iter().map(|value| value.ticks.to_string()).collect::<Vec<_>>().join(",");
    let empty_samples = clock_controls.iter().map(measurement_json).collect::<Vec<_>>().join(",");
    let text = format!("{{\n\"schema\":1,\"method_revision\":1,\"experiment\":\"C006 allocation under matched controls\",\"layout\":{},\"started_unix_seconds\":{unix_seconds},\"compiler\":\"musicalqcompiler-{}\",\"language_revision\":{},\"rustc_version\":{},\"clang_version\":{},\"os\":{},\"arch\":{},\"processor_identifier\":{},\"logical_processors_env\":{},\"qpc_frequency_hz\":{frequency},\"timer\":\"raw QueryPerformanceCounter batch start/end; no overhead subtraction\",\"sample_rate_hz\":48000,\"numerical_policy\":\"strict-f32-ftz-daz-0x9fc0\",\"llvm_opt\":3,\"rounds\":2,\"pairs_per_round\":32,\"warmup_pairs_per_round\":16,\"events_per_callback\":0,\"reset_policy\":\"one state reset outside clock immediately before each continuous arm batch; original default parameters unchanged\",\"comparison_policy\":\"round then comparison then pair; comparison sequence reversed in round1; AB/BA parity round+pair; A slot=round, B slot=1-round\",\"buffer_policy\":\"one common input slice and one common output allocation per case for all preflight, warmup and measured arms\",\"preflight_policy\":\"immutable full Evaluator horizon then bitwise finite output and callback-state checks on all12 retained backend/mode/context paths\",\"held_out_scope\":\"extended default-parameter/no-event horizon is shared-Plan differential evidence; C005 independent event oracle is unchanged\",\"percentiles\":\"median averages middle two; p95/p99 nearest rank; derived values are batch averages, not individual callback tails\",\"thread_priority\":\"unchanged\",\"power_policy\":\"unchanged\",\"affinity\":{},\"empty_clock_ticks_summary\":{},\"empty_clock_ticks\":[{empty_ticks}],\"empty_clock_samples\":[{empty_samples}],\"construction_order\":[{construction}],\"identity_hash\":\"FNV-1a-64 noncryptographic; exact persisted bytes separately SHA256-bound by root\",\"cases\":[{}],\"case_count\":15,\"verified_output_frames_total\":{verified_frames},\"timed_source_frames_total\":{timed_frames},\"warmup_source_frames_total\":{warmup_frames},\"run_elapsed_seconds\":{:.6}}}\n",
        quoted(if cfg.reverse { "reverse" } else { "forward" }), env!("CARGO_PKG_VERSION"), quoted(LANGUAGE_REVISION), quoted(&rustc), quoted(&clang), quoted(std::env::consts::OS), quoted(std::env::consts::ARCH),
        quoted(&std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unavailable".into())), quoted(&std::env::var("NUMBER_OF_PROCESSORS").unwrap_or_else(|_| "unavailable".into())), affinity.json(), summary(clock_controls.iter().map(|value| value.ticks as f64).collect()), cases.join(",\n"), started.elapsed().as_secs_f64());
    checked_wall(started)?;
    fs::write(cfg.directory.join("results.json"), text).map_err(|error| error.to_string())?;
    checked_wall(started)?;
    println!("Saved C006 raw pairs: {}; wall {:.3} s; thread affinity restored and checked", cfg.directory.join("results.json").display(), started.elapsed().as_secs_f64());
    Ok(())
}

fn main() { if let Err(error) = run() { eprintln!("C006 benchmark rejected: {error}"); std::process::exit(1); } }
