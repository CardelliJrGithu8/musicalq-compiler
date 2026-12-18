mod c120_child_delay_composition {
    use super::{integer_ops_are_unchanged, render, trace, words};
    use musicalqcompiler::{module, plan::{Instruction, Plan, MAX_VALUES}, public::Layout, reference::Evaluator};
    use musicalqlang::ir::{Node, Op, Program, Rate, Type, Value};

    const CELL: &str = "processor Cell { input x: f32; delay memory: f32[2]; output y: f32; process { y = tap(memory, 1 + 0); memory <- x; } }";
    const INPUT: [f32; 5] = [1.0, -2.0, 3.0, -4.0, 5.0];

    fn lowered(text: &str) -> (Program, Plan) {
        let program = musicalqlang::compile(text, Some("Parent")).unwrap();
        program.verify().unwrap();
        let before = program.dump();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(program.dump(), before);
        integer_ops_are_unchanged(&program, &plan);
        (program, plan)
    }

    #[test]
    fn sibling_nested_and_mixed_banks_have_literal_old_state_traces() {
        let text = format!("{CELL} processor Parent {{ input x: f32; node left: Cell; node right: Cell; output y: f32; process {{ y = left(x) + right(x * 2.0); }} }}");
        let (program, plan) = lowered(&text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(), ["Parent.left", "Parent.right"]);
        assert_eq!(program.delays.iter().map(|delay| delay.name.as_str()).collect::<Vec<_>>(), ["Parent.left.memory", "Parent.right.memory"]);
        assert_eq!(plan.state_initial, [0; 4]);
        let taps: Vec<_> = program.nodes.iter().enumerate().filter_map(|(id, node)| match node.op {
            Op::Tap(..) => Some(match plan.values[id].instruction { Instruction::State(slot) => slot, _ => panic!("tap is not a bank read") }),
            _ => None,
        }).collect();
        assert_eq!(taps, [0, 2]);
        trace(&plan, &INPUT, &[0.0, 3.0, -6.0, 9.0, -12.0],
            &[&[1.0, 0.0, 2.0, 0.0], &[-2.0, 1.0, -4.0, 2.0], &[3.0, -2.0, 6.0, -4.0],
                &[-4.0, 3.0, -8.0, 6.0], &[5.0, -4.0, 10.0, -8.0]]);

        let text = "processor One { input x: f32; delay memory: f32[1]; output y: f32; process { y = tap(memory, 1); memory <- x; } }
            processor Chain { input x: f32; node first: One; node second: One; output y: f32; process { y = second(first(x)); } }
            processor Parent { input x: f32; node chain: Chain; output y: f32; process { y = chain(x); } }";
        let (program, plan) = lowered(text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(), ["Parent.chain.first", "Parent.chain.second"]);
        trace(&plan, &INPUT, &[0.0, 0.0, 1.0, -2.0, 3.0],
            &[&[1.0, 0.0], &[-2.0, 1.0], &[3.0, -2.0], &[-4.0, 3.0], &[5.0, -4.0]]);

        let text = "processor Cell { input x: f32; delay memory: f32[2]; output y: f32; process { let one = 65536 * 65536 + 1; y = tap(memory, one) + tap(memory, 2); memory <- x; } }
            processor Parent { input x: f32; state held: f32 = 0.25; delay root: f32[1]; node child: Cell; output y: f32; process { y = held + tap(root, 1) + child(x); held <- x; root <- x * 2.0; } }";
        let (program, plan) = lowered(text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(), ["Parent", "Parent.child"]);
        assert_eq!(plan.state_initial, [0.25f32.to_bits(), 0, 0, 0]);
        trace(&plan, &INPUT, &[0.25, 4.0, -7.0, 10.0, -13.0],
            &[&[1.0, 2.0, 1.0, 0.0], &[-2.0, -4.0, -2.0, 1.0], &[3.0, 6.0, 3.0, -2.0],
                &[-4.0, -8.0, -4.0, 3.0], &[5.0, 10.0, 5.0, -4.0]]);
    }

    #[test]
    fn far_literal_and_write_only_child_histories_remain_distinct() {
        let text = "processor Cell { input x: f32; delay memory: f32[8]; output y: f32; process { y = tap(memory, (1 + 1) * (6 - 2)); memory <- x; } }
            processor Parent { input x: f32; node child: Cell; output y: f32; process { y = child(x); } }";
        let (_, plan) = lowered(text);
        let input = [1.0, -2.0, 3.0, -4.0, 5.0, -6.0, 7.0, -8.0, 9.0, -10.0, 11.0, -12.0];
        let (output, state) = render(&plan, &input);
        assert_eq!(output, words(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, -2.0, 3.0, -4.0]));
        assert_eq!(state, words(&[-12.0, 11.0, -10.0, 9.0, -8.0, 7.0, -6.0, 5.0]));

        let text = "processor Cell { input x: f32; delay memory: f32[2]; output y: f32; process { y = x; memory <- x; } }
            processor Parent { input x: f32; node child: Cell; output y: f32; process { y = child(x); } }";
        let (_, plan) = lowered(text);
        trace(&plan, &INPUT, &INPUT,
            &[&[1.0, 0.0], &[-2.0, 1.0], &[3.0, -2.0], &[-4.0, 3.0], &[5.0, -4.0]]);
    }

    #[test]
    fn eager_select_advances_both_unselected_and_constant_arm_banks() {
        for (condition, output) in [
            ("x > 0.0", vec![0.0, 2.0, -2.0, 6.0, -4.0]),
            ("true", vec![0.0, 1.0, -2.0, 3.0, -4.0]),
            ("false", vec![0.0, 2.0, -4.0, 6.0, -8.0]),
        ] {
            let text = format!("{CELL} processor Parent {{ input x: f32; node a: Cell; node b: Cell; output y: f32; process {{ y = select({condition}, a(x), b(x * 2.0)); }} }}");
            let (program, plan) = lowered(&text);
            assert_eq!(program.delays.len(), 2);
            trace(&plan, &INPUT, &output,
                &[&[1.0, 0.0, 2.0, 0.0], &[-2.0, 1.0, -4.0, 2.0], &[3.0, -2.0, 6.0, -4.0],
                    &[-4.0, 3.0, -8.0, 6.0], &[5.0, -4.0, 10.0, -8.0]]);
        }
    }

    #[test]
    fn unused_declarations_and_actual_expansion_order_define_banks() {
        let text = format!("{CELL} processor Parent {{ input x: f32; node unused: Cell; node used: Cell; output y: f32; process {{ y = used(x); }} }}");
        let (program, plan) = lowered(&text);
        assert_eq!(program.delays.len(), 1);
        assert_eq!(program.delays[0].owner, "Parent.used");
        assert_eq!(plan.state_initial.len(), 2);

        let cells = "processor Short { input x: f32; delay memory: f32[1]; output y: f32; process { y = tap(memory, 1); memory <- x; } }
            processor Long { input x: f32; delay memory: f32[3]; output y: f32; process { y = tap(memory, 3); memory <- x; } }";
        let text = format!("{cells} processor Parent {{ input x: f32; node a: Short; node b: Long; output y: f32; process {{ y = b(x * 2.0) + a(x); }} }}");
        let (program, plan) = lowered(&text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(), ["Parent.b", "Parent.a"]);
        assert_eq!(program.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [3, 1]);
        trace(&plan, &INPUT, &[0.0, 1.0, -2.0, 5.0, -8.0],
            &[&[2.0, 0.0, 0.0, 1.0], &[-4.0, 2.0, 0.0, -2.0], &[6.0, -4.0, 2.0, 3.0],
                &[-8.0, 6.0, -4.0, -4.0], &[10.0, -8.0, 6.0, 5.0]]);

        let text = format!("{cells} processor Parent {{ input x: f32; node a: Short; node b: Long; output y: f32; process {{ y = b(a(x)); }} }}");
        let (program, plan) = lowered(&text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(), ["Parent.a", "Parent.b"]);
        trace(&plan, &INPUT, &[0.0, 0.0, 0.0, 0.0, 1.0],
            &[&[1.0, 0.0, 0.0, 0.0], &[-2.0, 1.0, 0.0, 0.0], &[3.0, -2.0, 1.0, 0.0],
                &[-4.0, 3.0, -2.0, 1.0], &[5.0, -4.0, 3.0, -2.0]]);

        let text = "processor One { input x: f32; delay memory: f32[1]; output y: f32; process { y = tap(memory, 1); memory <- x; } }
            processor Chain { input x: f32; node first: One; node second: One; output y: f32; process { y = second(first(x)); } }
            processor Parent { input x: f32; node left: Chain; node right: Chain; output y: f32; process { y = left(x) + right(x * 2.0); } }";
        let (program, plan) = lowered(text);
        assert_eq!(program.delays.iter().map(|delay| delay.owner.as_str()).collect::<Vec<_>>(),
            ["Parent.left.first", "Parent.left.second", "Parent.right.first", "Parent.right.second"]);
        trace(&plan, &INPUT, &[0.0, 0.0, 3.0, -6.0, 9.0],
            &[&[1.0, 0.0, 2.0, 0.0], &[-2.0, 1.0, -4.0, 2.0], &[3.0, -2.0, 6.0, -4.0],
                &[-4.0, 3.0, -8.0, 6.0], &[5.0, -4.0, 10.0, -8.0]]);
    }

    #[test]
    fn fresh_model_restores_all_child_initial_words_after_a_warm_prefix() {
        let text = format!("{CELL} processor Parent {{ input x: f32; state held: f32 = 0.25; node child: Cell; output y: f32; process {{ y = held + child(x); held <- x; }} }}");
        let (_, plan) = lowered(&text);
        let mut warmed = Evaluator::new(&plan);
        for sample in INPUT { warmed.tick(&plan, sample, 48000.0); }
        assert_ne!(words(warmed.state()), plan.state_initial);
        let fresh = Evaluator::new(&plan);
        assert_eq!(words(fresh.state()), [0.25f32.to_bits(), 0, 0]);
        trace(&plan, &INPUT, &[0.25, 2.0, -4.0, 6.0, -8.0],
            &[&[1.0, 1.0, 0.0], &[-2.0, -2.0, 1.0], &[3.0, 3.0, -2.0], &[-4.0, -4.0, 3.0], &[5.0, 5.0, -4.0]]);
    }

    #[test]
    fn child_banks_share_the_existing_global_word_and_value_limits() {
        let cell = "processor Cell { input x: f32; delay memory: f32[512]; output y: f32; process { y = tap(memory, 512); memory <- x; } }";
        let text = format!("{cell} processor Parent {{ input x: f32; node left: Cell; node right: Cell; output y: f32; process {{ y = left(x) + right(x); }} }}");
        let (_, plan) = lowered(&text);
        assert_eq!(plan.state_initial.len(), 1024);
        let text = format!("{cell} processor Parent {{ input x: f32; state held: f32 = 0.0; node left: Cell; node right: Cell; output y: f32; process {{ y = left(x) + right(x) + held; held <- x; }} }}");
        let program = musicalqlang::compile(&text, Some("Parent")).unwrap();
        program.verify().unwrap();
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));

        let text = format!("{CELL} processor Parent {{ input x: f32; node child: Cell; output y: f32; process {{ y = child(x); }} }}");
        let mut program = musicalqlang::compile(&text, Some("Parent")).unwrap();
        while program.nodes.len() < MAX_VALUES {
            program.nodes.push(Node { op: Op::Constant(Value::F32(0.0)), ty: Type::F32, rate: Rate::Constant,
                span: musicalqlang::Span::default(), owner: None });
        }
        program.verify().unwrap();
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }

    #[test]
    fn inconsistent_direct_ir_owners_and_delay_writes_are_rejected() {
        let text = format!("{CELL} processor Parent {{ input x: f32; node child: Cell; output y: f32; process {{ y = child(x); }} }}");
        let original = musicalqlang::compile(&text, Some("Parent")).unwrap();
        let tap = original.nodes.iter().position(|node| matches!(node.op, Op::Tap(..))).unwrap();
        let mut wrong_read = original.clone();
        wrong_read.nodes[tap].owner = Some("Parent.other".into());
        let mut wrong_write = original.clone();
        wrong_write.delay_writes[0].owner = "Parent.other".into();
        let mut missing = original.clone(); missing.delay_writes.clear();
        let mut duplicate = original.clone(); duplicate.delay_writes.push(duplicate.delay_writes[0].clone());
        for program in [wrong_read, wrong_write, missing, duplicate] {
            assert!(program.verify().is_err());
            assert!(Plan::lower(&program).is_err());
        }

        let mut relabeled = original.clone();
        relabeled.delays[0].owner = "ExplicitFlatIR".into();
        relabeled.delays[0].name = "ExplicitFlatIR.memory".into();
        relabeled.nodes[tap].owner = Some("ExplicitFlatIR".into());
        relabeled.delay_writes[0].owner = "ExplicitFlatIR".into();
        relabeled.verify().unwrap();
        let (_, expected) = lowered(&text);
        let actual = Plan::lower(&relabeled).unwrap();
        assert_eq!(module::identity(&actual).unwrap(), module::identity(&expected).unwrap());
    }

    #[test]
    fn dynamic_float_public_and_completion_profiles_remain_closed() {
        for distance in ["1.0", "select(true, 1, 1)", "distance", "distance - distance + 1"] {
            let text = format!("processor Cell {{ input x: f32; state distance: i32 = 1; delay memory: f32[2]; output y: f32; process {{ y = tap(memory, {distance}); distance <- distance; memory <- x; }} }} processor Parent {{ input x: f32; node child: Cell; output y: f32; process {{ y = child(x); }} }}");
            let program = musicalqlang::compile(&text, Some("Parent")).unwrap();
            program.verify().unwrap();
            let diagnostic = Plan::lower_diagnostic(&program, "child.aud").unwrap_err();
            let tap = program.nodes.iter().find(|node| matches!(node.op, Op::Tap(..))).unwrap();
            assert_eq!(diagnostic.code, "MQC-L0001");
            assert_eq!(diagnostic.primary, Some(tap.span));
            assert_eq!(diagnostic.related[0].span, program.delays[0].span);
            assert_eq!(diagnostic.related[0].message, "delay 'Parent.child.memory' declared here");
        }
        let text = format!("{CELL} processor Parent {{ input x: f32; node child: Cell; output y: f32; process {{ y = child(x); }} }}");
        let (program, plan) = lowered(&text);
        for result in [Layout::new(&program, &plan), Layout::new_compact(&program, &plan), Layout::new_ssa(&program, &plan)] {
            assert_eq!(result.unwrap_err(), "public delay storage layout is unsupported; use the internal mq ABI");
        }
        let text = format!("{CELL} processor Parent {{ input x: f32; state quiet: bool = false; param on_id: f32 = 1.0; param off_id: f32 = 2.0; node child: Cell; output y: f32; process {{ y = child(x); quiet <- true; completion quiet,on_id,off_id using on_id,off_id; }} }}");
        let program = musicalqlang::compile(&text, Some("Parent")).unwrap();
        program.verify().unwrap();
        assert!(program.completion.is_some());
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }

    #[test]
    fn declared_and_omitted_voice_delay_membership_both_remain_refused() {
        let root_only = "processor Voice { note n: f32 = 0.5; output y: f32; process { y = n; } }
            processor Parent { delay root: f32[1]; voices group: Voice[1]; output y: f32; process { y = tap(root, 1) + group(); root <- 1.0; } }";
        let (_, plan) = lowered(root_only);
        trace(&plan, &[0.0, 0.0, 0.0], &[0.5, 1.5, 1.5], &[&[1.0], &[1.0], &[1.0]]);
        for text in [
            "processor Voice { note n: f32 = 0.0; delay memory: f32[2]; output y: f32; process { y = tap(memory, 1); memory <- n; } } processor Parent { voices group: Voice[2]; output y: f32; process { y = group(); } }",
            "processor Cell { input x: f32; delay memory: f32[2]; output y: f32; process { y = tap(memory, 1); memory <- x; } } processor Voice { note n: f32 = 0.0; node child: Cell; output y: f32; process { y = child(n); } } processor Parent { voices group: Voice[2]; output y: f32; process { y = group(); } }",
        ] {
            let program = musicalqlang::compile(text, Some("Parent")).unwrap();
            program.verify().unwrap();
            assert!(Plan::lower(&program).unwrap_err().contains("delay state is unsupported"));
            let mut omitted = program.clone();
            for group in &mut omitted.voices { for voice in &mut group.voices { voice.delays.clear(); } }
            omitted.verify().unwrap();
            assert!(Plan::lower(&omitted).is_err());
        }
    }

    #[test]
    fn frontend_once_per_tick_and_conditional_delay_rules_do_not_change() {
        let text = format!("{CELL} processor Parent {{ input x: f32; node child: Cell; output y: f32; process {{ y = child(x) + child(x); }} }}");
        assert!(musicalqlang::compile(&text, Some("Parent")).unwrap_err().to_string().contains("called more than once in one tick"));
        let text = format!("{CELL} processor Parent {{ input x: f32; state held: f32 = 0.0; node child: Cell; output y: f32; process {{ when every(2) {{ held <- child(x); }} y = held; }} }}");
        assert!(musicalqlang::compile(&text, Some("Parent")).unwrap_err().to_string().contains("cannot run inside a when block"));
    }

    #[test]
    fn root_delay_plan_and_descriptor_keep_the_retained_default_bytes() {
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/development/C117/fixtures/native_fixed_delay_expression.aud"));
        let program = musicalqlang::compile(source, Some("FixedDelay")).unwrap();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(plan.dump(), include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/checkpoint-C117-01/native-01/native.plan")));
        assert_eq!(module::descriptor(&plan).unwrap(), include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/artifacts/checkpoint-C117-01/native-01/native.descriptor.bin")));
    }
}
