use musicalqcompiler::{
    artifact::{self, Backend},
    compile_file, module,
    plan::{DelayPolicy, Instruction, Plan, ScalarType},
    reference::Evaluator,
    specialize::fold_static_choices,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn compile(root: &Path, name: &str) -> Plan {
    let source = root.join(name);
    compile_file(
        &fs::read_to_string(&source).unwrap(),
        None,
        &source,
        Some(root),
        DelayPolicy::Fixed,
    )
    .unwrap_or_else(|error| panic!("{}: {error}", source.display()))
}

#[test]
fn rooted_source_matches_literal_specialization() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let original = compile(
        &root.join("docs/development/C319/fixtures"),
        "held_input.aud",
    );
    let result = fold_static_choices(&original).unwrap();
    let specialized = result.plan;
    assert!(!result.folded_values.is_empty(), "{}", original.dump());
    assert_eq!(
        original.state_types,
        [ScalarType::I32, ScalarType::Bool, ScalarType::F32]
    );
    assert_eq!(original.state_initial, [0, 0, 0x8000_0000]);
    assert_eq!(
        original.value_types().unwrap(),
        specialized.value_types().unwrap()
    );
    assert_eq!(original.writes, specialized.writes);
    assert!(matches!(
        specialized.values[specialized.output].instruction,
        Instruction::Select(..)
    ));
    assert_ne!(
        module::descriptor(&original).unwrap(),
        module::descriptor(&specialized).unwrap()
    );
    println!("C319 folded {:?}", result.folded_values);

    for plan in [&original, &specialized] {
        let mut evaluator = Evaluator::new(plan);
        for (input, threshold, pcm, count, flip) in [
            (0.0, 2.0, 0x8000_0000, 0x8000_0000, 1),
            (3.0, 2.0, 0x4040_0000, 0x8000_0001, 0),
            (-1.0, 2.0, 0x4040_0000, 0x8000_0000, 1),
            (1.0, 0.0, 0x3f80_0000, 0x8000_0001, 0),
        ] {
            evaluator.parameters_mut()[0] = threshold;
            assert_eq!(evaluator.tick(plan, input, 48_000.0).to_bits(), pcm);
            assert_eq!(
                evaluator
                    .state()
                    .iter()
                    .map(|value| value.to_bits())
                    .collect::<Vec<_>>(),
                [count, flip, pcm]
            );
        }
    }

    for name in ["gain.aud", "conditional.aud"] {
        let plan = compile(&root.join("examples"), name);
        let unchanged = fold_static_choices(&plan).unwrap();
        assert!(unchanged.folded_values.is_empty(), "{name}");
        assert_eq!(unchanged.plan.dump(), plan.dump());
        assert_eq!(
            module::descriptor(&unchanged.plan).unwrap(),
            module::descriptor(&plan).unwrap()
        );
        println!("C319 no-op {name}");
    }

    let pulse = compile(&root.join("examples"), "integer_pulse.aud");
    let folded_pulse = fold_static_choices(&pulse).unwrap();
    assert!(!folded_pulse.folded_values.is_empty());
    assert!(folded_pulse.folded_values.iter().all(|&id| matches!(
        folded_pulse.plan.values[id].instruction,
        Instruction::IntConstant(-1)
    )));
    for plan in [&pulse, &folded_pulse.plan] {
        let mut evaluator = Evaluator::new(plan);
        for frame in 0..66 {
            let output = if frame / 32 % 2 == 0 {
                0x3e80_0000
            } else {
                0xbe80_0000
            };
            let state = [
                ((frame + 1) % 32) as u32,
                u32::from((frame + 1) / 32 % 2 == 0),
            ];
            assert_eq!(evaluator.tick(plan, 0.0, 48_000.0).to_bits(), output);
            assert_eq!(
                evaluator
                    .state()
                    .iter()
                    .map(|value| value.to_bits())
                    .collect::<Vec<_>>(),
                state
            );
        }
    }
    println!("C319 integer-pulse-folded {:?}", folded_pulse.folded_values);

    let Some(out) = std::env::var_os("MUSICALQ_C319_OUT").map(PathBuf::from) else {
        return;
    };
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    for (backend_name, backend, opt) in [
        ("native", Backend::Native, 3),
        ("llvm-o3", Backend::Llvm, 3),
    ] {
        for (name, plan) in [("baseline", &original), ("specialized", &specialized)] {
            let artifact =
                artifact::build_exact(plan, backend, &out.join(backend_name).join(name), opt)
                    .unwrap();
            assert_eq!(artifact.plan.dump(), plan.dump());
            assert_eq!(
                fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap(),
                module::descriptor(plan).unwrap()
            );
        }
    }
}
