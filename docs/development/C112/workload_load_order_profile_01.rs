use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent}, module, plan::{Plan, ScalarType, FP_MODE}, reference::Evaluator};
use std::{cell::RefCell, ffi::c_void, fmt::Write, fs::{self, File, OpenOptions}, hint::black_box,
    io::{Read, Write as IoWrite}, os::windows::{ffi::OsStrExt, fs::OpenOptionsExt}, path::{Path, PathBuf}, process::ExitCode, rc::Rc};

const SOURCE: &str = include_str!("../../../examples/math_voice.aud");
const DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin");
const PLAN_DUMP: &str = include_str!("../../../artifacts/checkpoint-C104-01/emission/llvm.plan");
const DEFAULT_IMAGE: &[u8] = include_bytes!("../../../artifacts/build-C104-01/link/llvm.dll");
const CANDIDATE_IMAGE: &[u8] = include_bytes!("../../../artifacts/build-C109-01/link/llvm.dll");
const FIXTURE: &[u8] = include_bytes!("../../../docs/development/C107/fixtures/development_expected_words_01.bin");
const DEFAULT_IMAGE_PATH: &str = "artifacts/build-C104-01/link/llvm.dll";
const CANDIDATE_IMAGE_PATH: &str = "artifacts/build-C109-01/link/llvm.dll";
const FIXTURE_PATH: &str = "docs/development/C107/fixtures/development_expected_words_01.bin";
const OUTPUT_ROOT: &str = "artifacts/checkpoint-C112-01/load-order-profile";
const FRAMES: usize = 16384;
const BLOCK: usize = 256;
const RATE: f32 = 48000.0;
const CALLER: u32 = 0x1f80;
const PAYLOAD_CAP: usize = 1024 * 1024;
const BINARY_CAP: usize = 12 * 1024 * 1024;
const STATE: [u32; 16] = [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1];
const INITIAL: [u32; 17] = [0x3f800000, 0, 0x435c0000, 0x3e000000, 0x3f800000, 0, 0x43898000, 0x3e000000, 0x3f800000, 0, 0x43a50000, 0x3e000000, 0x3f800000, 0, 0x43dc0000, 0x3e000000, 0x3f000000];

#[derive(Clone, Copy)]
struct Event { sequence: usize, frame: usize, parameter: usize, word: u32 }
const EVENTS: [Event; 21] = [
    Event { sequence: 0, frame: 257, parameter: 2, word: 0x43778000 },
    Event { sequence: 1, frame: 1023, parameter: 6, word: 0x43a50000 },
    Event { sequence: 2, frame: 2049, parameter: 8, word: 0 },
    Event { sequence: 3, frame: 3071, parameter: 15, word: 0x3d800000 },
    Event { sequence: 4, frame: 4095, parameter: 2, word: 0x43a50000 },
    Event { sequence: 5, frame: 4095, parameter: 2, word: 0x43dc0000 },
    Event { sequence: 6, frame: 4096, parameter: 16, word: 0x3ec00000 },
    Event { sequence: 7, frame: 5123, parameter: 8, word: 0x3f800000 },
    Event { sequence: 8, frame: 6143, parameter: 6, word: 0x43b90000 },
    Event { sequence: 9, frame: 7169, parameter: 12, word: 0 },
    Event { sequence: 10, frame: 8191, parameter: 3, word: 0x3e400000 },
    Event { sequence: 11, frame: 8192, parameter: 10, word: 0x43f78000 },
    Event { sequence: 12, frame: 9217, parameter: 14, word: 0x44250000 },
    Event { sequence: 13, frame: 10239, parameter: 12, word: 0x3f800000 },
    Event { sequence: 14, frame: 11265, parameter: 16, word: 0x3e800000 },
    Event { sequence: 15, frame: 12287, parameter: 4, word: 0 },
    Event { sequence: 16, frame: 13313, parameter: 2, word: 0x435c0000 },
    Event { sequence: 17, frame: 14335, parameter: 6, word: 0x43898000 },
    Event { sequence: 18, frame: 14335, parameter: 4, word: 0x3f800000 },
    Event { sequence: 19, frame: 15361, parameter: 16, word: 0x3f000000 },
    Event { sequence: 20, frame: 16320, parameter: 11, word: 0x3d800000 },
];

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
    fn GetCurrentProcessId() -> u32;
    fn GetModuleHandleExW(flags: u32, path: *const u16, module: *mut *mut c_void) -> i32;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
}

#[derive(Default)]
struct Counters {
    compile: usize, lower: usize, descriptor: usize, dump: usize, fixture_decodes: usize,
    reference_instances: usize, reference_ticks: usize, reference_word_comparisons: usize,
    loads_attempted: usize, loads_succeeded: usize, reprepares: usize, native_word_comparisons: usize,
    qpc_calls: usize, qpf_calls: usize, cpu_observations: usize,
    process_id_calls: usize, module_handle_attempts: usize, module_handle_successes: usize,
    export_address_attempts: usize, export_address_successes: usize,
}

#[derive(Default)]
struct Reference { output: Vec<u32>, boundaries: Vec<Snapshot>, fixture_joined: bool }
struct Snapshot { start: usize, end: usize, state: Vec<u32>, parameters: Vec<u32>, caller_after: u32 }
struct Window { start: usize, end: usize, absolute: Vec<Event>, local: Vec<ParameterEvent>, segments: usize }

#[derive(Default)]
struct AffinityRecord {
    group_count: u16, process: usize, system: usize, selected: usize, cpu: u32, original: usize,
    pin_returned: usize, pin_cpu: Option<u32>, restore_attempted: bool, restore_returned: Option<usize>,
    restore_readback: Option<usize>, restored: bool, drop_restore_attempted: bool, drop_restore_returned: Option<usize>,
}
struct Affinity { thread: *mut c_void, original: Option<usize>, record: Rc<RefCell<AffinityRecord>> }

#[derive(Default)]
struct ClockRecord { sequence: usize, start: Option<i64>, end: Option<i64>, ticks: Option<u64>, start_cpu: Option<u32>, end_cpu: Option<u32> }
struct Chronology { sequence: usize, record_type: &'static str, index: usize }
struct Arm {
    sequence: usize, kind: &'static str, slot: usize, pair: Option<usize>, pair_position: Option<usize>,
    round: Option<usize>, pair_class: Option<&'static str>,
    complete: bool, callbacks_attempted: usize, callbacks_succeeded: usize, processed_frames: usize,
    submitted_events: usize, segments: usize, initial_state: Vec<u32>, initial_parameters: Vec<u32>,
    output: Vec<u32>, final_state: Vec<u32>, final_parameters: Vec<u32>, boundaries: Vec<Snapshot>,
    caller_before: Option<u32>, caller_after: Option<u32>, start_cpu: Option<u32>, end_cpu: Option<u32>,
    start_qpc: Option<i64>, end_qpc: Option<i64>, ticks: Option<u64>,
    context_pointer: usize, parameters_pointer: usize, output_pointer: usize,
}

#[derive(Clone, Copy)]
struct Run { id: &'static str, ordinal: usize, first_image: &'static str, order: [usize; 4] }
impl Run { fn output(self) -> String { format!("{OUTPUT_ROOT}/run-{}", self.id) } }
struct LoadRecord {
    sequence: usize, slot: usize, loaded: bool, metadata_complete: bool,
    context_pointer: Option<usize>, state_pointer: Option<usize>, parameters_pointer: Option<usize>,
    module_base: Option<usize>, tick_pointer: Option<usize>, process_pointer: Option<usize>, query_pointer: Option<usize>,
    lookup_path: String, execution_mode: Option<&'static str>, sample_rate_word: Option<u32>, max_frames: Option<usize>,
    state: Vec<u32>, parameters: Vec<u32>,
}

#[derive(Default)]
struct Evidence {
    run: Option<Run>, process_id: Option<u32>, loads: Vec<LoadRecord>,
    stage: &'static str, owned_output: bool, observations_written: bool, observations_bytes: usize, binary_written: bool, binary_bytes: usize,
    initial_caller: u32, final_caller: u32, counters: Counters, reference: Reference, windows: Vec<Window>,
    affinity: Rc<RefCell<AffinityRecord>>, qpf_before: Option<i64>, qpf_after: Option<i64>,
    empty_before: Vec<ClockRecord>, empty_after: Vec<ClockRecord>, arms: Vec<Arm>, chronology: Vec<Chronology>,
    shared_output: Vec<f32>, default_image_verified: bool, candidate_image_verified: bool, descriptor_verified: bool, plan_verified: bool,
}

fn require(value: bool, reason: &str) -> Result<(), String> { if value { Ok(()) } else { Err(reason.into()) } }
fn windows_error(operation: &str) -> String { format!("{operation}: Windows error {}", unsafe { GetLastError() }) }
fn mxcsr() -> u32 { let mut value = 0; unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); } value }
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode { fn install(mode: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(mode); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

impl Affinity {
    fn pin(record: Rc<RefCell<AffinityRecord>>, counters: &mut Counters) -> Result<Self, String> {
        let groups = unsafe { GetActiveProcessorGroupCount() }; record.borrow_mut().group_count = groups;
        require(groups == 1, "pilot supports exactly one processor group")?;
        let (mut process, mut system) = (0usize, 0usize);
        if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } == 0 { return Err(windows_error("GetProcessAffinityMask")); }
        let available = process & system;
        { let mut row = record.borrow_mut(); row.process = process; row.system = system; }
        require(available != 0 && process & !system == 0, "valid nonempty process and system affinity masks")?;
        let selected = available & available.wrapping_neg(); let cpu = selected.trailing_zeros();
        { let mut row = record.borrow_mut(); row.selected = selected; row.cpu = cpu; }
        let thread = unsafe { GetCurrentThread() };
        let previous = unsafe { SetThreadAffinityMask(thread, selected) };
        { let mut row = record.borrow_mut(); row.original = previous; row.pin_returned = previous; }
        if previous == 0 { return Err(windows_error("SetThreadAffinityMask(pin)")); }
        let guard = Self { thread, original: Some(previous), record };
        std::thread::yield_now(); let observed = guard.check(counters)?; guard.record.borrow_mut().pin_cpu = Some(observed);
        Ok(guard)
    }
    fn check(&self, counters: &mut Counters) -> Result<u32, String> {
        counters.cpu_observations += 1; let cpu = unsafe { GetCurrentProcessorNumber() };
        if cpu != self.record.borrow().cpu { return Err(format!("pinned thread CPU mismatch: actual={cpu}, selected={}", self.record.borrow().cpu)); }
        Ok(cpu)
    }
    fn restore(&mut self) -> Result<(), String> {
        let original = self.original.ok_or("affinity already restored")?;
        self.record.borrow_mut().restore_attempted = true;
        let previous = unsafe { SetThreadAffinityMask(self.thread, original) };
        self.record.borrow_mut().restore_returned = Some(previous);
        if previous == 0 { return Err(windows_error("SetThreadAffinityMask(restore)")); }
        let readback = unsafe { SetThreadAffinityMask(self.thread, original) };
        self.record.borrow_mut().restore_readback = Some(readback);
        require(previous == self.record.borrow().selected && readback == original, "affinity restoration/readback mismatch")?;
        self.record.borrow_mut().restored = true; self.original = None;
        Ok(())
    }
}
impl Drop for Affinity {
    fn drop(&mut self) {
        if let Some(original) = self.original {
            let returned = unsafe { SetThreadAffinityMask(self.thread, original) };
            let mut row = self.record.borrow_mut(); row.drop_restore_attempted = true; row.drop_restore_returned = Some(returned);
        }
    }
}

fn counter(counters: &mut Counters) -> Result<i64, String> {
    counters.qpc_calls += 1; let mut value = 0;
    if unsafe { QueryPerformanceCounter(&mut value) } == 0 { Err(windows_error("QueryPerformanceCounter")) } else { Ok(value) }
}
fn frequency(counters: &mut Counters) -> Result<i64, String> {
    counters.qpf_calls += 1; let mut value = 0;
    if unsafe { QueryPerformanceFrequency(&mut value) } == 0 { return Err(windows_error("QueryPerformanceFrequency")); }
    require(value > 0, "positive actual QPC frequency")?; Ok(value)
}
fn delta(start: i64, end: i64, positive: bool) -> Result<u64, String> {
    let ticks = u64::try_from(end.checked_sub(start).ok_or("QPC subtraction overflow")?).map_err(|_| "QPC moved backwards")?;
    require(!positive || ticks > 0, "positive complete-fragment QPC interval")?; Ok(ticks)
}
fn equal(actual: &[u32], expected: &[u32], label: &str, comparisons: &mut usize) -> Result<(), String> {
    require(actual.len() == expected.len(), "comparison word extent differs")?;
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        *comparisons += 1;
        if actual != expected { return Err(format!("{label} word {index}: actual=0x{actual:08x}, expected=0x{expected:08x}")); }
    }
    Ok(())
}
fn typed(state: &[u32]) -> Result<(), String> {
    require(state.len() == 16, "typed state extent")?;
    for (index, word) in state.iter().enumerate() {
        require(if index % 4 == 3 { *word <= 1 } else if index % 4 == 0 || index % 4 == 2 { word & 0x7f800000 != 0x7f800000 } else { true }, "finite F32/canonical Bool/raw I32 state")?;
    }
    Ok(())
}

fn windows() -> Result<Vec<Window>, String> {
    let mut previous = 0;
    for (index, event) in EVENTS.iter().enumerate() {
        require(event.sequence == index && event.frame < FRAMES && event.parameter < 17 && (index == 0 || event.frame >= previous)
            && event.word & 0x7f800000 != 0x7f800000, "exact finite ordered development event shape")?;
        previous = event.frame;
    }
    let mut result = Vec::with_capacity(64);
    for start in (0..FRAMES).step_by(BLOCK) {
        let end = start + BLOCK;
        let absolute: Vec<_> = EVENTS.iter().copied().filter(|event| start <= event.frame && event.frame < end).collect();
        let local = absolute.iter().map(|event| ParameterEvent { offset: (event.frame - start) as u32, parameter: event.parameter as u32, value: f32::from_bits(event.word) }).collect();
        let mut previous = start; let mut segments = 0;
        for event in &absolute { if event.frame > previous { segments += 1; } previous = event.frame; }
        if end > previous { segments += 1; }
        result.push(Window { start, end, absolute, local, segments });
    }
    require(result.len() == 64 && result.iter().map(|window| window.absolute.len()).sum::<usize>() == 21
        && result.iter().map(|window| window.segments).sum::<usize>() == 81, "complete development window and segment accounting")?;
    Ok(result)
}

fn reference(plan: &Plan, result: &mut Reference, counters: &mut Counters) -> Result<(), String> {
    require(FIXTURE.len() == 73984 && FIXTURE.len() % 4 == 0, "exact accepted C106 development fixture extent")?;
    counters.fixture_decodes += 1;
    let expected: Vec<_> = FIXTURE.chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    require(expected.len() == 18496 && expected[..FRAMES].iter().all(|word| word & 0x7f800000 != 0x7f800000), "complete finite accepted fixture output")?;
    for record in expected[FRAMES..].chunks_exact(33) {
        typed(&record[..16])?;
        require(record[16..].iter().all(|word| word & 0x7f800000 != 0x7f800000), "finite accepted fixture parameters")?;
    }
    counters.reference_instances += 1; let mut evaluator = Evaluator::new(plan);
    require(evaluator.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>() == STATE, "reference source-default state")?;
    for (value, word) in evaluator.parameters_mut().iter_mut().zip(INITIAL) { *value = f32::from_bits(word); }
    let mut event_index = 0;
    for frame in 0..FRAMES {
        while event_index < EVENTS.len() && EVENTS[event_index].frame == frame {
            let event = EVENTS[event_index]; evaluator.parameters_mut()[event.parameter] = f32::from_bits(event.word); event_index += 1;
        }
        let guard = CallerMode::install(CALLER); counters.reference_ticks += 1;
        let output = evaluator.tick(plan, 0.0, RATE); let caller = mxcsr(); drop(guard);
        result.output.push(output.to_bits()); require(caller == CALLER, "reference complete caller MXCSR restoration")?;
        if (frame + 1) % BLOCK == 0 {
            let state = evaluator.state().iter().map(|value| value.to_bits()).collect();
            let parameters = evaluator.parameters_mut().iter().map(|value| value.to_bits()).collect();
            result.boundaries.push(Snapshot { start: frame + 1 - BLOCK, end: frame + 1, state, parameters, caller_after: caller });
        }
    }
    require(expected.len() == 18496 && result.output.len() == FRAMES && result.boundaries.len() == 64,
        "complete reference and fixture vectors")?;
    equal(&result.output, &expected[..FRAMES], "fresh reference versus accepted C106 output", &mut counters.reference_word_comparisons)?;
    for (index, boundary) in result.boundaries.iter().enumerate() {
        let at = FRAMES + index * 33;
        typed(&boundary.state)?;
        equal(&boundary.state, &expected[at..at + 16], "fresh reference versus accepted C106 state", &mut counters.reference_word_comparisons)?;
        equal(&boundary.parameters, &expected[at + 16..at + 33], "fresh reference versus accepted C106 parameters", &mut counters.reference_word_comparisons)?;
    }
    result.fixture_joined = true;
    Ok(())
}

fn run_config() -> Result<Run, String> {
    let args: Vec<_> = std::env::args_os().collect();
    require(args.len() == 3 && args[1].to_str() == Some("--run-id"), "load-order capture requires --run-id and exactly one frozen run ID")?;
    match args[2].to_str() {
        Some("00") => Ok(Run { id: "00", ordinal: 0, first_image: "default", order: [0, 1, 2, 3] }),
        Some("01") => Ok(Run { id: "01", ordinal: 1, first_image: "candidate", order: [1, 0, 3, 2] }),
        Some("02") => Ok(Run { id: "02", ordinal: 2, first_image: "candidate", order: [1, 0, 3, 2] }),
        Some("03") => Ok(Run { id: "03", ordinal: 3, first_image: "default", order: [0, 1, 2, 3] }),
        _ => Err("load-order capture requires frozen run ID 00, 01, 02 or 03".into()),
    }
}

fn observe_loaded(root: &Path, path: &str, instance: &Instance, counters: &mut Counters, row: &mut LoadRecord) -> Result<(), String> {
    row.loaded = true;
    row.context_pointer = Some(instance.state().as_ptr() as usize); row.state_pointer = row.context_pointer;
    row.parameters_pointer = Some(instance.parameters().as_ptr() as usize);
    row.execution_mode = Some(match instance.execution_mode() { ExecutionMode::Block => "block", ExecutionMode::Tick => "tick" });
    row.sample_rate_word = Some(instance.sample_rate().to_bits()); row.max_frames = Some(instance.max_frames());
    row.state = instance.state().to_vec(); row.parameters = instance.parameters().iter().map(|value| value.to_bits()).collect();
    require(instance.execution_mode() == ExecutionMode::Block && instance.sample_rate().to_bits() == RATE.to_bits()
        && instance.max_frames() == 4096 && row.state == STATE && row.parameters.len() == 17, "exact newly prepared instance shape")?;
    let absolute = root.join(path); require(absolute.is_absolute(), "full absolute observer path")?;
    row.lookup_path = absolute.to_string_lossy().replace('/', "\\");
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().map(|unit| if unit == 47 { 92 } else { unit }).chain(Some(0)).collect();
    let mut module = std::ptr::null_mut(); counters.module_handle_attempts += 1;
    let observed = unsafe { GetModuleHandleExW(2, wide.as_ptr(), &mut module) };
    row.module_base = Some(module as usize);
    if observed == 0 || module.is_null() { return Err(windows_error("GetModuleHandleExW(UNCHANGED_REFCOUNT)")); }
    counters.module_handle_successes += 1;
    let query_rva = if path == DEFAULT_IMAGE_PATH { 14336 } else { 14320 };
    for (name, pointer, expected_rva) in [(b"mq_query_v1\0".as_slice(), &mut row.query_pointer, query_rva),
        (b"mq_tick_v1\0".as_slice(), &mut row.tick_pointer, 4096), (b"mq_process_v1\0".as_slice(), &mut row.process_pointer, 11248)] {
        counters.export_address_attempts += 1;
        let address = unsafe { GetProcAddress(module, name.as_ptr().cast()) } as usize; *pointer = Some(address);
        if address == 0 { return Err(windows_error("GetProcAddress(named export)")); }
        counters.export_address_successes += 1;
        let rva = address.checked_sub(module as usize).ok_or("loaded export address precedes module base")?;
        require(rva == expected_rva && rva < 28672 && (module as usize).checked_add(expected_rva) == Some(address),
            "actual named export exact admitted RVA within SizeOfImage")?;
    }
    row.metadata_complete = true; Ok(())
}

fn image_handle(root: &Path, path: &str, expected: &[u8], extent: usize) -> Result<File, String> {
    let mut file = OpenOptions::new().read(true).share_mode(1).open(root.join(path)).map_err(|error| error.to_string())?;
    require(expected.len() == extent && file.metadata().map_err(|error| error.to_string())?.len() == extent as u64, "exact selected image extent")?;
    let mut actual = Vec::with_capacity(extent + 1);
    (&mut file).take(extent as u64 + 1).read_to_end(&mut actual).map_err(|error| error.to_string())?;
    require(actual == expected, "exact selected image bytes")?; Ok(file)
}

fn empty(affinity: &Affinity, counters: &mut Counters, row: &mut ClockRecord) -> Result<(), String> {
    row.start_cpu = Some(affinity.check(counters)?);
    row.start = Some(counter(counters)?); row.end = Some(counter(counters)?);
    row.end_cpu = Some(affinity.check(counters)?);
    row.ticks = Some(delta(row.start.unwrap(), row.end.unwrap(), false)?);
    Ok(())
}

fn capture(instance: &Instance, output: &[f32], row: &mut Arm) {
    row.output = output.iter().map(|value| value.to_bits()).collect(); row.final_state = instance.state().to_vec();
    row.final_parameters = instance.parameters().iter().map(|value| value.to_bits()).collect();
}

fn arm(instance: &mut Instance, reference: &Reference, windows: &[Window], output: &mut [f32], affinity: &Affinity,
       counters: &mut Counters, row: &mut Arm) -> Result<(), String> {
    counters.reprepares += 1; instance.reprepare(RATE, 4096)?;
    for (value, word) in instance.parameters_mut().iter_mut().zip(INITIAL) { *value = f32::from_bits(word); }
    output.fill(f32::from_bits(0x7fc04307));
    row.initial_state = instance.state().to_vec(); row.initial_parameters = instance.parameters().iter().map(|value| value.to_bits()).collect();
    require(row.initial_state == STATE && row.initial_parameters == INITIAL && instance.execution_mode() == ExecutionMode::Block
        && instance.sample_rate().to_bits() == RATE.to_bits() && instance.max_frames() == 4096, "exact fragment initialization")?;
    row.context_pointer = instance.state().as_ptr() as usize; row.parameters_pointer = instance.parameters().as_ptr() as usize; row.output_pointer = output.as_ptr() as usize;
    let guard = CallerMode::install(CALLER); row.caller_before = Some(mxcsr());
    row.start_cpu = Some(affinity.check(counters)?);
    if row.kind == "timed" { row.start_qpc = Some(counter(counters)?); }
    for (call, window) in windows.iter().enumerate() {
        row.callbacks_attempted += 1; row.submitted_events += window.local.len();
        if let Err(error) = instance.process_events(black_box(&[]), black_box(&mut output[window.start..window.end]), black_box(&window.local)) {
            row.caller_after = Some(mxcsr()); capture(instance, output, row); return Err(error.to_string());
        }
        row.callbacks_succeeded += 1; row.processed_frames += window.end - window.start; row.segments += window.segments;
        if row.kind == "preflight" {
            let snapshot = Snapshot { start: window.start, end: window.end, state: instance.state().to_vec(),
                parameters: instance.parameters().iter().map(|value| value.to_bits()).collect(), caller_after: mxcsr() };
            let actual: Vec<_> = output[window.start..window.end].iter().map(|value| value.to_bits()).collect();
            row.boundaries.push(snapshot); let boundary = row.boundaries.last().unwrap();
            require(boundary.caller_after == CALLER, "preflight callback complete caller MXCSR restoration")?;
            equal(&actual, &reference.output[window.start..window.end], "preflight output", &mut counters.native_word_comparisons)?;
            equal(&boundary.state, &reference.boundaries[call].state, "preflight typed state", &mut counters.native_word_comparisons)?;
            equal(&boundary.parameters, &reference.boundaries[call].parameters, "preflight parameter words", &mut counters.native_word_comparisons)?;
        }
    }
    if row.kind == "timed" { row.end_qpc = Some(counter(counters)?); }
    row.caller_after = Some(mxcsr()); let end_cpu = affinity.check(counters); drop(guard);
    black_box((&*output, instance.state(), instance.parameters()));
    capture(instance, output, row); row.end_cpu = Some(end_cpu?);
    require(row.caller_before == Some(CALLER) && row.caller_after == Some(CALLER), "fragment complete caller MXCSR restoration")?;
    if row.kind == "timed" { row.ticks = Some(delta(row.start_qpc.unwrap(), row.end_qpc.unwrap(), true)?); }
    if row.kind != "preflight" {
        equal(&row.output, &reference.output, "complete fragment output", &mut counters.native_word_comparisons)?;
        equal(&row.final_state, &reference.boundaries[63].state, "complete fragment typed state", &mut counters.native_word_comparisons)?;
        equal(&row.final_parameters, &reference.boundaries[63].parameters, "complete fragment parameters", &mut counters.native_word_comparisons)?;
    }
    typed(&row.final_state)?;
    require(row.callbacks_succeeded == 64 && row.processed_frames == FRAMES && row.submitted_events == 21 && row.segments == 81,
        "complete fragment successful host work")?;
    row.complete = true; Ok(())
}

fn new_arm(sequence: usize, kind: &'static str, slot: usize, round: Option<usize>, pair: Option<usize>, position: Option<usize>, pair_class: Option<&'static str>) -> Arm {
    Arm { sequence, kind, slot, pair, pair_position: position, round, pair_class, complete: false, callbacks_attempted: 0, callbacks_succeeded: 0,
        processed_frames: 0, submitted_events: 0, segments: 0, initial_state: Vec::new(), initial_parameters: Vec::new(),
        output: Vec::new(), final_state: Vec::new(), final_parameters: Vec::new(), boundaries: Vec::new(),
        caller_before: None, caller_after: None, start_cpu: None, end_cpu: None, start_qpc: None, end_qpc: None, ticks: None,
        context_pointer: 0, parameters_pointer: 0, output_pointer: 0 }
}

fn work(root: &Path, output: &Path, run: Run, evidence: &mut Evidence) -> Result<(), String> {
    evidence.stage = "arguments"; evidence.run = Some(run);
    evidence.stage = "exclusive-output"; fs::create_dir(output).map_err(|error| error.to_string())?; evidence.owned_output = true;
    evidence.stage = "process-identity"; evidence.counters.process_id_calls += 1; evidence.process_id = Some(unsafe { GetCurrentProcessId() });
    require(evidence.process_id != Some(0), "nonzero actual process ID")?;
    evidence.stage = "frontend"; evidence.counters.compile += 1;
    let program = musicalqlang::compile(SOURCE, Some("MathVoice")).map_err(|error| error.to_string())?;
    evidence.stage = "lowering"; evidence.counters.lower += 1; let plan = Plan::lower(&program)?;
    evidence.stage = "complete-plan-descriptor-identity";
    require(FP_MODE == 40896 && plan.name == "MathVoice" && !plan.has_input && plan.values.len() == 313 && plan.context_words() == 331
        && plan.parameter_initial.len() == 17 && plan.state_initial == STATE && plan.tables.is_empty() && plan.completion.is_none()
        && plan.persistent_types()? == [ScalarType::F32, ScalarType::I32, ScalarType::F32, ScalarType::Bool].repeat(4), "fresh admitted MathVoice Plan shape")?;
    evidence.counters.descriptor += 1; require(module::descriptor(&plan)? == DESCRIPTOR, "fresh complete C104 descriptor identity")?; evidence.descriptor_verified = true;
    evidence.counters.dump += 1; require(plan.dump() == PLAN_DUMP, "fresh complete C104 Plan dump identity")?; evidence.plan_verified = true;
    evidence.stage = "precomputed-absolute-event-windows"; evidence.windows = windows()?;
    evidence.stage = "fresh-reference-accepted-fixture-join"; reference(&plan, &mut evidence.reference, &mut evidence.counters)?;
    evidence.shared_output = vec![f32::from_bits(0x7fc04307); FRAMES];
    evidence.stage = "exact-default-image-hold";
    let _held_default_image = image_handle(root, DEFAULT_IMAGE_PATH, DEFAULT_IMAGE, 18432)?; evidence.default_image_verified = true;
    evidence.stage = "exact-candidate-image-hold";
    let _held_candidate_image = image_handle(root, CANDIDATE_IMAGE_PATH, CANDIDATE_IMAGE, 17920)?; evidence.candidate_image_verified = true;
    let mut slots: Vec<Option<Instance>> = (0..4).map(|_| None).collect();
    for slot in run.order {
        evidence.stage = "prepared-host-load"; evidence.counters.loads_attempted += 1;
        let path = if slot % 2 == 0 { DEFAULT_IMAGE_PATH } else { CANDIDATE_IMAGE_PATH };
        evidence.loads.push(LoadRecord { sequence: evidence.loads.len(), slot, loaded: false, metadata_complete: false,
            context_pointer: None, state_pointer: None, parameters_pointer: None, module_base: None,
            tick_pointer: None, process_pointer: None, query_pointer: None, lookup_path: String::new(), execution_mode: None,
            sample_rate_word: None, max_frames: None, state: Vec::new(), parameters: Vec::new() });
        slots[slot] = Some(unsafe { Instance::load_prepared(&root.join(path), &plan, RATE, 4096)? }); evidence.counters.loads_succeeded += 1;
        evidence.stage = "nonowning-loaded-image-observation";
        observe_loaded(root, path, slots[slot].as_ref().unwrap(), &mut evidence.counters, evidence.loads.last_mut().unwrap())?;
    }
    let mut instances: Vec<Instance> = slots.into_iter().collect::<Option<Vec<_>>>().ok_or("four retained logical instances")?;
    evidence.stage = "held-module-observation-consistency";
    let rows = (0..4).map(|slot| evidence.loads.iter().find(|row| row.slot == slot).ok_or("complete logical module observation"))
        .collect::<Result<Vec<_>, _>>()?;
    for (first, second) in [(0, 2), (1, 3)] {
        require(rows[first].module_base == rows[second].module_base && rows[first].tick_pointer == rows[second].tick_pointer
            && rows[first].process_pointer == rows[second].process_pointer && rows[first].query_pointer == rows[second].query_pointer,
            "same simultaneously held artifact has identical observed module and export addresses")?;
    }
    require(rows[0].module_base != rows[1].module_base, "two simultaneously held distinct images have distinct module bases")?;
    evidence.stage = "deterministic-affinity-pin"; let mut affinity = Affinity::pin(evidence.affinity.clone(), &mut evidence.counters)?;
    evidence.stage = "frequency-before"; evidence.qpf_before = Some(frequency(&mut evidence.counters)?);
    for index in 0..256 {
        evidence.stage = "empty-clock-before"; let sequence = evidence.chronology.len();
        evidence.chronology.push(Chronology { sequence, record_type: "empty_before", index });
        evidence.empty_before.push(ClockRecord { sequence, ..ClockRecord::default() });
        empty(&affinity, &mut evidence.counters, evidence.empty_before.last_mut().unwrap())?;
    }
    let mut schedule = Vec::with_capacity(140);
    for slot in 0..4 { schedule.push(("preflight", slot, None, None, None, None)); }
    for slot in [0, 1, 2, 3, 3, 2, 1, 0] { schedule.push(("warmup", slot, None, None, None, None)); }
    let classes = ["default_control", "matched_d0", "candidate_control", "matched_d1"];
    for round in 0..16 {
        let rotation = (round % 4 + round / 4) % 4;
        for position in 0..4 {
            let class = classes[(position + rotation) % 4];
            let mut slots = match class {
                "default_control" => [0, 2], "candidate_control" => [1, 3],
                "matched_d0" => [0, if round % 2 == 0 { 1 } else { 3 }],
                "matched_d1" => [2, if round % 2 == 0 { 3 } else { 1 }],
                _ => return Err("unrecognized frozen pair class".into()),
            };
            let reverse = match class {
                "default_control" | "candidate_control" => round % 2 == 1,
                "matched_d0" => (round / 2) % 2 == 1,
                "matched_d1" => (round / 2) % 2 == 0,
                _ => return Err("unrecognized frozen pair orientation".into()),
            };
            if reverse { slots.swap(0, 1); }
            for (pair_position, slot) in slots.into_iter().enumerate() {
                schedule.push(("timed", slot, Some(round), Some(4 * round + position), Some(pair_position), Some(class)));
            }
        }
    }
    require(schedule.len() == 140, "complete frozen matched schedule")?;
    for (kind, slot, round, pair, position, pair_class) in schedule {
        evidence.stage = "declared-fragment"; let sequence = evidence.chronology.len(); let index = evidence.arms.len();
        evidence.chronology.push(Chronology { sequence, record_type: "arm", index });
        evidence.arms.push(new_arm(sequence, kind, slot, round, pair, position, pair_class));
        arm(&mut instances[slot], &evidence.reference, &evidence.windows, &mut evidence.shared_output, &affinity,
            &mut evidence.counters, evidence.arms.last_mut().unwrap())?;
    }
    for index in 0..256 {
        evidence.stage = "empty-clock-after"; let sequence = evidence.chronology.len();
        evidence.chronology.push(Chronology { sequence, record_type: "empty_after", index });
        evidence.empty_after.push(ClockRecord { sequence, ..ClockRecord::default() });
        empty(&affinity, &mut evidence.counters, evidence.empty_after.last_mut().unwrap())?;
    }
    evidence.stage = "frequency-after"; evidence.qpf_after = Some(frequency(&mut evidence.counters)?);
    require(evidence.qpf_before == evidence.qpf_after, "QPC frequency unchanged across matched capture")?;
    evidence.stage = "affinity-restore"; affinity.restore()?;
    evidence.stage = "completed-counts";
    let c = &evidence.counters;
    require(c.compile == 1 && c.lower == 1 && c.descriptor == 1 && c.dump == 1 && c.fixture_decodes == 1
        && c.reference_instances == 1 && c.reference_ticks == 16384 && c.reference_word_comparisons == 18496
        && c.loads_attempted == 4 && c.loads_succeeded == 4 && c.process_id_calls == 1
        && c.module_handle_attempts == 4 && c.module_handle_successes == 4
        && c.export_address_attempts == 12 && c.export_address_successes == 12 && evidence.loads.len() == 4
        && evidence.loads.iter().all(|row| row.loaded && row.metadata_complete) && c.reprepares == 140 && c.native_word_comparisons == 2306696
        && c.qpc_calls == 1280 && c.qpf_calls == 2 && c.cpu_observations == 1305 && evidence.arms.len() == 140
        && evidence.arms.iter().all(|row| row.complete) && evidence.chronology.len() == 652,
        "exact completed declared matched counts")?;
    evidence.stage = "complete"; Ok(())
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for c in value.chars() { match c {
        '"' => result.push_str("\\\""), '\\' => result.push_str("\\\\"), '\n' => result.push_str("\\n"), '\r' => result.push_str("\\r"), '\t' => result.push_str("\\t"),
        c if c <= '\u{1f}' => write!(result, "\\u{:04x}", c as u32).unwrap(), c => result.push(c),
    } }
    result.push('"'); result
}
fn words(values: &[u32]) -> String { format!("[{}]", values.iter().map(|word| format!("\"0x{word:08x}\"")).collect::<Vec<_>>().join(",")) }
fn optional<T: std::fmt::Display>(value: Option<T>) -> String { value.map_or_else(|| "null".into(), |value| value.to_string()) }
fn pointer(value: usize) -> String { quoted(&format!("0x{value:016x}")) }
fn optional_pointer(value: Option<usize>) -> String { value.map_or_else(|| "null".into(), pointer) }
fn clock(value: &ClockRecord) -> String { format!("{{\"sequence\":{},\"start_qpc\":{},\"end_qpc\":{},\"delta_ticks\":{},\"start_cpu\":{},\"end_cpu\":{}}}", value.sequence, optional(value.start), optional(value.end), optional(value.ticks), optional(value.start_cpu), optional(value.end_cpu)) }
fn vector(binary: &mut Vec<u8>, values: &[u32]) -> Result<String, String> {
    let offset = binary.len() / 4;
    let end = values.len().checked_mul(4).and_then(|extent| binary.len().checked_add(extent)).ok_or("word evidence extent overflow")?;
    require(binary.len() % 4 == 0 && end <= BINARY_CAP, "bounded canonical word stream")?;
    for value in values { binary.extend_from_slice(&value.to_le_bytes()); }
    Ok(format!("{{\"offset_words\":{offset},\"words\":{}}}", values.len()))
}
fn snapshot(value: &Snapshot, binary: &mut Vec<u8>) -> Result<String, String> {
    let state = vector(binary, &value.state)?; let parameters = vector(binary, &value.parameters)?;
    Ok(format!("{{\"start\":{},\"end\":{},\"state_words\":{state},\"parameter_words\":{parameters},\"caller_mxcsr_after\":{}}}", value.start, value.end, value.caller_after))
}
fn instance_records(root: &Path) -> String {
    (0..4).map(|slot| {
        let (label, artifact, path, sha) = match slot {
            0 => ("D0", "default", DEFAULT_IMAGE_PATH, "52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347"),
            1 => ("F0", "candidate", CANDIDATE_IMAGE_PATH, "acfcafdef17029eeebe58aed6661da777c59161ee5708785801b3eb186634f98"),
            2 => ("D1", "default", DEFAULT_IMAGE_PATH, "52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347"),
            _ => ("F1", "candidate", CANDIDATE_IMAGE_PATH, "acfcafdef17029eeebe58aed6661da777c59161ee5708785801b3eb186634f98"),
        };
        format!("{{\"slot\":{slot},\"label\":{},\"artifact\":{},\"image\":{},\"image_expected_sha256\":{}}}", quoted(label), quoted(artifact), quoted(&root.join(path).to_string_lossy()), quoted(sha))
    }).collect::<Vec<_>>().join(",")
}
fn load_records(root: &Path, evidence: &Evidence) -> String {
    evidence.loads.iter().map(|row| {
        let path = if row.slot % 2 == 0 { DEFAULT_IMAGE_PATH } else { CANDIDATE_IMAGE_PATH };
        let artifact = if row.slot % 2 == 0 { "default" } else { "candidate" };
        let rate_word = row.sample_rate_word.map_or_else(|| "null".into(), |word| quoted(&format!("0x{word:08x}")));
        let execution_mode = row.execution_mode.map_or_else(|| "null".into(), quoted);
        let rva = |address: Option<usize>| address.and_then(|value| row.module_base.and_then(|base| value.checked_sub(base)));
        format!("{{\"sequence\":{},\"slot\":{},\"artifact\":{},\"image\":{},\"loaded\":{},\"metadata_complete\":{},\"observer_lookup_path\":{},\"execution_mode\":{execution_mode},\"sample_rate_word\":{rate_word},\"max_prepared_frames\":{},\"context_pointer\":{},\"state_pointer\":{},\"parameters_pointer\":{},\"module_base\":{},\"tick_pointer\":{},\"process_pointer\":{},\"query_pointer\":{},\"tick_rva\":{},\"process_rva\":{},\"query_rva\":{},\"initial_state_words\":{},\"initial_parameter_words\":{}}}", row.sequence, row.slot, quoted(artifact), quoted(&root.join(path).to_string_lossy()), row.loaded, row.metadata_complete, quoted(&row.lookup_path), optional(row.max_frames), optional_pointer(row.context_pointer), optional_pointer(row.state_pointer), optional_pointer(row.parameters_pointer), optional_pointer(row.module_base), optional_pointer(row.tick_pointer), optional_pointer(row.process_pointer), optional_pointer(row.query_pointer), optional_pointer(rva(row.tick_pointer)), optional_pointer(rva(row.process_pointer)), optional_pointer(rva(row.query_pointer)), words(&row.state), words(&row.parameters))
    }).collect::<Vec<_>>().join(",")
}

fn observations(root: &Path, evidence: &Evidence) -> Result<(String, Vec<u8>), String> {
    let mut binary = Vec::with_capacity(9385312);
    let reference_output = vector(&mut binary, &evidence.reference.output)?;
    let reference_boundaries = evidence.reference.boundaries.iter().map(|row| snapshot(row, &mut binary)).collect::<Result<Vec<_>, _>>()?.join(",");
    let windows = evidence.windows.iter().map(|window| {
        let events = window.absolute.iter().map(|event| format!("{{\"sequence\":{},\"absolute_frame\":{},\"local_offset\":{},\"parameter_index\":{},\"value_word\":\"0x{:08x}\"}}", event.sequence, event.frame, event.frame - window.start, event.parameter, event.word)).collect::<Vec<_>>().join(",");
        format!("{{\"start\":{},\"end\":{},\"inferred_segments\":{},\"events\":[{events}]}}", window.start, window.end, window.segments)
    }).collect::<Vec<_>>().join(",");
    let affinity = evidence.affinity.borrow();
    let affinity_json = format!("{{\"selection_rule\":\"least-significant-process-and-system-bit-single-group\",\"group_count\":{},\"process_mask\":{},\"system_mask\":{},\"selected_mask\":{},\"selected_cpu\":{},\"original_thread_mask\":{},\"pin_return_mask\":{},\"pin_cpu\":{},\"restore_attempted\":{},\"restore_return_mask\":{},\"restore_readback_mask\":{},\"restored\":{},\"drop_restore_attempted\":{},\"drop_restore_return_mask\":{}}}", affinity.group_count, pointer(affinity.process), pointer(affinity.system), pointer(affinity.selected), affinity.cpu, pointer(affinity.original), pointer(affinity.pin_returned), optional(affinity.pin_cpu), affinity.restore_attempted, optional_pointer(affinity.restore_returned), optional_pointer(affinity.restore_readback), affinity.restored, affinity.drop_restore_attempted, optional_pointer(affinity.drop_restore_returned));
    let mut arms = Vec::with_capacity(evidence.arms.len());
    for row in &evidence.arms {
        let initial_state = vector(&mut binary, &row.initial_state)?;
        let initial_parameters = vector(&mut binary, &row.initial_parameters)?;
        let output = vector(&mut binary, &row.output)?;
        let final_state = vector(&mut binary, &row.final_state)?;
        let final_parameters = vector(&mut binary, &row.final_parameters)?;
        let boundaries = row.boundaries.iter().map(|boundary| snapshot(boundary, &mut binary)).collect::<Result<Vec<_>, _>>()?.join(",");
        let measurement = if row.kind == "timed" { format!("{{\"start_qpc\":{},\"end_qpc\":{},\"delta_ticks\":{}}}", optional(row.start_qpc), optional(row.end_qpc), optional(row.ticks)) } else { "null".into() };
        let pair_class = row.pair_class.map_or_else(|| "null".into(), quoted);
        arms.push(format!("{{\"sequence\":{},\"kind\":{},\"slot\":{},\"pair_id\":{},\"pair_position\":{},\"round\":{},\"pair_class\":{pair_class},\"complete\":{},\"callback_attempts\":{},\"callback_successes\":{},\"processed_frames\":{},\"submitted_events\":{},\"inferred_segments\":{},\"initial_state_words\":{initial_state},\"initial_parameter_words\":{initial_parameters},\"output_words\":{output},\"final_state_words\":{final_state},\"final_parameter_words\":{final_parameters},\"preflight_boundaries\":[{boundaries}],\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"start_cpu\":{},\"end_cpu\":{},\"measurement\":{measurement},\"context_pointer\":{},\"parameters_pointer\":{},\"output_pointer\":{}}}", row.sequence, quoted(row.kind), row.slot, optional(row.pair), optional(row.pair_position), optional(row.round), row.complete, row.callbacks_attempted, row.callbacks_succeeded, row.processed_frames, row.submitted_events, row.segments, optional(row.caller_before), optional(row.caller_after), optional(row.start_cpu), optional(row.end_cpu), pointer(row.context_pointer), pointer(row.parameters_pointer), pointer(row.output_pointer)));
    }
    let arms = arms.join(",");
    let chronology = evidence.chronology.iter().map(|row| format!("{{\"sequence\":{},\"record_type\":{},\"index\":{}}}", row.sequence, quoted(row.record_type), row.index)).collect::<Vec<_>>().join(",");
    let empty_before = evidence.empty_before.iter().map(clock).collect::<Vec<_>>().join(",");
    let empty_after = evidence.empty_after.iter().map(clock).collect::<Vec<_>>().join(",");
    let inflight: Vec<_> = evidence.shared_output.iter().map(|value| value.to_bits()).collect();
    let inflight = vector(&mut binary, &inflight)?;
    let word_evidence = format!("{{\"path\":{},\"encoding\":\"raw-u32-little-endian\",\"bytes\":{},\"words\":{},\"extent_contract\":\"C112-word-stream-v1\"}}", quoted(&root.join(evidence.run.map_or_else(|| OUTPUT_ROOT.into(), Run::output)).join("WORDS_01.bin").to_string_lossy()), binary.len(), binary.len() / 4);
    let instances = instance_records(root);
    let loads = load_records(root, evidence);
    let run_id = evidence.run.map_or_else(|| "null".into(), |run| quoted(run.id));
    let run_ordinal = optional(evidence.run.map(|run| run.ordinal));
    let first_image = evidence.run.map_or_else(|| "null".into(), |run| quoted(run.first_image));
    let load_slots = evidence.run.map_or_else(|| "null".into(), |run| format!("[{},{},{},{}]", run.order[0], run.order[1], run.order[2], run.order[3]));
    let pid = optional(evidence.process_id);
    let json = format!("{{\"schema\":\"musicalqcompiler.load-order-profile-observations\",\"version\":1,\"run_id\":{run_id},\"run_ordinal\":{run_ordinal},\"first_image\":{first_image},\"load_slots\":{load_slots},\"process_id\":{pid},\"load_records\":[{loads}],\"fixture\":{{\"path\":{},\"bytes\":{},\"encoding\":\"raw-u32-little-endian\",\"words\":18496,\"output_words\":16384,\"boundary_records\":64,\"state_words_per_record\":16,\"parameter_words_per_record\":17}},\"initial_state_words\":{},\"initial_parameter_words\":{},\"state_types\":[\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\"],\"reference\":{{\"output_words\":{reference_output},\"boundaries\":[{reference_boundaries}],\"accepted_fixture_joined\":{}}},\"event_windows\":[{windows}],\"affinity\":{affinity_json},\"clocks\":{{\"qpf_before\":{},\"qpf_after\":{},\"empty_before\":[{empty_before}],\"empty_after\":[{empty_after}]}},\"arms\":[{arms}],\"chronology\":[{chronology}],\"inflight_shared_output_words\":{inflight},\"instances\":[{instances}],\"word_evidence\":{word_evidence}}}\n", quoted(FIXTURE_PATH), FIXTURE.len(), words(&STATE), words(&INITIAL), evidence.reference.fixture_joined, optional(evidence.qpf_before), optional(evidence.qpf_after));
    Ok((json, binary))
}
fn report(root: &Path, evidence: &Evidence, error: Option<&str>) -> String {
    let c = &evidence.counters;
    let run_id = evidence.run.map_or_else(|| "null".into(), |run| quoted(run.id));
    let run_ordinal = optional(evidence.run.map(|run| run.ordinal));
    let first_image = evidence.run.map_or_else(|| "null".into(), |run| quoted(run.first_image));
    let load_slots = evidence.run.map_or_else(|| "null".into(), |run| format!("[{},{},{},{}]", run.order[0], run.order[1], run.order[2], run.order[3]));
    let pid = optional(evidence.process_id);
    let process_calls = c.process_id_calls; let module_attempts = c.module_handle_attempts; let module_successes = c.module_handle_successes;
    let export_attempts = c.export_address_attempts; let export_successes = c.export_address_successes;
    let attempts: usize = evidence.arms.iter().map(|row| row.callbacks_attempted).sum();
    let successes: usize = evidence.arms.iter().map(|row| row.callbacks_succeeded).sum();
    let frames: usize = evidence.arms.iter().map(|row| row.processed_frames).sum();
    let events: usize = evidence.arms.iter().map(|row| row.submitted_events).sum();
    let segments: usize = evidence.arms.iter().map(|row| row.segments).sum();
    let completed = |kind| evidence.arms.iter().filter(|row| row.kind == kind && row.complete).count();
    let images = format!("[{{\"artifact\":\"default\",\"path\":{},\"bytes\":18432,\"expected_sha256\":\"52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347\"}},{{\"artifact\":\"candidate\",\"path\":{},\"bytes\":17920,\"expected_sha256\":\"acfcafdef17029eeebe58aed6661da777c59161ee5708785801b3eb186634f98\"}}]", quoted(&root.join(DEFAULT_IMAGE_PATH).to_string_lossy()), quoted(&root.join(CANDIDATE_IMAGE_PATH).to_string_lossy()));
    format!("{{\"schema\":\"musicalqcompiler.load-order-profile\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"run_id\":{run_id},\"run_ordinal\":{run_ordinal},\"first_image\":{first_image},\"load_slots\":{load_slots},\"process_id\":{pid},\"role\":\"development\",\"source\":\"examples/math_voice.aud\",\"entry\":\"MathVoice\",\"language_revision\":{},\"images\":{images},\"fixture\":{},\"fixture_expected_sha256\":\"99bd32c9464d3533b7a1775cfdafdca554b5f4df9f59498b27bf10e830b6d511\",\"identity_checks\":{{\"fresh_descriptor_exact_bytes\":{},\"fresh_plan_exact_dump\":{},\"held_default_image_exact_bytes\":{},\"held_candidate_image_exact_bytes\":{},\"accepted_fixture_reference_join\":{}}},\"sample_rate_hz\":48000,\"frames_per_fragment\":16384,\"frames_per_callback\":256,\"max_prepared_frames\":4096,\"processing_mxcsr\":{FP_MODE},\"caller_mxcsr\":{CALLER},\"initial_caller_mxcsr\":{},\"final_caller_mxcsr\":{},\"output_directory\":{},\"output_directory_created\":{},\"observations_written\":{},\"observations_bytes\":{},\"binary_written\":{},\"binary_bytes\":{},\"binary_words\":{},\"binary_path\":{},\"counters\":{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"descriptor_calls\":{},\"plan_dump_calls\":{},\"fixture_decode_calls\":{},\"fixture_words\":18496,\"reference_instances\":{},\"reference_tick_calls\":{},\"reference_word_comparisons\":{},\"host_load_prepared_attempts\":{},\"host_load_prepared_successes\":{},\"query_entries_inferred_from_successful_loads\":{},\"host_reprepare_calls\":{},\"fragment_attempts\":{},\"fragment_successes\":{},\"preflight_fragments\":{},\"warmup_fragments\":{},\"timed_fragments\":{},\"host_process_events_attempts\":{attempts},\"host_process_events_successes\":{successes},\"processed_source_frames_on_successful_returns\":{frames},\"submitted_parameter_events\":{events},\"process_entries_inferred_from_successful_host_segments\":{segments},\"native_word_comparisons\":{},\"explicit_qpc_calls\":{},\"explicit_qpf_calls\":{},\"cpu_observations\":{},\"empty_clock_records\":{},\"chronology_records\":{},\"emitter_calls\":0,\"artifact_build_calls\":0,\"source_oracle_calls\":0,\"tick_export_calls\":0,\"process_id_calls\":{process_calls},\"module_handle_attempts\":{module_attempts},\"module_handle_successes\":{module_successes},\"export_address_attempts\":{export_attempts},\"export_address_successes\":{export_successes}}},\"measurement_scope\":\"one complete 64-call checked host fragment including dispatch loop result checks barriers integer work-counter bookkeeping and generated numerical-mode save/restore; no harness setup comparison diagnostic MXCSR or CPU observations inside QPC\",\"caller_observation_scope\":\"each preflight callback; before and after every complete fragment; no timed per-callback observation\",\"raw_generated_entry_instrumentation\":false,\"candidate_comparison\":true,\"performance_decision_in_child\":false,\"heldout_performance\":false,\"callback_tail_qualification\":false,\"production_host_qualification\":false}}\n", quoted(if error.is_none() { "C112_LOAD_ORDER_PROFILE_REPORTED" } else { "C112_LOAD_ORDER_PROFILE_FAILED" }), quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), quoted(musicalqcompiler::LANGUAGE_REVISION), quoted(FIXTURE_PATH), evidence.descriptor_verified, evidence.plan_verified, evidence.default_image_verified, evidence.candidate_image_verified, evidence.reference.fixture_joined, evidence.initial_caller, evidence.final_caller, quoted(&root.join(evidence.run.map_or_else(|| OUTPUT_ROOT.into(), Run::output)).to_string_lossy()), evidence.owned_output, evidence.observations_written, evidence.observations_bytes, evidence.binary_written, evidence.binary_bytes, evidence.binary_bytes / 4, quoted(&root.join(evidence.run.map_or_else(|| OUTPUT_ROOT.into(), Run::output)).join("WORDS_01.bin").to_string_lossy()),
        c.compile, c.lower, c.descriptor, c.dump, c.fixture_decodes, c.reference_instances, c.reference_ticks, c.reference_word_comparisons, c.loads_attempted, c.loads_succeeded, c.loads_succeeded, c.reprepares, evidence.arms.len(), evidence.arms.iter().filter(|row| row.complete).count(), completed("preflight"), completed("warmup"), completed("timed"), c.native_word_comparisons, c.qpc_calls, c.qpf_calls, c.cpu_observations, evidence.empty_before.len() + evidence.empty_after.len(), evidence.chronology.len())
}
fn write_new(path: &Path, bytes: &[u8], cap: usize) -> Result<(), String> {
    require(bytes.len() <= cap, "declared evidence extent cap")?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?; file.flush().map_err(|error| error.to_string())?;
    require(file.metadata().map_err(|error| error.to_string())?.len() == bytes.len() as u64, "written evidence extent")
}
fn main() -> ExitCode {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")); let configuration = run_config();
    let output = root.join(configuration.as_ref().map_or_else(|_| OUTPUT_ROOT.into(), |run| run.output()));
    let original = mxcsr(); let _restore = CallerMode::install(original);
    let mut evidence = Evidence { initial_caller: original, ..Evidence::default() };
    let mut error = match configuration {
        Ok(run) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&root, &output, run, &mut evidence))) {
            Ok(result) => result.err(), Err(_) => Some("Rust load-order capture panic; retained in-memory prefix only".into()),
        },
        Err(error) => Some(error),
    };
    evidence.final_caller = mxcsr();
    if evidence.final_caller != original { error = Some(match error { Some(previous) => format!("{previous}; matched capture caller MXCSR changed"), None => "matched capture caller MXCSR changed".into() }); }
    if evidence.owned_output {
        match observations(&root, &evidence) {
            Ok((payload, binary)) => {
                evidence.observations_bytes = payload.len(); evidence.binary_bytes = binary.len();
                if error.is_none() && binary.len() != 9385312 { error = Some("complete canonical word extent mismatch".into()); }
                if let Err(failure) = write_new(&output.join("WORDS_01.bin"), &binary, BINARY_CAP) {
                    error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure });
                } else { evidence.binary_written = true; }
                if let Err(failure) = write_new(&output.join("OBSERVATIONS_01.json"), payload.as_bytes(), PAYLOAD_CAP) {
                    error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure });
                } else { evidence.observations_written = true; }
            }
            Err(failure) => { evidence.stage = "observation-serialization"; error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure }); }
        }
    }
    let mut line = report(&root, &evidence, error.as_deref());
    if evidence.owned_output {
        if let Err(failure) = write_new(&output.join("REPORT_01.json"), line.as_bytes(), 64 * 1024) {
            evidence.stage = "report-write"; error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure });
            line = report(&root, &evidence, error.as_deref());
        }
    }
    print!("{line}"); if error.is_none() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
