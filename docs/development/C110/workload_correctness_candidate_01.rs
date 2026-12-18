use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent}, module, plan::{Plan, ScalarType, FP_MODE}, reference::Evaluator};
use musicalqlang::ir::{Program, Type};
use std::fmt::Write;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SOURCE: &str = include_str!("../../../examples/math_voice.aud");
const C104_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin");
const C104_PLAN: &str = include_str!("../../../artifacts/checkpoint-C104-01/emission/llvm.plan");
const C109_IMAGE: &[u8] = include_bytes!("../../../artifacts/build-C109-01/link/llvm.dll");
const IMAGE_PATH: &str = "artifacts/build-C109-01/link/llvm.dll";
const OUTPUT: &str = "artifacts/checkpoint-C110-01/correctness";
const FRAMES: usize = 16_384;
const SAMPLE_RATE: f32 = 48_000.0;
const PAYLOAD_CAP: usize = 4 * 1024 * 1024;
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const PARTITIONS: [usize; 3] = [64, 256, 4096];
const STATE: [u32; 16] = [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1];
const DEFAULT_PARAMETERS: [u32; 17] = [0x3f800000, 0, 0x463b8000, 0x3e000000, 0x3f800000, 0, 0x463b8000, 0x3e000000, 0x3f800000, 0, 0x463b8000, 0x3e000000, 0x3f800000, 0, 0x463b8000, 0x3e000000, 0x3f800000];

#[derive(Clone, Copy)]
struct Event { sequence: usize, frame: usize, parameter: usize, word: u32 }

struct Role { name: &'static str, initial: [u32; 17], events: [Event; 21] }

const ROLES: [Role; 2] = [
    Role { name: "development", initial: [0x3f800000, 0, 0x435c0000, 0x3e000000, 0x3f800000, 0, 0x43898000, 0x3e000000, 0x3f800000, 0, 0x43a50000, 0x3e000000, 0x3f800000, 0, 0x43dc0000, 0x3e000000, 0x3f000000], events: [
        Event { sequence: 0, frame: 257, parameter: 2, word: 0x43778000 },
        Event { sequence: 1, frame: 1023, parameter: 6, word: 0x43a50000 },
        Event { sequence: 2, frame: 2049, parameter: 8, word: 0x00000000 },
        Event { sequence: 3, frame: 3071, parameter: 15, word: 0x3d800000 },
        Event { sequence: 4, frame: 4095, parameter: 2, word: 0x43a50000 },
        Event { sequence: 5, frame: 4095, parameter: 2, word: 0x43dc0000 },
        Event { sequence: 6, frame: 4096, parameter: 16, word: 0x3ec00000 },
        Event { sequence: 7, frame: 5123, parameter: 8, word: 0x3f800000 },
        Event { sequence: 8, frame: 6143, parameter: 6, word: 0x43b90000 },
        Event { sequence: 9, frame: 7169, parameter: 12, word: 0x00000000 },
        Event { sequence: 10, frame: 8191, parameter: 3, word: 0x3e400000 },
        Event { sequence: 11, frame: 8192, parameter: 10, word: 0x43f78000 },
        Event { sequence: 12, frame: 9217, parameter: 14, word: 0x44250000 },
        Event { sequence: 13, frame: 10239, parameter: 12, word: 0x3f800000 },
        Event { sequence: 14, frame: 11265, parameter: 16, word: 0x3e800000 },
        Event { sequence: 15, frame: 12287, parameter: 4, word: 0x00000000 },
        Event { sequence: 16, frame: 13313, parameter: 2, word: 0x435c0000 },
        Event { sequence: 17, frame: 14335, parameter: 6, word: 0x43898000 },
        Event { sequence: 18, frame: 14335, parameter: 4, word: 0x3f800000 },
        Event { sequence: 19, frame: 15361, parameter: 16, word: 0x3f000000 },
        Event { sequence: 20, frame: 16320, parameter: 11, word: 0x3d800000 },
    ] },
    Role { name: "predeclared-evaluation", initial: [0x3f800000, 0, 0x43250000, 0x3d800000, 0, 0, 0x43778000, 0x3e000000, 0x3f800000, 0, 0x43b90000, 0x3d800000, 0, 0, 0x43f78000, 0x3e000000, 0x3f000000], events: [
        Event { sequence: 0, frame: 63, parameter: 4, word: 0x3f800000 },
        Event { sequence: 1, frame: 513, parameter: 12, word: 0x3f800000 },
        Event { sequence: 2, frame: 1537, parameter: 2, word: 0x43390000 },
        Event { sequence: 3, frame: 3073, parameter: 8, word: 0x00000000 },
        Event { sequence: 4, frame: 4097, parameter: 7, word: 0x3e400000 },
        Event { sequence: 5, frame: 5001, parameter: 14, word: 0x44098000 },
        Event { sequence: 6, frame: 6145, parameter: 0, word: 0x00000000 },
        Event { sequence: 7, frame: 7167, parameter: 10, word: 0x43dc0000 },
        Event { sequence: 8, frame: 7167, parameter: 8, word: 0x3f800000 },
        Event { sequence: 9, frame: 8193, parameter: 16, word: 0x3ec00000 },
        Event { sequence: 10, frame: 9215, parameter: 6, word: 0x43a50000 },
        Event { sequence: 11, frame: 9215, parameter: 6, word: 0x435c0000 },
        Event { sequence: 12, frame: 10241, parameter: 2, word: 0x43778000 },
        Event { sequence: 13, frame: 10241, parameter: 0, word: 0x3f800000 },
        Event { sequence: 14, frame: 11263, parameter: 12, word: 0x00000000 },
        Event { sequence: 15, frame: 12289, parameter: 7, word: 0x3d800000 },
        Event { sequence: 16, frame: 13311, parameter: 14, word: 0x44250000 },
        Event { sequence: 17, frame: 14337, parameter: 12, word: 0x3f800000 },
        Event { sequence: 18, frame: 15359, parameter: 10, word: 0x43b90000 },
        Event { sequence: 19, frame: 16001, parameter: 16, word: 0x3e800000 },
        Event { sequence: 20, frame: 16319, parameter: 0, word: 0x00000000 },
    ] },
];

#[derive(Default)]
struct Counters {
    compile: usize, lower: usize, descriptor: usize, dump: usize,
    source_traces: usize, source_frames: usize, reference_instances: usize, reference_ticks: usize,
    load_attempts: usize, loads: usize, reprepares: usize, process_attempts: usize, process_returns: usize,
    processed_frames: usize, submitted_events: usize, returned_segments: usize,
    oracle_word_comparisons: usize, native_word_comparisons: usize, partition_word_comparisons: usize,
}

#[derive(Default)]
struct Trace { output: Vec<u32>, states: Vec<[u32; 16]>, parameters: Vec<[u32; 17]> }

struct Oracle { role: usize, source: Trace, reference: Trace, active: [usize; 4], resting: [usize; 4] }

struct Boundary {
    start: usize, end: usize, events: Vec<Event>, caller_before: u32, caller_after: u32,
    state: Vec<u32>, parameters: Vec<u32>, expected_state: [u32; 16], expected_parameters: [u32; 17],
    process_succeeded: bool,
}

struct Scenario {
    role: usize, frames_per_call: usize, caller_mode: u32, output: Vec<f32>,
    initial_state: Vec<u32>, initial_parameters: Vec<u32>, boundaries: Vec<Boundary>, complete: bool,
}

#[derive(Default)]
struct Evidence {
    stage: &'static str, owned_output: bool, observations_written: bool, observations_bytes: usize,
    counters: Counters, oracles: Vec<Oracle>, scenarios: Vec<Scenario>, oracle_witness: Option<String>,
    initial_caller_mode: u32, final_caller_mode: u32,
    descriptor_identity_verified: bool, plan_identity_verified: bool, image_identity_verified: bool,
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }

struct CallerMode(u32);
impl CallerMode {
    fn install(mode: u32) -> Self { let previous = mxcsr(); unsafe { set_mxcsr(mode); } Self(previous) }
}
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

#[inline(never)]
fn a(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("addss {x}, {y}", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x }
#[inline(never)]
fn s(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("subss {x}, {y}", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x }
#[inline(never)]
fn m(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("mulss {x}, {y}", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x }
#[inline(never)]
fn d(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("divss {x}, {y}", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x }
fn n(x: f32) -> f32 { f32::from_bits(x.to_bits() ^ 0x80000000) }
#[inline(never)]
fn lt(mut x: f32, y: f32) -> bool { unsafe { std::arch::asm!("cmpss {x}, {y}, 1", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x.to_bits() != 0 }
#[inline(never)]
fn eq(mut x: f32, y: f32) -> bool { unsafe { std::arch::asm!("cmpss {x}, {y}, 0", x = inout(xmm_reg) x, y = in(xmm_reg) y, options(nostack)); } x.to_bits() != 0 }
#[inline(never)]
fn ge(x: f32, mut y: f32) -> bool { unsafe { std::arch::asm!("cmpss {y}, {x}, 2", y = inout(xmm_reg) y, x = in(xmm_reg) x, options(nostack)); } y.to_bits() != 0 }
fn choose(condition: bool, yes: f32, no: f32) -> f32 { if condition { yes } else { no } }

fn source_sin2pi(x: f32) -> f32 {
    let k = s(a(x, 12582912.0), 12582912.0); let c = s(x, k);
    let r = s(c, s(a(c, 12582912.0), 12582912.0));
    let p = s(0.5, r); let q = s(-0.5, r); let b = choose(lt(p, r), p, choose(lt(r, q), q, r));
    let z = m(b, b);
    let poly = a(-2.082313e-7, m(z, a(-41.34168, m(z, a(81.602234, m(z, a(-76.57499, m(z, 39.710907))))))));
    let v = a(m(b, 6.2831855), m(b, poly));
    choose(eq(v, n(v)), m(x, 0.0), v)
}

fn validate_role(role: &Role) -> Result<(), String> {
    if role.initial.iter().any(|word| !f32::from_bits(*word).is_finite()) { return Err("nonfinite initial role parameter".into()); }
    let mut previous = 0;
    for (index, event) in role.events.iter().enumerate() {
        if event.sequence != index || event.frame >= FRAMES || event.parameter >= 17 || (index != 0 && event.frame < previous)
            || !f32::from_bits(event.word).is_finite() { return Err(format!("invalid frozen event in {} at {index}", role.name)); }
        previous = event.frame;
    }
    Ok(())
}

fn validate_plan(program: &Program, plan: &Plan) -> Result<(), String> {
    if FP_MODE != 40896 || program.name != "MathVoice" || plan.name != "MathVoice" || program.has_input || plan.has_input
        || !program.tables.is_empty() || !program.delays.is_empty() || !program.delay_writes.is_empty() || !plan.tables.is_empty()
        || program.completion.is_some() || plan.completion.is_some() || program.params.len() != 17 || program.states.len() != 16
        || program.nodes.len() != 313 || plan.values.len() != 313 || plan.context_words() != 331 || plan.writes.len() != 16
        || plan.output != 312 || plan.state_initial != STATE || plan.parameter_initial != DEFAULT_PARAMETERS {
        return Err("fresh Program/Plan differs from admitted C103/C104 workload".into());
    }
    let types = [ScalarType::F32, ScalarType::I32, ScalarType::F32, ScalarType::Bool].repeat(4);
    if plan.persistent_types()? != types || plan.state_types != types { return Err("persistent Plan types differ".into()); }
    for (index, slot) in program.params.iter().enumerate() {
        let name = if index == 16 { "MathVoice.v.gain".into() } else { format!("MathVoice.v[{}].{}", index / 4, ["on", "off", "pitch", "velocity"][index % 4]) };
        if slot.name != name || slot.initial.ty() != Type::F32 || slot.initial.bits() != DEFAULT_PARAMETERS[index] {
            return Err(format!("fresh parameter identity differs at {index}"));
        }
    }
    for (index, slot) in program.states.iter().enumerate() {
        let name = format!("MathVoice.v[{}].{}", index / 4, ["phase", "count", "seen", "gate"][index % 4]);
        let expected_type = [Type::F32, Type::I32, Type::F32, Type::Bool][index % 4];
        if slot.name != name || slot.initial.ty() != expected_type || slot.initial.bits() != STATE[index] {
            return Err(format!("fresh persistent identity differs at {index}"));
        }
    }
    Ok(())
}

fn source_trace(role: &Role, oracle: &mut Oracle, counters: &mut Counters) {
    counters.source_traces += 1;
    let _guard = CallerMode::install(FP_MODE);
    let mut state = STATE; let mut parameters = role.initial; let mut event_index = 0;
    for frame in 0..FRAMES {
        while event_index < role.events.len() && role.events[event_index].frame == frame {
            let event = role.events[event_index]; parameters[event.parameter] = event.word; event_index += 1;
        }
        let mut sum = 0.0; let mut next = state;
        for voice in 0..4 {
            let p = voice * 4; let on = f32::from_bits(parameters[p]); let off = f32::from_bits(parameters[p + 1]);
            if eq(on, off) { oracle.resting[voice] += 1; continue; }
            oracle.active[voice] += 1;
            let phase = f32::from_bits(state[p]); let signal = source_sin2pi(phase);
            sum = a(sum, m(m(signal, f32::from_bits(parameters[p + 3])), f32::from_bits(parameters[16])));
            let advanced = a(phase, d(f32::from_bits(parameters[p + 2]), SAMPLE_RATE));
            next[p] = choose(ge(advanced, 1.0), s(advanced, 1.0), advanced).to_bits();
            next[p + 1] = (state[p + 1] as i32).wrapping_add(1) as u32;
            next[p + 2] = parameters[p]; next[p + 3] = u32::from(!eq(on, off));
        }
        oracle.source.output.push(sum.to_bits()); oracle.source.states.push(next); oracle.source.parameters.push(parameters);
        state = next; counters.source_frames += 1;
    }
}

fn reference_trace(plan: &Plan, role: &Role, trace: &mut Trace, counters: &mut Counters) -> Result<(), String> {
    counters.reference_instances += 1;
    let mut reference = Evaluator::new(plan);
    if reference.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>() != STATE { return Err("reference initial state differs".into()); }
    for (value, word) in reference.parameters_mut().iter_mut().zip(role.initial) { *value = f32::from_bits(word); }
    let mut event_index = 0;
    for frame in 0..FRAMES {
        while event_index < role.events.len() && role.events[event_index].frame == frame {
            let event = role.events[event_index]; reference.parameters_mut()[event.parameter] = f32::from_bits(event.word); event_index += 1;
        }
        let guard = CallerMode::install(0x9fe5); counters.reference_ticks += 1;
        let value = reference.tick(plan, 0.0, SAMPLE_RATE); let restored = mxcsr(); drop(guard);
        trace.output.push(value.to_bits());
        trace.states.push(reference.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>().try_into().map_err(|_| "reference state extent differs")?);
        trace.parameters.push(reference.parameters_mut().iter().map(|value| value.to_bits()).collect::<Vec<_>>().try_into().map_err(|_| "reference parameter extent differs")?);
        if restored != 0x9fe5 { return Err(format!("reference caller MXCSR differs at {} frame {frame}: {restored:08x}", role.name)); }
    }
    Ok(())
}

fn equal_words(actual: &[u32], expected: &[u32], context: &str, comparisons: &mut usize) -> Result<(), String> {
    if actual.len() != expected.len() { return Err(format!("{context}: word extent differs")); }
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        *comparisons += 1;
        if actual != expected { return Err(format!("{context} word {index}: actual=0x{actual:08x}, expected=0x{expected:08x}")); }
    }
    Ok(())
}

fn validate_state(state: &[u32], context: &str) -> Result<(), String> {
    if state.len() != 16 { return Err(format!("{context}: persistent extent differs")); }
    for (index, word) in state.iter().enumerate() {
        if ((index % 4 == 0 || index % 4 == 2) && !f32::from_bits(*word).is_finite()) || (index % 4 == 3 && *word > 1) {
            return Err(format!("{context}: invalid typed persistent word {index}=0x{word:08x}"));
        }
    }
    Ok(())
}

fn compare_oracle(oracle: &Oracle, counters: &mut Counters) -> Result<(), (String, String)> {
    if oracle.source.output.len() != FRAMES || oracle.reference.output.len() != FRAMES { return Err(("oracle trace incomplete".into(), "null".into())); }
    for frame in 0..FRAMES {
        let source = &oracle.source; let reference = &oracle.reference;
        let context = format!("{} frame {frame}", ROLES[oracle.role].name);
        let verdict = equal_words(&reference.output[frame..frame + 1], &source.output[frame..frame + 1], &format!("reference/source output {context}"), &mut counters.oracle_word_comparisons)
            .and_then(|_| equal_words(&reference.states[frame], &source.states[frame], &format!("reference/source state {context}"), &mut counters.oracle_word_comparisons))
            .and_then(|_| equal_words(&reference.parameters[frame], &source.parameters[frame], &format!("reference/source parameters {context}"), &mut counters.oracle_word_comparisons))
            .and_then(|_| validate_state(&source.states[frame], &context));
        if let Err(error) = verdict {
            let witness = format!("{{\"role\":{},\"frame\":{frame},\"source_output\":{},\"reference_output\":{},\"source_state\":{},\"reference_state\":{},\"source_parameters\":{},\"reference_parameters\":{}}}", quoted(ROLES[oracle.role].name), words(&source.output[frame..frame + 1]), words(&reference.output[frame..frame + 1]), words(&source.states[frame]), words(&reference.states[frame]), words(&source.parameters[frame]), words(&reference.parameters[frame]));
            return Err((error, witness));
        }
    }
    if oracle.source.output.iter().any(|word| !f32::from_bits(*word).is_finite())
        || !oracle.source.output.iter().any(|word| *word & 0x7fffffff != 0)
        || oracle.source.output.iter().all(|word| *word == oracle.source.output[0]) {
        return Err(("oracle output fails finite/nondegenerate screen".into(), "null".into()));
    }
    Ok(())
}

fn image_handle(root: &Path) -> Result<File, String> {
    let mut handle = OpenOptions::new().read(true).share_mode(1).open(root.join(IMAGE_PATH)).map_err(|error| error.to_string())?;
    if C109_IMAGE.len() != 17_920 || handle.metadata().map_err(|error| error.to_string())?.len() != C109_IMAGE.len() as u64 {
        return Err("held C109 candidate image extent differs".into());
    }
    let mut bytes = Vec::with_capacity(C109_IMAGE.len() + 1);
    (&mut handle).take(C109_IMAGE.len() as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes != C109_IMAGE { return Err("held C109 candidate image bytes differ".into()); }
    Ok(handle)
}

fn run_scenario(instance: &mut Instance, role: &Role, expected: &Trace, scenario: &mut Scenario, counters: &mut Counters) -> Result<(), String> {
    counters.reprepares += 1; instance.reprepare(SAMPLE_RATE, 4096)?;
    for (value, word) in instance.parameters_mut().iter_mut().zip(role.initial) { *value = f32::from_bits(word); }
    scenario.initial_state = instance.state().to_vec(); scenario.initial_parameters = instance.parameters().iter().map(|value| value.to_bits()).collect();
    if scenario.initial_state != STATE || scenario.initial_parameters != role.initial
        || instance.max_frames() != 4096 || instance.sample_rate().to_bits() != SAMPLE_RATE.to_bits() || instance.execution_mode() != ExecutionMode::Block {
        return Err("prepared scenario initialization differs".into());
    }
    let mut events_seen = 0;
    for start in (0..FRAMES).step_by(scenario.frames_per_call) {
        let end = start + scenario.frames_per_call;
        let absolute: Vec<Event> = role.events.iter().copied().filter(|event| start <= event.frame && event.frame < end).collect();
        let local: Vec<ParameterEvent> = absolute.iter().map(|event| ParameterEvent { offset: (event.frame - start) as u32, parameter: event.parameter as u32, value: f32::from_bits(event.word) }).collect();
        events_seen += local.len();
        let mut previous = start; let mut segments = 0;
        for event in &absolute { if event.frame > previous { segments += 1; } previous = event.frame; }
        if end > previous { segments += 1; }
        scenario.boundaries.push(Boundary { start, end, events: absolute, caller_before: scenario.caller_mode, caller_after: 0,
            state: Vec::new(), parameters: Vec::new(), expected_state: expected.states[end - 1], expected_parameters: expected.parameters[end - 1], process_succeeded: false });
        let boundary = scenario.boundaries.last_mut().unwrap();
        let guard = CallerMode::install(scenario.caller_mode); boundary.caller_before = mxcsr(); counters.process_attempts += 1;
        counters.submitted_events += local.len();
        let result = instance.process_events(&[], &mut scenario.output[start..end], &local);
        boundary.caller_after = mxcsr(); drop(guard);
        boundary.state = instance.state().to_vec(); boundary.parameters = instance.parameters().iter().map(|value| value.to_bits()).collect();
        result.map_err(|error| format!("{} block {} [{start},{end}): {error}", role.name, scenario.frames_per_call))?;
        boundary.process_succeeded = true; counters.process_returns += 1; counters.processed_frames += end - start; counters.returned_segments += segments;
        if boundary.caller_before != scenario.caller_mode || boundary.caller_after != scenario.caller_mode {
            return Err(format!("{} block {} [{start},{end}): caller MXCSR differs", role.name, scenario.frames_per_call));
        }
        let actual: Vec<_> = scenario.output[start..end].iter().map(|value| value.to_bits()).collect();
        equal_words(&actual, &expected.output[start..end], &format!("native output {} [{start},{end})", role.name), &mut counters.native_word_comparisons)?;
        equal_words(&boundary.state, &boundary.expected_state, &format!("native typed state {} end {end}", role.name), &mut counters.native_word_comparisons)?;
        equal_words(&boundary.parameters, &boundary.expected_parameters, &format!("native parameter transport {} end {end}", role.name), &mut counters.native_word_comparisons)?;
        validate_state(&boundary.state, "native callback")?;
        if actual.iter().any(|word| !f32::from_bits(*word).is_finite()) { return Err("native callback contains a nonfinite output".into()); }
    }
    if events_seen != 21 { return Err("scenario event assignment is incomplete".into()); }
    scenario.complete = true;
    Ok(())
}

fn compare_partitions(scenarios: &[Scenario], counters: &mut Counters) -> Result<(), String> {
    for role in 0..2 {
        let matched: Vec<_> = scenarios.iter().filter(|scenario| scenario.role == role && scenario.complete).collect();
        if matched.len() != 3 { return Err("partition matrix is incomplete".into()); }
        let baseline = matched[0]; let baseline_words: Vec<_> = baseline.output.iter().map(|value| value.to_bits()).collect();
        let baseline_end = baseline.boundaries.last().ok_or("baseline final boundary absent")?;
        for alternative in &matched[1..] {
            let alternative_words: Vec<_> = alternative.output.iter().map(|value| value.to_bits()).collect();
            equal_words(&alternative_words, &baseline_words, "whole-fragment partition output", &mut counters.partition_word_comparisons)?;
            let end = alternative.boundaries.last().ok_or("alternative final boundary absent")?;
            equal_words(&end.state, &baseline_end.state, "final partition typed state", &mut counters.partition_word_comparisons)?;
            equal_words(&end.parameters, &baseline_end.parameters, "final partition parameters", &mut counters.partition_word_comparisons)?;
        }
    }
    Ok(())
}

fn work(root: &Path, output: &Path, evidence: &mut Evidence) -> Result<(), String> {
    evidence.stage = "arguments";
    if std::env::args_os().len() != 1 { return Err("correctness harness accepts no arguments".into()); }
    evidence.stage = "exclusive-output"; fs::create_dir(output).map_err(|error| error.to_string())?; evidence.owned_output = true;
    evidence.stage = "schedule-shape";
    for role in &ROLES { validate_role(role)?; }
    evidence.stage = "frontend"; evidence.counters.compile += 1;
    let program = musicalqlang::compile(SOURCE, Some("MathVoice")).map_err(|error| error.to_string())?;
    evidence.stage = "lowering"; evidence.counters.lower += 1;
    let plan = Plan::lower(&program)?;
    evidence.stage = "program-plan-identity"; validate_plan(&program, &plan)?;
    evidence.counters.descriptor += 1;
    if module::descriptor(&plan)? != C104_DESCRIPTOR { return Err("fresh complete descriptor differs from C104".into()); }
    evidence.descriptor_identity_verified = true;
    evidence.counters.dump += 1;
    if plan.dump() != C104_PLAN { return Err("fresh complete Plan dump differs from C104".into()); }
    evidence.plan_identity_verified = true;
    for (index, role) in ROLES.iter().enumerate() {
        evidence.oracles.push(Oracle { role: index, source: Trace::default(), reference: Trace::default(), active: [0; 4], resting: [0; 4] });
        let oracle = evidence.oracles.last_mut().unwrap();
        evidence.stage = "independent-source-trace"; source_trace(role, oracle, &mut evidence.counters);
        evidence.stage = "plan-reference-trace"; reference_trace(&plan, role, &mut oracle.reference, &mut evidence.counters)?;
        evidence.stage = "independent-oracle-comparison";
        if let Err((error, witness)) = compare_oracle(oracle, &mut evidence.counters) { evidence.oracle_witness = Some(witness); return Err(error); }
    }
    evidence.stage = "exact-image-hold"; let _image_handle = image_handle(root)?; evidence.image_identity_verified = true;
    evidence.stage = "prepared-host-load"; evidence.counters.load_attempts += 1;
    let mut instance = unsafe { Instance::load_prepared(&root.join(IMAGE_PATH), &plan, SAMPLE_RATE, 4096)? };
    evidence.counters.loads += 1;
    for (role_index, role) in ROLES.iter().enumerate() {
        for (partition_index, frames_per_call) in PARTITIONS.iter().copied().enumerate() {
            let caller_mode = MODES[role_index * 3 + partition_index];
            evidence.scenarios.push(Scenario { role: role_index, frames_per_call, caller_mode, output: vec![f32::from_bits(0x7fc04306); FRAMES], initial_state: Vec::new(), initial_parameters: Vec::new(), boundaries: Vec::new(), complete: false });
            evidence.stage = "native-callback-matrix";
            run_scenario(&mut instance, role, &evidence.oracles[role_index].reference, evidence.scenarios.last_mut().unwrap(), &mut evidence.counters)?;
        }
    }
    evidence.stage = "partition-invariance"; compare_partitions(&evidence.scenarios, &mut evidence.counters)?;
    let c = &evidence.counters;
    if c.compile != 1 || c.lower != 1 || c.descriptor != 1 || c.dump != 1 || c.source_traces != 2 || c.source_frames != 32_768
        || c.reference_instances != 2 || c.reference_ticks != 32_768 || c.load_attempts != 1 || c.loads != 1 || c.reprepares != 6
        || c.process_attempts != 648 || c.process_returns != 648 || c.processed_frames != 98_304 || c.submitted_events != 126 || c.returned_segments != 752
        || c.oracle_word_comparisons != 1_114_112 || c.native_word_comparisons != 119_688 || c.partition_word_comparisons != 65_668 {
        return Err("completed workload counters differ from the frozen matrix".into());
    }
    evidence.stage = "complete";
    Ok(())
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(), c => out.push(c),
        }
    }
    out.push('"'); out
}

fn words(values: &[u32]) -> String { format!("[{}]", values.iter().map(|value| format!("\"0x{value:08x}\"")).collect::<Vec<_>>().join(",")) }
fn counts(values: &[usize]) -> String { format!("[{}]", values.iter().map(usize::to_string).collect::<Vec<_>>().join(",")) }
fn events(values: &[Event]) -> String {
    format!("[{}]", values.iter().map(|event| format!("{{\"sequence\":{},\"frame\":{},\"parameter_index\":{},\"value_word\":\"0x{:08x}\"}}", event.sequence, event.frame, event.parameter, event.word)).collect::<Vec<_>>().join(","))
}

fn observations(evidence: &Evidence) -> String {
    let roles = evidence.oracles.iter().map(|oracle| {
        let role = &ROLES[oracle.role];
        let source_last_state = oracle.source.states.last().map_or_else(|| "null".into(), |value| words(value));
        let reference_last_state = oracle.reference.states.last().map_or_else(|| "null".into(), |value| words(value));
        let source_last_parameters = oracle.source.parameters.last().map_or_else(|| "null".into(), |value| words(value));
        let reference_last_parameters = oracle.reference.parameters.last().map_or_else(|| "null".into(), |value| words(value));
        format!("{{\"role\":{},\"initial_parameters\":{},\"initial_state\":{},\"events\":{},\"source_output_words\":{},\"reference_output_words\":{},\"last_source_state\":{source_last_state},\"last_reference_state\":{reference_last_state},\"last_source_parameters\":{source_last_parameters},\"last_reference_parameters\":{reference_last_parameters},\"active_source_frames_by_voice\":{},\"resting_source_frames_by_voice\":{}}}", quoted(role.name), words(&role.initial), words(&STATE), events(&role.events), words(&oracle.source.output), words(&oracle.reference.output), counts(&oracle.active), counts(&oracle.resting))
    }).collect::<Vec<_>>().join(",");
    let scenarios = evidence.scenarios.iter().map(|scenario| {
        let boundaries = scenario.boundaries.iter().map(|boundary| format!("{{\"start\":{},\"end\":{},\"events\":{},\"process_succeeded\":{},\"caller_mxcsr_before\":{},\"caller_mxcsr_after\":{},\"actual_state_words\":{},\"expected_state_words\":{},\"actual_parameter_words\":{},\"expected_parameter_words\":{}}}", boundary.start, boundary.end, events(&boundary.events), boundary.process_succeeded, boundary.caller_before, boundary.caller_after, words(&boundary.state), words(&boundary.expected_state), words(&boundary.parameters), words(&boundary.expected_parameters))).collect::<Vec<_>>().join(",");
        let output: Vec<_> = scenario.output.iter().map(|value| value.to_bits()).collect();
        format!("{{\"role\":{},\"frames_per_call\":{},\"caller_mxcsr\":{},\"complete\":{},\"initial_state_words\":{},\"initial_parameter_words\":{},\"output_words\":{},\"boundaries\":[{boundaries}]}}", quoted(ROLES[scenario.role].name), scenario.frames_per_call, scenario.caller_mode, scenario.complete, words(&scenario.initial_state), words(&scenario.initial_parameters), words(&output))
    }).collect::<Vec<_>>().join(",");
    format!("{{\"schema\":\"musicalqcompiler.workload-correctness-observations\",\"version\":1,\"state_types\":[\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\",\"f32\",\"i32\",\"f32\",\"bool\"],\"roles\":[{roles}],\"scenarios\":[{scenarios}],\"oracle_failure_witness\":{}}}\n", evidence.oracle_witness.as_deref().unwrap_or("null"))
}

fn report(evidence: &Evidence, error: Option<&str>) -> String {
    let c = &evidence.counters;
    let identity_checks = format!("{{\"fresh_descriptor_exact_bytes\":{},\"fresh_plan_exact_dump\":{},\"held_image_exact_bytes\":{}}}", evidence.descriptor_identity_verified, evidence.plan_identity_verified, evidence.image_identity_verified);
    format!("{{\"schema\":\"musicalqcompiler.workload-correctness\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"source\":\"examples/math_voice.aud\",\"entry\":\"MathVoice\",\"language_revision\":{},\"image\":{},\"image_expected_sha256\":\"acfcafdef17029eeebe58aed6661da777c59161ee5708785801b3eb186634f98\",\"descriptor_expected_sha256\":\"af9363c9766b8fc198f91c18b2109653e0f6f0f400cb06324e5570dda645bd20\",\"identity_checks\":{identity_checks},\"processing_mxcsr\":{FP_MODE},\"sample_rate_hz\":48000,\"frames_per_role\":{FRAMES},\"max_prepared_frames\":4096,\"input_frames\":0,\"output_directory\":{},\"output_directory_created\":{},\"observations_written\":{},\"observations_bytes\":{},\"initial_caller_mxcsr\":{},\"final_caller_mxcsr\":{},\"counters\":{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"descriptor_calls\":{},\"plan_dump_calls\":{},\"independent_source_trace_calls\":{},\"independent_source_frame_steps\":{},\"reference_instances\":{},\"reference_tick_calls\":{},\"host_load_prepared_attempts\":{},\"host_load_prepared_successes\":{},\"query_entries_inferred_from_successful_loads\":{},\"host_reprepare_calls\":{},\"host_process_events_attempts\":{},\"host_process_events_successes\":{},\"processed_source_frames_on_successful_returns\":{},\"submitted_parameter_events\":{},\"process_entries_inferred_from_successful_host_segments\":{},\"oracle_word_comparisons\":{},\"native_word_comparisons\":{},\"partition_word_comparisons\":{},\"emitter_calls\":0,\"artifact_build_calls\":0,\"tick_export_calls\":0,\"benchmark_calls\":0}},\"counter_scope\":\"explicit harness calls; query and process entries inferred only from normal existing-host paths; incomplete failing prefixes remain unobserved\",\"raw_generated_entry_instrumentation\":false,\"performance_measured\":false,\"host_production_qualification\":false}}\n",
        quoted(if error.is_none() { "C110_CANDIDATE_WORKLOAD_CORRECTNESS_REPORTED" } else { "C110_CANDIDATE_WORKLOAD_CORRECTNESS_FAILED" }), quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), quoted(musicalqcompiler::LANGUAGE_REVISION), quoted(IMAGE_PATH), quoted(OUTPUT), evidence.owned_output, evidence.observations_written, evidence.observations_bytes, evidence.initial_caller_mode, evidence.final_caller_mode,
        c.compile, c.lower, c.descriptor, c.dump, c.source_traces, c.source_frames, c.reference_instances, c.reference_ticks, c.load_attempts, c.loads, c.loads, c.reprepares, c.process_attempts, c.process_returns, c.processed_frames, c.submitted_events, c.returned_segments, c.oracle_word_comparisons, c.native_word_comparisons, c.partition_word_comparisons)
}

fn write_new(path: &Path, bytes: &[u8], cap: usize) -> Result<(), String> {
    if bytes.len() > cap { return Err(format!("evidence exceeds declared cap: {}", path.display())); }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?; file.flush().map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() != bytes.len() as u64 { return Err("evidence extent differs after write".into()); }
    Ok(())
}

fn main() -> ExitCode {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")); let output = root.join(OUTPUT);
    let original = mxcsr(); let _restore = CallerMode::install(original);
    let mut evidence = Evidence { initial_caller_mode: original, ..Evidence::default() };
    let mut error = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&root, &output, &mut evidence))) {
        Ok(result) => result.err(), Err(_) => Some("Rust harness panic; retained prefix only".into()),
    };
    evidence.final_caller_mode = mxcsr();
    if evidence.final_caller_mode != original {
        error = Some(match error { Some(previous) => format!("{previous}; harness caller MXCSR changed"), None => "harness caller MXCSR changed".into() });
    }
    if evidence.owned_output {
        let payload = observations(&evidence); evidence.observations_bytes = payload.len();
        match write_new(&output.join("OBSERVATIONS_01.json"), payload.as_bytes(), PAYLOAD_CAP) {
            Ok(()) => evidence.observations_written = true,
            Err(failure) => { evidence.stage = "observations-write"; error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure }); }
        }
    }
    let mut line = report(&evidence, error.as_deref());
    if evidence.owned_output {
        if let Err(failure) = write_new(&output.join("REPORT_01.json"), line.as_bytes(), 64 * 1024) {
            evidence.stage = "report-write"; error = Some(match error { Some(previous) => format!("{previous}; {failure}"), None => failure });
            line = report(&evidence, error.as_deref());
        }
    }
    print!("{line}");
    if error.is_none() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
