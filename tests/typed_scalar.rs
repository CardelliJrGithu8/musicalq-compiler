use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance, ParameterEvent}, module, native,
    plan::{Arithmetic, BooleanOp, Comparison, Instruction, Located, Plan, ScalarType}, reference::Evaluator};
use musicalqlang::Span;
use std::{cmp::Ordering, path::{Path, PathBuf}};

#[path = "fixtures/typed_held_out_data.rs"]
#[allow(dead_code)]
mod held_out;

const WORDS: [u32; 24] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff,
    0x00800000, 0x80800000, 0x00800001, 0x80800001, 0x3f000000, 0xbf000000,
    0x3f800000, 0xbf800000, 0x7f7fffff, 0xff7fffff, 0x7f800000, 0xff800000,
    0x7fc00001, 0xffc00001, 0x7fa00001, 0xffa00001, 0x7f800001, 0xff800001];
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const COMPARISONS: [Comparison; 6] = [Comparison::Eq, Comparison::Ne, Comparison::Lt, Comparison::Le, Comparison::Gt, Comparison::Ge];

struct Variant { name: String, instance: Instance }

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C007"))
        .join("typed-scalar").join(name)
}

fn artifacts(plan: &Plan, name: &str) -> Vec<(String, artifact::Artifact)> {
    [(Backend::Native, 3), (Backend::NativeAllocated, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)]
        .into_iter().map(|(backend, opt)| {
            let label = format!("{}-o{opt}", backend.name());
            let artifact = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), opt).unwrap();
            (label, artifact)
        }).collect()
}

fn variants(plan: &Plan, name: &str) -> Vec<Variant> {
    let mut result = Vec::new();
    for (label, artifact) in artifacts(plan, name) {
        for mode in [ExecutionMode::Tick, ExecutionMode::Block] {
            let mut instance = unsafe { Instance::load_prepared(&artifact.dll, plan, 48000.0, 127).unwrap() };
            instance.set_execution_mode(mode);
            result.push(Variant { name: format!("{label}-{mode:?}"), instance });
        }
    }
    result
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

fn process(variant: &mut Variant, input: &[f32], output: &mut [f32], events: &[ParameterEvent], mode: u32) {
    let guard = CallerMode::install(mode);
    let result = variant.instance.process_events(input, output, events);
    let restored = mxcsr();
    drop(guard);
    assert_eq!(restored, mode, "{} caller MXCSR", variant.name);
    result.unwrap();
}

fn reference_tick(model: &mut Evaluator, plan: &Plan, input: f32, output_word: u32, state_words: &[u32], mode: u32) {
    let guard = CallerMode::install(mode);
    let output = model.tick(plan, input, 48000.0);
    let restored = mxcsr(); drop(guard);
    assert_eq!(restored, mode, "reference caller MXCSR");
    assert_eq!(output.to_bits(), output_word, "reference output");
    assert_eq!(model.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), state_words, "reference state");
}

fn push(values: &mut Vec<Located>, instruction: Instruction) -> usize {
    let index = values.len(); values.push(Located { instruction, span: Span::default() }); index
}

fn valid(plan: Plan) -> Plan { plan.verify().unwrap(); plan }
fn flag(value: bool) -> u32 { if value { 0x3f800000 } else { 0 } }
fn daz(word: u32) -> u32 { if word & 0x7f800000 == 0 { word & 0x80000000 } else { word } }

fn ordered_words(a: u32, b: u32) -> Option<Ordering> {
    let a = daz(a); let b = daz(b);
    let nan = |word: u32| word & 0x7f800000 == 0x7f800000 && word & 0x007fffff != 0;
    if nan(a) || nan(b) { return None; }
    if a & 0x7fffffff == 0 && b & 0x7fffffff == 0 { return Some(Ordering::Equal); }
    if (a ^ b) & 0x80000000 != 0 { return Some(if a & 0x80000000 != 0 { Ordering::Less } else { Ordering::Greater }); }
    Some(if a & 0x80000000 == 0 { a.cmp(&b) } else { b.cmp(&a) })
}

fn compare_words(op: Comparison, a: u32, b: u32) -> bool {
    let order = ordered_words(a, b);
    match op {
        Comparison::Eq => order == Some(Ordering::Equal), Comparison::Ne => order != Some(Ordering::Equal),
        Comparison::Lt => order == Some(Ordering::Less), Comparison::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        Comparison::Gt => order == Some(Ordering::Greater), Comparison::Ge => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
    }
}

#[test]
fn integer_word_oracle_has_daz_zero_nan_and_negative_order_witnesses() {
    assert_eq!(ordered_words(1, 0), Some(Ordering::Equal));
    assert_eq!(ordered_words(0x807fffff, 0), Some(Ordering::Equal));
    assert_eq!(ordered_words(0x80000000, 0), Some(Ordering::Equal));
    assert_eq!(ordered_words(0x80800000, 0x80000000), Some(Ordering::Less));
    assert_eq!(ordered_words(0xbf800000, 0xbf000000), Some(Ordering::Less));
    assert_eq!(ordered_words(0x7f800000, 0x7f7fffff), Some(Ordering::Greater));
    for nan in [0x7fc00001, 0xffc00001, 0x7f800001, 0xffa00001] {
        assert_eq!(ordered_words(nan, nan), None);
        for comparison in COMPARISONS { assert_eq!(compare_words(comparison, nan, nan), comparison == Comparison::Ne); }
    }
}

#[test]
fn six_comparisons_match_integer_oracle_for_the_complete_word_matrix() {
    let mut values = Vec::new();
    let a = push(&mut values, Instruction::Input); let b = push(&mut values, Instruction::Parameter(0));
    let yes = push(&mut values, Instruction::Constant(0x3f800000)); let no = push(&mut values, Instruction::Constant(0));
    let mut writes = Vec::new();
    for comparison in COMPARISONS {
        let condition = push(&mut values, Instruction::Compare(comparison, a, b));
        let result = push(&mut values, Instruction::Select(condition, yes, no));
        writes.push((writes.len(), result));
        let selected_word = push(&mut values, Instruction::Select(condition, a, b));
        writes.push((writes.len(), selected_word));
    }
    let output = writes.last().unwrap().1;
    let plan = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedComparisonMatrix".into(), has_input: true, values,
        state_types: Vec::new(), state_initial: vec![0x3e800000; 12], parameter_initial: vec![0], writes, output });
    let mut modules = variants(&plan, "comparison-matrix");
    let mut reference = Evaluator::new(&plan);
    for mode in MODES { for a in WORDS { for b in WORDS {
        let expected: Vec<_> = COMPARISONS.into_iter().flat_map(|op| {
            let condition = compare_words(op, a, b); [flag(condition), if condition { a } else { b }]
        }).collect();
        reference.parameters_mut()[0] = f32::from_bits(b);
        reference_tick(&mut reference, &plan, f32::from_bits(a), expected[11], &expected, mode);
        let input = [f32::from_bits(a); 7];
        for variant in &mut modules {
            variant.instance.parameters_mut()[0] = f32::from_bits(b);
            let before = variant.instance.state().to_vec();
            process(variant, &[], &mut [], &[], mode);
            assert_eq!(variant.instance.state(), before.as_slice());
            let mut start = 0;
            for frames in [1, 2, 4] {
                let mut output = vec![f32::from_bits(0xdeadbeef); frames];
                process(variant, &input[start..start + frames], &mut output, &[], mode);
                for value in output { assert_eq!(value.to_bits(), expected[11], "{} {a:08x} {b:08x}", variant.name); }
                assert_eq!(variant.instance.state(), expected.as_slice(), "{} {a:08x} {b:08x}", variant.name);
                start += frames;
            }
        }
    }}}
}

fn boolean_plan() -> Plan {
    let mut values = Vec::new();
    let input = push(&mut values, Instruction::Input);
    let parameter = push(&mut values, Instruction::Parameter(0));
    let true_payload = push(&mut values, Instruction::Parameter(1));
    let false_payload = push(&mut values, Instruction::Parameter(2));
    let zero = push(&mut values, Instruction::Constant(0)); let one = push(&mut values, Instruction::Constant(0x3f800000));
    let a = push(&mut values, Instruction::Compare(Comparison::Ne, input, zero));
    let b = push(&mut values, Instruction::Compare(Comparison::Ne, parameter, zero));
    let not_a = push(&mut values, Instruction::Not(a)); let not_b = push(&mut values, Instruction::Not(b));
    let yes = push(&mut values, Instruction::BoolConstant(true)); let no = push(&mut values, Instruction::BoolConstant(false));
    let and = push(&mut values, Instruction::Boolean(BooleanOp::And, a, b));
    let or = push(&mut values, Instruction::Boolean(BooleanOp::Or, a, b));
    let eq = push(&mut values, Instruction::Boolean(BooleanOp::Eq, a, b));
    let ne = push(&mut values, Instruction::Boolean(BooleanOp::Ne, a, b));
    let nested_a = push(&mut values, Instruction::Select(a, b, not_b));
    let nested_b = push(&mut values, Instruction::Select(b, not_a, a));
    let nested = push(&mut values, Instruction::Select(nested_a, not_a, nested_b));
    let mut booleans = vec![a, b, not_a, not_b, yes, no, and, or, eq, ne, nested_a, nested_b, nested];
    for instruction in [Instruction::Select(a, a, a), Instruction::Select(a, a, b), Instruction::Select(a, b, a), Instruction::Select(a, b, b),
        Instruction::Boolean(BooleanOp::And, a, a), Instruction::Boolean(BooleanOp::Or, a, a),
        Instruction::Boolean(BooleanOp::Eq, a, a), Instruction::Boolean(BooleanOp::Ne, a, a),
        Instruction::Boolean(BooleanOp::And, yes, a), Instruction::Boolean(BooleanOp::Eq, yes, a), Instruction::Boolean(BooleanOp::Or, no, b)] {
        booleans.push(push(&mut values, instruction));
    }
    let mut writes = Vec::new();
    for boolean in booleans { let selected = push(&mut values, Instruction::Select(boolean, one, zero)); writes.push((writes.len(), selected)); }
    let output = push(&mut values, Instruction::Select(nested, true_payload, false_payload));
    writes.push((writes.len(), output));
    valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedBooleanAliases".into(), has_input: true, state_types: Vec::new(), state_initial: vec![0; writes.len()],
        parameter_initial: vec![0, 0, 0], writes, output, values })
}

fn truth_flags(a: bool, b: bool) -> Vec<u32> {
    let nested_a = if a { b } else { !b };
    let nested_b = if b { !a } else { a };
    let nested = if nested_a { !a } else { nested_b };
    [a, b, !a, !b, true, false, a && b, a || b, a == b, a != b, nested_a, nested_b, nested,
        a, if a { a } else { b }, if a { b } else { a }, b, a, a, true, false, a, a, b]
        .into_iter().map(flag).collect()
}

#[test]
fn boolean_truth_nested_aliases_and_parameter_select_transport_are_exact() {
    let plan = boolean_plan();
    let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers && report.spill_stores > 0 && report.spill_reloads > 0);
    let mut modules = variants(&plan, "boolean-aliases");
    let mut reference = Evaluator::new(&plan);
    for mode in MODES { for a in [false, true] { for b in [false, true] { for index in 0..WORDS.len() {
        let true_word = WORDS[index]; let false_word = WORDS[(index + 7) % WORDS.len()];
        let mut expected = truth_flags(a, b);
        let output_word = if expected[12] != 0 { true_word } else { false_word };
        expected.push(output_word);
        let input = [f32::from_bits(flag(a)); 7];
        reference.parameters_mut().copy_from_slice(&[f32::from_bits(flag(b)), f32::from_bits(true_word), f32::from_bits(false_word)]);
        reference_tick(&mut reference, &plan, input[0], output_word, &expected, mode);
        for variant in &mut modules {
            variant.instance.parameters_mut().copy_from_slice(&[f32::from_bits(flag(b)), f32::from_bits(true_word), f32::from_bits(false_word)]);
            let before = variant.instance.state().to_vec();
            process(variant, &[], &mut [], &[], mode);
            assert_eq!(variant.instance.state(), before.as_slice());
            let mut start = 0;
            for frames in [1, 2, 4] {
                let mut output = vec![0.0; frames];
                process(variant, &input[start..start + frames], &mut output, &[], mode);
                for value in output { assert_eq!(value.to_bits(), output_word, "{} a={a} b={b}", variant.name); }
                assert_eq!(variant.instance.state(), expected.as_slice(), "{} a={a} b={b}", variant.name);
                start += frames;
            }
        }
    }}}}
}

#[test]
fn selected_literal_words_and_repeated_float_arms_survive_real_spills() {
    let mut values: Vec<_> = WORDS.into_iter().map(|word| Located { instruction: Instruction::Constant(word), span: Span::default() }).collect();
    let parameter = push(&mut values, Instruction::Parameter(0));
    let condition = push(&mut values, Instruction::Compare(Comparison::Ne, parameter, 0));
    let mut writes = Vec::new();
    for i in 0..WORDS.len() {
        let selected = push(&mut values, Instruction::Select(condition, i, (i + 1) % WORDS.len()));
        writes.push((writes.len(), selected));
    }
    for i in 0..WORDS.len() { let selected = push(&mut values, Instruction::Select(condition, i, i)); writes.push((writes.len(), selected)); }
    let output = writes[7].1;
    let plan = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedLiteralSelectPressure".into(), has_input: false, state_types: Vec::new(), state_initial: vec![0; writes.len()],
        parameter_initial: vec![0], writes, output, values });
    let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers && report.spill_stores > 0 && report.spill_reloads > 0);
    for variant in &mut variants(&plan, "literal-select-pressure") {
        let mut reference = Evaluator::new(&plan);
        for mode in MODES { for condition in [false, true] {
            variant.instance.parameters_mut()[0] = f32::from_bits(flag(condition));
            let expected: Vec<_> = (0..WORDS.len()).map(|i| WORDS[if condition { i } else { (i + 1) % WORDS.len() }])
                .chain(WORDS).collect();
            reference.parameters_mut()[0] = f32::from_bits(flag(condition));
            reference_tick(&mut reference, &plan, 0.0, expected[7], &expected, mode);
            let before = variant.instance.state().to_vec();
            process(variant, &[], &mut [], &[], mode);
            assert_eq!(variant.instance.state(), before.as_slice());
            for frames in [1, 7, 23, 96] {
                let mut output = vec![0.0; frames]; process(variant, &[], &mut output, &[], mode);
                for value in output { assert_eq!(value.to_bits(), expected[7], "{}", variant.name); }
                assert_eq!(variant.instance.state(), expected.as_slice(), "{}", variant.name);
            }
        }}
    }
}

#[test]
fn conditional_pressure_uses_old_state_and_commits_selected_words_simultaneously() {
    let mut values = Vec::new();
    let input = push(&mut values, Instruction::Input); let zero = push(&mut values, Instruction::Constant(0));
    let condition = push(&mut values, Instruction::Compare(Comparison::Gt, input, zero));
    let yes = push(&mut values, Instruction::BoolConstant(true)); let no = push(&mut values, Instruction::BoolConstant(false));
    let selected_condition = push(&mut values, Instruction::Select(condition, yes, no));
    let states: Vec<_> = (0..8).map(|slot| push(&mut values, Instruction::State(slot))).collect();
    let writes: Vec<_> = (0..8).map(|slot| (slot,
        push(&mut values, Instruction::Select(selected_condition, states[(slot + 1) % 8], states[(slot + 7) % 8])))).collect();
    let initial = vec![0x7f800001, 0x80000000, 1, 0x807fffff, 0x3f800000, 0xffa00001, 0x00800000, 0x7fc00001];
    let plan = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedStateRotation".into(), has_input: true, values, state_types: Vec::new(), state_initial: initial.clone(),
        parameter_initial: vec![], writes, output: states[0] });
    let report = native::allocation_report(&plan).unwrap();
    assert!(report.peak_live_values > report.value_registers && report.spill_stores > 0 && report.spill_reloads > 0);
    let words: Vec<_> = (0..127).map(|i| WORDS[(i * 7 + 12) % WORDS.len()]).collect();
    let input: Vec<_> = words.iter().map(|word| f32::from_bits(*word)).collect();
    let mut state = initial;
    let mut expected_output = Vec::new(); let mut expected_states = Vec::new();
    for word in words {
        expected_output.push(state[0]);
        let direction = if compare_words(Comparison::Gt, word, 0) { 1 } else { 7 };
        state = (0..8).map(|i| state[(i + direction) % 8]).collect(); expected_states.push(state.clone());
    }
    assert_ne!(expected_output[0], expected_states[0][0]);
    for variant in &mut variants(&plan, "selected-state-pressure") {
        for mode in MODES {
            let mut reference = Evaluator::new(&plan);
            for frame in 0..input.len() { reference_tick(&mut reference, &plan, input[frame], expected_output[frame], &expected_states[frame], mode); }
            variant.instance.reset(); let mut start = 0;
            for frames in [0, 1, 7, 23, 32, 64] {
                let end = start + frames; let mut output = vec![0.0; frames];
                let before = variant.instance.state().to_vec();
                process(variant, &input[start..end], &mut output, &[], mode);
                assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), expected_output[start..end], "{} frame {start}", variant.name);
                if frames == 0 { assert_eq!(variant.instance.state(), before.as_slice()); }
                else { assert_eq!(variant.instance.state(), expected_states[end - 1].as_slice(), "{} boundary {end}", variant.name); }
                start = end;
            }
            assert_eq!(start, 127);
        }
    }
}

#[test]
fn frontend_conditional_gate_matches_integer_events_and_partition_oracle() {
    let plan = compile(include_str!("../examples/conditional.aud"), None).unwrap();
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::Compare(..))));
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::Boolean(..))));
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::Select(..))));
    let words: Vec<_> = (0..127).map(|frame| WORDS[(frame * 11 + 2) % WORDS.len()]).collect();
    let input: Vec<_> = words.iter().map(|word| f32::from_bits(*word)).collect();
    let changes = [(0, 0x3e800000), (7, 0), (7, 0x3f000000), (31, 0x80000000), (63, 1), (95, 0x80800000), (126, 0x7fc00001)];
    let events: Vec<_> = changes.iter().map(|&(offset, word)| ParameterEvent { offset, parameter: 0, value: f32::from_bits(word) }).collect();
    let mut threshold = 0x3e800000; let mut held = 0;
    let mut output_words = Vec::new(); let mut state_words = Vec::new(); let mut parameter_words = Vec::new();
    for (frame, word) in words.into_iter().enumerate() {
        for &(offset, value) in &changes { if offset as usize == frame { threshold = value; } }
        let audible = compare_words(Comparison::Ge, word, threshold) || compare_words(Comparison::Le, word, threshold ^ 0x80000000);
        let moving = audible && !compare_words(Comparison::Eq, word, held);
        if moving { held = word; }
        output_words.push(if audible { held } else { 0 }); state_words.push(held); parameter_words.push(threshold);
    }
    for variant in &mut variants(&plan, "frontend-conditional") {
        for mode in MODES { for rate in [48000.0, 96000.0] {
            variant.instance.reprepare(rate, 127).unwrap();
            let mut output = [0.0; 127];
            process(variant, &input, &mut output, &events, mode);
            assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), output_words, "{} whole", variant.name);
            assert_eq!(variant.instance.state(), &[state_words[126]]);
            assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_words[126]);
            variant.instance.reprepare(rate, 127).unwrap(); let mut start = 0;
            for frames in [0, 1, 7, 23, 32, 64] {
                let end = start + frames;
                let local: Vec<_> = events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
                    .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect();
                let before = variant.instance.state().to_vec();
                process(variant, &input[start..end], &mut output[start..end], &local, mode);
                if frames == 0 { assert_eq!(variant.instance.state(), before.as_slice()); }
                else {
                    assert_eq!(variant.instance.state(), &[state_words[end - 1]], "{} boundary {end}", variant.name);
                    assert_eq!(variant.instance.parameters()[0].to_bits(), parameter_words[end - 1]);
                }
                start = end;
            }
            assert_eq!(start, 127);
            assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), output_words, "{} partitioned", variant.name);
        }}
    }
}

#[test]
fn verification_rejects_mixed_types_non_f32_outputs_and_invalid_sources() {
    let mut values = Vec::new();
    for instruction in [Instruction::Constant(0), Instruction::BoolConstant(true), Instruction::BoolConstant(false),
        Instruction::Select(1, 1, 2), Instruction::Select(3, 0, 0)] { push(&mut values, instruction); }
    let base = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedVerification".into(), has_input: false, values, state_types: Vec::new(), state_initial: vec![],
        parameter_initial: vec![], writes: vec![], output: 4 });
    assert_eq!(base.value_types().unwrap(), [ScalarType::F32, ScalarType::Bool, ScalarType::Bool, ScalarType::Bool, ScalarType::F32]);
    for instruction in [Instruction::Neg(1), Instruction::Binary(Arithmetic::Add, 1, 1), Instruction::Compare(Comparison::Lt, 1, 2),
        Instruction::Not(0), Instruction::Boolean(BooleanOp::And, 1, 0), Instruction::Select(0, 0, 0),
        Instruction::Select(1, 0, 2), Instruction::Not(5), Instruction::Select(usize::MAX, 0, 0)] {
        let mut invalid = base.clone(); push(&mut invalid.values, instruction);
        assert!(invalid.verify().is_err(), "invalid typed operand accepted");
    }
    let mut output = base.clone(); output.output = 1; assert!(output.verify().is_err());
    let mut commit = base; commit.state_initial.push(0); commit.writes.push((0, 1)); assert!(commit.verify().is_err());
    for source in [
        "processor Bad { output y: f32; process { y = to_f32(1 / 2); } }",
        "processor Bad { output y: f32; process { y = to_f32(true); } }",
        "processor Bad { state n: i32 = 1; output y: f32; process { y = 0.0; n <- 1.0; } }",
        "processor Bad { param flag: bool = true; output y: f32; process { y = select(flag, 1.0, 0.0); } }",
        "processor Bad { input x: f32; output y: f32; process { y = select(x, 1.0, 0.0); } }",
        "processor Bad { input x: f32; output y: f32; process { y = select(x > 0.0, true, 0.0); } }",
    ] { assert!(compile(source, None).is_err(), "unsupported/invalid typed source accepted: {source}"); }
}

#[test]
fn exact_typed_descriptor_rejects_same_shape_semantic_mutations() {
    let instructions = [Instruction::Constant(0), Instruction::Constant(0x3f800000), Instruction::Input, Instruction::Parameter(0),
        Instruction::Compare(Comparison::Lt, 2, 3), Instruction::BoolConstant(true), Instruction::BoolConstant(false),
        Instruction::Boolean(BooleanOp::And, 4, 5), Instruction::Not(4), Instruction::Select(7, 2, 3),
        Instruction::Select(4, 5, 6), Instruction::Select(10, 9, 1)];
    let mut values = Vec::new(); for instruction in instructions { push(&mut values, instruction); }
    let plan = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedDescriptor".into(), has_input: true, values, state_types: Vec::new(), state_initial: vec![0],
        parameter_initial: vec![0x3e800000], writes: vec![(0, 9)], output: 11 });
    let descriptor = module::descriptor(&plan).unwrap();
    assert_eq!(u32::from_le_bytes(descriptor[8..12].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(descriptor[48..52].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(descriptor[module::HEADER_BYTES..module::HEADER_BYTES + 4].try_into().unwrap()), 2);
    assert_eq!(module::identity(&plan).unwrap().len(), 7 * 4 + plan.values.len() * 16 + 2 * 4 + 8);
    let legacy = valid(Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "LegacyIdentity".into(), has_input: false,
        values: vec![Located { instruction: Instruction::Constant(0x3f800000), span: Span::default() }],
        state_types: Vec::new(), state_initial: vec![], parameter_initial: vec![], writes: vec![], output: 0 });
    let legacy_words = [1u32, 0, 1, 0, 0, 0, 0, 0, 0x3f800000, 0];
    assert_eq!(module::identity(&legacy).unwrap(), legacy_words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
    let mut mutations = Vec::new();
    for (index, instruction) in [(4, Instruction::Compare(Comparison::Ge, 2, 3)), (9, Instruction::Select(8, 2, 3)),
        (9, Instruction::Select(7, 3, 3)), (9, Instruction::Select(7, 2, 2)), (5, Instruction::BoolConstant(false)),
        (7, Instruction::Boolean(BooleanOp::Or, 4, 5)), (8, Instruction::Not(5)), (10, Instruction::Select(4, 6, 5))] {
        let mut changed = plan.clone(); changed.values[index].instruction = instruction; changed.verify().unwrap();
        let changed_descriptor = module::descriptor(&changed).unwrap();
        assert_eq!(&descriptor[..module::HEADER_BYTES], &changed_descriptor[..module::HEADER_BYTES]);
        assert_ne!(descriptor, changed_descriptor); mutations.push(changed);
    }
    for (label, artifact) in artifacts(&plan, "typed-descriptor") {
        let matching = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() }; drop(matching);
        for changed in &mutations {
            let error = unsafe { Instance::load(&artifact.dll, changed, 48000.0) }.err().unwrap();
            assert!(error.contains("semantic Plan identity mismatch"), "{label}: {error}");
        }
    }
}

fn held_out_parameter(frame: usize) -> u32 {
    let mut parameter = held_out::INITIAL_PARAMETERS[0];
    for (offset, _, word) in held_out::EVENTS { if offset as usize <= frame { parameter = word; } }
    parameter
}

#[test]
fn independently_frozen_typed_stream_matches_all_words_states_events_and_partitions() {
    let plan = compile(include_str!("../docs/development/C007/held-out.aud"), None).unwrap();
    assert_eq!(plan.state_initial, held_out::INITIAL_STATE); assert_eq!(plan.parameter_initial, held_out::INITIAL_PARAMETERS);
    let input: Vec<_> = held_out::INPUT.into_iter().map(f32::from_bits).collect();
    let events: Vec<_> = held_out::EVENTS.into_iter().map(|(offset, parameter, word)| ParameterEvent { offset, parameter, value: f32::from_bits(word) }).collect();
    assert_eq!(held_out::OUTPUT[0], 0x3ed00000); assert_eq!(held_out::STATES[0], [0x3ec00000, 0x3e800000]);
    assert_ne!(held_out::OUTPUT[0], 0x3eb00000); assert_ne!(held_out::STATES[0][1], 0x3e400000);
    for mode in MODES {
        let mut reference = Evaluator::new(&plan);
        for frame in 0..input.len() {
            for event in &events { if event.offset as usize == frame { reference.parameters_mut()[event.parameter as usize] = event.value; } }
            reference_tick(&mut reference, &plan, input[frame], held_out::OUTPUT[frame], &held_out::STATES[frame], mode);
        }
    }
    for variant in &mut variants(&plan, "held-out-typed") {
        for mode in MODES {
            variant.instance.reprepare(48000.0, 127).unwrap();
            let mut output = vec![0.0; input.len()];
            process(variant, &input, &mut output, &events, mode);
            assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out::OUTPUT, "{} whole", variant.name);
            assert_eq!(variant.instance.state(), &held_out::STATES[input.len() - 1]);
            assert_eq!(variant.instance.parameters().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out::FINAL_PARAMETERS);
            variant.instance.reprepare(48000.0, 127).unwrap(); let mut start = 0;
            for frames in held_out::PARTITIONS {
                let end = start + frames;
                let local: Vec<_> = events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
                    .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect();
                process(variant, &input[start..end], &mut output[start..end], &local, mode);
                assert_eq!(variant.instance.state(), &held_out::STATES[end - 1], "{} boundary {end}", variant.name);
                assert_eq!(variant.instance.parameters()[0].to_bits(), held_out_parameter(end - 1));
                start = end;
            }
            assert_eq!(start, input.len());
            assert_eq!(output.iter().map(|value| value.to_bits()).collect::<Vec<_>>(), held_out::OUTPUT, "{} partitioned", variant.name);
            variant.instance.reprepare(48000.0, 127).unwrap();
            for frame in 0..input.len() {
                let local: Vec<_> = events.iter().filter(|event| event.offset as usize == frame)
                    .map(|event| ParameterEvent { offset: 0, ..*event }).collect();
                process(variant, &input[frame..frame + 1], &mut output[frame..frame + 1], &local, mode);
                assert_eq!(output[frame].to_bits(), held_out::OUTPUT[frame], "{} frame {frame}", variant.name);
                assert_eq!(variant.instance.state(), &held_out::STATES[frame], "{} state frame {frame}", variant.name);
                assert_eq!(variant.instance.parameters()[0].to_bits(), held_out_parameter(frame));
            }
        }
    }
}
