use musicalqcompiler::{completion_queries, plan::Plan, public::Layout, reference::Evaluator};

fn assert_refusal<T>(result: musicalqcompiler::Result<T>, topic: &str) {
    match result {
        Err(error) => {
            assert!(error.contains("input-free table-free"), "{topic}: {error}");
            println!("{topic}: {error}");
        }
        Ok(_) => panic!("{topic}: an input effect unexpectedly reached emission"),
    }
}

fn main() {
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let program = musicalqlang::compile(include_str!("mono_effect.aud"), None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    assert!(plan.has_input && plan.completion.is_some());
    assert!(plan.channels.is_none() && plan.tables.is_empty() && plan.delays.is_empty());
    let layout = Layout::new(&program, &plan).unwrap();
    let mut model = Evaluator::new(&plan);
    for (input, output, flags) in [(-1.0, -1.0f32, 1), (0.25, -0.75, 1), (0.75, 1.0, 3), (-0.125, 0.625, 1)] {
        let sample = model.tick(&plan, input, 48_000.0);
        assert_eq!(sample.to_bits(), output.to_bits());
        assert_eq!(model.state()[0].to_bits(), input.to_bits());
        assert_eq!(model.completion().words(), [flags, 1.0f32.to_bits(), 2.0f32.to_bits(), 0]);
        println!("{:08x} {:08x} {:08x?}", input.to_bits(), sample.to_bits(), model.completion().words());
    }
    assert_refusal(musicalqcompiler::emit_native_completion_legacy(&program), "Native ordinary");
    assert_refusal(musicalqcompiler::emit_native_completion_legacy_events(&program), "Native events");
    assert_refusal(musicalqcompiler::emit_llvm_completion_legacy(&program), "LLVM ordinary");
    assert_refusal(completion_queries::native(&plan, &layout), "standalone Native queries");
}
