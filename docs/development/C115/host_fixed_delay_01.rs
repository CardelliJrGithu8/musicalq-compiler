use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module,
    plan::{Plan, ScalarType, FP_MODE}, reference::Evaluator};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;
use std::process::ExitCode;

const SOURCE: &str = include_str!("../C114/fixtures/native_fixed_delay.aud");
const RETAINED_PLAN: &str = include_str!("../../../artifacts/checkpoint-C114-01/native-01/native.plan");
const RETAINED_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C114-01/native-01/native.descriptor.bin");
const RETAINED_IMAGE: &[u8] = include_bytes!("../../../artifacts/checkpoint-C114-01/native-01/native.dll");
const IMAGE: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\checkpoint-C114-01\native-01\native.dll";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\checkpoint-C115-01\host-01";
const REPORT_CAP: usize = 2 * 1024 * 1024;
const STDOUT_CAP: usize = 64 * 1024;
const CANARY: u32 = 0x7fc1_2345;
const INITIAL: [u32; 10] = [0x3e80_0000, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const INPUT: [u32; 8] = [0, 0x3f00_0000, 0xbf00_0000, 0x3f80_0000, 0xbf80_0000, 0x3e80_0000, 0xbe80_0000, 0];
const EVENT_OFFSETS: [usize; 8] = [0, 1, 8, 8, 16, 31, 32, 63];
const EVENT_WORDS: [u32; 8] = [0x3f00_0000, 0x3f80_0000, 0x3e80_0000, 0xbf00_0000, 0, 0x3f80_0000, 0x3f00_0000, 0x3e80_0000];
const FIRST_EIGHT: [u32; 8] = [0, 0x3e80_0000, 0x3f00_0000, 0, 0x3f00_0000, 0, 0xbf40_0000, 0];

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
fn event(offset: usize, word: u32) -> ParameterEvent { ParameterEvent { offset: offset as u32, parameter: 0, value: f32::from_bits(word) } }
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
struct Snapshot { state: Vec<u32>, parameter: u32, rate: u32, capacity: usize, mode: ExecutionMode }
impl Snapshot {
    fn take(instance: &Instance) -> Self {
        Self { state: instance.state().to_vec(), parameter: instance.parameters()[0].to_bits(),
            rate: instance.sample_rate().to_bits(), capacity: instance.max_frames(), mode: instance.execution_mode() }
    }
    fn json(&self) -> String {
        format!("{{\"state_words\":{},\"parameter_words\":{},\"sample_rate_word\":\"0x{:08x}\",\"max_frames\":{},\"execution_mode\":{}}}",
            words(&self.state), words(&[self.parameter]), self.rate, self.capacity, quoted(mode_name(self.mode)))
    }
    fn same(&self, other: &Self) -> bool {
        self.state == other.state && self.parameter == other.parameter && self.rate == other.rate && self.capacity == other.capacity && self.mode == other.mode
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
        (self.compile,self.lower,self.dump,self.descriptor,self.image_reads) == (1,1,1,1,2)
            && (self.evaluator_instances,self.reference_ticks,self.queue_steps) == (8,89,89)
            && (self.load_attempts,self.load_returns,self.load_successes,self.mode_sets) == (28,28,28,28)
            && (self.process_attempts,self.process_returns,self.process_successes,self.inplace_attempts,self.inplace_returns,self.inplace_successes) == (309,309,300,288,288,288)
            && (self.zero_successes,self.processed_frames,self.submitted_events,self.successful_events,self.rejected_events) == (17,1561,1230,197,1033)
            && (self.inferred_tick,self.inferred_process,self.resets,self.reprepare_attempts,self.reprepare_returns,self.reprepare_successes,self.explicit_drops) == (786,318,2,6,6,1,1)
            && (self.main_configurations,self.main_attempts,self.main_successes,self.main_zero,self.main_frames,self.main_events,self.main_tick,self.main_process) == (24,576,576,16,1536,192,768,312)
            && (self.invalid_buffers,self.invalid_events) == (3,6)
    }
}

#[derive(Default)]
struct Evidence {
    stage: &'static str, owned_output: bool, counts: Counts, semantic: Option<String>, model_records: Vec<String>, host_records: Vec<String>,
    completed_main: Vec<String>, initial_mxcsr: u32, final_mxcsr: Option<u32>, error: Option<String>,
}

struct Queue { state: [u32; 10], gain: u32 }
impl Queue {
    fn new(gain: u32) -> Self { Self { state: INITIAL, gain } }
    fn tick(&mut self, input: u32) -> u32 {
        let _guard = CallerMode::install(FP_MODE);
        let old = self.state;
        let y = add(add(f32::from_bits(old[1]), f32::from_bits(old[2])), f32::from_bits(old[9]));
        let next = add(f32::from_bits(old[0]), mul(f32::from_bits(old[9]), f32::from_bits(self.gain)));
        self.state[0] = input; self.state[1] = input; self.state[2] = next.to_bits();
        self.state[3..10].copy_from_slice(&old[2..9]);
        y.to_bits()
    }
}

struct Model { queue: Queue, evaluator: Evaluator }
#[derive(Clone)]
struct Step { output: u32, state: Vec<u32>, gain: u32 }
impl Model {
    fn new(plan: &Plan, gain: u32, label: &str, e: &mut Evidence) -> Result<Self, String> {
        e.counts.evaluator_instances += 1;
        let mut evaluator = Evaluator::new(plan);
        evaluator.parameters_mut()[0] = f32::from_bits(gain);
        let queue = Queue::new(gain);
        let state = bits(evaluator.state());
        let parameter = evaluator.parameters_mut()[0].to_bits();
        e.model_records.push(format!("{{\"kind\":\"initial\",\"label\":{},\"queue_state_words\":{},\"reference_state_words\":{},\"queue_gain\":{},\"reference_gain\":{}}}",
            quoted(label),words(&queue.state),words(&state),word(gain),word(parameter)));
        need(state == queue.state && parameter == gain, "model initial/reset parameter and state identity")?;
        Ok(Self { queue, evaluator })
    }
    fn parameter(&mut self, value: u32) { self.queue.gain = value; self.evaluator.parameters_mut()[0] = f32::from_bits(value); }
    fn tick(&mut self, plan: &Plan, input: u32, rate: f32, label: &str, e: &mut Evidence) -> Result<Step, String> {
        e.counts.queue_steps += 1;
        let output = self.queue.tick(input);
        e.counts.reference_ticks += 1;
        let reference = self.evaluator.tick(plan, f32::from_bits(input), rate).to_bits();
        let state = bits(self.evaluator.state());
        let gain = self.evaluator.parameters_mut()[0].to_bits();
        e.model_records.push(format!("{{\"kind\":\"frame\",\"label\":{},\"input_word\":{},\"queue_output\":{},\"reference_output\":{},\"queue_state_words\":{},\"reference_state_words\":{},\"queue_gain\":{},\"reference_gain\":{}}}",
            quoted(label),word(input),word(output),word(reference),words(&self.queue.state),words(&state),word(self.queue.gain),word(gain)));
        need(output == reference && state == self.queue.state && gain == self.queue.gain, "literal queue/reference word trace mismatch")?;
        Ok(Step { output, state, gain })
    }
}

fn load_instance(plan: &Plan, mode: ExecutionMode, caller: u32, capacity: usize, label: &str, e: &mut Evidence) -> Result<Instance, String> {
    e.counts.load_attempts += 1;
    let guard = CallerMode::install(caller);
    let before = mxcsr();
    let result = unsafe { Instance::load_prepared(Path::new(IMAGE), plan, 48000.0, capacity) };
    let after = mxcsr();
    drop(guard);
    e.counts.load_returns += 1;
    let error = result.as_ref().err().map_or_else(|| "null".into(), |value| quoted(value));
    e.host_records.push(format!("{{\"kind\":\"load\",\"label\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"loader_mxcsr_preservation_claimed\":false,\"error\":{error}}}",
        quoted(label),word(before),word(after)));
    let mut instance = result?;
    e.counts.load_successes += 1;
    e.counts.mode_sets += 1;
    instance.set_execution_mode(mode);
    let state = Snapshot::take(&instance);
    e.host_records.push(format!("{{\"kind\":\"loaded_state\",\"label\":{},\"snapshot\":{}}}",quoted(label),state.json()));
    need(state.state == INITIAL && state.parameter == 0x3f00_0000 && state.rate == 48000.0f32.to_bits()
         && state.capacity == capacity && state.mode == mode, "new host instance exact initial public state")?;
    Ok(instance)
}

struct Call { before: Snapshot, after: Snapshot, output: Vec<u32>, error: Option<ProcessError> }

fn invoke(instance: &mut Instance, input: &[u32], initial_output: &[u32], events: &[ParameterEvent], in_place: bool,
    caller: u32, label: &str, main: bool, e: &mut Evidence) -> Result<Call, String> {
    need(!in_place || input == initial_output, "declared in-place input identity")?;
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

fn success(call: &Call, output: &[u32], state: &[u32], gain: u32) -> Result<(), String> {
    need(call.error.is_none() && call.output == output && call.after.state == state && call.after.parameter == gain,
         "successful callback exact output/persistent-state/parameter words")?;
    need(call.before.rate == call.after.rate && call.before.capacity == call.after.capacity && call.before.mode == call.after.mode,
         "processing preserves public preparation metadata")
}

fn canonical(plan: &Plan, e: &mut Evidence) -> Result<Vec<Step>, String> {
    let mut model = Model::new(plan, 0x3f00_0000, "main-canonical", e)?;
    let mut trace = Vec::new();
    for frame in 0..64 {
        for (index, offset) in EVENT_OFFSETS.iter().enumerate() { if *offset == frame { model.parameter(EVENT_WORDS[index]); } }
        let step = model.tick(plan, INPUT[frame % 8], 48000.0, &format!("main-canonical-{frame:02}"), e)?;
        if frame < FIRST_EIGHT.len() { need(step.output == FIRST_EIGHT[frame], "independent literal first-eight output words before any Native load")?; }
        trace.push(step);
    }
    Ok(trace)
}

fn main_matrix(plan: &Plan, trace: &[Step], e: &mut Evidence) -> Result<(), String> {
    for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
        for in_place in [false, true] {
            for caller in [0x1f80, 0x9fe5] {
                for (partition, frames) in [("whole", vec![64]), ("unit", vec![1; 64]), ("mixed", vec![0,1,7,8,0,16,32])] {
                    let label = format!("main-{}-{}-{caller:04x}-{partition}", mode_name(mode), if in_place { "in-place" } else { "separate" });
                    let mut instance = load_instance(plan, mode, caller, 64, &label, e)?;
                    let mut start = 0;
                    for (index, size) in frames.iter().copied().enumerate() {
                        let end = start + size;
                        let input: Vec<_> = (start..end).map(|frame| INPUT[frame % 8]).collect();
                        let initial = if in_place { input.clone() } else { vec![CANARY; size] };
                        let events: Vec<_> = EVENT_OFFSETS.iter().enumerate().filter(|(_, offset)| **offset >= start && **offset < end)
                            .map(|(index, offset)| event(*offset - start, EVENT_WORDS[index])).collect();
                        let call = invoke(&mut instance,&input,&initial,&events,in_place,caller,&format!("{label}-callback-{index:02}"),true,e)?;
                        let expected: Vec<_> = trace[start..end].iter().map(|step| step.output).collect();
                        let (state, gain) = if end == 0 { (INITIAL.as_slice(), 0x3f00_0000) } else { (trace[end-1].state.as_slice(), trace[end-1].gain) };
                        success(&call,&expected,state,gain)?;
                        start = end;
                    }
                    need(start == 64, "complete frozen 64-frame partition")?;
                    e.counts.main_configurations += 1; e.completed_main.push(label);
                }
            }
        }
    }
    Ok(())
}

fn model_callback(plan: &Plan, model: &mut Model, input: &[u32], events: &[ParameterEvent], rate: f32, label: &str, e: &mut Evidence) -> Result<Vec<u32>, String> {
    let mut result = Vec::new();
    for (frame, word) in input.iter().copied().enumerate() {
        for event in events { if event.offset as usize == frame { model.parameter(event.value.to_bits()); } }
        result.push(model.tick(plan,word,rate,&format!("{label}-frame-{frame}"),e)?.output);
    }
    Ok(result)
}

fn modeled_call(plan: &Plan, instance: &mut Instance, model: &mut Model, input: &[u32], events: &[ParameterEvent], caller: u32, label: &str, e: &mut Evidence) -> Result<Call, String> {
    let output = model_callback(plan,model,input,events,instance.sample_rate(),label,e)?;
    let call = invoke(instance,input,&vec![CANARY;input.len()],events,false,caller,label,false,e)?;
    success(&call,&output,&model.queue.state,model.queue.gain)?;
    Ok(call)
}

fn reset(plan: &Plan, instance: &mut Instance, model: &mut Model, caller: u32, label: &str, e: &mut Evidence) -> Result<(), String> {
    let before_state = Snapshot::take(instance);
    e.counts.resets += 1;
    let guard = CallerMode::install(caller);
    let before = mxcsr(); instance.reset(); let after = mxcsr(); drop(guard);
    let actual = Snapshot::take(instance);
    e.host_records.push(format!("{{\"kind\":\"reset\",\"label\":{},\"before\":{},\"after\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{}}}",
        quoted(label),before_state.json(),actual.json(),word(before),word(after)));
    need(before == caller && after == caller && actual.state == INITIAL && actual.parameter == before_state.parameter
         && actual.rate == before_state.rate && actual.capacity == before_state.capacity && actual.mode == before_state.mode,
         "reset restores only persistent defaults and preserves caller/preparation/parameter metadata")?;
    *model = Model::new(plan,before_state.parameter,label,e)?;
    Ok(())
}

fn lifecycle_and_refusals(plan: &Plan, e: &mut Evidence) -> Result<(), String> {
    let caller = 0x9fe5;
    let mut instance = load_instance(plan,ExecutionMode::Tick,caller,8,"lifecycle",e)?;
    let mut model = Model::new(plan,0x3f00_0000,"lifecycle-initial",e)?;
    modeled_call(plan,&mut instance,&mut model,&INPUT,&[event(0,0x3e80_0000)],caller,"lifecycle-prefix",e)?;
    reset(plan,&mut instance,&mut model,caller,"lifecycle-reset",e)?;
    modeled_call(plan,&mut instance,&mut model,&[0x3f00_0000,0xbf00_0000],&[],caller,"lifecycle-after-reset",e)?;
    for (label, rate, capacity, accepted) in [("nan",f32::from_bits(0x7fc0_0000),8,false), ("low-rate",7999.0,8,false),
        ("high-rate",192001.0,8,false), ("zero-capacity",48000.0,0,false), ("large-capacity",48000.0,4097,false), ("valid",96000.0,4,true)] {
        let saved = Snapshot::take(&instance);
        e.counts.reprepare_attempts += 1;
        let guard = CallerMode::install(caller);
        let before = mxcsr(); let result = instance.reprepare(rate,capacity); let after = mxcsr(); drop(guard);
        e.counts.reprepare_returns += 1;
        let actual = Snapshot::take(&instance);
        if result.is_ok() { e.counts.reprepare_successes += 1; }
        e.host_records.push(format!("{{\"kind\":\"reprepare\",\"label\":{},\"requested_rate_word\":{},\"requested_capacity\":{capacity},\"before\":{},\"after\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"error\":{}}}",
            quoted(label),word(rate.to_bits()),saved.json(),actual.json(),word(before),word(after),result.as_ref().err().map_or_else(|| "null".into(),|value|quoted(value))));
        need(before == caller && after == caller && result.is_ok() == accepted, "prospective reprepare typed outcome and caller restoration")?;
        if accepted {
            need(actual.state == INITIAL && actual.parameter == 0x3f00_0000 && actual.rate == rate.to_bits() && actual.capacity == capacity
                 && actual.rate != saved.rate && actual.capacity != saved.capacity && actual.mode == saved.mode,
                 "valid reprepare restores defaults and preserves execution mode")?;
            model = Model::new(plan,0x3f00_0000,"lifecycle-reprepared",e)?;
        } else { need(actual.same(&saved) && result.as_ref().err().map(String::as_str) == Some("invalid sample rate or prepared frame capacity"), "invalid reprepare is atomic with exact refusal")?; }
    }
    modeled_call(plan,&mut instance,&mut model,&[0xbe80_0000,0,0x3e80_0000],&[event(1,0x3f80_0000)],caller,"lifecycle-after-reprepare",e)?;
    modeled_call(plan,&mut instance,&mut model,&[],&[],caller,"lifecycle-zero",e)?;
    let wrong = ParameterEvent { offset:0, parameter:1, value:0.5 };
    let cases = vec![
        ("length",vec![0],2,vec![],ProcessError::InvalidBuffers),
        ("prepared-capacity",vec![0;5],5,vec![],ProcessError::InvalidBuffers),
        ("buffer-precedes-event",vec![0],2,vec![wrong],ProcessError::InvalidBuffers),
        ("valid-prefix-invalid-later",vec![0;2],2,vec![event(0,0x3e80_0000),event(2,0x3f80_0000)],ProcessError::InvalidEvents),
        ("decreasing-offset",vec![0;2],2,vec![event(1,0x3e80_0000),event(0,0x3f80_0000)],ProcessError::InvalidEvents),
        ("offset-equals-frames",vec![0;2],2,vec![event(2,0x3f00_0000)],ProcessError::InvalidEvents),
        ("parameter-one",vec![0;2],2,vec![wrong],ProcessError::InvalidEvents),
        ("excess-event-count",vec![0;2],2,vec![event(0,0x3f00_0000);1025],ProcessError::InvalidEvents),
        ("zero-frame-event",vec![],0,vec![event(0,0x3f00_0000)],ProcessError::InvalidEvents),
    ];
    for (label,input,frames,events,error) in cases {
        let sentinel = vec![CANARY;frames];
        let call = invoke(&mut instance,&input,&sentinel,&events,false,caller,label,false,e)?;
        need(call.error == Some(error) && call.output == sentinel && call.after.same(&call.before), "whole rejected callback is atomic with exact refusal precedence")?;
    }
    Ok(())
}

fn signed_zero(plan: &Plan, e: &mut Evidence) -> Result<(), String> {
    let mut instance = load_instance(plan,ExecutionMode::Block,0x1f80,4,"signed-zero",e)?;
    let mut model = Model::new(plan,0x3f00_0000,"signed-zero-initial",e)?;
    for (frame,input) in [0x8000_0000,0,0x8000_0000,0].into_iter().enumerate() {
        let call = modeled_call(plan,&mut instance,&mut model,&[input],&[],0x1f80,&format!("signed-zero-{frame}"),e)?;
        need(call.after.state[0] == input && call.after.state[1] == input, "literal held/short signed-zero storage copies")?;
    }
    Ok(())
}

fn isolation(plan: &Plan, e: &mut Evidence) -> Result<(), String> {
    let mut a = load_instance(plan,ExecutionMode::Block,0x1f80,8,"isolation-A",e)?;
    let mut b = load_instance(plan,ExecutionMode::Tick,0x9fe5,8,"isolation-B",e)?;
    let mut ma = Model::new(plan,0x3f00_0000,"isolation-A-initial",e)?;
    let mut mb = Model::new(plan,0x3f00_0000,"isolation-B-initial",e)?;
    modeled_call(plan,&mut a,&mut ma,&[0x3f00_0000,0xbf00_0000],&[event(0,0x3f80_0000)],0x1f80,"isolation-A-prefix",e)?;
    modeled_call(plan,&mut b,&mut mb,&[0xbe80_0000,0x3e80_0000,0x3f80_0000],&[event(1,0x3e80_0000)],0x9fe5,"isolation-B-prefix",e)?;
    let saved = Snapshot::take(&b);
    reset(plan,&mut a,&mut ma,0x1f80,"isolation-reset-A",e)?;
    let after_reset = Snapshot::take(&b);
    e.host_records.push(format!("{{\"kind\":\"isolation-B-after-reset-A\",\"before\":{},\"after\":{}}}",saved.json(),after_reset.json()));
    need(after_reset.same(&saved), "resetting A preserves every visible B word and preparation field")?;
    modeled_call(plan,&mut a,&mut ma,&[0x3f80_0000],&[],0x1f80,"isolation-A-after-reset",e)?;
    e.counts.explicit_drops += 1;
    drop(a);
    let after_drop = Snapshot::take(&b);
    e.host_records.push(format!("{{\"kind\":\"isolation-B-after-drop-A\",\"before\":{},\"after\":{},\"OS_unmapping_claimed\":false}}",saved.json(),after_drop.json()));
    need(after_drop.same(&saved), "dropping A preserves every visible B word and preparation field")?;
    modeled_call(plan,&mut b,&mut mb,&[0x3f00_0000,0],&[event(1,0x3f00_0000)],0x9fe5,"isolation-B-survivor",e)?;
    Ok(())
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
    let mut bytes = Vec::new();
    fs::File::open(IMAGE).map_err(|error|error.to_string())?.take(RETAINED_IMAGE.len() as u64 + 1).read_to_end(&mut bytes).map_err(|error|error.to_string())?;
    need(bytes == RETAINED_IMAGE && bytes.len() == 3072, "same complete embedded retained Native image bytes")
}

fn work(e: &mut Evidence) -> Result<(), String> {
    e.stage = "arguments-and-output";
    need(std::env::args_os().len() == 1 && cfg!(all(target_os="windows",target_arch="x86_64")), "no arguments and Windows x64 only")?;
    let output = Path::new(OUTPUT);
    for ancestor in output.ancestors().skip(1) { ordinary_directory(ancestor)?; }
    fs::create_dir(output).map_err(|error|error.to_string())?; e.owned_output = true;
    e.stage = "frontend"; e.counts.compile += 1;
    let program = musicalqlang::compile(SOURCE,Some("FixedDelay")).map_err(|error|error.to_string())?;
    e.stage = "lowering"; e.counts.lower += 1;
    let plan = Plan::lower(&program)?;
    e.stage = "plan-dump"; e.counts.dump += 1; let dump = plan.dump();
    e.stage = "descriptor"; e.counts.descriptor += 1; let descriptor = module::descriptor(&plan)?;
    e.semantic = Some(format!("{{\"frontend_nodes\":{},\"plan_values\":{},\"context_words\":{},\"plan_dump\":{},\"descriptor_words\":{},\"source_entry\":\"FixedDelay\"}}",
        program.nodes.len(),plan.values.len(),plan.context_words(),quoted(&dump),words(&descriptor.chunks_exact(4).map(|value|u32::from_le_bytes(value.try_into().unwrap())).collect::<Vec<_>>())));
    need(FP_MODE == 0x9fc0 && dump == RETAINED_PLAN && dump.len() == 801 && descriptor == RETAINED_DESCRIPTOR && descriptor.len() == 576 && program.nodes.len() == 13 && plan.values.len() == 20
        && plan.state_initial == INITIAL && plan.state_types == vec![ScalarType::F32;10] && plan.parameter_initial == [0x3f00_0000]
        && plan.context_words() == 32 && plan.completion.is_none() && plan.tables.is_empty() && plan.has_input,
        "whole retained Plan/identity3 descriptor and fixed defaults before any load")?;
    e.stage = "image-before-load"; image(e)?;
    e.stage = "canonical-queue-reference"; let trace = canonical(&plan,e)?;
    e.stage = "main-matrix"; main_matrix(&plan,&trace,e)?;
    e.stage = "lifecycle-and-refusals"; lifecycle_and_refusals(&plan,e)?;
    e.stage = "signed-zero"; signed_zero(&plan,e)?;
    e.stage = "isolation"; isolation(&plan,e)?;
    e.stage = "image-after-cases"; image(e)?;
    e.stage = "finite-counts"; need(e.counts.expected(), "exact prospectively frozen Main and extra call/word-stream counts")?;
    e.stage = "complete";
    Ok(())
}

fn report(e: &Evidence) -> String {
    format!(concat!("{{\"schema\":\"C115-native-fixed-delay-host-correctness-v1\",\"status\":{},\"stage\":{},\"error\":{},\"language_revision\":{},",
        "\"image_expected_sha256\":\"8e1dd4f0d1eb379dc3629a9cc613938f056f47a84fe53c7a55b1aae626d212fc\",\"output_directory\":{},\"output_directory_created\":{},",
        "\"semantic\":{},\"counts\":{},\"main_configurations\":[{}],\"model_records\":[{}],\"host_records\":[{}],\"initial_caller_mxcsr\":{},\"final_caller_mxcsr\":{},",
        "\"counter_scope\":\"Explicit host attempts, completed returns, successful callbacks and refused event memberships are separate. Query, host descriptor and kernel entries are inferred only from successful unchanged host paths, never instrumented. Recorded failing prefixes grant no accepted correctness credit.\",",
        "\"Native_private_scratch_observed\":false,\"Native_per_frame_state_observed_inside_whole_blocks\":false,\"performance_measured\":false,\"OS_unmapping_qualified\":false,\"production_host_qualified\":false,\"Legacy18_credit_changed\":false}}\n"),
        quoted(if e.error.is_none() {"PASS"} else {"FAILED"}),quoted(e.stage),e.error.as_ref().map_or_else(||"null".into(),|value|quoted(value)),quoted(musicalqcompiler::LANGUAGE_REVISION),
        quoted(OUTPUT),e.owned_output,e.semantic.as_deref().unwrap_or("null"),e.counts.json(),e.completed_main.iter().map(|value|quoted(value)).collect::<Vec<_>>().join(","),
        e.model_records.join(","),e.host_records.join(","),word(e.initial_mxcsr),e.final_mxcsr.map_or_else(||"null".into(),word))
}

fn publish(bytes: &[u8]) -> Result<(), String> {
    need(bytes.len() <= REPORT_CAP,"complete detailed report within2MiB")?;
    let path = Path::new(OUTPUT).join("REPORT_01.json");
    ordinary_directory(Path::new(OUTPUT))?;
    let mut stream = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|error|error.to_string())?;
    stream.write_all(bytes).map_err(|error|error.to_string())?;
    stream.flush().map_err(|error|error.to_string())?; stream.sync_all().map_err(|error|error.to_string())?;
    let mut actual = Vec::new();
    fs::File::open(path).map_err(|error|error.to_string())?.take(REPORT_CAP as u64+1).read_to_end(&mut actual).map_err(|error|error.to_string())?;
    need(actual == bytes,"complete exclusive report readback")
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
    if evidence.final_mxcsr != Some(initial) { evidence.error = Some(format!("{}; outer caller MXCSR differs",evidence.error.as_deref().unwrap_or("no earlier error"))); }
    let detailed = report(&evidence);
    let mut detail = detailed.as_bytes().to_vec();
    if detail.len() > REPORT_CAP {
        let extent = detail.len();
        evidence.error = Some(format!("detailed report exceeds2MiB; actual bytes={extent}; full raw record content omitted from bounded fallback; no accepted credit"));
        detail = format!("{{\"schema\":\"C115-host-report-bound-failure-v1\",\"status\":\"FAILED\",\"original_report_bytes\":{extent},\"omitted_scope\":\"complete oversized detailed report\",\"counts\":{}}}\n",evidence.counts.json()).into_bytes();
    }
    let publication = if evidence.owned_output { publish(&detail) } else { Err("exclusive output directory unavailable".into()) };
    if let Err(error) = &publication {
        evidence.error = Some(format!("{}; report publication: {error}",evidence.error.as_deref().unwrap_or("no earlier error")));
        let _ = std::io::stderr().write_all(&detail);
    }
    let summary = format!("{{\"schema\":\"C115-native-host-summary-v1\",\"status\":{},\"stage\":{},\"error\":{},\"report_bytes\":{},\"report_published_and_verified\":{},\"counts\":{},\"performance_measured\":false,\"production_host_qualified\":false}}\n",
        quoted(if evidence.error.is_none(){"PASS"}else{"FAILED"}),quoted(evidence.stage),evidence.error.as_ref().map_or_else(||"null".into(),|value|quoted(value)),detail.len(),publication.is_ok(),evidence.counts.json());
    let summary = if summary.len() <= STDOUT_CAP { summary } else {
        evidence.error = Some("summary exceeds64KiB; complete oversized summary omitted; no accepted credit".into());
        format!("{{\"schema\":\"C115-host-summary-bound-failure-v1\",\"status\":\"FAILED\",\"original_summary_bytes\":{},\"report_bytes\":{},\"report_published_and_verified\":{}}}\n",summary.len(),detail.len(),publication.is_ok())
    };
    if std::io::stdout().write_all(summary.as_bytes()).is_err() { return ExitCode::FAILURE; }
    if evidence.error.is_none() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
