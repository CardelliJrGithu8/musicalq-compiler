use musicalqcompiler::{compile, llvm, module, plan::{DelayPolicy, Instruction, IntegerArithmetic, Plan, ScalarType, MAX_VALUES}, public::Layout, reference::Evaluator};
use musicalqlang::ir::{Node, Op, Program, Rate, Type, Value};

fn source(capacity: usize, tap: &str) -> String {
    format!("processor History {{ input x: f32; delay history: f32[{capacity}]; output y: f32; process {{ y = tap(history, {tap}); history <- x; }} }}")
}

fn words(values: &[f32]) -> Vec<u32> {
    values.iter().map(|value| value.to_bits()).collect()
}

fn render(plan: &Plan, input: &[f32]) -> (Vec<u32>, Vec<u32>) {
    let mut evaluator = Evaluator::new(plan);
    let output = input.iter().map(|sample| evaluator.tick(plan, *sample, 48000.0).to_bits()).collect();
    (output, words(evaluator.state()))
}

fn trace(plan: &Plan, input: &[f32], expected_output: &[f32], expected_states: &[&[f32]]) {
    assert_eq!(input.len(), expected_output.len());
    assert_eq!(input.len(), expected_states.len());
    let mut evaluator = Evaluator::new(plan);
    assert_eq!(words(evaluator.state()), plan.state_initial);
    for (frame, ((sample, output), state)) in input.iter().zip(expected_output).zip(expected_states).enumerate() {
        assert_eq!(evaluator.tick(plan, *sample, 48000.0).to_bits(), output.to_bits(), "output frame {frame}");
        assert_eq!(words(evaluator.state()), words(state), "state frame {frame}");
    }
}

fn first_tap(program: &Program) -> (usize, usize) {
    program.nodes.iter().enumerate().find_map(|(id, node)| match &node.op {
        Op::Tap(_, index) => Some((id, *index)),
        _ => None,
    }).unwrap()
}

fn integer_ops_are_unchanged(program: &Program, plan: &Plan) {
    for (id, node) in program.nodes.iter().enumerate() {
        assert_eq!(plan.values[id].span, node.span);
        if node.ty != Type::I32 { continue; }
        match (&node.op, &plan.values[id].instruction) {
            (Op::Constant(Value::I32(value)), Instruction::IntConstant(actual)) => assert_eq!(actual, value),
            (Op::Unary(op, input), Instruction::IntNeg(actual)) if op == "-" => assert_eq!(actual, input),
            (Op::Binary(op, a, b), Instruction::IntBinary(kind, x, y)) if matches!(op.as_str(), "+" | "-" | "*") => {
                let expected = match op.as_str() {
                    "+" => IntegerArithmetic::Add,
                    "-" => IntegerArithmetic::Sub,
                    "*" => IntegerArithmetic::Mul,
                    _ => unreachable!(),
                };
                assert_eq!(*kind, expected);
                assert_eq!((*x, *y), (*a, *b));
            }
            (Op::Constant(Value::I32(_)) | Op::Unary(_, _) | Op::Binary(_, _, _), _) => panic!("integer operation changed at {id}"),
            _ => {},
        }
    }
}

fn append_i32(program: &mut Program, op: Op) -> usize {
    let id = program.nodes.len();
    program.nodes.push(Node { op, ty: Type::I32, rate: Rate::Constant, span: musicalqlang::Span::default(), owner: None });
    id
}

fn replaced_distance(capacity: usize, build: impl FnOnce(&mut Program) -> usize) -> Program {
    let mut program = musicalqlang::compile(&source(capacity, "1"), None).unwrap();
    let (tap, _) = first_tap(&program);
    assert_eq!(program.outputs[0].node, tap);
    assert_eq!(tap + 1, program.nodes.len());
    let mut node = program.nodes.pop().unwrap();
    let index = build(&mut program);
    node.op = Op::Tap(0, index);
    program.outputs[0].node = program.nodes.len();
    program.nodes.push(node);
    program.verify().unwrap();
    program
}

#[test]
fn fixed_taps_match_literal_history() {
    let input = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0];
    for (capacity, tap, output, state) in [
        (1, "1", vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0], vec![12.0]),
        (8, "1", vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0], vec![12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0]),
        (8, "8", vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0], vec![12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0]),
    ] {
        let program = musicalqlang::compile(&source(capacity, tap), None).unwrap();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(plan.output, program.outputs[0].node);
        assert_eq!(plan.state_initial, vec![0; capacity]);
        assert_eq!(plan.state_types, vec![ScalarType::F32; capacity]);
        assert_eq!(plan.values.len(), program.nodes.len() + capacity - 1);
        let (tap_value, _) = first_tap(&program);
        let distance: usize = tap.parse().unwrap();
        assert!(matches!(plan.values[tap_value].instruction, Instruction::State(slot) if slot == distance - 1));
        let mut expected_writes = vec![(0, program.delay_writes[0].value)];
        for age in 1..capacity {
            let copy = program.nodes.len() + age - 1;
            assert!(matches!(plan.values[copy].instruction, Instruction::State(slot) if slot == age - 1));
            assert_eq!(plan.values[copy].span, program.delays[0].span);
            expected_writes.push((age, copy));
        }
        assert_eq!(plan.writes, expected_writes);
        assert_eq!(render(&plan, &input), (words(&output), words(&state)));
    }
    for (capacity, expression, distance) in [
        (1, "1 + 0", 1), (1, "3 - 2", 1), (1, "1 * 1", 1), (1, "-(-1)", 1),
        (8, "2 * 4", 8), (8, "10 - 2", 8), (8, "-(-8)", 8), (8, "(1 + 1) * (6 - 2)", 8),
        (1, "((2147483647 + 1) + (2147483647 + 1)) + 1", 1),
        (1, "(2147483647 - (-2147483647)) + 3", 1),
        (1, "(65536 * 65536) + 1", 1),
        (1, "-(-2147483647 - 1) - 2147483647", 1),
    ] {
        let program = musicalqlang::compile(&source(capacity, expression), None).unwrap();
        program.verify().unwrap();
        let (tap, index) = first_tap(&program);
        assert_eq!(program.nodes[index].ty, Type::I32);
        assert_eq!(program.nodes[index].rate, Rate::Constant);
        assert!(matches!(&program.nodes[index].op, Op::Unary(_, _) | Op::Binary(_, _, _)));
        let original = program.dump();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(program.dump(), original);
        integer_ops_are_unchanged(&program, &plan);
        assert!(matches!(plan.values[tap].instruction, Instruction::State(slot) if slot == distance - 1));
        assert_eq!(plan.output, program.outputs[0].node);
        assert_eq!(plan.values.len(), program.nodes.len() + capacity - 1);
        assert_eq!(plan.state_initial, vec![0; capacity]);
        let expected = if distance == 1 { words(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0]) }
            else { words(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0]) };
        let state = if capacity == 1 { words(&[12.0]) } else { words(&[12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0]) };
        assert_eq!(render(&plan, &input), (expected, state), "{expression}");
    }
    let program = musicalqlang::compile("processor Shared { input x: f32; delay history: f32[4]; output y: f32; process { let half = 1 + 1; let distance = half + half; y = tap(history, distance) + tap(history, distance); history <- x; } }", None).unwrap();
    let taps: Vec<_> = program.nodes.iter().enumerate().filter_map(|(id, node)| match &node.op { Op::Tap(_, index) => Some((id, *index)), _ => None }).collect();
    assert_eq!(taps.len(), 2);
    assert_eq!(taps[0].1, taps[1].1);
    assert!(matches!(&program.nodes[taps[0].1].op, Op::Binary(op, a, b) if op == "+" && a == b));
    let plan = Plan::lower(&program).unwrap();
    integer_ops_are_unchanged(&program, &plan);
    assert!(taps.iter().all(|(id, _)| matches!(plan.values[*id].instruction, Instruction::State(3))));
    trace(&plan, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[0.0, 0.0, 0.0, 0.0, 2.0, 4.0],
        &[&[1.0, 0.0, 0.0, 0.0], &[2.0, 1.0, 0.0, 0.0], &[3.0, 2.0, 1.0, 0.0], &[4.0, 3.0, 2.0, 1.0], &[5.0, 4.0, 3.0, 2.0], &[6.0, 5.0, 4.0, 3.0]]);
}

#[test]
fn write_only_history_is_retained() {
    let plan = compile("processor WriteOnly { input x: f32; delay history: f32[8]; output y: f32; process { y = x; history <- x; } }", None).unwrap();
    let (output, state) = render(&plan, &[1.0, 2.0, 3.0]);
    assert_eq!(output, words(&[1.0, 2.0, 3.0]));
    assert_eq!(state, words(&[3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let program = musicalqlang::compile("processor WriteOnly { input x: f32; delay history: f32[2]; output y: f32; process { let unused = select(true, 1, 1); y = x; history <- x; } }", None).unwrap();
    assert!(program.nodes.iter().any(|node| matches!(node.op, Op::Select(_, _, _)) && node.ty == Type::I32));
    let plan = Plan::lower(&program).unwrap();
    trace(&plan, &[1.0, -2.0, 3.0], &[1.0, -2.0, 3.0], &[&[1.0, 0.0], &[-2.0, 1.0], &[3.0, -2.0]]);
}

#[test]
fn independent_histories_and_feedback_match_literals() {
    let plan = compile("processor Two { input x: f32; delay a: f32[1]; delay b: f32[2]; output y: f32; process { y = tap(a, 1) + tap(b, 2); a <- x; b <- x * 2.0; } }", None).unwrap();
    assert_eq!(render(&plan, &[1.0, 2.0, 3.0, 4.0]), (words(&[0.0, 1.0, 4.0, 7.0]), words(&[4.0, 8.0, 6.0])));
    let plan = compile("processor Feedback { input x: f32; delay history: f32[2]; output y: f32; process { let next = x + tap(history, 2) * 0.5; y = next; history <- next; } }", None).unwrap();
    assert_eq!(render(&plan, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]), (words(&[1.0, 0.0, 0.5, 0.0, 0.25, 0.0, 0.125, 0.0]), words(&[0.0, 0.125])));
    let plan = compile("processor Two { input x: f32; delay a: f32[1]; delay b: f32[2]; output y: f32; process { y = tap(a, -(-1)) + tap(b, 1 + 1); a <- x; b <- x * 2.0; } }", None).unwrap();
    trace(&plan, &[1.0, 2.0, 3.0, 4.0], &[0.0, 1.0, 4.0, 7.0], &[&[1.0, 2.0, 0.0], &[2.0, 4.0, 2.0], &[3.0, 6.0, 4.0], &[4.0, 8.0, 6.0]]);
    let plan = compile("processor Feedback { input x: f32; delay history: f32[2]; output y: f32; process { let next = x + tap(history, 3 - 1) * 0.5; y = next; history <- next; } }", None).unwrap();
    trace(&plan, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], &[1.0, 0.0, 0.5, 0.0, 0.25, 0.0, 0.125, 0.0],
        &[&[1.0, 0.0], &[0.0, 1.0], &[0.5, 0.0], &[0.0, 0.5], &[0.25, 0.0], &[0.0, 0.25], &[0.125, 0.0], &[0.0, 0.125]]);
}

#[test]
fn user_state_and_history_commit_old_values() {
    let plan = compile("processor Old { input x: f32; state held: f32 = 4.0; delay history: f32[2]; output y: f32; process { y = held + tap(history, 1); held <- x; history <- held; } }", None).unwrap();
    assert_eq!(plan.state_initial, words(&[4.0, 0.0, 0.0]));
    assert_eq!(render(&plan, &[1.0, 2.0, 3.0, 4.0]), (words(&[4.0, 5.0, 3.0, 5.0]), words(&[4.0, 3.0, 2.0])));
    let plan = compile("processor Old { input x: f32; state held: f32 = 4.0; delay history: f32[2]; output y: f32; process { y = held + tap(history, (6 * 3) - 17); held <- x; history <- held; } }", None).unwrap();
    assert_eq!(plan.state_initial, words(&[4.0, 0.0, 0.0]));
    trace(&plan, &[1.0, 2.0, 3.0, 4.0], &[4.0, 5.0, 3.0, 5.0], &[&[1.0, 4.0, 0.0], &[2.0, 1.0, 4.0], &[3.0, 2.0, 1.0], &[4.0, 3.0, 2.0]]);
}

#[test]
fn delay_copies_preserve_signed_zero() {
    for distance in ["1", "-(0 - 1)"] {
        let plan = compile(&source(1, distance), None).unwrap();
        let (output, state) = render(&plan, &[f32::from_bits(0x8000_0000), 1.0, 0.0, -1.0]);
        assert_eq!(output, vec![0, 0x8000_0000, 0x3f80_0000, 0]);
        assert_eq!(state, vec![0xbf80_0000]);
        trace(&plan, &[f32::from_bits(0x8000_0000), 1.0, 0.0, -1.0], &[0.0, f32::from_bits(0x8000_0000), 1.0, 0.0],
            &[&[f32::from_bits(0x8000_0000)], &[1.0], &[0.0], &[-1.0]]);
    }
}

#[test]
fn fresh_evaluator_clears_history_and_restores_defaults() {
    for distance in ["1", "1 * 1"] {
        let text = format!("processor Fresh {{ param level: f32 = 0.5; delay history: f32[1]; output y: f32; process {{ y = tap(history, {distance}); history <- level; }} }}");
        let plan = compile(&text, None).unwrap();
        let mut first = Evaluator::new(&plan);
        assert_eq!(first.tick(&plan, 0.0, 48000.0).to_bits(), 0);
        first.parameters_mut()[0] = 0.75;
        assert_eq!(first.tick(&plan, 0.0, 48000.0).to_bits(), 0x3f00_0000);
        assert_eq!(words(first.state()), vec![0x3f40_0000]);
        let mut fresh = Evaluator::new(&plan);
        assert_eq!(words(fresh.state()), vec![0]);
        assert_eq!(words(fresh.parameters_mut()), vec![0x3f00_0000]);
        assert_eq!(fresh.tick(&plan, 0.0, 48000.0).to_bits(), 0);
        assert_eq!(words(fresh.state()), vec![0x3f00_0000]);
    }
}

#[test]
fn exact_expansion_bounds_precede_expanded_storage() {
    assert_eq!(compile(&source(1024, "1"), None).unwrap().state_initial.len(), 1024);
    assert!(compile(&source(1025, "1"), None).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    let mut program = musicalqlang::compile(&source(2, "1"), None).unwrap();
    let input = program.nodes.iter().find(|node| matches!(node.op, Op::Input(_))).unwrap().clone();
    program.nodes.resize(MAX_VALUES - 1, input.clone());
    program.verify().unwrap();
    assert_eq!(Plan::lower(&program).unwrap().values.len(), MAX_VALUES);
    program.nodes.push(input);
    program.verify().unwrap();
    assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    for policy in [DelayPolicy::Ring, DelayPolicy::RingAlways] {
        let rings = Plan::lower_with_delays(&program, policy).unwrap();
        assert_eq!((rings.values.len(), rings.delays.len(), rings.delays[0].capacity), (MAX_VALUES, 1, 2));
        rings.verify().unwrap();
    }
    let source = "processor Total { input x: f32; state held: f32 = 0.0; delay a: f32[512]; delay b: f32[512]; output y: f32; process { y = x; held <- x; a <- x; b <- x; } }";
    assert!(compile(source, None).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    let mut deep = replaced_distance(1, |program| {
        let one = append_i32(program, Op::Constant(Value::I32(1)));
        let zero = append_i32(program, Op::Constant(Value::I32(0)));
        let mut value = one;
        while program.nodes.len() < MAX_VALUES - 1 {
            value = append_i32(program, Op::Binary("+".into(), value, zero));
        }
        value
    });
    assert_eq!(deep.nodes.len(), MAX_VALUES);
    assert!(deep.nodes.iter().filter(|node| matches!(node.op, Op::Binary(_, _, _))).count() > MAX_VALUES - 8);
    let plan = Plan::lower(&deep).unwrap();
    assert_eq!(plan.values.len(), MAX_VALUES);
    assert_eq!(plan.state_initial, vec![0]);
    assert!(matches!(plan.values[plan.output].instruction, Instruction::State(0)));
    integer_ops_are_unchanged(&deep, &plan);
    assert_eq!(render(&plan, &[1.0, 2.0]), (words(&[0.0, 1.0]), words(&[2.0])));
    deep.delays[0].capacity = 2;
    deep.verify().unwrap();
    assert!(Plan::lower(&deep).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    for policy in [DelayPolicy::Ring, DelayPolicy::RingAlways] {
        let rings = Plan::lower_with_delays(&deep, policy).unwrap();
        assert_eq!((rings.values.len(), rings.delays.len(), rings.delays[0].capacity), (MAX_VALUES, 1, 2));
        assert_eq!(render(&rings, &[1.0, 2.0]).0, words(&[0.0, 1.0]));
    }
    deep.delays[0].capacity = 1;
    append_i32(&mut deep, Op::Constant(Value::I32(1)));
    assert_eq!(deep.nodes.len(), MAX_VALUES + 1);
    assert!(deep.verify().unwrap_err().to_string().contains("IR declared resource bound exceeded"));
    assert!(Plan::lower(&deep).unwrap_err().contains("invalid compiler Program value/output bound"));
    let valid = musicalqlang::compile(&self::source(2, "1 + 0"), None).unwrap();
    let (_, index) = first_tap(&valid);
    for malformed in ["forward", "type", "rate"] {
        let mut invalid = valid.clone();
        let expected = if malformed == "forward" {
            invalid.nodes[index].op = Op::Binary("+".into(), index, index);
            "IR forward dependency or zero-delay cycle"
        } else {
            if malformed == "type" { invalid.nodes[index].ty = Type::F32; }
            else { invalid.nodes[index].rate = Rate::Sample; }
            "IR type/rate annotation mismatch"
        };
        assert!(invalid.verify().unwrap_err().to_string().contains(expected));
        assert!(Plan::lower(&invalid).unwrap_err().contains(expected));
    }
}

#[test]
fn dynamic_float_and_out_of_range_taps_remain_refused() {
    for text in [source(2, "1.0"), source(2, "1.0 + 0.0"), source(2, "to_f32(1 + 0)"), source(2, "select(true, 1, 1)"),
        "processor Dynamic { input x: f32; state distance: i32 = 1; delay history: f32[2]; output y: f32; process { y = tap(history, distance); distance <- distance; history <- x; } }".into(),
        "processor Dynamic { input x: f32; state distance: i32 = 1; delay history: f32[2]; output y: f32; process { y = tap(history, distance - distance + 1); distance <- distance; history <- x; } }".into(),
        "processor Parameter { input x: f32; param distance: f32 = 1.0; delay history: f32[2]; output y: f32; process { y = tap(history, distance); history <- x; } }".into(), source(2, "sample_rate")] {
        let program = musicalqlang::compile(&text, None).unwrap();
        program.verify().unwrap();
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }
    for expression in ["1 - 1", "1 - 2", "2 + 1", "65536 * 65536", "2147483647 + 1", "(-2147483647 - 1) - 1"] {
        assert!(musicalqlang::compile(&source(2, expression), None).unwrap_err().to_string().contains("constant tap delay"));
    }
    for distance in [0, -1, 3] {
        let program = replaced_distance(2, |program| append_i32(program, Op::Constant(Value::I32(distance))));
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }
    for (operation, left, right) in [("+", i32::MAX, 1), ("-", i32::MIN, 1), ("*", 65536, 65536)] {
        let program = replaced_distance(2, |program| {
            let a = append_i32(program, Op::Constant(Value::I32(left)));
            let b = append_i32(program, Op::Constant(Value::I32(right)));
            append_i32(program, Op::Binary(operation.into(), a, b))
        });
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }
    let program = replaced_distance(2, |program| {
        let value = append_i32(program, Op::Constant(Value::I32(i32::MIN)));
        append_i32(program, Op::Unary("-".into(), value))
    });
    assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
}

#[test]
fn public_legacy_accepts_root_delay_while_compact_and_ssa_refuse() {
    for distance in ["1", "1 + 0", "3 - 1"] {
        let program = musicalqlang::compile(&source(2, distance), None).unwrap();
        let plan = Plan::lower(&program).unwrap();
        let legacy = Layout::new(&program, &plan).unwrap();
        assert_eq!((legacy.state_bytes, legacy.parameter_offset), (24, 24));
        legacy.verify_program(&program, &plan).unwrap();
        for layout in [Layout::new_compact(&program, &plan), Layout::new_ssa(&program, &plan)] {
            assert_eq!(layout.unwrap_err(), "public delay storage layout is unsupported; use the internal mq ABI");
        }
    }
}

#[test]
fn completion_delay_compositions_remain_refused() {
    for distance in ["1", "1 + 0"] {
        let text = format!("processor Completed {{ state quiet: bool = false; param on_id: f32 = 1.0; param off_id: f32 = 2.0; delay history: f32[1]; output y: f32; process {{ y = tap(history, {distance}); quiet <- true; history <- 0.0; completion quiet,on_id,off_id using on_id,off_id; }} }}");
        let program = musicalqlang::compile(&text, None).unwrap();
        assert!(program.completion.is_some());
        assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    }
}

#[test]
fn non_delay_artifacts_keep_retained_default_bytes() {
    let plan = compile(include_str!("../examples/math_voice.aud"), Some("MathVoice")).unwrap();
    // Exact C104 predecessor bytes; origin bindings remain in the adjacent fixture provenance.
    assert_eq!(plan.dump(), include_str!("fixtures/c155_legacy_compile_inputs/c104_math_voice.plan"));
    let descriptor = module::descriptor(&plan).unwrap();
    assert_eq!(descriptor.as_slice(), include_bytes!("fixtures/c155_legacy_compile_inputs/c104_math_voice.descriptor.bin"));
    let text = llvm::emit(&plan).unwrap() + &module::llvm_query(&descriptor).unwrap();
    assert_eq!(text, include_str!("fixtures/c155_legacy_compile_inputs/c104_math_voice.ll"));
}

#[test]
fn mixed_tap_diagnostic_points_to_the_actual_unsupported_use() {
    for distance in ["1.0", "distance", "distance - distance + 1", "select(true, 1, 1)"] {
        let text = format!("processor Mixed {{ input x: f32; state distance: i32 = 1; delay first: f32[2]; delay second: f32[2]; output y: f32; process {{ y = tap(first, 1 + 0) + tap(second, {distance}); distance <- distance; first <- x; second <- x; }} }}");
        let program = musicalqlang::compile(&text, None).unwrap();
        let (first, index) = first_tap(&program);
        assert!(matches!(&program.nodes[index].op, Op::Binary(op, _, _) if op == "+"));
        let diagnostic = Plan::lower_diagnostic(&program, "mixed.aud").unwrap_err();
        let start = text.rfind("tap(").unwrap();
        assert!(program.nodes[first].span.start < start);
        assert_eq!(diagnostic.code, "MQC-L0001");
        assert_eq!(diagnostic.primary, Some(musicalqlang::Span { start, end: start + 3 }));
        assert_eq!(diagnostic.related.len(), 1);
        assert_eq!(diagnostic.related[0].span, program.delays[1].span);
        assert_eq!(diagnostic.related[0].message, "delay 'Mixed.second' declared here");
        assert_eq!(diagnostic.message, "unsupported compiler feature: delay lowering; no backend fallback");
        assert_eq!(Plan::lower(&program).unwrap_err(), diagnostic.message);
    }
    let text = "processor Mixed { input x: f32; delay first: f32[2]; delay second: f32[2]; output y: f32; process { y = tap(first, 1 + 0) + tap(second, 1 + 0); first <- x; second <- x; } }";
    let mut program = musicalqlang::compile(text, None).unwrap();
    let index = program.nodes.iter().filter_map(|node| match &node.op { Op::Tap(1, index) => Some(*index), _ => None }).next().unwrap();
    program.nodes[index].op = Op::Constant(Value::I32(0));
    program.verify().unwrap();
    let diagnostic = Plan::lower_diagnostic(&program, "mixed.aud").unwrap_err();
    let start = text.rfind("tap(").unwrap();
    assert_eq!(diagnostic.primary, Some(musicalqlang::Span { start, end: start + 3 }));
    assert_eq!(diagnostic.related[0].span, program.delays[1].span);
    assert_eq!(diagnostic.related[0].message, "delay 'Mixed.second' declared here");
}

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
        let error = musicalqlang::compile(&text, Some("Parent")).unwrap_err();
        assert_eq!(error.message, "node 'unused' must execute exactly once per tick");
        assert_eq!(&text[error.span.start..error.span.end], "unused");

        let unused_type = "processor Unused { input x: f32; delay history: f32[3]; output y: f32; process { y = tap(history, 3); history <- x; } }";
        let text = format!("{unused_type} {CELL} processor Parent {{ input x: f32; node used: Cell; output y: f32; process {{ y = used(x); }} }}");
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
    fn child_legacy_accepts_while_dynamic_float_compact_ssa_and_completion_remain_closed() {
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
        let legacy = Layout::new(&program, &plan).unwrap();
        assert_eq!((legacy.state_bytes, legacy.parameter_offset), (24, 24));
        legacy.verify_program(&program, &plan).unwrap();
        for result in [Layout::new_compact(&program, &plan), Layout::new_ssa(&program, &plan)] {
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
            "processor Cell { input x: f32; delay memory: f32[2]; output y: f32; process { y = tap(memory, 1); memory <- x; } } processor Voice { note n: f32 = 0.0; node child: Cell; output y: f32; process { y = child(n); } } processor Parent { delay root: f32[1]; voices group: Voice[2]; output y: f32; process { y = tap(root, 1) + group(); root <- 1.0; } }",
            "processor Voice { note n: f32 = 0.0; delay memory: f32[2]; output y: f32; process { y = n; memory <- n; } } processor Parent { delay root: f32[1]; voices group: Voice[2]; output y: f32; process { y = tap(root, 1) + group(); root <- 1.0; } }",
        ] {
            let program = musicalqlang::compile(text, Some("Parent")).unwrap();
            program.verify().unwrap();
            assert!(Plan::lower(&program).unwrap_err().contains("delay state is unsupported"));
            let delay = program.voices[0].voices[0].delays[0];
            let expected_span = program.nodes.iter().find_map(|node| match node.op {
                Op::Tap(index, _) if index == delay => Some(node.span),
                _ => None,
            }).unwrap_or_else(|| program.delay_writes.iter().find(|write| write.slot == delay).unwrap().span);
            let mut omitted = program.clone();
            for group in &mut omitted.voices { for voice in &mut group.voices { voice.delays.clear(); } }
            omitted.verify().unwrap();
            let diagnostic = Plan::lower_diagnostic(&omitted, "voice.aud").unwrap_err();
            assert_eq!(diagnostic.code, "MQC-L0001");
            assert_eq!(diagnostic.primary, Some(expected_span));
            assert_eq!(diagnostic.related[0].span, program.delays[delay].span);
            assert_eq!(diagnostic.related[0].message, format!("delay '{}' declared here", program.delays[delay].name));

            let mut orphan = omitted.clone();
            for group in &program.voices {
                for (index, voice) in group.voices.iter().enumerate() {
                    for &slot in &voice.delays {
                        let old_owner = orphan.delays[slot].owner.clone();
                        let owner = format!("{}[{}]{}", group.name, index + 99, old_owner.strip_prefix(voice.owner.as_str()).unwrap());
                        let local = orphan.delays[slot].name.strip_prefix(old_owner.as_str()).unwrap().to_owned();
                        orphan.delays[slot].owner = owner.clone();
                        orphan.delays[slot].name = format!("{owner}{local}");
                        for node in &mut orphan.nodes {
                            if matches!(node.op, Op::Tap(id, _) if id == slot) { node.owner = Some(owner.clone()); }
                        }
                        for write in &mut orphan.delay_writes {
                            if write.slot == slot { write.owner = owner.clone(); }
                        }
                    }
                }
            }
            orphan.verify().unwrap();
            let diagnostic = Plan::lower_diagnostic(&orphan, "orphan.aud").unwrap_err();
            assert_eq!(diagnostic.code, "MQC-L0001");
            assert_eq!(diagnostic.primary, Some(expected_span));
            assert_eq!(diagnostic.related[0].span, orphan.delays[delay].span);
            assert_eq!(diagnostic.related[0].message, format!("delay '{}' declared here", orphan.delays[delay].name));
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
        // Exact C117 predecessor Plan/descriptor; the original checkpoint is preserved.
        assert_eq!(plan.dump(), include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/c155_legacy_compile_inputs/c117_fixed_delay_expression.plan")));
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(descriptor.as_slice(), include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/c155_legacy_compile_inputs/c117_fixed_delay_expression.descriptor.bin")));
    }
}

mod c122_public_legacy_delay {
    use super::{source, words};
    use musicalqcompiler::{module, native_public, plan::{Instruction, Plan}, public::{self, Layout, Storage}, reference::Evaluator};
    use musicalqlang::ir::{Op, Program};

    const CHILD: &str = include_str!("../docs/development/C121/fixtures/child_fixed_delay_01.aud");

    fn child(held: &str) -> (Program, Plan) {
        let text = CHILD.replace("state held: f32 = 0.25;", &format!("state held: f32 = {held}; param gain: f32 = -0.0;"));
        let program = musicalqlang::compile(&text, Some("Parent")).unwrap();
        let plan = Plan::lower(&program).unwrap();
        (program, plan)
    }

    fn llvm_function<'a>(ir: &'a str, name: &str) -> &'a str {
        let start = ir.find(&format!("define i32 @{name}(")).unwrap();
        ir[start..].split("\n}\n").next().unwrap()
    }

    fn immediate_store(offset: u32, word: u32) -> Vec<u8> {
        let mut bytes = vec![0xc7, 0x81];
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&word.to_le_bytes());
        bytes
    }

    #[test]
    fn six_state_child_layout_places_parameters_after_all_histories() {
        let (program, plan) = child("0.25");
        assert_eq!(program.states.len(), 1);
        assert_eq!(program.delays.iter().map(|d| (d.owner.as_str(), d.capacity)).collect::<Vec<_>>(),
            [("Parent", 1), ("Parent.b.inner", 3), ("Parent.a", 1)]);
        assert_eq!(plan.state_initial, [0x3e800000, 0, 0, 0, 0, 0]);
        assert_eq!(plan.parameter_initial, [0x80000000]);
        let layout = Layout::new(&program, &plan).unwrap();
        assert_eq!((layout.state_bytes, layout.parameter_offset, layout.fingerprint >> 20), (44, 40, 11));
        assert_eq!(layout.storage, Storage::Legacy);
        assert!(layout.compact.is_none() && layout.completion_binding.is_none());
        layout.verify_program(&program, &plan).unwrap();
        let mut evaluator = Evaluator::new(&plan);
        evaluator.tick(&plan, -0.0, 48000.0);
        assert_eq!(words(evaluator.state()), [0x80000000, 0x80000000, 0x80000000, 0, 0, 0x80000000]);
        assert_eq!(words(Evaluator::new(&plan).state()), [0x3e800000, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn legacy_emitters_initialize_reset_and_copy_every_delay_word() {
        for held in ["0.25", "-0.0"] {
            let (program, plan) = child(held);
            let layout = Layout::new(&program, &plan).unwrap();
            let ir = public::emit_llvm(&plan, &layout).unwrap();
            let prepare = llvm_function(&ir, "aud_prepare");
            let reset = llvm_function(&ir, "aud_reset");
            let process = llvm_function(&ir, "aud_process");
            let native = native_public::encode(&plan, &layout).unwrap();
            let native_function = |name: &str| {
                let f = native.functions.iter().find(|f| f.name == name).unwrap();
                &native.bytes[f.start as usize..f.end as usize]
            };
            for (slot, word) in plan.state_initial.iter().enumerate() {
                let statement = format!("%s{slot} = getelementptr i32, ptr %state, i64 {}\n  store i32 {word}, ptr %s{slot}, align 4", 4 + slot);
                assert!(prepare.contains(&statement));
                assert!(reset.contains(&statement));
                let expected = immediate_store(16 + slot as u32 * 4, *word);
                assert!(native_function("aud_prepare").windows(expected.len()).any(|bytes| bytes == expected.as_slice()));
                assert!(native_function("aud_reset").windows(expected.len()).any(|bytes| bytes == expected.as_slice()));
                assert!(process.contains(&format!("%pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %old{slot} = load i32, ptr %pub{slot}, align 4", 4 + slot)));
                assert!(process.contains(&format!("%next{slot} = load i32, ptr %ctx{slot}, align 4\n  store i32 %next{slot}, ptr %pub{slot}, align 4")));
                assert!(native.assembly.contains(&format!("mov eax, dword ptr [rcx + {}]\n", 16 + slot * 4)));
                assert!(native.assembly.contains(&format!("mov dword ptr [r8 + {}], eax\n", 16 + slot * 4)));
            }
            assert!(prepare.contains("%p0 = getelementptr i32, ptr %state, i64 10\n  store i32 2147483648, ptr %p0, align 4"));
            let parameter = immediate_store(40, 0x80000000);
            assert!(native_function("aud_prepare").windows(parameter.len()).any(|bytes| bytes == parameter.as_slice()));
            assert!(!native_function("aud_reset").windows(parameter.len()).any(|bytes| bytes == parameter.as_slice()));
            assert!(!reset.contains("%p0") && !prepare.contains("%s6") && !process.contains("%pub6"));
            assert!(!native.assembly.contains("mov dword ptr [r8 + 40], eax\n"));
            assert!(llvm_function(&ir, "aud_set_param").contains("%params = getelementptr i8, ptr %state, i64 40"));
            assert!(process.contains("%params = getelementptr i8, ptr %state, i64 40"));
            assert!(native.stack_bytes < public::MAX_STACK_BYTES);
        }
    }

    #[test]
    fn delay_layout_tags_distinguish_names_capacity_order_and_resolved_bases() {
        let (program, plan) = child("0.25");
        let original = Layout::new(&program, &plan).unwrap();
        let parameterized = CHILD.replace("state held: f32 = 0.25;", "state held: f32 = 0.25; param gain: f32 = -0.0;");
        let variants = [
            parameterized.replace("delay root:", "delay past:").replace("tap(root,", "tap(past,").replace("root <-", "past <-"),
            parameterized.replace("node a: Short;", "node z: Short;").replace("a(x)", "z(x)"),
            parameterized.replace("delay memory: f32[1];", "delay memory: f32[2];").replace("delay memory: f32[3];", "delay memory: f32[2];").replace("tap(memory, 3)", "tap(memory, 2)"),
            parameterized.replace("select(x > 0.0, b(x * 2.0), a(x))", "select(x > 0.0, a(x), b(x * 2.0))"),
            parameterized.replace("state held: f32 = 0.25; ", "").replace("y = held +", "y =").replace("held <- x;", "").replace("delay memory: f32[1];", "delay memory: f32[2];"),
        ];
        for (index, text) in variants.iter().enumerate() {
            let changed = musicalqlang::compile(text, Some("Parent")).unwrap();
            let changed_plan = Plan::lower(&changed).unwrap();
            let changed_layout = Layout::new(&changed, &changed_plan).unwrap();
            assert_eq!((changed_layout.state_bytes, changed_layout.parameter_offset), (44, 40));
            assert_ne!(changed_layout.fingerprint, original.fingerprint, "finite layout control {index}");
            assert!(original.verify_program(&changed, &changed_plan).is_err());
            if index == 3 {
                assert_eq!(changed.delays.iter().map(|d| d.owner.as_str()).collect::<Vec<_>>(), ["Parent", "Parent.a", "Parent.b.inner"]);
            }
            if index == 4 {
                assert_eq!(changed.states.len(), 0);
                let slots = changed.nodes.iter().enumerate().filter_map(|(i, n)| match n.op {
                    Op::Tap(..) => match changed_plan.values[i].instruction { Instruction::State(slot) => Some(slot), _ => unreachable!() },
                    _ => None,
                }).collect::<Vec<_>>();
                assert_eq!(slots, [0, 3, 4]);
            }
        }
    }

    #[test]
    fn program_join_rejects_semantic_mismatch_while_plan_only_layout_stays_generic() {
        let first = musicalqlang::compile(&source(2, "1"), None).unwrap();
        let second = musicalqlang::compile(&source(2, "2"), None).unwrap();
        let first_plan = Plan::lower(&first).unwrap();
        let second_plan = Plan::lower(&second).unwrap();
        assert_ne!(module::descriptor(&first_plan).unwrap(), module::descriptor(&second_plan).unwrap());
        let layout = Layout::new(&first, &first_plan).unwrap();
        assert!(Layout::new(&first, &second_plan).unwrap_err().contains("public Program and Plan differ"));
        assert!(layout.verify_program(&first, &second_plan).unwrap_err().contains("public Program and Plan differ"));
        layout.verify(&second_plan).unwrap();
        let literal = Layout { state_bytes: layout.state_bytes, fingerprint: layout.fingerprint,
            parameter_offset: layout.parameter_offset, frame_bytes: layout.frame_bytes,
            storage: Storage::Legacy, compact: None, completion_binding: None };
        literal.verify(&second_plan).unwrap();
        assert!(native_public::encode(&second_plan, &literal).is_ok());
        let mut changed = first_plan.clone();
        changed.state_initial[0] = 0x80000000;
        assert!(Layout::new(&first, &changed).unwrap_err().contains("public Program and Plan differ"));
    }

    #[test]
    fn legacy_delay_layout_preserves_physical_bounds_and_generic_field_checks() {
        let (program, plan) = child("0.25");
        let layout = Layout::new(&program, &plan).unwrap();
        for field in 0..4 {
            let mut bad = layout.clone();
            match field { 0 => bad.state_bytes -= 4, 1 => bad.parameter_offset -= 4,
                2 => bad.fingerprint ^= 1 << 20, 3 => bad.frame_bytes += 16, _ => unreachable!() }
            assert!(bad.verify(&plan).unwrap_err().contains("inconsistent or over-bound public layout/frame"));
        }
        let large = musicalqlang::compile(&source(512, "1"), None).unwrap();
        let large_plan = Plan::lower(&large).unwrap();
        assert!(Layout::new(&large, &large_plan).unwrap_err().starts_with("public stack frame "));
        assert_eq!(Layout::new_compact(&large, &large_plan).unwrap_err(), "public delay storage layout is unsupported; use the internal mq ABI");
        assert_eq!(Layout::new_ssa(&large, &large_plan).unwrap_err(), "public delay storage layout is unsupported; use the internal mq ABI");
    }

    #[test]
    fn no_delay_legacy_layout_and_emission_keep_retained_c011_goldens() {
        let program = musicalqlang::compile(include_str!("../examples/cooperation_effect.aud"), None).unwrap();
        let plan = Plan::lower(&program).unwrap();
        let layout = Layout::new(&program, &plan).unwrap();
        assert_eq!((layout.state_bytes, layout.parameter_offset, layout.fingerprint, layout.frame_bytes), (24, 20, 6623332, 120));
        let native = native_public::encode(&plan, &layout).unwrap();
        // Exact C011 predecessor goldens, copied without changing emitted-code expectations.
        assert_eq!(native.bytes.as_slice(), include_bytes!("fixtures/c155_legacy_compile_inputs/c011_effect_native_o3.bin"));
        assert_eq!(public::emit_llvm(&plan, &layout).unwrap(), include_str!("fixtures/c155_legacy_compile_inputs/c011_effect_llvm_o0.ll"));
    }
}
