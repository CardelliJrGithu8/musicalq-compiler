use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module,
    plan::{Plan, ScalarType, FP_MODE}, reference::Evaluator};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;
use std::process::ExitCode;

const SOURCE: &str = include_str!("fixtures/child_fixed_delay_01.aud");
const FROZEN_SPEC: &str = include_str!("CHILD_HOST_SPEC_01.json");
const RETAINED_ORACLE: &str = include_str!("../../../artifacts/C121-host-build-01/operation/00-capture-oracle.stdout");
const RETAINED_PLAN: &str = include_str!("../../../artifacts/C121-native-construction-01/payload/native.plan");
const RETAINED_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/C121-native-construction-01/payload/native.descriptor.bin");
const RETAINED_IMAGE: &[u8] = include_bytes!("../../../artifacts/C121-native-construction-01/payload/native.dll");
const IMAGE: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C121-native-construction-01\payload\native.dll";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C121-host-native-01\host-01";
const REPORT_CAP: usize = 2 * 1024 * 1024 - 8192;
const STDOUT_CAP: usize = 4096;
const CANARY: u32 = 0x7fc1_2345;
const INITIAL: [u32; 6] = [0x3e80_0000, 0, 0, 0, 0, 0];
const INPUT: [u32; 16] = [0x80000000, 0x80000000, 0x80000000, 0x00000000, 0x3f800000, 0xbf800000, 0x40000000, 0xbf000000, 0x00000000, 0x3e800000, 0xbe800000, 0x80000000, 0x3fc00000, 0xbfc00000, 0x3f000000, 0xc0000000];
const EXPECTED_OUTPUT: [u32; 16] = [0x3e800000, 0x80000000, 0x80000000, 0x80000000, 0x00000000, 0x40800000, 0xc0400000, 0x41000000, 0xc0000000, 0x40800000, 0x3f800000, 0xbf800000, 0x3f000000, 0x40c00000, 0xc0900000, 0x40000000];
const EXPECTED_STATES: [[u32; 6]; 17] = [
    [0x3e800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000],
    [0x80000000, 0x80000000, 0x80000000, 0x00000000, 0x00000000, 0x80000000],
    [0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x00000000, 0x80000000],
    [0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000, 0x80000000],
    [0x00000000, 0x00000000, 0x00000000, 0x80000000, 0x80000000, 0x00000000],
    [0x3f800000, 0x40000000, 0x40000000, 0x00000000, 0x80000000, 0x3f800000],
    [0xbf800000, 0xc0000000, 0xc0000000, 0x40000000, 0x00000000, 0xbf800000],
    [0x40000000, 0x40800000, 0x40800000, 0xc0000000, 0x40000000, 0x40000000],
    [0xbf000000, 0xbf800000, 0xbf800000, 0x40800000, 0xc0000000, 0xbf000000],
    [0x00000000, 0x00000000, 0x00000000, 0xbf800000, 0x40800000, 0x00000000],
    [0x3e800000, 0x3f000000, 0x3f000000, 0x00000000, 0xbf800000, 0x3e800000],
    [0xbe800000, 0xbf000000, 0xbf000000, 0x3f000000, 0x00000000, 0xbe800000],
    [0x80000000, 0x80000000, 0x80000000, 0xbf000000, 0x3f000000, 0x80000000],
    [0x3fc00000, 0x40400000, 0x40400000, 0x80000000, 0xbf000000, 0x3fc00000],
    [0xbfc00000, 0xc0400000, 0xc0400000, 0x40400000, 0x80000000, 0xbfc00000],
    [0x3f000000, 0x3f800000, 0x3f800000, 0xc0400000, 0x40400000, 0x3f000000],
    [0xc0000000, 0xc0800000, 0xc0800000, 0x3f800000, 0xc0400000, 0xc0000000],
];

fn need(value: bool, reason: &str) -> Result<(), String> {
    if value { Ok(()) } else { Err(reason.to_owned()) }
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(), c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn words(values: &[u32]) -> String {
    format!("[{}]", values.iter().map(|value| format!("\"0x{value:08x}\"")).collect::<Vec<_>>().join(","))
}

fn word(value: u32) -> String { format!("\"0x{value:08x}\"") }
fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn mode_name(mode: ExecutionMode) -> &'static str { match mode { ExecutionMode::Block => "Block", ExecutionMode::Tick => "Tick" } }

fn events_json(events: &[ParameterEvent]) -> String {
    format!("[{}]", events.iter().map(|event| format!("{{\"offset\":{},\"parameter\":{},\"value_word\":\"0x{:08x}\"}}",
        event.offset, event.parameter, event.value.to_bits())).collect::<Vec<_>>().join(","))
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

struct CallerMode(u32);
impl CallerMode {
    fn install(value: u32) -> Self {
        let previous = mxcsr();
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }
        Self(previous)
    }
}
impl Drop for CallerMode {
    fn drop(&mut self) { unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &self.0, options(nostack)); } }
}

fn add(mut a: f32, b: f32) -> f32 {
    unsafe { std::arch::asm!("addss {a}, {b}", a = inout(xmm_reg) a, b = in(xmm_reg) b, options(nostack)); }
    a
}

fn mul(mut a: f32, b: f32) -> f32 {
    unsafe { std::arch::asm!("mulss {a}, {b}", a = inout(xmm_reg) a, b = in(xmm_reg) b, options(nostack)); }
    a
}

#[derive(Clone)]
struct Snapshot { state: Vec<u32>, parameters: Vec<u32>, rate: u32, capacity: usize, mode: ExecutionMode }
impl Snapshot {
    fn take(instance: &Instance) -> Self {
        Self { state: instance.state().to_vec(), parameters: bits(instance.parameters()),
            rate: instance.sample_rate().to_bits(), capacity: instance.max_frames(), mode: instance.execution_mode() }
    }
    fn json(&self) -> String {
        format!("{{\"state_words\":{},\"parameter_words\":{},\"sample_rate_word\":\"0x{:08x}\",\"max_frames\":{},\"execution_mode\":{}}}",
            words(&self.state), words(&self.parameters), self.rate, self.capacity, quoted(mode_name(self.mode)))
    }

}

#[derive(Default)]
struct Counts {
    compile: usize, lower: usize, dump: usize, descriptor: usize, image_reads: usize,
    evaluator_instances: usize, reference_ticks: usize, queue_steps: usize,
    load_attempts: usize, load_returns: usize, load_successes: usize, mode_sets: usize,
    process_attempts: usize, process_returns: usize, process_successes: usize, inplace_attempts: usize, inplace_returns: usize, inplace_successes: usize,
    zero_successes: usize, processed_frames: usize, submitted_events: usize, successful_events: usize, rejected_events: usize,
    inferred_tick: usize, inferred_process: usize, resets: usize, reprepare_attempts: usize, reprepare_returns: usize, reprepare_successes: usize, explicit_drops: usize,
    main_configurations: usize, main_attempts: usize, main_successes: usize, main_zero: usize, main_frames: usize,
    main_events: usize, main_tick: usize, main_process: usize, invalid_buffers: usize, invalid_events: usize,
}
impl Counts {
    fn json(&self) -> String {
        format!(concat!("{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"plan_dump_calls\":{},\"explicit_descriptor_calls\":{},\"image_byte_reads\":{},",
            "\"evaluator_instances\":{},\"reference_tick_calls\":{},\"queue_frame_steps\":{},\"host_load_attempts\":{},\"host_load_returns\":{},\"host_load_successes\":{},\"mode_set_calls\":{},",
            "\"host_process_events_attempts\":{},\"host_process_events_returns\":{},\"host_process_events_successes\":{},\"host_process_in_place_attempts\":{},\"host_process_in_place_returns\":{},\"host_process_in_place_successes\":{},",
            "\"host_callback_attempts\":{},\"host_callback_returns\":{},\"host_callback_successes\":{},\"host_callback_refusals\":{},",
            "\"successful_zero_frame_callbacks\":{},\"processed_frames_on_success\":{},\"all_submitted_event_memberships\":{},\"successful_event_memberships\":{},\"rejected_event_memberships\":{},",
            "\"query_entries_inferred_from_successful_loads\":{},\"internal_descriptors_inferred_from_successful_loads\":{},\"tick_entries_inferred\":{},\"process_entries_inferred\":{},",
            "\"reset_calls\":{},\"reprepare_attempts\":{},\"reprepare_returns\":{},\"reprepare_successes\":{},\"explicit_drop_calls\":{},\"main_configurations\":{},\"main_callback_attempts\":{},",
            "\"main_callback_successes\":{},\"main_zero_callbacks\":{},\"main_processed_frames\":{},\"main_event_memberships\":{},\"main_tick_entries_inferred\":{},\"main_process_entries_inferred\":{},",
            "\"invalid_buffers_returns\":{},\"invalid_events_returns\":{},\"encoder_calls\":0,\"artifact_build_calls\":0,\"assembler_or_linker_calls\":0,\"admission_reader_calls\":0,\"direct_generated_export_calls\":0,\"benchmark_calls\":0}}"),
            self.compile,self.lower,self.dump,self.descriptor,self.image_reads,self.evaluator_instances,self.reference_ticks,self.queue_steps,
            self.load_attempts,self.load_returns,self.load_successes,self.mode_sets,self.process_attempts,self.process_returns,self.process_successes,self.inplace_attempts,self.inplace_returns,self.inplace_successes,
            self.process_attempts+self.inplace_attempts,self.process_returns+self.inplace_returns,self.process_successes+self.inplace_successes,self.invalid_buffers+self.invalid_events,
            self.zero_successes,self.processed_frames,self.submitted_events,self.successful_events,self.rejected_events,self.load_successes,self.load_successes,self.inferred_tick,self.inferred_process,
            self.resets,self.reprepare_attempts,self.reprepare_returns,self.reprepare_successes,self.explicit_drops,self.main_configurations,self.main_attempts,self.main_successes,self.main_zero,self.main_frames,
            self.main_events,self.main_tick,self.main_process,self.invalid_buffers,self.invalid_events)
    }
    fn expected(&self) -> bool {
        (self.compile,self.lower,self.dump,self.descriptor,self.image_reads) == (1,1,1,1,5)
            && (self.evaluator_instances,self.reference_ticks,self.queue_steps) == (1,16,16)
            && (self.load_attempts,self.load_returns,self.load_successes,self.mode_sets) == (4,4,4,4)
            && (self.process_attempts,self.process_returns,self.process_successes,self.inplace_attempts,self.inplace_returns,self.inplace_successes) == (22,22,22,0,0,0)
            && (self.zero_successes,self.processed_frames,self.submitted_events,self.successful_events,self.rejected_events) == (7,80,0,0,0)
            && (self.inferred_tick,self.inferred_process,self.resets,self.reprepare_attempts,self.reprepare_returns,self.reprepare_successes,self.explicit_drops) == (48,6,1,1,1,1,0)
            && (self.main_configurations,self.main_attempts,self.main_successes,self.main_zero,self.main_frames,self.main_events,self.main_tick,self.main_process) == (4,18,18,6,64,0,32,6)
            && (self.invalid_buffers,self.invalid_events) == (0,0)
    }
}

#[derive(Default)]
struct Evidence {
    stage: &'static str, owned_output: bool, counts: Counts, semantic: Option<String>, model_records: Vec<String>, host_records: Vec<String>,
    completed_main: Vec<String>, initial_mxcsr: u32, final_mxcsr: Option<u32>, error: Option<String>,
}

struct Queue { state: [u32; 6] }
impl Queue {
    fn new() -> Self { Self { state: INITIAL } }
    fn tick(&mut self, input: u32) -> u32 {
        let _guard = CallerMode::install(FP_MODE);
        let old = self.state;
        let x = f32::from_bits(input);
        let selected = if x > 0.0 { old[4] } else { old[5] };
        let y = add(add(f32::from_bits(old[0]),f32::from_bits(old[1])),f32::from_bits(selected));
        let doubled = mul(x,2.0).to_bits();
        self.state = [input,doubled,doubled,old[2],old[3],input];
        y.to_bits()
    }
}

struct Model { queue: Queue, evaluator: Evaluator }
#[derive(Clone)]
struct Step { output: u32, state: Vec<u32> }
impl Model {
    fn new(plan: &Plan, e: &mut Evidence) -> Result<Self, String> {
        e.counts.evaluator_instances += 1;
        let _guard = CallerMode::install(FP_MODE);
        let mut evaluator = Evaluator::new(plan);
        let queue = Queue::new();
        let state = bits(evaluator.state());
        let parameters = bits(evaluator.parameters_mut());
        e.model_records.push(format!("{{\"kind\":\"initial\",\"label\":\"canonical\",\"queue_state_words\":{},\"reference_state_words\":{},\"queue_parameter_words\":[],\"reference_parameter_words\":{}}}",words(&queue.state),words(&state),words(&parameters)));
        need(state == INITIAL && state == EXPECTED_STATES[0] && parameters.is_empty(),"exact initial six-word queue/reference/defaults")?;
        Ok(Self { queue, evaluator })
    }
    fn tick(&mut self, plan: &Plan, frame: usize, e: &mut Evidence) -> Result<Step,String> {
        let input = INPUT[frame];
        e.counts.queue_steps += 1;
        let output = self.queue.tick(input);
        e.counts.reference_ticks += 1;
        let _guard = CallerMode::install(FP_MODE);
        let reference = self.evaluator.tick(plan,f32::from_bits(input),48000.0).to_bits();
        let state = bits(self.evaluator.state());
        let parameters = bits(self.evaluator.parameters_mut());
        e.model_records.push(format!("{{\"kind\":\"frame\",\"label\":\"canonical-{frame:02}\",\"input_word\":{},\"queue_output\":{},\"reference_output\":{},\"queue_state_words\":{},\"reference_state_words\":{},\"queue_parameter_words\":[],\"reference_parameter_words\":{}}}",word(input),word(output),word(reference),words(&self.queue.state),words(&state),words(&parameters)));
        need(output == reference && output == EXPECTED_OUTPUT[frame] && state == self.queue.state && state == EXPECTED_STATES[frame+1] && parameters.is_empty(),"complete frozen literal queue/reference output/state words")?;
        Ok(Step { output, state })
    }
}

fn load_instance(plan: &Plan, mode: ExecutionMode, caller: u32, label: &str, e: &mut Evidence) -> Result<Instance,String> {
    image(e)?;
    e.counts.load_attempts += 1;
    let guard = CallerMode::install(caller);
    let before = mxcsr();
    let result = unsafe { Instance::load_prepared(Path::new(IMAGE),plan,48000.0,16) };
    let after = mxcsr();
    drop(guard);
    e.counts.load_returns += 1;
    match result {
        Err(error) => {
            e.host_records.push(format!("{{\"kind\":\"load\",\"label\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"loader_mxcsr_preservation_claimed\":false,\"error\":{},\"snapshot\":null}}",quoted(label),word(before),word(after),quoted(&error)));
            Err(error)
        }
        Ok(mut instance) => {
            e.counts.load_successes += 1;
            e.counts.mode_sets += 1;
            instance.set_execution_mode(mode);
            let state = Snapshot::take(&instance);
            e.host_records.push(format!("{{\"kind\":\"load\",\"label\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"loader_mxcsr_preservation_claimed\":false,\"error\":null,\"snapshot\":{}}}",quoted(label),word(before),word(after),state.json()));
            need(before == caller && state.state == INITIAL && state.parameters.is_empty() && state.rate == 48000.0f32.to_bits() && state.capacity == 16 && state.mode == mode,"new instance exact six-word public defaults and preparation")?;
            Ok(instance)
        }
    }
}

struct Call { before: Snapshot, after: Snapshot, output: Vec<u32>, error: Option<ProcessError> }

fn invoke(instance: &mut Instance, input: &[u32], initial_output: &[u32], events: &[ParameterEvent], in_place: bool,
    caller: u32, label: &str, main: bool, e: &mut Evidence) -> Result<Call, String> {
    need(!in_place && events.is_empty() && input.len() == initial_output.len(), "frozen separate no-event callback only")?;
    let before_state = Snapshot::take(instance);
    let input_values: Vec<_> = input.iter().map(|word| f32::from_bits(*word)).collect();
    let mut output: Vec<_> = initial_output.iter().map(|word| f32::from_bits(*word)).collect();
    if in_place { e.counts.inplace_attempts += 1; } else { e.counts.process_attempts += 1; }
    e.counts.submitted_events += events.len();
    if main { e.counts.main_attempts += 1; }
    let guard = CallerMode::install(caller);
    let before = mxcsr();
    let result = if in_place { instance.process_in_place(&mut output, events) } else { instance.process_events(&input_values, &mut output, events) };
    let after = mxcsr();
    drop(guard);
    if in_place { e.counts.inplace_returns += 1; } else { e.counts.process_returns += 1; }
    let output = bits(&output);
    let after_state = Snapshot::take(instance);
    let error = result.err();
    let error_json = error.map_or_else(|| "null".into(), |value| quoted(match value { ProcessError::InvalidBuffers => "InvalidBuffers", ProcessError::InvalidEvents => "InvalidEvents" }));
    if error.is_none() {
        if in_place { e.counts.inplace_successes += 1; } else { e.counts.process_successes += 1; }
        let frames = output.len();
        e.counts.processed_frames += frames; e.counts.successful_events += events.len();
        if frames == 0 { e.counts.zero_successes += 1; }
        let segments = if frames == 0 { 0 } else { 1 + events.iter().filter(|event| event.offset > 0).map(|event| event.offset).collect::<std::collections::BTreeSet<_>>().len() };
        let (tick, process) = if before_state.mode == ExecutionMode::Tick { (frames, 0) } else { (0, segments) };
        e.counts.inferred_tick += tick; e.counts.inferred_process += process;
        if main {
            e.counts.main_successes += 1; e.counts.main_frames += frames; e.counts.main_events += events.len();
            e.counts.main_tick += tick; e.counts.main_process += process;
            if frames == 0 { e.counts.main_zero += 1; }
        }
    } else {
        e.counts.rejected_events += events.len();
        if error == Some(ProcessError::InvalidBuffers) { e.counts.invalid_buffers += 1; }
        else { e.counts.invalid_events += 1; }
    }
    e.host_records.push(format!(concat!("{{\"kind\":\"callback\",\"label\":{},\"main_matrix\":{},\"in_place\":{},\"input_words\":{},\"initial_output_words\":{},",
        "\"events\":{},\"output_words\":{},\"before\":{},\"after\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"error\":{}}}"),
        quoted(label),main,in_place,words(input),words(initial_output),events_json(events),words(&output),before_state.json(),after_state.json(),word(before),word(after),error_json));
    need(before == caller && after == caller, "immediate process caller MXCSR restoration")?;
    Ok(Call { before: before_state, after: after_state, output, error })
}

fn success(call: &Call, output: &[u32], state: &[u32]) -> Result<(),String> {
    need(call.error.is_none() && call.output == output && call.after.state == state && call.before.parameters.is_empty() && call.after.parameters.is_empty(),"successful exact output/six-state/empty-parameter words")?;
    need(call.before.rate == call.after.rate && call.before.capacity == call.after.capacity && call.before.mode == call.after.mode,"processing preserves preparation metadata")
}

fn canonical(plan: &Plan, e: &mut Evidence) -> Result<Vec<Step>,String> {
    let mut model = Model::new(plan,e)?;
    let mut trace = Vec::new();
    for frame in 0..INPUT.len() { trace.push(model.tick(plan,frame,e)?); }
    Ok(trace)
}

fn prefix_call(instance: &mut Instance, trace: &[Step], start: usize, size: usize, caller: u32, label: &str, main: bool, e: &mut Evidence) -> Result<(),String> {
    let end = start.checked_add(size).ok_or("prefix extent overflow")?;
    need(end <= INPUT.len(),"frozen input prefix extent")?;
    let call = invoke(instance,&INPUT[start..end],&vec![CANARY;size],&[],false,caller,label,main,e)?;
    let output: Vec<_> = trace[start..end].iter().map(|step| step.output).collect();
    let state = if end == 0 { INITIAL.as_slice() } else { trace[end-1].state.as_slice() };
    success(&call,&output,state)
}

fn reduced_lifecycle(instance: &mut Instance, trace: &[Step], e: &mut Evidence) -> Result<(),String> {
    let caller = 0x9fe5;
    let before_state = Snapshot::take(instance);
    e.counts.resets += 1;
    let guard = CallerMode::install(caller);
    let before = mxcsr(); instance.reset(); let after = mxcsr(); drop(guard);
    let actual = Snapshot::take(instance);
    e.host_records.push(format!("{{\"kind\":\"reset\",\"label\":\"lifecycle-reset\",\"before\":{},\"after\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{}}}",before_state.json(),actual.json(),word(before),word(after)));
    need(before == caller && after == caller && actual.state == INITIAL && actual.parameters.is_empty() && actual.rate == before_state.rate && actual.capacity == before_state.capacity && actual.mode == before_state.mode,"reset exact defaults preserving rate/cap/mode")?;
    prefix_call(instance,trace,0,8,caller,"reset-prefix-callback-00",false,e)?;
    let saved = Snapshot::take(instance);
    let rate = 44100.0f32;
    let capacity = 8;
    e.counts.reprepare_attempts += 1;
    let guard = CallerMode::install(caller);
    let before = mxcsr(); let result = instance.reprepare(rate,capacity); let after = mxcsr(); drop(guard);
    e.counts.reprepare_returns += 1;
    let actual = Snapshot::take(instance);
    if result.is_ok() { e.counts.reprepare_successes += 1; }
    e.host_records.push(format!("{{\"kind\":\"reprepare\",\"label\":\"lifecycle-valid\",\"requested_rate_word\":{},\"requested_capacity\":{capacity},\"before\":{},\"after\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"error\":{}}}",word(rate.to_bits()),saved.json(),actual.json(),word(before),word(after),result.as_ref().err().map_or_else(||"null".into(),|error|quoted(error))));
    need(before == caller && after == caller && result.is_ok() && actual.state == INITIAL && actual.parameters.is_empty() && actual.rate == rate.to_bits() && actual.capacity == capacity && actual.mode == saved.mode && actual.rate != saved.rate && actual.capacity != saved.capacity,"reprepare exact defaults/new rate and cap/preserved mode")?;
    let mut start = 0;
    for (index,size) in [2,0,6].into_iter().enumerate() {
        prefix_call(instance,trace,start,size,caller,&format!("reprepare-prefix-callback-{index:02}"),false,e)?;
        start += size;
    }
    need(start == 8,"complete reprepare prefix")
}

fn main_matrix(plan: &Plan, trace: &[Step], e: &mut Evidence) -> Result<(),String> {
    let mut lifecycle = None;
    for mode in [ExecutionMode::Tick,ExecutionMode::Block] {
        for (partition,frames,caller) in [("whole",vec![16],0x1f80),("mixed",vec![0,1,2,0,3,5,0,5],0x9fe5)] {
            let label = format!("{}-{partition}",if mode == ExecutionMode::Tick {"tick"} else {"block"});
            let mut instance = load_instance(plan,mode,caller,&label,e)?;
            let mut start = 0;
            for (index,size) in frames.into_iter().enumerate() {
                prefix_call(&mut instance,trace,start,size,caller,&format!("{label}-callback-{index:02}"),true,e)?;
                start += size;
            }
            need(start == INPUT.len(),"complete frozen main partition")?;
            e.counts.main_configurations += 1; e.completed_main.push(label);
            if mode == ExecutionMode::Tick && partition == "mixed" { lifecycle = Some(instance); }
        }
    }
    e.stage = "one-reset-and-one-reprepare";
    reduced_lifecycle(lifecycle.as_mut().ok_or("missing retained Tick mixed instance")?,trace,e)
}

fn ordinary_directory(path: &Path) -> Result<(), String> {
    let info = fs::symlink_metadata(path).map_err(|error| format!("{}: {error}",path.display()))?;
    need(info.is_dir() && !info.file_type().is_symlink(), "ordinary output directory")?;
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; need(info.file_attributes() & 0x400 == 0, "no reparse output ancestor")?; }
    Ok(())
}

fn image(e: &mut Evidence) -> Result<(), String> {
    e.counts.image_reads += 1;
    for ancestor in Path::new(IMAGE).ancestors().skip(1) { ordinary_directory(ancestor)?; }
    let metadata = fs::symlink_metadata(IMAGE).map_err(|error|error.to_string())?;
    need(metadata.is_file() && !metadata.file_type().is_symlink(),"ordinary retained image")?;
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; need(metadata.file_attributes() & 0x400 == 0,"no reparse retained image")?; }
    let mut bytes = Vec::new();
    fs::File::open(IMAGE).map_err(|error|error.to_string())?.take(RETAINED_IMAGE.len() as u64 + 1).read_to_end(&mut bytes).map_err(|error|error.to_string())?;
    need(bytes == RETAINED_IMAGE && !bytes.is_empty(), "same complete embedded admitted C121 Native image bytes")
}

fn work(e: &mut Evidence) -> Result<(), String> {
    e.stage = "arguments-and-output";
    need(std::env::args_os().len() == 1 && cfg!(all(target_os="windows",target_arch="x86_64")), "no arguments and Windows x64 only")?;
    let output = Path::new(OUTPUT);
    for ancestor in output.ancestors().skip(1) { ordinary_directory(ancestor)?; }
    fs::create_dir(output).map_err(|error|error.to_string())?; e.owned_output = true;
    e.stage = "frontend"; e.counts.compile += 1;
    let program = musicalqlang::compile(SOURCE,Some("Parent")).map_err(|error|error.to_string())?;
    e.stage = "lowering"; e.counts.lower += 1;
    let plan = Plan::lower(&program)?;
    e.stage = "plan-dump"; e.counts.dump += 1; let dump = plan.dump();
    e.stage = "descriptor"; e.counts.descriptor += 1; let descriptor = module::descriptor(&plan)?;
    e.semantic = Some(format!("{{\"frontend_nodes\":{},\"plan_values\":{},\"context_words\":{},\"plan_dump\":{},\"descriptor_words\":{},\"source_entry\":\"Parent\",\"frozen_spec_utf8\":{},\"retained_oracle_utf8\":{}}}",program.nodes.len(),plan.values.len(),plan.context_words(),quoted(&dump),words(&descriptor.chunks_exact(4).map(|value|u32::from_le_bytes(value.try_into().unwrap())).collect::<Vec<_>>()),quoted(FROZEN_SPEC),quoted(RETAINED_ORACLE)));
    need(FP_MODE == 0x9fc0 && dump == RETAINED_PLAN && descriptor == RETAINED_DESCRIPTOR && descriptor.len() % 4 == 0
        && plan.state_initial == INITIAL && plan.state_types == vec![ScalarType::F32;6] && plan.parameter_initial.is_empty()
        && plan.completion.is_none() && plan.tables.is_empty() && plan.has_input && 0 < RETAINED_ORACLE.len() && RETAINED_ORACLE.len() <= 262144,
        "complete admitted Plan/descriptor/six defaults and retained once-captured oracle before loads")?;
    e.stage = "canonical-queue-reference"; let trace = canonical(&plan,e)?;
    e.stage = "main-matrix"; main_matrix(&plan,&trace,e)?;
    e.stage = "image-after-cases"; image(e)?;
    e.stage = "finite-counts"; need(e.counts.expected() && e.completed_main.len() == 4 && e.host_records.len() == 28 && e.model_records.len() == 17, "exact prospectively frozen reduced call/word-stream and record counts")?;
    e.stage = "complete";
    Ok(())
}

fn report(e: &Evidence) -> String {
    format!(concat!("{{\"schema\":\"C121-native-child-host-report-v1\",\"status\":{},\"stage\":{},\"error\":{},\"language_revision\":{},",
        "\"image_expected_sha256\":\"a17bf001f946ccc4643dc86d22da9e424e2c85cf1de05e8a615070c0283d27c9\",\"output_directory\":{},\"output_directory_created\":{},",
        "\"semantic\":{},\"counts\":{},\"main_configurations\":[{}],\"model_records\":[{}],\"host_records\":[{}],\"initial_caller_mxcsr\":{},\"final_caller_mxcsr\":{},",
        "\"counter_scope\":\"Explicit host attempts, completed returns, successful callbacks and refused event memberships are separate. Query, host descriptor and kernel entries are inferred only from successful unchanged host paths, never instrumented. Recorded failing prefixes grant no accepted correctness credit.\",",
        "\"Native_private_scratch_observed\":false,\"Native_per_frame_state_observed_inside_whole_blocks\":false,\"performance_measured\":false,\"OS_unmapping_qualified\":false,\"production_host_qualified\":false,\"Legacy18_credit_changed\":false}}\n"),
        quoted(if e.error.is_none() {"PASS"} else {"FAILED"}),quoted(e.stage),e.error.as_ref().map_or_else(||"null".into(),|value|quoted(value)),quoted(musicalqcompiler::LANGUAGE_REVISION),
        quoted(OUTPUT),e.owned_output,e.semantic.as_deref().unwrap_or("null"),e.counts.json(),e.completed_main.iter().map(|value|quoted(value)).collect::<Vec<_>>().join(","),
        e.model_records.join(","),e.host_records.join(","),word(e.initial_mxcsr),e.final_mxcsr.map_or_else(||"null".into(),word))
}

fn publish(bytes: &[u8]) -> Result<(), String> {
    need(bytes.len() <= REPORT_CAP,"complete detailed report within declared combined-stream reserve")?;
    let path = Path::new(OUTPUT).join("REPORT_01.json");
    ordinary_directory(Path::new(OUTPUT))?;
    let mut stream = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|error|error.to_string())?;
    stream.write_all(bytes).map_err(|error|error.to_string())?;
    stream.flush().map_err(|error|error.to_string())?; stream.sync_all().map_err(|error|error.to_string())?;
    let mut actual = Vec::new();
    fs::File::open(path).map_err(|error|error.to_string())?.take(REPORT_CAP as u64+1).read_to_end(&mut actual).map_err(|error|error.to_string())?;
    need(actual == bytes,"complete exclusive report readback")
}

fn append_error(evidence: &mut Evidence, extra: String) {
    evidence.error = Some(match evidence.error.take() { Some(previous) => format!("{previous}; {extra}"), None => extra });
}

fn clipped(value: &str, cap: usize) -> &str {
    let mut end = value.len().min(cap);
    while !value.is_char_boundary(end) { end -= 1; }
    &value[..end]
}

fn bounded_detail(evidence: &mut Evidence) -> Vec<u8> {
    let detailed = report(evidence);
    if detailed.len() <= REPORT_CAP { return detailed.into_bytes(); }
    let extent = detailed.len();
    append_error(evidence,format!("complete detailed report exceeds cap; actual bytes={extent}; oversized raw detail explicitly omitted"));
    let error = evidence.error.as_deref().unwrap_or("missing error");
    format!("{{\"schema\":\"C121-host-report-bound-failure-v1\",\"status\":\"FAILED\",\"original_report_bytes\":{extent},\"report_cap_bytes\":{REPORT_CAP},\"error_prefix\":{},\"full_error_utf8_bytes\":{},\"error_prefix_complete\":{},\"omitted_scope\":\"complete oversized detailed report; no accepted credit\",\"counts\":{}}}\n",quoted(clipped(error,1024)),error.len(),error.len() <= 1024,evidence.counts.json()).into_bytes()
}

fn main() -> ExitCode {
    let initial = mxcsr();
    let guard = CallerMode::install(initial);
    let mut evidence = Evidence { initial_mxcsr:initial, ..Evidence::default() };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||work(&mut evidence)));
    evidence.error = match result { Ok(result) => result.err(), Err(value) => Some(format!("panic: {}",value.downcast_ref::<String>().map(String::as_str)
        .or_else(||value.downcast_ref::<&str>().copied()).unwrap_or("non-text panic payload; raw panic hook diagnostics remain on stderr"))) };
    drop(guard);
    evidence.final_mxcsr = Some(mxcsr());
    if evidence.final_mxcsr != Some(initial) { append_error(&mut evidence,"outer caller MXCSR differs".into()); }
    let mut detail = bounded_detail(&mut evidence);
    let publication = if evidence.owned_output { publish(&detail) } else { Err("exclusive output directory unavailable".into()) };
    if let Err(error) = &publication {
        append_error(&mut evidence,format!("report publication: {error}"));
        detail = bounded_detail(&mut evidence);
        if detail.len() <= REPORT_CAP { let _ = std::io::stderr().write_all(&detail); }
    }
    let error = evidence.error.as_deref();
    let summary = format!("{{\"schema\":\"C121-native-child-host-summary-v1\",\"status\":{},\"stage\":{},\"error\":{},\"error_utf8_bytes\":{},\"error_prefix_complete\":{},\"report_bytes\":{},\"report_published_and_verified\":{},\"counts\":{},\"performance_measured\":false,\"production_host_qualified\":false}}\n",quoted(if error.is_none(){"PASS"}else{"FAILED"}),quoted(evidence.stage),error.map_or_else(||"null".into(),|value|quoted(clipped(value,512))),error.map_or(0,str::len),error.is_none_or(|value|value.len() <= 512),detail.len(),publication.is_ok(),evidence.counts.json());
    let summary = if summary.len() <= STDOUT_CAP { summary } else {
        append_error(&mut evidence,"summary exceeds4096; complete oversized summary omitted".into());
        format!("{{\"schema\":\"C121-host-summary-bound-failure-v1\",\"status\":\"FAILED\",\"original_summary_bytes\":{},\"report_bytes\":{},\"report_published_and_verified\":{}}}\n",summary.len(),detail.len(),publication.is_ok())
    };
    if std::io::stdout().write_all(summary.as_bytes()).is_err() { return ExitCode::FAILURE; }
    if evidence.error.is_none() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
