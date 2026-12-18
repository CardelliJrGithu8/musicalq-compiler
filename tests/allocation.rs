use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, native,
    plan::{Arithmetic, Instruction, Located, Plan}, reference::{equivalent, Evaluator}};
use musicalqlang::Span;
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, path::{Path, PathBuf}};

#[path = "fixtures/held_out_data.rs"]
#[allow(dead_code)]
mod held_out_data;

struct Counter;
thread_local! {
    static TRACK: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK.try_with(Cell::get).unwrap_or(false) { let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1)); }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        if TRACK.try_with(Cell::get).unwrap_or(false) { let _ = FREES.try_with(|count| count.set(count.get() + 1)); }
        System.dealloc(pointer, layout);
    }
}
#[global_allocator]
static ALLOCATOR: Counter = Counter;

struct Variant { name: String, module: Instance }

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C005"))
        .join("conformance").join(name)
}

fn variants(plan: &Plan, name: &str) -> Vec<Variant> {
    let mut result = Vec::new();
    for (backend, opt) in [(Backend::NativeAllocated, 3), (Backend::Native, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)] {
        let label = format!("{}-o{opt}", backend.name());
        let artifact = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), opt).unwrap();
        for mode in [ExecutionMode::Tick, ExecutionMode::Block] {
            let mut module = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() };
            module.set_execution_mode(mode);
            result.push(Variant { name: format!("{label}-{mode:?}"), module });
        }
    }
    result
}

fn state_matches(module: &Instance, reference: &Evaluator, label: &str) {
    assert_eq!(module.state().len(), reference.state().len());
    for (got, expected) in module.state().iter().zip(reference.state()) {
        assert!(equivalent(f32::from_bits(*got), *expected), "{label}: state {got:08x} != {:08x}", expected.to_bits());
    }
}

fn outputs_match(output: &[f32], expected: &[f32], label: &str) {
    assert_eq!(output.len(), expected.len());
    for (i, (got, wanted)) in output.iter().zip(expected).enumerate() {
        assert!(equivalent(*got, *wanted), "{label}: frame {i}, {:08x} != {:08x}", got.to_bits(), wanted.to_bits());
    }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode {
    fn install(mode: u32) -> Self { let saved = mxcsr(); unsafe { set_mxcsr(mode); } Self(saved) }
}
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

fn instruction(instruction: Instruction) -> Located { Located { instruction, span: Span::default() } }

#[test]
fn eight_state_dyadic_witness_executes_real_spills() {
    let plan = compile(include_str!("../examples/pressure.aud"), None).unwrap();
    let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers);
    assert!(report.spill_stores > 0 && report.spill_reloads > 0);
    let first_state: Vec<_> = (0..8).map(|k| (k as f32 / 16.0).to_bits()).collect();
    let second_state: Vec<_> = (0..8).map(|k| (k as f32 / 32.0).to_bits()).collect();
    for variant in &mut variants(&plan, "dyadic-pressure") {
        let mut first = [123.0];
        variant.module.process(&[0.0], &mut first).unwrap();
        assert_eq!(first, [1.75], "{}", variant.name);
        assert_eq!(variant.module.state(), first_state, "{}", variant.name);
        let mut second = [123.0];
        variant.module.process(&[0.0], &mut second).unwrap();
        assert_eq!(second, [0.875]);
        assert_eq!(variant.module.state(), second_state);
        variant.module.reset();
        let mut output = [123.0; 7];
        variant.module.process(&[0.0; 7], &mut output).unwrap();
        assert_eq!(output, [1.75, 0.875, 0.4375, 0.21875, 0.109375, 0.0546875, 0.02734375]);
        assert_eq!(variant.module.state(), (0..8).map(|k| (k as f32 / 1024.0).to_bits()).collect::<Vec<_>>());
    }
}

fn pressure_plan(seed: usize) -> Plan {
    let has_input = seed % 2 == 0;
    let add_or_sub = if seed % 3 == 0 { Arithmetic::Sub } else { Arithmetic::Add };
    let values = vec![
        if has_input { Instruction::Input } else { Instruction::Constant((-0.125f32).to_bits()) },
        Instruction::Parameter(0), Instruction::State(0), Instruction::State(1), Instruction::State(2), Instruction::State(3),
        Instruction::SampleRate, Instruction::Constant(1.0f32.to_bits()),
        Instruction::Binary(Arithmetic::Mul, 2, 1), Instruction::Binary(add_or_sub, 3, 0),
        Instruction::Binary(Arithmetic::Sub, 4, 5), Instruction::Neg(2),
        Instruction::Binary(Arithmetic::Add, 8, 9), Instruction::Binary(add_or_sub, 10, 11),
        Instruction::Binary(Arithmetic::Mul, 2, 2), Instruction::Binary(Arithmetic::Sub, 7, 1),
        Instruction::Binary(Arithmetic::Div, 14, 6), Instruction::Binary(Arithmetic::Add, 12, 13),
        Instruction::Binary(Arithmetic::Sub, 17, 16), Instruction::Binary(Arithmetic::Mul, 18, 15),
        Instruction::Binary(Arithmetic::Add, 3, 4), Instruction::Binary(Arithmetic::Add, 19, 20),
        Instruction::Binary(Arithmetic::Sub, 1, 0), Instruction::Binary(Arithmetic::Div, 5, 7),
        Instruction::Binary(Arithmetic::Add, 21, 22), Instruction::Binary(Arithmetic::Sub, 24, 23),
    ];
    let plan = Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: format!("AllocationPressure{seed}"), has_input, values: values.into_iter().map(instruction).collect(),
        state_types: Vec::new(), state_initial: [0.5f32, 0.25, -0.5, 0.125].into_iter().map(f32::to_bits).collect(),
        parameter_initial: vec![((seed + 1) as f32 / 8.0).to_bits()], writes: vec![(0, 9), (1, 8), (2, 11), (3, 10)],
        output: match seed % 3 { 0 => 3, 1 => 14, _ => 25 } };
    plan.verify().unwrap(); plan
}

#[test]
fn deterministic_plan_pressure_preserves_fanout_old_outputs_and_rate() {
    for seed in 0..6 {
        let plan = pressure_plan(seed);
        let mut modules = variants(&plan, &format!("plan-pressure-{seed}"));
        for rate in [8000.0, 48000.0, 192000.0] {
            let mut model = Evaluator::new(&plan);
            for variant in &mut modules { variant.module.reprepare(rate, 4096).unwrap(); }
            let mut random = 0x923a_c513u32 ^ seed as u32;
            for frames in [0, 1, 7, 63, 127] {
                let input: Vec<_> = (0..frames).map(|_| {
                    random ^= random << 13; random ^= random >> 17; random ^= random << 5;
                    if plan.has_input { ((random & 31) as i32 - 16) as f32 / 64.0 } else { 0.0 }
                }).collect();
                let expected: Vec<_> = input.iter().map(|x| model.tick(&plan, *x, rate)).collect();
                for variant in &mut modules {
                    let mut output = vec![123.0; frames];
                    variant.module.process(if plan.has_input { &input } else { &[] }, &mut output).unwrap();
                    outputs_match(&output, &expected, &variant.name);
                    state_matches(&variant.module, &model, &variant.name);
                }
            }
        }
    }
}

#[test]
fn declared_workloads_match_shared_plan_differential_and_reduce_static_accesses() {
    for (name, source, baseline_accesses) in [
        ("gain", include_str!("../examples/gain.aud"), 6),
        ("decay", include_str!("../examples/decay.aud"), 7),
        ("recurrence", include_str!("../examples/recurrence.aud"), 24),
    ] {
        let plan = compile(source, None).unwrap();
        let report = native::allocation_report(&plan).unwrap();
        assert!(report.scratch_reads + report.scratch_writes < baseline_accesses,
            "{name}: candidate {} reads + {} writes must improve baseline {baseline_accesses}", report.scratch_reads, report.scratch_writes);
        let mut modules = variants(&plan, &format!("declared-{name}"));
        for rate in [8000.0, 48000.0, 192000.0] {
            let mut model = Evaluator::new(&plan);
            for variant in &mut modules { variant.module.reprepare(rate, 127).unwrap(); }
            let mut frame = 0usize;
            for frames in [1, 7, 63, 127] {
                let input: Vec<_> = (0..frames).map(|_| {
                    let numerator = ((frame * 17 + 11) % 31 + 1) as f32;
                    let value = if frame % 2 == 0 { numerator / 64.0 } else { -numerator / 64.0 };
                    frame += 1;
                    value
                }).collect();
                let expected: Vec<_> = input.iter().map(|x| model.tick(&plan, *x, rate)).collect();
                for variant in &mut modules {
                    let mut output = vec![123.0; frames];
                    variant.module.process(if plan.has_input { &input } else { &[] }, &mut output).unwrap();
                    let label = format!("{name} at {rate} Hz, {}", variant.name);
                    outputs_match(&output, &expected, &label);
                    state_matches(&variant.module, &model, &label);
                }
            }
        }
    }
}

const WORDS: [u32; 20] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
    0x3f800000, 0xbf800000, 0x7f7fffff, 0xff7fffff, 0x7f800000, 0xff800000,
    0x7fc00001, 0xffc00001, 0x7fa00001, 0xffa00001, 0x7f800001, 0xff800001];
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];

#[test]
fn literal_negation_and_input_bits_survive_spills_and_caller_modes() {
    let mut values: Vec<_> = WORDS.iter().map(|word| instruction(Instruction::Constant(*word))).collect();
    for i in 0..WORDS.len() { values.push(instruction(Instruction::Neg(i))); }
    let literal = Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "LiteralPressure".into(), has_input: false, state_types: Vec::new(), state_initial: vec![0; values.len()], parameter_initial: vec![],
        writes: (0..values.len()).map(|i| (i, i)).collect(), output: 3, values };
    literal.verify().unwrap();
    let report = native::allocation_report(&literal).unwrap();
    assert!(report.spill_stores > 0 && report.spill_reloads > 0);
    let expected: Vec<_> = WORDS.into_iter().chain(WORDS.into_iter().map(|word| word ^ 0x80000000)).collect();
    for variant in &mut variants(&literal, "literal-pressure") {
        for mode in MODES {
            variant.module.reset();
            let mut output = [0.0; 7];
            let guard = CallerMode::install(mode);
            variant.module.process(&[], &mut output).unwrap();
            let restored = mxcsr(); drop(guard);
            assert_eq!(restored, mode);
            assert_eq!(variant.module.state(), expected, "{}", variant.name);
            for value in output { assert_eq!(value.to_bits(), WORDS[3]); }
        }
    }
    let copy = Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "CopyAndNegate".into(), has_input: true, values: vec![instruction(Instruction::Input), instruction(Instruction::Neg(0))],
        state_types: Vec::new(), state_initial: vec![0, 0], parameter_initial: vec![], writes: vec![(0, 0), (1, 1)], output: 1 };
    for variant in &mut variants(&copy, "input-negation") {
        for mode in MODES { for word in WORDS {
            let mut output = [0.0; 7];
            let input = [f32::from_bits(word); 7];
            let guard = CallerMode::install(mode);
            variant.module.process(&input, &mut output).unwrap();
            let restored = mxcsr(); drop(guard);
            assert_eq!(restored, mode);
            assert_eq!(variant.module.state(), &[word, word ^ 0x80000000]);
            for value in output { assert_eq!(value.to_bits(), word ^ 0x80000000); }
        }}
    }
}

#[test]
fn arithmetic_pressure_matches_nan_class_and_exact_non_nan_bits() {
    let source = "processor EdgePressure { input x: f32; param p: f32 = 0.5; state a: f32 = 0.25; state b: f32 = -0.5; state c: f32 = 0.125; output y: f32; process { let u0 = x * a; let u1 = x + b; let u2 = x - c; let u3 = x / p; let u4 = x * x; let u5 = a + b; let u6 = c + p; let u7 = b - c; y = -(u0 + u1 + u2 + u3 + u4 + u5 + u6 + u7); a <- u0; b <- u1; c <- u2; } }";
    let plan = compile(source, None).unwrap();
    let mut modules = variants(&plan, "arithmetic-pressure");
    for mode in MODES { for word in WORDS {
        let input = [f32::from_bits(word); 7];
        let mut model = Evaluator::new(&plan);
        let expected: Vec<_> = input.iter().map(|x| model.tick(&plan, *x, 48000.0)).collect();
        for variant in &mut modules {
            variant.module.reset();
            let mut output = [123.0; 7];
            let guard = CallerMode::install(mode);
            variant.module.process(&input, &mut output).unwrap();
            let restored = mxcsr(); drop(guard);
            assert_eq!(restored, mode);
            outputs_match(&output, &expected, &variant.name);
            state_matches(&variant.module, &model, &variant.name);
        }
    }}
}

#[test]
fn allocated_events_obey_an_integer_timeline_and_same_frame_order() {
    let plan = compile(include_str!("../examples/accumulator.aud"), None).unwrap();
    let changes = [(0, 1), (1, 2), (7, -1), (7, 3), (31, 0), (63, -2), (126, 4)];
    let events: Vec<_> = changes.iter().map(|&(offset, quarters)| ParameterEvent { offset, parameter: 0, value: quarters as f32 / 4.0 }).collect();
    let mut quarters = 2; let mut sum = 0i32;
    let expected: Vec<_> = (0..127).map(|frame| {
        for &(offset, value) in &changes { if offset == frame { quarters = value; } }
        sum += quarters; sum as f32 / 4.0
    }).collect();
    assert_eq!(expected[7] - expected[6], 0.75);
    for variant in &mut variants(&plan, "integer-events") {
        let mut output = [123.0; 127];
        variant.module.process_events(&[1.0; 127], &mut output, &events).unwrap();
        assert_eq!(output.as_slice(), expected);
        assert_eq!(variant.module.state(), &[expected[126].to_bits()]);
        variant.module.reprepare(48000.0, 4096).unwrap();
        let mut start = 0;
        for frames in [1, 7, 23, 32, 64] {
            let end = start + frames;
            let local: Vec<_> = events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
                .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect();
            variant.module.process_events(&[1.0; 127][start..end], &mut output[start..end], &local).unwrap();
            assert_eq!(variant.module.state(), &[expected[end - 1].to_bits()]);
            start = end;
        }
        assert_eq!(start, 127); assert_eq!(output.as_slice(), expected);
    }
}

#[test]
fn allocated_lifecycle_invalid_events_and_processing_are_allocation_free() {
    let plan = compile(include_str!("../examples/pressure.aud"), None).unwrap();
    let good = [ParameterEvent { offset: 0, parameter: 0, value: 0.25 }, ParameterEvent { offset: 17, parameter: 0, value: 0.5 }, ParameterEvent { offset: 17, parameter: 0, value: 0.125 }];
    let bad = [good[0], ParameterEvent { offset: 62, parameter: 1, value: 1.0 }];
    for variant in &mut variants(&plan, "lifecycle") {
        let mut disjoint = [123.0; 63];
        variant.module.process_events(&[0.25; 63], &mut disjoint, &good).unwrap();
        let state = variant.module.state().to_vec();
        variant.module.reprepare(48000.0, 4096).unwrap();
        let mut in_place = [0.25; 63];
        variant.module.process_in_place(&mut in_place, &good).unwrap();
        assert_eq!(in_place, disjoint); assert_eq!(variant.module.state(), state);
        variant.module.reset();
        assert_eq!(variant.module.parameters(), &[0.125]); assert_eq!(variant.module.state(), plan.state_initial);
        variant.module.reprepare(96000.0, 63).unwrap();
        assert_eq!(variant.module.parameters(), &[0.5]); assert_eq!(variant.module.sample_rate(), 96000.0); assert_eq!(variant.module.max_frames(), 63);
        assert!(variant.module.reprepare(f32::NAN, 63).is_err());
        assert_eq!(variant.module.sample_rate(), 96000.0); assert_eq!(variant.module.parameters(), &[0.5]);
        let before = variant.module.state().to_vec(); let parameters = variant.module.parameters().to_vec();
        let mut unchanged = [123.0; 63]; let mut too_large = [123.0; 64];
        ALLOCATIONS.with(|v| v.set(0)); FREES.with(|v| v.set(0));
        let guard = CallerMode::install(0x9fe5);
        TRACK.with(|v| v.set(true));
        let invalid = variant.module.process_events(&[0.0; 63], &mut unchanged, &bad);
        let empty = variant.module.process(&[], &mut []);
        let large = variant.module.process(&[0.0; 64], &mut too_large);
        TRACK.with(|v| v.set(false));
        let restored = mxcsr(); drop(guard);
        assert_eq!(invalid, Err(ProcessError::InvalidEvents)); assert!(empty.is_ok()); assert_eq!(large, Err(ProcessError::InvalidBuffers));
        assert_eq!(variant.module.state(), before); assert_eq!(variant.module.parameters(), parameters);
        assert_eq!(unchanged, [123.0; 63]); assert_eq!(too_large, [123.0; 64]); assert_eq!(restored, 0x9fe5);
        assert_eq!(ALLOCATIONS.with(Cell::get), 0); assert_eq!(FREES.with(Cell::get), 0);
        let mut output = [0.0; 63]; let mut inplace_zero = [0.0; 63];
        ALLOCATIONS.with(|v| v.set(0)); FREES.with(|v| v.set(0)); TRACK.with(|v| v.set(true));
        let mut valid = true;
        for _ in 0..512 { valid &= variant.module.process_events(&[0.0; 63], &mut output, &good).is_ok(); }
        valid &= variant.module.process_in_place(&mut inplace_zero, &[]).is_ok();
        TRACK.with(|v| v.set(false));
        assert!(valid); assert_eq!(ALLOCATIONS.with(Cell::get), 0); assert_eq!(FREES.with(Cell::get), 0);
    }
}

#[test]
fn independently_frozen_held_out_stream_matches_every_word_and_state() {
    let plan = compile(include_str!("../docs/development/C005/held-out.aud"), None).unwrap();
    assert_eq!(plan.state_initial, held_out_data::INITIAL_STATE);
    assert_eq!(plan.parameter_initial, held_out_data::INITIAL_PARAMETERS);
    let input: Vec<_> = held_out_data::INPUT.into_iter().map(f32::from_bits).collect();
    let events: Vec<_> = held_out_data::EVENTS.into_iter().map(|(offset, parameter, bits)| ParameterEvent { offset, parameter, value: f32::from_bits(bits) }).collect();
    assert_eq!(held_out_data::OUTPUT[0], 0x3ec00000);
    assert_eq!(held_out_data::STATES[0], [0xbd800000, 0x3e000000]);
    assert_ne!(held_out_data::STATES[0][1], 0xbe200000);
    for variant in &mut variants(&plan, "held-out") {
        let mut output = vec![123.0; input.len()];
        variant.module.process_events(&input, &mut output, &events).unwrap();
        assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out_data::OUTPUT, "{}", variant.name);
        assert_eq!(variant.module.state(), &held_out_data::STATES[input.len() - 1]);
        assert_eq!(variant.module.parameters().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out_data::FINAL_PARAMETERS);
        variant.module.reprepare(48000.0, 4096).unwrap();
        let mut start = 0;
        for frames in held_out_data::PARTITIONS {
            let end = start + frames;
            let local: Vec<_> = events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
                .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect();
            variant.module.process_events(&input[start..end], &mut output[start..end], &local).unwrap();
            assert_eq!(variant.module.state(), &held_out_data::STATES[end - 1], "{} boundary {end}", variant.name);
            start = end;
        }
        assert_eq!(start, input.len());
        assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out_data::OUTPUT);
        variant.module.reprepare(48000.0, 4096).unwrap();
        for frame in 0..input.len() {
            let local: Vec<_> = events.iter().filter(|event| event.offset as usize == frame)
                .map(|event| ParameterEvent { offset: 0, ..*event }).collect();
            variant.module.process_events(&input[frame..frame + 1], &mut output[frame..frame + 1], &local).unwrap();
            assert_eq!(output[frame].to_bits(), held_out_data::OUTPUT[frame], "{} frame {frame}", variant.name);
            assert_eq!(variant.module.state(), &held_out_data::STATES[frame], "{} state at frame {frame}", variant.name);
        }
    }
}
