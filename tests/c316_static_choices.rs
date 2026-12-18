use musicalqcompiler::{
    artifact::{self, Backend}, module,
    plan::{BooleanOp, Comparison, Instruction, IntegerArithmetic, Located, PairOp, Plan, ScalarType, UnaryOp},
    reference::Evaluator, specialize::fold_static_choices,
};
use musicalqlang::Span;
use std::{fs, path::PathBuf};

const MINUS_ZERO: u32 = 0x8000_0000;
const NAN_PAYLOAD: u32 = 0x7fc1_2345;

pub(crate) fn fixture(newer_operators: bool) -> Plan {
    use Instruction::*;
    let mut values = vec![
        IntConstant(i32::MAX), IntConstant(1), IntBinary(IntegerArithmetic::Add, 0, 1), IntNeg(2),
        IntCompare(Comparison::Lt, 3, 1), BoolConstant(false), Not(5), Boolean(BooleanOp::And, 4, 6),
        Constant(MINUS_ZERO), Constant(NAN_PAYLOAD), Select(7, 8, 9), Select(5, 8, 9),
        Input, Parameter(0), Compare(Comparison::Gt, 12, 13), Select(14, 10, 11),
        State(0), IntBinary(IntegerArithmetic::Add, 16, 1), State(1), Boolean(BooleanOp::Eq, 18, 5),
        Select(19, 2, 17), ToF32(20), Select(7, 12, 9),
    ];
    let output = if newer_operators {
        values.extend([IntConstant(-1), Pair(PairOp::Shl, 1, 23), Pair(PairOp::Sar, 2, 23), Pair(PairOp::Shr, 2, 23),
            Unary(UnaryOp::IntAbs, 2), Unary(UnaryOp::IntNot, 23), IntCompare(Comparison::Eq, 24, 2),
            Boolean(BooleanOp::And, 29, 7), Select(30, 15, 8)]);
        31
    } else { 15 };
    Plan {
        name: "static_choices".into(), has_input: true,
        values: values.into_iter().enumerate().map(|(i, instruction)| Located { instruction, span: Span { start: 2 * i, end: 2 * i + 1 } }).collect(),
        state_initial: vec![0, 0, 0, 0], state_types: vec![ScalarType::I32, ScalarType::Bool, ScalarType::F32, ScalarType::F32],
        parameter_initial: vec![2.0f32.to_bits()], tables: Vec::new(), completion: None, delays: Vec::new(), channels: None,
        writes: vec![(0, 20), (1, 19), (2, 21), (3, 22)], output,
    }
}

#[test]
fn literal_specialization_preserves_typed_runtime_choices_and_build_identity() {
    use Instruction::*;
    let original = fixture(true);
    let original_dump = original.dump();
    let folded = fold_static_choices(&original).unwrap();
    let specialized = &folded.plan;
    assert_eq!(folded.folded_values, [2, 3, 4, 6, 7, 10, 11, 24, 25, 26, 27, 28, 29, 30]);
    assert!(matches!(specialized.values[2].instruction, IntConstant(i32::MIN)));
    assert!(matches!(specialized.values[10].instruction, Constant(MINUS_ZERO)));
    assert!(matches!(specialized.values[11].instruction, Constant(NAN_PAYLOAD)));
    assert!(matches!(specialized.values[24].instruction, IntConstant(i32::MIN)));
    assert!(matches!(specialized.values[25].instruction, IntConstant(-1)));
    assert!(matches!(specialized.values[26].instruction, IntConstant(1)));
    assert!(matches!(specialized.values[27].instruction, IntConstant(i32::MIN)));
    assert!(matches!(specialized.values[28].instruction, IntConstant(0)));
    assert!(matches!(specialized.values[30].instruction, BoolConstant(true)));
    assert!(matches!(specialized.values[31].instruction, Select(30, 15, 8)));
    assert!(matches!(specialized.values[15].instruction, Select(14, 10, 11)));
    assert!(matches!(specialized.values[20].instruction, Select(19, 2, 17)));
    assert!(matches!(specialized.values[21].instruction, ToF32(20)));
    assert!(matches!(specialized.values[22].instruction, Select(7, 12, 9)));
    assert_eq!(original.dump(), original_dump);
    assert_eq!(original.value_types().unwrap(), specialized.value_types().unwrap());
    assert_eq!(original.writes, specialized.writes);
    assert_eq!(original.output, specialized.output);
    assert_eq!(original.context_words(), specialized.context_words());
    assert_eq!(original.values.iter().map(|value| value.span).collect::<Vec<_>>(),
               specialized.values.iter().map(|value| value.span).collect::<Vec<_>>());
    let again = fold_static_choices(specialized).unwrap();
    assert!(again.folded_values.is_empty());
    assert_eq!(again.plan.dump(), specialized.dump());

    let mut a = Evaluator::new(&original);
    let mut b = Evaluator::new(specialized);
    for (sample, param, expected_output, expected_count, expected_toggle) in [
        (3.0, 2.0, MINUS_ZERO, i32::MIN, 1), (3.0, 4.0, NAN_PAYLOAD, i32::MIN + 1, 0),
        (-1.0, 2.0, NAN_PAYLOAD, i32::MIN, 1), (1.0, 0.0, MINUS_ZERO, i32::MIN + 1, 0),
    ] {
        a.parameters_mut()[0] = param;
        b.parameters_mut()[0] = param;
        assert_eq!(a.tick(&original, sample, 48000.0).to_bits(), expected_output);
        assert_eq!(b.tick(specialized, sample, 48000.0).to_bits(), expected_output);
        let state = [expected_count as u32, expected_toggle, (expected_count as f32).to_bits(), sample.to_bits()];
        assert_eq!(a.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), state);
        assert_eq!(b.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), state);
    }

    let baseline = module::descriptor(&original).unwrap();
    let candidate = module::descriptor(specialized).unwrap();
    assert_ne!(baseline, candidate);
    let mut invalid = original.clone();
    invalid.values[2].instruction = IntNeg(2);
    assert!(fold_static_choices(&invalid).unwrap_err().contains("value 2"));
    let Some(out) = std::env::var_os("MUSICALQ_C316_OUT").map(PathBuf::from) else { return; };
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    let common = fixture(false);
    let common_specialized = fold_static_choices(&common).unwrap().plan;
    let build = |plan: &Plan, backend, opt, directory: PathBuf| {
        let artifact = artifact::build_exact(plan, backend, &directory, opt).unwrap();
        assert_eq!(artifact.plan.dump(), plan.dump());
        assert_eq!(fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap(), module::descriptor(plan).unwrap());
    };
    for (name, backend, opt) in [("native", Backend::Native, 3), ("llvm-o0", Backend::Llvm, 0), ("llvm-o3", Backend::Llvm, 3)] {
        for (version, plan) in [("baseline", &common), ("specialized", &common_specialized)] {
            build(plan, backend, opt, out.join(name).join(version));
        }
    }
    let refused = out.join("newer-native-baseline");
    let error = artifact::build_exact(&original, Backend::Native, &refused, 3).err().unwrap();
    assert!(error.contains("i32 bit operators are emitted only by"), "{error}");
    assert!(!refused.exists());
    build(&original, Backend::Llvm, 0, out.join("newer-llvm-baseline"));
    build(specialized, Backend::Native, 3, out.join("newer-native-specialized"));
}
