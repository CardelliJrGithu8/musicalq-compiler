use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module, native,
    plan::{BooleanOp, Comparison, Instruction, IntegerArithmetic, Located, Plan, ScalarType}, reference::Evaluator};
use musicalqlang::Span;
use std::{cmp::Ordering, path::{Path, PathBuf}};

#[path = "fixtures/typed_state_held_out_data.rs"]
mod held_out;

const INTEGERS: [i32; 20] = [i32::MIN, i32::MIN + 1, -16777219, -16777218, -16777217, -16777216,
    -65537, -46341, -1, 0, 1, 46341, 65537, 16777215, 16777216, 16777217, 16777218, 16777219, i32::MAX - 1, i32::MAX];
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const COMPARISONS: [Comparison; 6] = [Comparison::Eq, Comparison::Ne, Comparison::Lt, Comparison::Le, Comparison::Gt, Comparison::Ge];
const INITIAL: [u32; 12] = [0x7fffffff, 1, 0x80000000, 0xffffffff, 0x01000001, 0x00010001, 1, 0, 1, 0, 0x7f800001, 0x80000001];

struct Variant { name: String, instance: Instance }
fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C008"))
        .join("typed-state").join(name)
}
fn artifacts(plan: &Plan, name: &str) -> Vec<(String, artifact::Artifact)> {
    [(Backend::Native, 3), (Backend::NativeAllocated, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)].into_iter().map(|(backend, opt)| {
        let label = format!("{}-o{opt}", backend.name());
        let artifact = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), opt).unwrap(); (label, artifact)
    }).collect()
}
fn variants(plan: &Plan, name: &str) -> Vec<Variant> {
    let mut result = Vec::new();
    for (label, artifact) in artifacts(plan, name) { for execution in [ExecutionMode::Tick, ExecutionMode::Block] {
        let mut instance = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() }; instance.set_execution_mode(execution);
        result.push(Variant { name: format!("{label}-{execution:?}"), instance });
    }} result
}
fn mxcsr() -> u32 { let mut value = 0; unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); } value }
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode { fn install(mode: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(mode); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }
fn process(variant: &mut Variant, input: &[f32], output: &mut [f32], events: &[ParameterEvent], mode: u32) {
    let guard = CallerMode::install(mode); let result = variant.instance.process_events(input, output, events);
    let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{} caller mode", variant.name); result.unwrap();
}
fn reference_tick(model: &mut Evaluator, plan: &Plan, input: f32, output: u32, state: &[u32], mode: u32) {
    let guard = CallerMode::install(mode); let actual = model.tick(plan, input, 48000.0); let restored = mxcsr(); drop(guard);
    assert_eq!(restored, mode); assert_eq!(actual.to_bits(), output, "reference output");
    assert_eq!(model.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), state, "reference raw state");
}
fn push(values: &mut Vec<Located>, instruction: Instruction) -> usize { let index = values.len(); values.push(Located { instruction, span: Span::default() }); index }
fn valid(plan: Plan) -> Plan { plan.verify().unwrap(); plan }
fn reduced(value: i64) -> i32 { ((value as u64 & 0xffffffff) as u32) as i32 }
fn add(a: i32, b: i32) -> i32 { reduced(a as i64 + b as i64) }
fn sub(a: i32, b: i32) -> i32 { reduced(a as i64 - b as i64) }
fn mul(a: i32, b: i32) -> i32 { reduced(a as i64 * b as i64) }
fn neg(a: i32) -> i32 { reduced(-(a as i64)) }
fn compare(op: Comparison, a: i32, b: i32) -> bool {
    let order = (a as i64).cmp(&(b as i64));
    match op { Comparison::Eq => order == Ordering::Equal, Comparison::Ne => order != Ordering::Equal,
        Comparison::Lt => order == Ordering::Less, Comparison::Le => order != Ordering::Greater,
        Comparison::Gt => order == Ordering::Greater, Comparison::Ge => order != Ordering::Less }
}
fn float_word(value: i32) -> u32 {
    if value == 0 { return 0; }
    let sign = if value < 0 { 0x80000000 } else { 0 };
    let magnitude = if value < 0 { -(value as i64) as u64 } else { value as u64 };
    let mut exponent = 63 - magnitude.leading_zeros();
    let mut significand = if exponent <= 23 { magnitude << (23 - exponent) } else {
        let shift = exponent - 23; let kept = magnitude >> shift;
        let remainder = magnitude & ((1u64 << shift) - 1); let half = 1u64 << (shift - 1);
        kept + u64::from(remainder > half || (remainder == half && kept & 1 != 0))
    };
    if significand == 1 << 24 { significand >>= 1; exponent += 1; }
    sign | ((exponent + 127) << 23) | (significand as u32 & 0x007fffff)
}

#[test]
fn widened_integer_oracles_cover_overflow_signed_order_and_nearest_even_ties() {
    assert_eq!(add(i32::MAX, 1), i32::MIN); assert_eq!(sub(i32::MIN, 1), i32::MAX);
    assert_eq!(mul(65537, 65537), 131073); assert_eq!(mul(i32::MIN, -1), i32::MIN); assert_eq!(neg(i32::MIN), i32::MIN);
    assert!(compare(Comparison::Lt, i32::MIN, i32::MAX)); assert!(compare(Comparison::Gt, i32::MAX, -1));
    for (value, bits) in [(0, 0), (1, 0x3f800000), (-1, 0xbf800000), (16777216, 0x4b800000),
        (16777217, 0x4b800000), (16777218, 0x4b800001), (16777219, 0x4b800002),
        (-16777217, 0xcb800000), (-16777219, 0xcb800002), (i32::MAX, 0x4f000000), (i32::MIN, 0xcf000000)] {
        assert_eq!(float_word(value), bits);
    }
}

fn matrix_plan() -> Plan {
    let mut values = Vec::new();
    let integers: Vec<_> = INTEGERS.into_iter().map(|value| push(&mut values, Instruction::IntConstant(value))).collect();
    let index_a = push(&mut values, Instruction::Parameter(0)); let index_b = push(&mut values, Instruction::Parameter(1));
    let mut a = integers[0]; let mut b = integers[0];
    for index in 1..integers.len() {
        let literal = push(&mut values, Instruction::Constant(float_word(index as i32)));
        let is_a = push(&mut values, Instruction::Compare(Comparison::Eq, index_a, literal));
        let is_b = push(&mut values, Instruction::Compare(Comparison::Eq, index_b, literal));
        a = push(&mut values, Instruction::Select(is_a, integers[index], a)); b = push(&mut values, Instruction::Select(is_b, integers[index], b));
    }
    let mut results = vec![a, b];
    for instruction in [Instruction::IntBinary(IntegerArithmetic::Add, a, b), Instruction::IntBinary(IntegerArithmetic::Sub, a, b),
        Instruction::IntBinary(IntegerArithmetic::Mul, a, b), Instruction::IntNeg(a), Instruction::IntBinary(IntegerArithmetic::Add, a, a),
        Instruction::IntBinary(IntegerArithmetic::Mul, a, a), Instruction::IntBinary(IntegerArithmetic::Sub, a, a)] { results.push(push(&mut values, instruction)); }
    let mut predicates = Vec::new();
    for op in COMPARISONS { let condition = push(&mut values, Instruction::IntCompare(op, a, b)); predicates.push(condition);
        results.push(push(&mut values, Instruction::Select(condition, a, b))); }
    results.push(push(&mut values, Instruction::Select(predicates[4], a, a)));
    let mut writes = Vec::new(); let mut state_types = Vec::new();
    for value in &results { writes.push((writes.len(), *value)); state_types.push(ScalarType::I32); }
    for value in predicates { writes.push((writes.len(), value)); state_types.push(ScalarType::Bool); }
    let mut output = 0;
    for value in results { output = push(&mut values, Instruction::ToF32(value)); writes.push((writes.len(), output)); state_types.push(ScalarType::F32); }
    let held_slot = state_types.len(); state_types.extend([ScalarType::I32, ScalarType::F32]);
    let held = push(&mut values, Instruction::State(held_slot)); let observed_hold = push(&mut values, Instruction::ToF32(held));
    writes.push((held_slot + 1, observed_hold)); let mut state_initial = vec![0; state_types.len()]; state_initial[held_slot] = 0x7f800001;
    valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedIntegerMatrix".into(), has_input: false, values, state_initial, state_types,
        parameter_initial: vec![0, 0], writes, output })
}
fn matrix_words(a: i32, b: i32) -> Vec<u32> {
    let mut integers = vec![a, b, add(a, b), sub(a, b), mul(a, b), neg(a), add(a, a), mul(a, a), sub(a, a)];
    for op in COMPARISONS { integers.push(if compare(op, a, b) { a } else { b }); } integers.push(a);
    integers.iter().map(|value| *value as u32).chain(COMPARISONS.into_iter().map(|op| u32::from(compare(op, a, b))))
        .chain(integers.iter().copied().map(float_word)).chain([0x7f800001, float_word(0x7f800001)]).collect()
}

#[test]
fn bounded_integer_matrix_matches_raw_wrapping_bool_and_conversion_words() {
    let plan = matrix_plan(); let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers && report.spill_stores > 0 && report.spill_reloads > 0);
    let mut modules = variants(&plan, "integer-matrix"); let mut reference = Evaluator::new(&plan);
    for mode in MODES { for (ia, a) in INTEGERS.into_iter().enumerate() { for (ib, b) in INTEGERS.into_iter().enumerate() {
        let expected = matrix_words(a, b); let parameters = [f32::from_bits(float_word(ia as i32)), f32::from_bits(float_word(ib as i32))];
        reference.parameters_mut().copy_from_slice(&parameters); reference_tick(&mut reference, &plan, 0.0, float_word(a), &expected, mode);
        for variant in &mut modules {
            variant.instance.parameters_mut().copy_from_slice(&parameters); let before = variant.instance.state().to_vec();
            process(variant, &[], &mut [], &[], mode); assert_eq!(variant.instance.state(), before.as_slice());
            for frames in [1, 2, 4] { let mut output = vec![0.0; frames]; process(variant, &[], &mut output, &[], mode);
                for value in output { assert_eq!(value.to_bits(), float_word(a), "{} a={a} b={b}", variant.name); }
                assert_eq!(variant.instance.state(), expected.as_slice(), "{} a={a} b={b}", variant.name);
                assert!(variant.instance.state()[16..22].iter().all(|word| *word <= 1));
            }
        }
    }}}
}

fn daz(word: u32) -> u32 { if word & 0x7f800000 == 0 { word & 0x80000000 } else { word } }
fn float_ne(a: u32, b: u32) -> bool {
    let (a, b) = (daz(a), daz(b));
    let nan = |word: u32| word & 0x7fffffff > 0x7f800000;
    nan(a) || nan(b) || (a != b && !(a & 0x7fffffff == 0 && b & 0x7fffffff == 0))
}
fn mixed_plan() -> Plan {
    let mut values = Vec::new();
    let input = push(&mut values, Instruction::Input); let parameter = push(&mut values, Instruction::Parameter(0));
    let gate = push(&mut values, Instruction::Compare(Comparison::Ne, input, parameter));
    let s: Vec<_> = (0..INITIAL.len()).map(|slot| push(&mut values, Instruction::State(slot))).collect();
    let output = push(&mut values, Instruction::ToF32(s[0]));
    let sum = push(&mut values, Instruction::IntBinary(IntegerArithmetic::Add, s[0], s[1]));
    let difference = push(&mut values, Instruction::IntBinary(IntegerArithmetic::Sub, s[2], s[3]));
    let next_zero = push(&mut values, Instruction::Select(s[6], sum, difference));
    let next_one = push(&mut values, Instruction::IntNeg(s[0]));
    let next_two = push(&mut values, Instruction::IntBinary(IntegerArithmetic::Mul, s[1], s[2]));
    let next_three = push(&mut values, Instruction::Select(gate, s[4], s[5]));
    let next_four = push(&mut values, Instruction::Select(s[7], s[5], s[4]));
    let next_five = push(&mut values, Instruction::IntBinary(IntegerArithmetic::Add, s[3], s[3]));
    let next_six = push(&mut values, Instruction::IntCompare(Comparison::Lt, s[0], s[1]));
    let next_seven = push(&mut values, Instruction::Not(s[6]));
    let next_eight = push(&mut values, Instruction::Boolean(BooleanOp::Eq, s[7], s[8]));
    let next_nine = push(&mut values, Instruction::Boolean(BooleanOp::Ne, s[9], gate));
    let next_ten = push(&mut values, Instruction::Select(s[8], s[11], s[10]));
    let next_eleven = push(&mut values, Instruction::Select(gate, s[10], s[11]));
    let writes = [next_zero, next_one, next_two, next_three, next_four, next_five, next_six, next_seven,
        next_eight, next_nine, next_ten, next_eleven].into_iter().enumerate().collect();
    valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "MixedPersistentPressure".into(), has_input: true, values,
        state_initial: INITIAL.to_vec(), state_types: [vec![ScalarType::I32; 6], vec![ScalarType::Bool; 4], vec![ScalarType::F32; 2]].concat(),
        parameter_initial: vec![0], writes, output })
}
fn mixed_step(state: &[u32; 12], input: u32, parameter: u32) -> (u32, [u32; 12]) {
    let old: Vec<_> = state[..6].iter().map(|word| *word as i32).collect();
    let gate = float_ne(input, parameter);
    let next = [
        (if state[6] == 1 { add(old[0], old[1]) } else { sub(old[2], old[3]) }) as u32,
        neg(old[0]) as u32, mul(old[1], old[2]) as u32,
        if gate { state[4] } else { state[5] }, if state[7] == 1 { state[5] } else { state[4] },
        add(old[3], old[3]) as u32, u32::from(compare(Comparison::Lt, old[0], old[1])), 1 - state[6],
        u32::from(state[7] == state[8]), u32::from((state[9] == 1) != gate),
        if state[8] == 1 { state[11] } else { state[10] }, if gate { state[10] } else { state[11] },
    ];
    (float_word(old[0]), next)
}
fn mixed_input() -> Vec<f32> {
    let words = [0, 0x80000000, 1, 0x80000001, 0x00800000, 0x80800000, 0x3f800000, 0xbf800000,
        0x7f800000, 0xff800000, 0x7fc00001, 0x7f800001];
    (0..127).map(|frame| f32::from_bits(words[(frame * 7 + 3) % words.len()])).collect()
}
fn events(changes: &[(u32, u32)]) -> Vec<ParameterEvent> {
    changes.iter().map(|&(offset, word)| ParameterEvent { offset, parameter: 0, value: f32::from_bits(word) }).collect()
}
fn local_events(events: &[ParameterEvent], start: usize, end: usize) -> Vec<ParameterEvent> {
    events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
        .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect()
}
fn parameter_at(initial: u32, events: &[ParameterEvent], frame: usize) -> u32 {
    events.iter().filter(|event| event.offset as usize <= frame).fold(initial, |_, event| event.value.to_bits())
}
fn mixed_events() -> Vec<ParameterEvent> { events(&[(0, 0), (7, 0x3f800000), (7, 0xbf800000), (31, 1), (63, 0x7fc00001), (95, 0x80000000)]) }
fn mixed_trace(input: &[f32], events: &[ParameterEvent]) -> (Vec<u32>, Vec<[u32; 12]>) {
    let mut state = INITIAL; let mut output = Vec::new(); let mut states = Vec::new();
    for (frame, value) in input.iter().enumerate() {
        let (word, next) = mixed_step(&state, value.to_bits(), parameter_at(0, events, frame));
        output.push(word); states.push(next); state = next;
    }
    (output, states)
}
fn output_words(output: &[f32]) -> Vec<u32> { output.iter().map(|value| value.to_bits()).collect() }

#[test]
fn mixed_persistent_pressure_preserves_old_output_and_simultaneous_raw_commits() {
    let plan = mixed_plan(); let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers && report.spill_stores > 0 && report.spill_reloads > 0);
    let input = mixed_input(); let events = mixed_events(); let (expected, states) = mixed_trace(&input, &events);
    assert_eq!(expected[0], 0x4f000000); assert_eq!(states[0][0], 0x80000000); assert_eq!(states[0][1], 0x80000001);
    assert_ne!(expected[0], float_word(states[0][0] as i32)); assert_ne!(states[0][1], neg(states[0][0] as i32) as u32);
    for mode in MODES {
        let mut reference = Evaluator::new(&plan);
        for frame in 0..input.len() {
            reference.parameters_mut()[0] = f32::from_bits(parameter_at(0, &events, frame));
            reference_tick(&mut reference, &plan, input[frame], expected[frame], &states[frame], mode);
        }
    }
    for variant in &mut variants(&plan, "mixed-pressure") { for mode in MODES {
        variant.instance.reprepare(48000.0, 127).unwrap(); let mut output = vec![0.0; input.len()];
        process(variant, &input, &mut output, &events, mode);
        assert_eq!(output_words(&output), expected, "{} whole", variant.name); assert_eq!(variant.instance.state(), &states[126]);
        variant.instance.reprepare(48000.0, 127).unwrap(); let mut start = 0;
        for frames in [0, 1, 7, 23, 32, 64] {
            let end = start + frames; let local = local_events(&events, start, end); let before = variant.instance.state().to_vec();
            process(variant, &input[start..end], &mut output[start..end], &local, mode);
            if frames == 0 { assert_eq!(variant.instance.state(), before.as_slice()); } else {
                assert_eq!(variant.instance.state(), &states[end - 1], "{} boundary {end}", variant.name);
                assert!(variant.instance.state()[6..10].iter().all(|word| *word <= 1));
                assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_at(0, &events, end - 1));
            }
            start = end;
        }
        assert_eq!(start, input.len()); assert_eq!(output_words(&output), expected, "{} partitioned", variant.name);
    }}
}

#[test]
fn frontend_integer_pulse_matches_dyadic_events_and_partitioned_waveform() {
    let plan = compile(include_str!("../examples/integer_pulse.aud"), None).unwrap();
    assert_eq!(plan.persistent_types().unwrap(), [ScalarType::I32, ScalarType::Bool]);
    assert_eq!(plan.state_initial, [0, 1]); assert_eq!(plan.parameter_initial, [0x3e800000]); assert!(!plan.has_input);
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::ToF32(_))));
    let events = events(&[(0, 0x3e800000), (31, 0x3f000000), (31, 0x3e000000), (95, 1), (127, 0x80000000), (255, 0x00800000)]);
    let mut expected = Vec::new(); let mut states = Vec::new(); let mut phase = 0; let mut positive = true;
    for frame in 0..257 {
        let gain = daz(parameter_at(0x3e800000, &events, frame));
        expected.push(gain ^ if positive { 0 } else { 0x80000000 });
        phase += 1; if phase == 32 { phase = 0; positive = !positive; }
        states.push([phase, u32::from(positive)]);
    }
    for mode in MODES {
        let mut reference = Evaluator::new(&plan);
        for frame in 0..expected.len() {
            reference.parameters_mut()[0] = f32::from_bits(parameter_at(0x3e800000, &events, frame));
            reference_tick(&mut reference, &plan, 0.0, expected[frame], &states[frame], mode);
        }
    }
    for variant in &mut variants(&plan, "integer-pulse") { for mode in MODES { for rate in [48000.0, 96000.0] {
        variant.instance.reprepare(rate, 257).unwrap(); let mut output = vec![0.0; expected.len()];
        process(variant, &[], &mut output, &events, mode); assert_eq!(output_words(&output), expected, "{} whole", variant.name);
        assert_eq!(variant.instance.state(), &states[256]);
        variant.instance.reprepare(rate, 257).unwrap(); let mut start = 0;
        for frames in [0, 1, 7, 31, 64, 3, 127, 24] {
            let end = start + frames; let local = local_events(&events, start, end); let before = variant.instance.state().to_vec();
            process(variant, &[], &mut output[start..end], &local, mode);
            if frames == 0 { assert_eq!(variant.instance.state(), before.as_slice()); } else {
                assert_eq!(variant.instance.state(), &states[end - 1], "{} boundary {end}", variant.name);
                assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_at(0x3e800000, &events, end - 1));
            }
            start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(output_words(&output), expected, "{} partitioned", variant.name);
        variant.instance.reprepare(48000.0, 480).unwrap(); let mut default = [0.0; 480]; process(variant, &[], &mut default, &[], mode);
        for (frame, value) in default.iter().enumerate() { assert_eq!(value.to_bits(), if frame % 64 < 32 { 0x3e800000 } else { 0xbe800000 }); }
        assert_eq!(variant.instance.state(), &[0, 0]);
    }}}
}

#[test]
fn typed_state_reset_reprepare_in_place_and_late_invalid_calls_are_atomic() {
    let plan = mixed_plan(); let input = mixed_input(); let events = mixed_events(); let (expected, states) = mixed_trace(&input, &events);
    for variant in &mut variants(&plan, "typed-lifecycle") { for mode in MODES {
        variant.instance.reprepare(96000.0, 127).unwrap();
        let mut in_place = input.clone(); let guard = CallerMode::install(mode);
        let result = variant.instance.process_in_place(&mut in_place, &events); let restored = mxcsr(); drop(guard);
        assert_eq!(restored, mode); result.unwrap(); assert_eq!(output_words(&in_place), expected, "{} in-place", variant.name);
        assert_eq!(variant.instance.state(), &states[126]);
        let parameter = variant.instance.parameters()[0].to_bits(); variant.instance.reset();
        assert_eq!(variant.instance.state(), &INITIAL); assert_eq!(variant.instance.parameters()[0].to_bits(), parameter);
        variant.instance.reprepare(48000.0, 127).unwrap(); assert_eq!(variant.instance.state(), &INITIAL); assert_eq!(variant.instance.parameters()[0].to_bits(), 0);
        let execution = variant.instance.execution_mode();
        assert!(variant.instance.reprepare(f32::NAN, 127).is_err()); assert!(variant.instance.reprepare(48000.0, 0).is_err());
        assert_eq!(variant.instance.state(), &INITIAL); assert_eq!(variant.instance.parameters()[0].to_bits(), 0);
        assert_eq!(variant.instance.sample_rate(), 48000.0); assert_eq!(variant.instance.max_frames(), 127); assert_eq!(variant.instance.execution_mode(), execution);
        let invalid_events = [ParameterEvent { offset: 0, parameter: 0, value: 1.0 }, ParameterEvent { offset: 126, parameter: 1, value: 0.0 }];
        let mut output = [f32::from_bits(0x7f800001); 127]; let before = output_words(&output);
        let guard = CallerMode::install(mode); let result = variant.instance.process_events(&input, &mut output, &invalid_events);
        let restored = mxcsr(); drop(guard); assert_eq!(restored, mode); assert_eq!(result, Err(ProcessError::InvalidEvents));
        assert_eq!(output_words(&output), before); assert_eq!(variant.instance.state(), &INITIAL); assert_eq!(variant.instance.parameters()[0].to_bits(), 0);
        let mut too_long = [0.0; 128]; let guard = CallerMode::install(mode);
        let result = variant.instance.process_events(&[0.0; 128], &mut too_long, &[]); let restored = mxcsr(); drop(guard);
        assert_eq!(restored, mode); assert_eq!(result, Err(ProcessError::InvalidBuffers)); assert_eq!(variant.instance.state(), &INITIAL);
        process(variant, &input, &mut [], &[], mode); assert_eq!(variant.instance.state(), &INITIAL);
        process(variant, &input, &mut output, &events, mode); assert_eq!(output_words(&output), expected); assert_eq!(variant.instance.state(), &states[126]);
    }}
}

#[test]
fn typed_storage_and_integer_operations_reject_invalid_kinds_and_noncanonical_bools() {
    let mut values = Vec::new();
    for instruction in [Instruction::Constant(0), Instruction::BoolConstant(true), Instruction::IntConstant(3),
        Instruction::ToF32(2), Instruction::State(0), Instruction::State(1), Instruction::State(2)] { push(&mut values, instruction); }
    let base = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedStorageVerification".into(), has_input: false, values,
        state_initial: vec![0, 1, 0], state_types: vec![ScalarType::I32, ScalarType::Bool, ScalarType::F32],
        parameter_initial: vec![], writes: vec![(0, 2), (1, 1), (2, 3)], output: 3 });
    assert_eq!(base.persistent_types().unwrap(), [ScalarType::I32, ScalarType::Bool, ScalarType::F32]);
    assert_eq!(base.value_types().unwrap(), [ScalarType::F32, ScalarType::Bool, ScalarType::I32, ScalarType::F32,
        ScalarType::I32, ScalarType::Bool, ScalarType::F32]);
    for types in [vec![ScalarType::I32], vec![ScalarType::I32; 4]] {
        let mut invalid = base.clone(); invalid.state_types = types; assert!(invalid.verify().is_err());
    }
    for word in [2, 0x80000000, 0xffffffff] { let mut invalid = base.clone(); invalid.state_initial[1] = word; assert!(invalid.verify().is_err()); }
    for (slot, value) in [(0, 0), (0, 1), (1, 2), (1, 3), (2, 1), (2, 2)] {
        let mut invalid = base.clone(); invalid.writes[slot] = (slot, value); assert!(invalid.verify().is_err());
    }
    for value in [1, 2] { let mut invalid = base.clone(); invalid.output = value; assert!(invalid.verify().is_err()); }
    for instruction in [Instruction::IntNeg(0), Instruction::IntNeg(1), Instruction::IntBinary(IntegerArithmetic::Add, 2, 0),
        Instruction::IntBinary(IntegerArithmetic::Mul, 1, 2), Instruction::IntCompare(Comparison::Eq, 0, 2),
        Instruction::IntCompare(Comparison::Ge, 2, 1), Instruction::ToF32(0), Instruction::ToF32(1),
        Instruction::Select(1, 0, 2), Instruction::Select(2, 2, 2), Instruction::IntNeg(7)] {
        let mut invalid = base.clone(); push(&mut invalid.values, instruction); assert!(invalid.verify().is_err(), "invalid integer operand accepted");
    }
    for source in [
        "processor Bad { output y: f32; process { y = to_f32(1 / 2); } }",
        "processor Bad { param n: i32 = 1; output y: f32; process { y = to_f32(n); } }",
        "processor Bad { param flag: bool = true; output y: f32; process { y = select(flag, 1.0, 0.0); } }",
        "processor Bad { state n: i32 = 1; output y: f32; process { y = 0.0; n <- 1.0; } }",
        "processor Bad { state b: bool = true; output y: f32; process { y = 0.0; b <- 1; } }",
        "processor Bad { output y: i32; process { y = 1; } }",
        "processor Bad { output y: f32; process { y = to_f32(true); } }",
        "processor Bad { output y: f32; process { y = to_f32(select(true, 1, 1.0)); } }",
    ] { assert!(compile(source, None).is_err(), "invalid typed source accepted: {source}"); }
}

#[test]
fn schema_three_exact_identity_rejects_valid_state_kind_and_integer_semantic_changes() {
    let instructions = [Instruction::State(0), Instruction::IntConstant(16777217), Instruction::IntConstant(-1),
        Instruction::IntNeg(1), Instruction::IntBinary(IntegerArithmetic::Add, 1, 2), Instruction::IntCompare(Comparison::Lt, 1, 2),
        Instruction::Select(5, 3, 4), Instruction::ToF32(6)];
    let mut values = Vec::new(); for instruction in instructions { push(&mut values, instruction); }
    let plan = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedStateIdentity".into(), has_input: false, values,
        state_initial: vec![0], state_types: vec![ScalarType::I32], parameter_initial: vec![], writes: vec![(0, 0)], output: 7 });
    let identity = module::identity(&plan).unwrap(); let descriptor = module::descriptor(&plan).unwrap();
    let word = |bytes: &[u8], offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(word(&identity, 0), 3); assert_eq!(identity.len(), 7 * 4 + plan.values.len() * 16 + 2 * 4 + 8);
    let kind_offset = 7 * 4 + plan.values.len() * 16; assert_eq!(word(&identity, kind_offset), 1);
    assert_eq!(word(&descriptor, 8), 1); assert_eq!(word(&descriptor, 48), 1);
    let mut mutations = Vec::new();
    for (kind, tag) in [(ScalarType::F32, 0), (ScalarType::Bool, 2)] {
        let mut changed = plan.clone(); changed.state_types[0] = kind; changed.verify().unwrap();
        assert_eq!(word(&module::identity(&changed).unwrap(), kind_offset), tag); mutations.push(changed);
    }
    for (index, instruction) in [(1, Instruction::IntConstant(16777219)), (3, Instruction::IntNeg(2)),
        (4, Instruction::IntBinary(IntegerArithmetic::Sub, 1, 2)), (5, Instruction::IntCompare(Comparison::Ge, 1, 2)),
        (6, Instruction::Select(5, 4, 3)), (6, Instruction::Select(5, 3, 3)), (7, Instruction::ToF32(4))] {
        let mut changed = plan.clone(); changed.values[index].instruction = instruction; changed.verify().unwrap(); mutations.push(changed);
    }
    for changed in &mutations {
        let changed_descriptor = module::descriptor(changed).unwrap();
        assert_eq!(&descriptor[..module::HEADER_BYTES], &changed_descriptor[..module::HEADER_BYTES]); assert_ne!(descriptor, changed_descriptor);
    }
    let legacy = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "ExplicitLegacyState".into(), has_input: false,
        values: vec![Located { instruction: Instruction::State(0), span: Span::default() }],
        state_initial: vec![0x3f800000], state_types: vec![], parameter_initial: vec![], writes: vec![(0, 0)], output: 0 });
    let mut explicit = legacy.clone(); explicit.state_types.push(ScalarType::F32);
    assert_eq!(module::identity(&legacy).unwrap(), module::identity(&explicit).unwrap()); assert_eq!(module::identity_version(&legacy), 1);
    for (label, artifact) in artifacts(&plan, "typed-state-descriptor") {
        drop(unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() });
        for changed in &mutations {
            let error = unsafe { Instance::load(&artifact.dll, changed, 48000.0) }.err().unwrap();
            assert!(error.contains("semantic Plan identity mismatch"), "{label}: {error}");
        }
    }
}

#[test]
fn frozen_mixed_state_stream_matches_every_raw_word_event_and_partition() {
    let plan = compile(include_str!("../docs/development/C008/held-out.aud"), None).unwrap();
    assert_eq!(plan.persistent_types().unwrap(), [ScalarType::I32, ScalarType::Bool, ScalarType::I32, ScalarType::F32]);
    assert_eq!(plan.state_initial, held_out::INITIAL_STATE); assert_eq!(plan.parameter_initial, held_out::INITIAL_PARAMETERS);
    assert_eq!(held_out::SOURCE_SHA256, "0032fa4aa20e8517503ab21c62e80dda7ee07641a5b7e93aea80c5496912fda5");
    assert_eq!(held_out::MANIFEST_SHA256, "036f3c5efbaa210d523b9fac1b48e1dbba9e7ebae16c0895476a62c73bae0b61");
    let input: Vec<_> = held_out::INPUT.into_iter().map(f32::from_bits).collect();
    let events: Vec<_> = held_out::EVENTS.into_iter().map(|(offset, parameter, word)| ParameterEvent { offset, parameter, value: f32::from_bits(word) }).collect();
    assert_eq!(held_out::OUTPUT[0], 0x3ebf0000); assert_eq!(held_out::STATES[0], [0x80000001, 0, 0x7efffffc, 0x3e7e0000]);
    for fault in [0xbe000000, 0xbdfc0000, 0x3e9ec000] { assert_ne!(held_out::OUTPUT[0], fault); }
    assert_eq!(float_word(16777223), 0x4b800004); assert_eq!(float_word(16777229), 0x4b800006);
    for mode in MODES {
        let mut reference = Evaluator::new(&plan);
        for frame in 0..input.len() {
            reference.parameters_mut()[0] = f32::from_bits(parameter_at(held_out::INITIAL_PARAMETERS[0], &events, frame));
            reference_tick(&mut reference, &plan, input[frame], held_out::OUTPUT[frame], &held_out::STATES[frame], mode);
        }
    }
    for variant in &mut variants(&plan, "frozen-mixed-state") { for mode in MODES {
        variant.instance.reprepare(48000.0, 127).unwrap(); let mut output = vec![0.0; input.len()];
        process(variant, &input, &mut output, &events, mode);
        assert_eq!(output_words(&output), held_out::OUTPUT, "{} whole", variant.name); assert_eq!(variant.instance.state(), &held_out::STATES[15]);
        assert_eq!(output_words(variant.instance.parameters()), held_out::FINAL_PARAMETERS);
        variant.instance.reprepare(48000.0, 127).unwrap(); let mut start = 0;
        for frames in held_out::PARTITIONS {
            let end = start + frames; let local = local_events(&events, start, end);
            process(variant, &input[start..end], &mut output[start..end], &local, mode);
            assert_eq!(variant.instance.state(), &held_out::STATES[end - 1], "{} boundary {end}", variant.name);
            assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_at(held_out::INITIAL_PARAMETERS[0], &events, end - 1));
            assert!(variant.instance.state()[1] <= 1); start = end;
        }
        assert_eq!(start, input.len()); assert_eq!(output_words(&output), held_out::OUTPUT, "{} partitioned", variant.name);
        variant.instance.reprepare(48000.0, 127).unwrap();
        for frame in 0..input.len() {
            let local = local_events(&events, frame, frame + 1);
            process(variant, &input[frame..frame + 1], &mut output[frame..frame + 1], &local, mode);
            assert_eq!(output[frame].to_bits(), held_out::OUTPUT[frame], "{} frame {frame}", variant.name);
            assert_eq!(variant.instance.state(), &held_out::STATES[frame], "{} state frame {frame}", variant.name);
            assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_at(held_out::INITIAL_PARAMETERS[0], &events, frame));
            assert!(variant.instance.state()[1] <= 1);
        }
    }}
}
