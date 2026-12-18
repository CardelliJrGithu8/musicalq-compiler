// C023 measures checked host calls to retained C022 DLLs. It never builds audio code.
use musicalqcompiler::{compile, host::{Instance, ParameterEvent}, llvm::{self, IntervalDivisions, Literals, Options}, module, plan::{Plan, ScalarType}, reference::Evaluator, Result};
use std::{ffi::{c_void, OsString}, fmt::Write, fs, hint::black_box, os::windows::ffi::{OsStrExt, OsStringExt}, path::{Path, PathBuf}, time::{Instant, SystemTime, UNIX_EPOCH}};

const RATE: f32 = 48000.0;
const POLY_HORIZON: usize = 16384;
const GAIN_HORIZON: usize = 1048576;
const SHAPES: [(usize, usize); 6] = [(1, 1), (256, 1), (256, 8), (256, 64), (256, 256), (4096, 4096)];
const INPUT: [u32; 8] = [0xbf800000, 0xbf400000, 0xbf000000, 0xbe800000, 0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000];
const GAIN_HALF: [u32; 8] = [0xbf000000, 0xbec00000, 0xbe800000, 0xbe000000, 0x3e000000, 0x3e800000, 0x3ec00000, 0x3f000000];
const GAIN_THREE_QUARTERS: [u32; 8] = [0xbf400000, 0xbf100000, 0xbec00000, 0xbe400000, 0x3e400000, 0x3ec00000, 0x3f100000, 0x3f400000];
const COMPARISONS: [&str; 3] = ["candidate", "legacy-aa", "candidate-aa"];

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

struct Config { directory: PathBuf, run: usize, measure: bool }
struct Affinity { thread: *mut c_void, original: Option<usize>, original_record: usize, process: usize, system: usize, restored: Option<usize> }
struct Symbols { module: *mut c_void, dll: PathBuf, bytes: Vec<u8>, tick: usize, process: usize, query: usize }
struct Workload { name: &'static str, plan: Plan, initial: Vec<u32>, symbols: Vec<Symbols>, instances: Vec<Instance>, manifest: String }
struct Reference { output: Vec<u32>, states: Vec<u32>, parameters: Vec<u32> }
struct Case { workload: usize, frames: usize, horizon: usize, events: Vec<ParameterEvent>, input: Vec<f32>, output: Vec<f32>, reference: Reference, manifest: String }
struct Task { round: usize, case: usize, case_order: usize, comparison: usize, comparison_order: usize, pairs: Vec<usize> }
struct Measurement { start: i64, end: i64, ticks: u64, start_cpu: u32, end_cpu: u32 }

fn error(operation: &str) -> String { format!("{operation}: Windows error {}", unsafe { GetLastError() }) }
fn require(condition: bool, message: &str) -> Result<()> { if condition { Ok(()) } else { Err(message.into()) } }
fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() { match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), ch if ch < ' ' => write!(out, "\\u{:04x}", ch as u32).unwrap(), _ => out.push(ch) } }
    out.push('"'); out
}
fn object(fields: &[(&str, String)]) -> String { format!("{{{}}}", fields.iter().map(|(key, value)| format!("{}:{value}", quoted(key))).collect::<Vec<_>>().join(",")) }
fn array(values: &[String]) -> String { format!("[{}]", values.join(",")) }
fn words(values: &[u32]) -> Vec<u8> { values.iter().flat_map(|word| word.to_le_bytes()).collect() }
fn float_words(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn fingerprint(bytes: &[u8]) -> String { format!("{:016x}", bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100000001b3))) }
fn pointer(value: usize) -> String { quoted(&format!("0x{value:016x}")) }
fn save(path: &Path, bytes: &[u8]) -> Result<String> {
    fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(object(&[("path", quoted(&fs::canonicalize(path).map_err(|e| e.to_string())?.display().to_string())), ("fnv1a64", quoted(&fingerprint(bytes))), ("bytes", bytes.len().to_string())]))
}
fn config() -> Result<Config> {
    let mut directory = None; let mut run = None; let mut measure = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("missing value after {flag}"))?;
        match flag.as_str() {
            "--out" if directory.is_none() => directory = Some(PathBuf::from(value)),
            "--run-index" if run.is_none() => run = Some(value.parse::<usize>().map_err(|_| "invalid run index")?),
            "--phase" if measure.is_none() => measure = Some(match value.as_str() { "verify" => false, "measure" => true, _ => return Err("--phase verify|measure".into()) }),
            _ => return Err(format!("unknown or duplicate flag {flag}")),
        }
    }
    let cfg = Config { directory: directory.ok_or("--out is required")?, run: run.ok_or("--run-index is required")?, measure: measure.ok_or("--phase is required")? };
    require(cfg.run < 3, "run index must be 0, 1 or 2")?;
    require(!cfg.directory.try_exists().map_err(|e| e.to_string())?, "output directory exists; preserve attempts and declare a fresh --out")?;
    Ok(cfg)
}

impl Affinity {
    fn pin() -> Result<Self> {
        require(unsafe { GetActiveProcessorGroupCount() } == 1, "exactly one processor group is required")?;
        let (mut process, mut system) = (0, 0);
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } == 0 { return Err(error("GetProcessAffinityMask")); }
        require(process & 4 != 0 && process & !system == 0, "CPU2 is outside the process affinity mask")?;
        let thread = unsafe { GetCurrentThread() }; let original = unsafe { SetThreadAffinityMask(thread, 4) };
        if original == 0 { return Err(error("SetThreadAffinityMask(pin)")); }
        let guard = Self { thread, original: Some(original), original_record: original, process, system, restored: None };
        std::thread::yield_now(); guard.check()?; Ok(guard)
    }
    fn check(&self) -> Result<u32> { let cpu = unsafe { GetCurrentProcessorNumber() }; require(cpu == 2, "pinned thread ran outside CPU2")?; Ok(cpu) }
    fn restore(&mut self) -> Result<()> {
        let previous = unsafe { SetThreadAffinityMask(self.thread, self.original_record) };
        if previous == 0 { return Err(error("SetThreadAffinityMask(restore)")); }
        let readback = unsafe { SetThreadAffinityMask(self.thread, self.original_record) };
        require(previous == 4 && readback == self.original_record, "thread affinity restore/readback mismatch")?;
        self.restored = Some(readback); self.original = None; Ok(())
    }
    fn json(&self) -> String { object(&[("cpu", "2".into()), ("group", "0".into()), ("mask", pointer(4)), ("original_mask", pointer(self.original_record)), ("process_mask", pointer(self.process)), ("system_mask", pointer(self.system)), ("restored_mask", self.restored.map_or_else(|| "null".into(), pointer))]) }
}
impl Drop for Affinity { fn drop(&mut self) { if let Some(original) = self.original { unsafe { SetThreadAffinityMask(self.thread, original); } } } }

impl Symbols {
    fn load(path: &Path, expected: &[u8]) -> Result<Self> {
        let dll = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let bytes = fs::read(&dll).map_err(|e| e.to_string())?;
        let wide = dll.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() { return Err(error("LoadLibraryW")); }
        let mut owned = Self { module, dll, bytes, tick: 0, process: 0, query: 0 };
        let mut buffer = vec![0u16; 32768];
        let len = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
        require(len > 0 && len < buffer.len(), "loaded module path unavailable or truncated")?;
        let actual = fs::canonicalize(PathBuf::from(OsString::from_wide(&buffer[..len]))).map_err(|e| e.to_string())?;
        require(actual == owned.dll, "loaded module canonical path differs from requested retained DLL")?;
        for (name, destination) in [(b"mq_tick_v1\0".as_slice(), &mut owned.tick), (b"mq_process_v1\0".as_slice(), &mut owned.process), (b"mq_query_v1\0".as_slice(), &mut owned.query)] {
            let address = unsafe { GetProcAddress(module, name.as_ptr().cast()) } as usize;
            require(address > module as usize, "missing/invalid module export")?; *destination = address;
        }
        let query = unsafe { std::mem::transmute::<usize, unsafe extern "C" fn() -> *const u8>(owned.query) };
        let descriptor = unsafe { query() };
        require(!descriptor.is_null() && descriptor as usize % 4 == 0, "invalid descriptor address")?;
        require(unsafe { std::slice::from_raw_parts(descriptor, module::HEADER_BYTES) } == &expected[..module::HEADER_BYTES], "loaded descriptor header differs")?;
        require(unsafe { std::slice::from_raw_parts(descriptor, expected.len()) } == expected, "loaded exact Plan descriptor differs")?;
        require(fs::read(owned.dll.with_extension("descriptor.bin")).map_err(|e| e.to_string())? == expected, "retained descriptor sidecar differs")?;
        Ok(owned)
    }
    fn json(&self, policy: &str) -> String {
        object(&[("policy", quoted(policy)), ("dll", quoted(&self.dll.display().to_string())), ("dll_fnv1a64", quoted(&fingerprint(&self.bytes))), ("module_base", pointer(self.module as usize)), ("tick_pointer", pointer(self.tick)), ("process_pointer", pointer(self.process)), ("query_pointer", pointer(self.query)), ("tick_rva", pointer(self.tick - self.module as usize)), ("process_rva", pointer(self.process - self.module as usize)), ("query_rva", pointer(self.query - self.module as usize))])
    }
}
impl Drop for Symbols { fn drop(&mut self) { unsafe { FreeLibrary(self.module); } } }

fn construct(cfg: &Config) -> Result<(Vec<Workload>, Vec<String>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")); let retained = root.join("artifacts/development-C022/attempt-03/regression");
    let mut workloads = (0..3).map(|_| None).collect::<Vec<Option<Workload>>>(); let mut construction = Vec::new();
    let mut order = vec![0, 1, 2]; if cfg.run % 2 == 1 { order.reverse(); }
    for id in order {
        let (name, opt, source, entry) = match id { 0 => ("poly-O0", 0, include_str!("../docs/development/C013/poly.aud"), Some("Poly")), 1 => ("poly-O3", 3, include_str!("../docs/development/C013/poly.aud"), Some("Poly")), _ => ("gain-O3", 3, include_str!("gain.aud"), None) };
        let plan = compile(source, entry)?; let descriptor = module::descriptor(&plan)?;
        let mut initial = plan.parameter_initial.clone();
        if id != 2 {
            require((plan.values.len(), plan.state_initial.len(), initial.len()) == (2049, 64, 37), "Poly Plan shape changed")?;
            require(llvm::interval_division_values(&plan)? == vec![169, 425, 681, 937, 1193, 1449, 1705, 1961], "Poly eligible IDs changed")?;
            for voice in 0..8 { initial[voice * 4] = 1.0f32.to_bits(); initial[voice * 4 + 1] = 0; initial[voice * 4 + 2] = (220.0f32 + 55.0 * voice as f32).to_bits(); initial[voice * 4 + 3] = (0.25f32 + 0.0625 * voice as f32).to_bits(); }
        } else {
            require((plan.values.len(), plan.state_initial.len(), initial.len()) == (3, 0, 1), "Gain Plan shape changed")?;
            require(llvm::interval_division_values(&plan)?.is_empty(), "Gain unexpectedly has eligible divisions")?;
        }
        let directory = cfg.directory.join("modules").join(name); fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let source_record = save(&directory.join("source.aud"), source.as_bytes())?; let descriptor_record = save(&directory.join("descriptor.bin"), &descriptor)?;
        let initial_record = save(&directory.join("initial-parameters.bin"), &words(&initial))?;
        let gain_ir = if id == 2 {
            let options = Options { literals: Literals::Legacy, ..Options::default() };
            let legacy = llvm::emit_with_interval_divisions(&plan, options, IntervalDivisions::Legacy)?;
            let candidate = llvm::emit_with_interval_divisions(&plan, options, IntervalDivisions::FirstFrame)?;
            require(legacy == candidate, "no-eligible Gain full IR differs")?;
            object(&[("legacy", save(&directory.join("gain-legacy.ll"), legacy.as_bytes())?), ("first_frame", save(&directory.join("gain-first-frame.ll"), candidate.as_bytes())?)])
        } else { "null".into() };
        let paths = if id == 2 { let path = retained.join("conformance/declared-gain-llvm-o3/llvm.dll"); vec![path.clone(), path] } else { vec![retained.join(format!("llvm-interval-divisions/poly/baseline-O{opt}/llvm.dll")), retained.join(format!("llvm-interval-divisions/poly/candidate-O{opt}/llvm.dll"))] };
        let mut policy_order = vec![0, 1]; if cfg.run % 2 == 1 { policy_order.reverse(); }
        let mut symbols = (0..2).map(|_| None).collect::<Vec<Option<Symbols>>>();
        for policy in &policy_order { symbols[*policy] = Some(Symbols::load(&paths[*policy], &descriptor)?); }
        let symbols = symbols.into_iter().map(Option::unwrap).collect::<Vec<_>>();
        let mut instances = (0..4).map(|_| None).collect::<Vec<Option<Instance>>>(); let mut slots = vec![0, 1, 2, 3]; if cfg.run % 2 == 1 { slots.reverse(); }
        for slot in slots {
            let instance = unsafe { Instance::load_prepared(&symbols[slot / 2].dll, &plan, RATE, 4096)? };
            construction.push(object(&[("index", construction.len().to_string()), ("workload", id.to_string()), ("slot", slot.to_string()), ("policy", quoted(if slot < 2 { "legacy" } else { "first-frame" })), ("context_pointer", pointer(instance.state().as_ptr() as usize)), ("parameter_pointer", pointer(instance.parameters().as_ptr() as usize))]));
            instances[slot] = Some(instance);
        }
        let manifest = object(&[("id", id.to_string()), ("name", quoted(name)), ("optimization", opt.to_string()), ("literal_policy", quoted(if id == 2 { "legacy" } else { "interned" })), ("source", source_record), ("descriptor", descriptor_record), ("initial_parameters", initial_record), ("no_eligible_ir", gain_ir), ("module_load_order", format!("{policy_order:?}")), ("context_words", plan.context_words().to_string()), ("state_words", plan.state_initial.len().to_string()), ("parameter_words", initial.len().to_string()), ("modules", array(&[symbols[0].json("legacy"), symbols[1].json(if id == 2 { "same-code no-eligible control" } else { "first-frame" })]))]);
        workloads[id] = Some(Workload { name, plan, initial, symbols, instances: instances.into_iter().map(Option::unwrap).collect(), manifest });
    }
    Ok((workloads.into_iter().map(Option::unwrap).collect(), construction))
}

fn restore(instance: &mut Instance, initial: &[u32]) { instance.reset(); for (value, word) in instance.parameters_mut().iter_mut().zip(initial) { *value = f32::from_bits(*word); } }
fn horizon(workload: usize) -> usize { if workload == 2 { GAIN_HORIZON } else { POLY_HORIZON } }
fn events(workload: usize, frames: usize, stride: usize) -> Vec<ParameterEvent> {
    (stride..frames).step_by(stride).enumerate().map(|(i, offset)| ParameterEvent { offset: offset as u32, parameter: if workload == 2 { 0 } else { 2 }, value: if workload == 2 { if i % 2 == 0 { 0.75 } else { 0.5 } } else if i % 2 == 0 { 330.0 } else { 220.0 } }).collect()
}
fn reference(workload: &Workload, id: usize, frames: usize, input: &[f32], events: &[ParameterEvent]) -> Result<Reference> {
    let mut evaluator = Evaluator::new(&workload.plan); for (value, word) in evaluator.parameters_mut().iter_mut().zip(&workload.initial) { *value = f32::from_bits(*word); }
    let mut result = Reference { output: Vec::with_capacity(horizon(id)), states: Vec::new(), parameters: Vec::new() }; let types = workload.plan.persistent_types()?;
    for _ in 0..horizon(id) / frames {
        let mut event_index = 0;
        for frame in 0..frames {
            while event_index < events.len() && events[event_index].offset as usize == frame { let event = events[event_index]; evaluator.parameters_mut()[event.parameter as usize] = event.value; event_index += 1; }
            let value = evaluator.tick(&workload.plan, if id == 2 { input[frame] } else { 0.0 }, RATE);
            require(value.is_finite(), "reference output is nonfinite")?;
            let expected = if id == 2 { match evaluator.parameters_mut()[0].to_bits() { 0x3f000000 => GAIN_HALF[frame % 8], 0x3f400000 => GAIN_THREE_QUARTERS[frame % 8], _ => return Err("Gain parameter left independent dyadic oracle".into()) } } else { value.to_bits() };
            require(value.to_bits() == expected, "Gain evaluator differs from independent literal output table")?; result.output.push(expected);
            for (state, kind) in evaluator.state().iter().zip(&types) { require(*kind != ScalarType::F32 || state.is_finite(), "reference F32 state is nonfinite")?; }
        }
        result.states.extend(float_words(evaluator.state())); result.parameters.extend(float_words(evaluator.parameters_mut()));
    }
    require(result.output.iter().any(|word| word & 0x7fffffff != 0), "full workload output is silent")?; Ok(result)
}
fn check(instance: &Instance, output: &[f32], case: &Case, callback: usize) -> Result<()> {
    let state_words = instance.state().len(); let parameter_words = instance.parameters().len();
    require(output.len() == case.frames && output.iter().zip(&case.reference.output[callback * case.frames..(callback + 1) * case.frames]).all(|(value, word)| value.to_bits() == *word), "callback output differs from full-horizon witness")?;
    require(instance.state() == &case.reference.states[callback * state_words..(callback + 1) * state_words], "typed callback state words differ")?;
    require(instance.parameters().iter().zip(&case.reference.parameters[callback * parameter_words..(callback + 1) * parameter_words]).all(|(value, word)| value.to_bits() == *word), "callback parameters differ")
}
fn prepare_cases(cfg: &Config, workloads: &mut [Workload]) -> Result<Vec<Case>> {
    let mut cases = Vec::new();
    for workload in 0..3 { for (frames, stride) in SHAPES {
        let id = cases.len(); let directory = cfg.directory.join("cases").join(format!("{id:02}")); fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let item = &mut workloads[workload]; let horizon = horizon(workload);
        let input = if workload == 2 { (0..frames).map(|frame| f32::from_bits(INPUT[frame % 8])).collect() } else { Vec::new() }; let events = events(workload, frames, stride);
        let reference = reference(item, workload, frames, &input, &events)?;
        let event_json = array(&events.iter().map(|event| format!("[{},{},{}]", event.offset, event.parameter, event.value.to_bits())).collect::<Vec<_>>());
        let manifest = object(&[("id", id.to_string()), ("workload", workload.to_string()), ("name", quoted(item.name)), ("frames", frames.to_string()), ("stride", stride.to_string()), ("horizon_frames", horizon.to_string()), ("callbacks", (horizon / frames).to_string()), ("intervals_per_callback", (events.len() + 1).to_string()), ("events", event_json), ("input", save(&directory.join("input.bin"), &words(&float_words(&input)))?), ("reference_output", save(&directory.join("reference-output.bin"), &words(&reference.output))?), ("reference_states", save(&directory.join("reference-states.bin"), &words(&reference.states))?), ("reference_parameters", save(&directory.join("reference-parameters.bin"), &words(&reference.parameters))?), ("oracle", quoted(if workload == 2 { "independent literal dyadic output tables; evaluator supplementary" } else { "existing Plan evaluator differential; no independent Poly numerical oracle" }))]);
        let mut case = Case { workload, frames, horizon, events, input, output: vec![f32::NAN; frames], reference, manifest };
        for slot in 0..4 {
            restore(&mut item.instances[slot], &item.initial);
            for callback in 0..horizon / frames {
                item.instances[slot].process_events(&case.input, &mut case.output, &case.events).map_err(|e| e.to_string())?;
                check(&item.instances[slot], &case.output, &case, callback)?;
            }
        }
        case.reference.output = case.reference.output[horizon - frames..].to_vec();
        case.reference.states = case.reference.states[case.reference.states.len() - item.plan.state_initial.len()..].to_vec();
        case.reference.parameters = case.reference.parameters[case.reference.parameters.len() - item.initial.len()..].to_vec();
        fs::write(directory.join("case.json"), format!("{}\n", case.manifest)).map_err(|e| e.to_string())?; cases.push(case);
    } }
    Ok(cases)
}

fn next(state: &mut u32) -> u32 { *state = state.wrapping_mul(1664525).wrapping_add(1013904223); *state }
fn shuffle(values: &mut [usize], state: &mut u32) { for index in (1..values.len()).rev() { let selected = next(state) as usize % (index + 1); values.swap(index, selected); } }
fn schedule(run: usize) -> Vec<Task> {
    let mut state = 0xc023d00du32 ^ (run as u32).wrapping_mul(0x9e3779b9); let mut result = Vec::new();
    for round in 0..2 {
        let mut cases = (0..18).collect::<Vec<_>>(); shuffle(&mut cases, &mut state);
        for (case_order, case) in cases.into_iter().enumerate() {
            let mut comparisons = vec![0, 1, 2]; shuffle(&mut comparisons, &mut state);
            for (comparison_order, comparison) in comparisons.into_iter().enumerate() { let mut pairs = (0..12).collect::<Vec<_>>(); shuffle(&mut pairs, &mut state); result.push(Task { round, case, case_order, comparison, comparison_order, pairs }); }
        }
    }
    result
}
fn counter() -> Result<i64> { let mut value = 0; if unsafe { QueryPerformanceCounter(&mut value) } == 0 { Err(error("QueryPerformanceCounter")) } else { Ok(value) } }
fn measurement(start: i64, end: i64, start_cpu: u32, end_cpu: u32) -> Result<Measurement> { Ok(Measurement { start, end, ticks: u64::try_from(end.checked_sub(start).ok_or("QPC difference overflow")?).map_err(|_| "QPC went backwards")?, start_cpu, end_cpu }) }
fn measurement_json(value: &Measurement) -> String { object(&[("start_tick", value.start.to_string()), ("end_tick", value.end.to_string()), ("batch_ticks", value.ticks.to_string()), ("start_cpu", value.start_cpu.to_string()), ("end_cpu", value.end_cpu.to_string())]) }
fn exclusive(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as IoWrite;
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?; file.sync_all().map_err(|e| e.to_string())
}
fn gate(cfg: &Config, prepared: Instant, prepared_fnv: &str) -> Result<String> {
    require(prepared.elapsed().as_secs() < 300, "declared 300-second preparation wall limit reached")?;
    let ready = format!("{}\n", object(&[("decision", quoted("C023")), ("run_index", cfg.run.to_string()), ("status", quoted("C023_PREPARED_VERIFY_PASS")), ("prepared_fnv1a64", quoted(prepared_fnv)), ("case_count", "18".into()), ("preflight_source_frames", (4 * (12 * POLY_HORIZON + 6 * GAIN_HORIZON)).to_string()), ("timed_pairs", "0".into()), ("warmup_pairs", "0".into())]));
    let ready_path = cfg.directory.join("ready.json"); let temporary = cfg.directory.join("ready.json.pending");
    require(!ready_path.try_exists().map_err(|e| e.to_string())?, "ready marker already exists")?;
    exclusive(&temporary, ready.as_bytes())?;
    fs::rename(&temporary, &ready_path).map_err(|e| e.to_string())?;
    let token = fingerprint(ready.as_bytes());
    let expected = format!("{{\"decision\":\"C023\",\"run_index\":{},\"ready_fnv1a64\":\"{token}\"}}\n", cfg.run);
    let waiting = Instant::now();
    loop {
        let go = cfg.directory.join("go.json"); let abort = cfg.directory.join("abort.json");
        let has_go = go.try_exists().map_err(|e| e.to_string())?; let has_abort = abort.try_exists().map_err(|e| e.to_string())?;
        require(!(has_go && has_abort), "both go and abort gate markers are present")?;
        if has_go || has_abort {
            let marker = if has_go { &go } else { &abort }; let bytes = fs::read(marker).map_err(|e| e.to_string())?;
            require(bytes == expected.as_bytes(), "gate marker decision/run/readiness token differs from exact declaration")?;
            if has_abort {
                let status = format!("{}\n", object(&[("decision", quoted("C023")), ("run_index", cfg.run.to_string()), ("status", quoted("C023_GATE_ABORTED_BEFORE_WARMUP")), ("ready_fnv1a64", quoted(&token)), ("timed_pairs", "0".into()), ("warmup_pairs", "0".into())]));
                exclusive(&cfg.directory.join("gate-aborted.json"), status.as_bytes())?;
                return Err("root quiet gate aborted before warmup or timed pairs".into());
            }
            return Ok(object(&[("ready_fnv1a64", quoted(&token)), ("go_fnv1a64", quoted(&fingerprint(&bytes))), ("wait_seconds", format!("{:.6}", waiting.elapsed().as_secs_f64()))]));
        }
        require(waiting.elapsed().as_secs() < 60, "declared 60-second readiness gate wait reached before any warmup/timed pairs")?;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
fn arm(workload: &mut Workload, slot: usize, case: &mut Case, affinity: &Affinity, timed: bool) -> Result<String> {
    let instance = &mut workload.instances[slot]; restore(instance, &workload.initial); case.output.fill(f32::NAN);
    let start_cpu = affinity.check()?; let start = if timed { counter()? } else { 0 };
    for _ in 0..case.horizon / case.frames { instance.process_events(black_box(&case.input), black_box(&mut case.output), black_box(&case.events)).map_err(|e| e.to_string())?; }
    let end = if timed { counter()? } else { 0 }; let end_cpu = affinity.check()?;
    check(instance, &case.output, case, 0)?; black_box((&case.output, instance.state(), instance.parameters()));
    Ok(object(&[("slot", slot.to_string()), ("context_pointer", pointer(instance.state().as_ptr() as usize)), ("parameter_pointer", pointer(instance.parameters().as_ptr() as usize)), ("input_pointer", pointer(if workload.plan.has_input { case.input.as_ptr() as usize } else { 0 })), ("input_slice_pointer", pointer(case.input.as_ptr() as usize)), ("output_pointer", pointer(case.output.as_ptr() as usize)), ("measurement", measurement_json(&measurement(start, end, start_cpu, end_cpu)?)), ("final_output_fnv1a64", quoted(&fingerprint(&words(&float_words(&case.output))))), ("final_state_fnv1a64", quoted(&fingerprint(&words(instance.state())))), ("final_parameters_fnv1a64", quoted(&fingerprint(&words(&float_words(instance.parameters())))))]))
}

fn run() -> Result<()> {
    let cfg = config()?; fs::create_dir_all(&cfg.directory).map_err(|e| e.to_string())?;
    let started = Instant::now(); let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let (mut workloads, construction) = construct(&cfg)?; let mut affinity = Affinity::pin()?;
    let mut cases = prepare_cases(&cfg, &mut workloads)?; let tasks = schedule(cfg.run);
    let schedule_json = array(&tasks.iter().map(|task| object(&[("round", task.round.to_string()), ("case", task.case.to_string()), ("case_order", task.case_order.to_string()), ("comparison", task.comparison.to_string()), ("comparison_order", task.comparison_order.to_string()), ("pair_order", format!("{:?}", task.pairs))])).collect::<Vec<_>>());
    exclusive(&cfg.directory.join("schedule.json"), format!("{schedule_json}\n").as_bytes())?;
    require(started.elapsed().as_secs() < 300, "declared 300-second preparation wall limit reached")?;
    for workload in &workloads { for symbols in &workload.symbols { require(fs::read(&symbols.dll).map_err(|e| e.to_string())? == symbols.bytes, "retained DLL bytes changed during preparation")?; } }
    let horizon_sum = cases.iter().map(|case| case.horizon).sum::<usize>();
    let mut common = vec![
        ("schema", "1".into()), ("decision", quoted("C023")), ("phase", quoted(if cfg.measure { "measure" } else { "verify" })),
        ("run_index", cfg.run.to_string()), ("started_unix_seconds", unix.to_string()), ("sample_rate_hz", "48000".into()),
        ("horizon_frames_per_arm", object(&[("poly", POLY_HORIZON.to_string()), ("gain", GAIN_HORIZON.to_string())])),
        ("case_count", cases.len().to_string()), ("preflight_contexts_per_case", "4".into()), ("preflight_source_frames", (4 * horizon_sum).to_string()),
        ("rounds", "2".into()), ("pairs_per_comparison_round", "12".into()), ("warmup_pairs_per_comparison_round", "4".into()),
        ("timer", quoted("raw QueryPerformanceCounter batch start/end; no overhead subtraction")),
        ("estimand", quoted("checked Instance::process_events continuous batch average including validation, event routing and kernel calls; not callback tail latency; Gain is a same-code ratio screen with a different horizon")),
        ("reset_policy", quoted("state reset and exact active initial parameter words restored outside every warmup/measured arm; state/parameters persist within continuous batch")),
        ("construction_direction", quoted(if cfg.run % 2 == 1 { "reverse" } else { "forward" })),
        ("shuffle", quoted("seed=0xc023d00d XOR run_index*0x9e3779b9; wrapping LCG1664525/1013904223; descending Fisher-Yates next%(i+1); rounds->case->comparison->pair; pairID+round parity balances AB/BA")),
        ("identity_hash", quoted("FNV-1a-64 raw-byte fingerprint; root separately binds SHA256")), ("priority_and_power", quoted("unchanged")),
        ("affinity", affinity.json()), ("cpu_prepared", affinity.check()?.to_string()),
        ("modules", array(&workloads.iter().map(|workload| workload.manifest.clone()).collect::<Vec<_>>())), ("construction", array(&construction)),
        ("cases", array(&cases.iter().map(|case| case.manifest.clone()).collect::<Vec<_>>())), ("schedule", schedule_json),
    ];
    let mut prepared_fields = common.clone(); prepared_fields.extend([("status", quoted("C023_PREPARED_VERIFY_PASS")), ("timed_pairs", "0".into()), ("warmup_pairs", "0".into())]);
    let prepared = format!("{}\n", object(&prepared_fields)); exclusive(&cfg.directory.join("prepared.json"), prepared.as_bytes())?;
    let prepared_fnv = fingerprint(prepared.as_bytes());
    let mut frequency = 0; let mut empty = Vec::new(); let mut samples = Vec::new();
    let mut gate_record = "null".to_string(); let mut post_go_started = None;
    if cfg.measure {
        gate_record = match gate(&cfg, started, &prepared_fnv) {
            Ok(record) => record,
            Err(message) => {
                affinity.restore()?;
                let stop = format!("{}\n", object(&[("decision", quoted("C023")), ("run_index", cfg.run.to_string()), ("status", quoted("C023_GATE_STOPPED_BEFORE_WARMUP")), ("error", quoted(&message)), ("prepared_fnv1a64", quoted(&prepared_fnv)), ("timed_pairs", "0".into()), ("warmup_pairs", "0".into()), ("affinity", affinity.json())]));
                exclusive(&cfg.directory.join("gate-stop.json"), stop.as_bytes())?; return Err(message);
            }
        }; let measuring = Instant::now(); post_go_started = Some(measuring);
        if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 { return Err(error("QueryPerformanceFrequency")); } require(frequency > 0, "invalid QPC frequency")?;
        for _ in 0..1024 { let start_cpu = affinity.check()?; let start = counter()?; let end = counter()?; let end_cpu = affinity.check()?; empty.push(measurement_json(&measurement(start, end, start_cpu, end_cpu)?)); }
        for task in &tasks {
            require(measuring.elapsed().as_secs() < 300, "declared 300-second post-go measurement wall limit reached")?;
            let case = &mut cases[task.case]; let workload = &mut workloads[case.workload];
            let (slot_a, slot_b) = match task.comparison { 0 => (task.round, 2 + 1 - task.round), 1 => (task.round, 1 - task.round), _ => (2 + task.round, 2 + 1 - task.round) };
            for warm in 0..4 { let (first, second) = if (warm + task.round) % 2 == 0 { (slot_a, slot_b) } else { (slot_b, slot_a) }; arm(workload, first, case, &affinity, false)?; arm(workload, second, case, &affinity, false)?; }
            for (pair_order, pair) in task.pairs.iter().copied().enumerate() {
                require(measuring.elapsed().as_secs() < 300, "declared 300-second post-go measurement wall limit reached")?;
                let first_a = (pair + task.round) % 2 == 0;
                let (a, b) = if first_a { (arm(workload, slot_a, case, &affinity, true)?, arm(workload, slot_b, case, &affinity, true)?) } else { let b = arm(workload, slot_b, case, &affinity, true)?; (arm(workload, slot_a, case, &affinity, true)?, b) };
                samples.push(object(&[("sequence", samples.len().to_string()), ("round", task.round.to_string()), ("case", task.case.to_string()), ("case_order", task.case_order.to_string()), ("comparison", task.comparison.to_string()), ("comparison_name", quoted(COMPARISONS[task.comparison])), ("comparison_order", task.comparison_order.to_string()), ("pair", pair.to_string()), ("pair_order", pair_order.to_string()), ("first", quoted(if first_a { "a" } else { "b" })), ("a", a), ("b", b)]));
            }
            fs::write(cfg.directory.join("pairs-progress.json"), format!("{}\n", array(&samples))).map_err(|e| e.to_string())?;
        }
        require(samples.len() == 1296, "fixed paired-record budget differs")?;
    }
    for workload in &workloads { for symbols in &workload.symbols { require(fs::read(&symbols.dll).map_err(|e| e.to_string())? == symbols.bytes, "retained loaded DLL bytes changed during worker")?; } }
    affinity.restore()?;
    let post_go_elapsed = post_go_started.map(|instant| instant.elapsed().as_secs_f64());
    require(post_go_elapsed.is_none_or(|seconds| seconds <= 300.0), "declared post-go measurement wall limit exceeded after final checks and affinity restoration")?;
    common.iter_mut().find(|(name, _)| *name == "affinity").unwrap().1 = affinity.json();
    common.extend([
        ("status", quoted(if cfg.measure { "C023_MEASURE_WORKER_PASS" } else { "C023_VERIFY_WORKER_PASS" })), ("prepared_fnv1a64", quoted(&prepared_fnv)),
        ("gate", gate_record), ("pair_count", samples.len().to_string()), ("warmup_pair_count", (if cfg.measure { 432usize } else { 0 }).to_string()),
        ("timed_source_frames", (if cfg.measure { 144 * horizon_sum } else { 0 }).to_string()), ("warmup_source_frames", (if cfg.measure { 48 * horizon_sum } else { 0 }).to_string()),
        ("qpc_frequency_hz", frequency.to_string()), ("empty_clock_records", array(&empty)), ("samples", array(&samples)), ("elapsed_seconds", format!("{:.6}", started.elapsed().as_secs_f64())),
        ("post_go_elapsed_seconds", post_go_elapsed.map_or_else(|| "null".into(), |seconds| format!("{seconds:.6}"))),
    ]);
    exclusive(&cfg.directory.join("results.json"), format!("{}\n", object(&common)).as_bytes())?;
    println!("C023 {}: 18 full-horizon cells verified; {} paired records; affinity restored", if cfg.measure { "measure" } else { "verify" }, samples.len()); Ok(())
}
fn main() { if let Err(error) = run() { eprintln!("C023 worker rejected: {error}"); std::process::exit(1); } }
