#[path = "support/c153_boundary.rs"]
mod boundary;

use musicalqcompiler::{compact, lanes::{self, Place}, llvm, module,
    plan::{Arithmetic, Instruction, Plan, MAX_VALUES}, public, reference::Evaluator};
use musicalqlang::ir::{Op, MAX_NODES};

fn word(bytes: &[u8], offset: usize) -> u32 { u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) }

#[test]
fn language_and_plan_frontiers_preserve_last_index_outputs_and_deferred_uses() {
    assert_eq!((MAX_VALUES, MAX_NODES), (65_536, 65_536));
    for count in [65_535, 65_536] {
        let program = boundary::committed_program(count).unwrap();
        assert_eq!(program.nodes.len(), count);
        assert_eq!((program.outputs[0].node, program.writes[0].value), (count - 1, count - 1));
        program.verify().unwrap();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!((plan.values.len(), plan.output), (count, count - 1));
        assert_eq!(plan.writes, [(0, count - 1)]);
        assert!(matches!(plan.values[count - 1].instruction, Instruction::Binary(Arithmetic::Add, a, 1) if a == count - 2));
        plan.verify().unwrap();
    }
}

#[test]
fn oversized_and_cyclic_high_id_programs_and_plans_are_refused_before_emission() {
    let error = musicalqlang::compile(&boundary::source(65_537), None).unwrap_err();
    assert!(error.message.contains("expanded graph exceeds 65536 operations"), "{}", error.message);
    let (_, valid, plan) = boundary::fixture(boundary::FRONTIER).unwrap();
    let last = valid.nodes.len() - 1;
    let mut oversized = valid.clone();
    oversized.nodes.push(valid.nodes[last].clone());
    assert!(oversized.verify().unwrap_err().message.contains("resource bound"));
    assert!(Plan::lower(&oversized).unwrap_err().contains("65537"));
    let mut oversized_plan = plan.clone();
    oversized_plan.values.push(plan.values[last].clone());
    assert_eq!(oversized_plan.verify().unwrap_err(), "invalid plan value/output bound");
    assert!(module::descriptor(&oversized_plan).is_err());
    for (definition, dependency) in [(last, last), (last - 1, last)] {
        let mut bad = valid.clone();
        bad.nodes[definition].op = Op::Binary("+".into(), dependency, 1);
        assert!(bad.verify().unwrap_err().message.contains("forward dependency"));
        assert!(Plan::lower(&bad).is_err());
        let mut bad_plan = plan.clone();
        bad_plan.values[definition].instruction = Instruction::Binary(Arithmetic::Add, dependency, 1);
        let reason = format!("invalid plan dependency/storage/type at value {definition}");
        assert_eq!(bad_plan.verify().unwrap_err(), reason);
        assert_eq!(module::descriptor(&bad_plan).unwrap_err(), reason);
        assert_eq!(llvm::emit(&bad_plan).unwrap_err(), reason);
        assert!(lanes::plan(&bad_plan, lanes::Options::ALL).is_err());
    }
}

#[test]
fn descriptor_compact_and_static_consumers_retain_32_bit_value_identity() {
    let program = boundary::committed_program(boundary::FRONTIER).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let (count, last) = (65_536usize, 65_535usize);
    let descriptor = module::descriptor(&plan).unwrap();
    let start = module::HEADER_BYTES;
    assert_eq!(word(&descriptor, 4) as usize, descriptor.len());
    assert_eq!(word(&descriptor, start), 1);
    assert_eq!(word(&descriptor, start + 8), 65_536);
    assert_eq!(word(&descriptor, start + 24), 65_535);
    let operation = start + 28 + last * 12;
    assert_eq!([word(&descriptor, operation), word(&descriptor, operation + 4),
        word(&descriptor, operation + 8)], [6, 65_534, 1]);
    let commit = start + 28 + count * 12 + 8;
    assert_eq!((word(&descriptor, commit), word(&descriptor, commit + 4)), (0, 65_535));
    let compact = compact::Context::new(&plan).unwrap();
    assert_eq!((compact.offsets.len(), compact.last_uses.len(), compact.scratch_words), (count, count, 3));
    assert_eq!((compact.last_uses[1], compact.last_uses[last - 1], compact.last_uses[last]), (last, last, count));
    assert_eq!((compact.offsets[1], compact.offsets[last - 1], compact.offsets[last]), (8, 12, 4));
    assert!(compact.offsets.iter().all(|offset| [4, 8, 12].contains(offset)));
    assert_eq!((compact.saved_mode_offset(&plan), compact.mode_offset(&plan), compact.context_words(&plan)), (16, 20, 6));
    assert_eq!(compact.descriptor, descriptor);
    let layout = public::Layout::new_ssa(&program, &plan).unwrap();
    let emitted = public::emit_llvm_with_options(&plan, &layout, public::LlvmOptions::default()).unwrap();
    assert!(emitted.contains("define i32 @aud_process("));
    assert!(emitted.contains("%v65535 = call float @llvm.experimental.constrained.fadd.f32(float %v65534, float %v1,"));
    assert!(emitted.contains("store volatile float %v65535"));
    let lanes = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert_eq!((lanes.types.len(), lanes.place.len(), lanes.live.len(), lanes.vectors), (count, count, count, 0));
    assert!(lanes.live.iter().all(|live| *live));
    assert!(lanes.place.iter().all(|place| *place == Place::Scalar));
}

#[test]
fn finite_frontier_reference_matches_literal_dyadic_words() {
    let (_, _, plan) = boundary::fixture(boundary::FRONTIER).unwrap();
    for (step, expected) in boundary::ORACLES {
        let mut evaluator = Evaluator::new(&plan);
        evaluator.parameters_mut()[0] = f32::from_bits(step);
        let actual: Vec<u32> = boundary::INPUT_WORDS.iter().map(|word|
            evaluator.tick(&plan, f32::from_bits(*word), 48000.0).to_bits()).collect();
        assert_eq!(actual, expected);
        assert!(actual.iter().all(|word| f32::from_bits(*word).is_finite()));
    }
}
