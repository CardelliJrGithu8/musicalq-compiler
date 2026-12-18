//! C033 source/data tests. Root copies this frozen file to tests/v001_foundation.rs.
//! Expectations are preimplementation hand literals and genuine retained None bytes.
//! These tests authorize no Some DLL production or native completion execution.
use musicalqcompiler::{artifact::{self, Backend}, compact, completion, host, invariants,
    llvm, module, native, native_public, plan::{Arithmetic, BooleanOp, Comparison,
        CompletionObservation, Instruction, IntegerArithmetic, Located, Plan, ScalarType},
    public::{self, Layout, Storage}, reference};
use musicalqlang::{ir::{CompletionObservation as IrCompletion, Node, Op, ParamInfo,
    Program, Rate, Slot, TableResource, Type, Value, Write}, Span};
use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}};

#[path = "../docs/development/C033/fixtures/golden.rs"]
mod golden;

fn at(instruction: Instruction) -> Located { Located { instruction, span: Span::default() } }
fn observation(complete: usize, on_token: usize, off_token: usize) -> CompletionObservation {
    CompletionObservation { complete, on_token, off_token, on_parameter: 0, off_parameter: 1 }
}
fn core() -> Plan {
    Plan { delays: vec![], channels: None, name: "CoreA".into(), has_input: false,
        values: vec![Instruction::BoolConstant(true), Instruction::BoolConstant(false),
            Instruction::Parameter(0), Instruction::Parameter(1), Instruction::Constant(0)]
            .into_iter().map(at).collect(),
        state_initial: vec![0x80000000], state_types: vec![], parameter_initial: vec![0, 0],
        writes: vec![], output: 4, tables: vec![], completion: Some(observation(0, 2, 3)) }
}
fn resources() -> Vec<Vec<u32>> {
    vec![vec![0x80000000], vec![0x80000000, 0x3f800000, 0xc0000000],
        vec![0x80000000, 0x3f800000, 0xc0000000], vec![0x41000000, 0x41800000]]
}
fn incoming(next: bool) -> Plan {
    Plan { delays: vec![], channels: None, name: "Incoming".into(), has_input: false,
        values: vec![Instruction::State(0), Instruction::BoolConstant(true),
            Instruction::Parameter(0), Instruction::Parameter(1), Instruction::Constant(0)]
            .into_iter().map(at).collect(),
        state_initial: vec![0], state_types: vec![ScalarType::Bool],
        parameter_initial: golden::INCOMING_CONTROLS.to_vec(), writes: vec![(0, 1)],
        output: 4, tables: vec![], completion: Some(observation(usize::from(next), 2, 3)) }
}
fn latched() -> Plan {
    Plan { delays: vec![], channels: None, name: "Latched".into(), has_input: false,
        values: vec![Instruction::State(0), Instruction::State(1), Instruction::Parameter(0),
            Instruction::Parameter(1), Instruction::BoolConstant(true), Instruction::Constant(0)]
            .into_iter().map(at).collect(),
        state_initial: vec![0, 0], state_types: vec![], parameter_initial: vec![0, 0],
        writes: vec![(0, 2), (1, 3)], output: 5, tables: vec![], completion: Some(observation(4, 0, 1)) }
}
fn pressure() -> Plan {
    Plan { delays: vec![], channels: None, name: "Pressure".into(), has_input: false,
        values: vec![Instruction::BoolConstant(true), Instruction::Parameter(0),
            Instruction::Parameter(1), Instruction::Constant(0x3f000000),
            Instruction::Constant(0x3f800000), Instruction::Binary(Arithmetic::Add, 3, 4),
            Instruction::Constant(0), Instruction::Neg(5)].into_iter().map(at).collect(),
        state_initial: vec![0], state_types: vec![],
        parameter_initial: golden::INCOMING_CONTROLS.to_vec(), writes: vec![(0, 7)],
        output: 6, tables: vec![], completion: Some(observation(0, 1, 2)) }
}
fn bytes(words: &[u32]) -> Vec<u8> { words.iter().flat_map(|word| word.to_le_bytes()).collect() }
fn words(raw: &[u8]) -> Vec<u32> {
    assert_eq!(raw.len() % 4, 0);
    raw.chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect()
}
fn state_words(evaluator: &reference::Evaluator) -> Vec<u32> {
    evaluator.state().iter().map(|value| value.to_bits()).collect()
}
fn expect_refusal<T>(result: Result<T, String>) {
    match result {
        Err(error) => assert!(error.contains(completion::EMISSION_UNSUPPORTED), "wrong refusal: {error}"),
        Ok(_) => panic!("unqualified Some machine path accepted"),
    }
}

// Fixture construction is independent of Plan::lower/value_types. It covers
// only the hand graphs used here and gives storage reads their exact root owner.
fn program(plan: &Plan) -> Program {
    let state_kind = |index: usize| plan.state_types.get(index).copied().unwrap_or(ScalarType::F32);
    let kind = |ty| match ty { ScalarType::F32 => Type::F32, ScalarType::I32 => Type::I32, ScalarType::Bool => Type::Bool };
    let initial = |index: usize, word: u32| match state_kind(index) {
        ScalarType::F32 => Value::F32(f32::from_bits(word)), ScalarType::I32 => Value::I32(word as i32),
        ScalarType::Bool => Value::Bool(word != 0),
    };
    let mut nodes: Vec<Node> = Vec::new();
    for located in &plan.values {
        let (op, ty, rate, owner) = match located.instruction {
            Instruction::Constant(word) => (Op::Constant(Value::F32(f32::from_bits(word))), Type::F32, Rate::Constant, None),
            Instruction::BoolConstant(value) => (Op::Constant(Value::Bool(value)), Type::Bool, Rate::Constant, None),
            Instruction::IntConstant(value) => (Op::Constant(Value::I32(value)), Type::I32, Rate::Constant, None),
            Instruction::Parameter(index) => (Op::Parameter(index), Type::F32, Rate::Parameter, Some(plan.name.clone())),
            Instruction::State(index) => (Op::State(index), kind(state_kind(index)), Rate::Sample, Some(plan.name.clone())),
            Instruction::Input => (Op::Input(0), Type::F32, Rate::Sample, None),
            Instruction::InputChannel(channel) => (Op::Input(channel), Type::F32, Rate::Sample, None),
            Instruction::SampleRate => (Op::SampleRate, Type::F32, Rate::Prepare, None),
            Instruction::Neg(index) => (Op::Unary("-".into(), index), Type::F32, nodes[index].rate, None),
            Instruction::Not(index) => (Op::Unary("!".into(), index), Type::Bool, nodes[index].rate, None),
            Instruction::IntNeg(index) => (Op::Unary("-".into(), index), Type::I32, nodes[index].rate, None),
            Instruction::ToF32(index) => (Op::ToF32(index), Type::F32, nodes[index].rate, None),
            Instruction::Binary(arithmetic, a, b) => (Op::Binary(match arithmetic {
                Arithmetic::Add => "+", Arithmetic::Sub => "-", Arithmetic::Mul => "*", Arithmetic::Div => "/"
            }.into(), a, b), Type::F32, nodes[a].rate.max(nodes[b].rate), None),
            Instruction::IntBinary(arithmetic, a, b) => (Op::Binary(match arithmetic {
                IntegerArithmetic::Add => "+", IntegerArithmetic::Sub => "-", IntegerArithmetic::Mul => "*"
            }.into(), a, b), Type::I32, nodes[a].rate.max(nodes[b].rate), None),
            Instruction::Compare(compare, a, b) | Instruction::IntCompare(compare, a, b) => (Op::Binary(match compare {
                Comparison::Eq => "==", Comparison::Ne => "!=", Comparison::Lt => "<", Comparison::Le => "<=",
                Comparison::Gt => ">", Comparison::Ge => ">="
            }.into(), a, b), Type::Bool, nodes[a].rate.max(nodes[b].rate), None),
            Instruction::Boolean(boolean, a, b) => (Op::Binary(match boolean {
                BooleanOp::And => "&&", BooleanOp::Or => "||", BooleanOp::Eq => "==", BooleanOp::Ne => "!="
            }.into(), a, b), Type::Bool, nodes[a].rate.max(nodes[b].rate), None),
            Instruction::Select(condition, a, b) => (Op::Select(condition, a, b), nodes[a].ty,
                nodes[condition].rate.max(nodes[a].rate).max(nodes[b].rate), None),
            Instruction::TableRead { resource, index } => (Op::TableRead { resource, index }, Type::F32, nodes[index].rate, None),
            // CL16 (Claude): the periodic table operations convert back one to one.
            Instruction::TableReadWrap { resource, index } => (Op::TableReadWrap { resource, index }, Type::F32, nodes[index].rate, None),
            Instruction::TableLerpWrap { resource, index, fraction } => (Op::TableLerpWrap { resource, index, fraction }, Type::F32, nodes[index].rate.max(nodes[fraction].rate), None),
            Instruction::TableCycle { resource, phase } => (Op::TableCycle { resource, phase }, Type::F32, nodes[phase].rate, None),
            Instruction::Tap { delay, distance } => (Op::Tap(delay as usize, distance), Type::F32, Rate::Sample, None),
            // CL18 (Claude): the operators of the language's D029 to D035 convert back one to one.
            Instruction::Unary(op, index) => {
                use musicalqcompiler::plan::UnaryOp;
                let (name, ty) = match op { UnaryOp::Sqrt => ("sqrt", Type::F32), UnaryOp::Abs => ("abs", Type::F32),
                    UnaryOp::IntAbs => ("abs", Type::I32), UnaryOp::ToI32 => ("to_i32", Type::I32), UnaryOp::IntNot => ("!", Type::I32) };
                (Op::Unary(name.into(), index), ty, nodes[index].rate, None)
            }
            Instruction::Pair(op, a, b) => {
                use musicalqcompiler::plan::PairOp;
                let name = match op { PairOp::Min | PairOp::IntMin => "min", PairOp::Max | PairOp::IntMax => "max", PairOp::And => "&",
                    PairOp::Or => "|", PairOp::Xor => "^", PairOp::Shl => "<<", PairOp::Sar => ">>", PairOp::Shr => ">>>" };
                (Op::Binary(name.into(), a, b), if op.float() { Type::F32 } else { Type::I32 }, nodes[a].rate.max(nodes[b].rate), None)
            }
        };
        nodes.push(Node { op, ty, rate, owner, span: located.span });
    }
    Program { host_time: Default::default(), sample_bank: None, sample_lanes: Vec::new(),
        scratch: Vec::new(), scratch_writes: Vec::new(), name: plan.name.clone(), inputs: if plan.has_input { vec!["x".into()] } else { vec![] }, nodes,
        states: plan.state_initial.iter().enumerate().map(|(index, &word)| Slot {
            name: format!("{}.state{index}", plan.name), owner: plan.name.clone(), initial: initial(index, word), span: Span::default() }).collect(),
        params: plan.parameter_initial.iter().enumerate().map(|(index, &word)| Slot {
            name: format!("{}.control{index}", plan.name), owner: plan.name.clone(), initial: Value::F32(f32::from_bits(word)), span: Span::default() }).collect(),
        writes: plan.writes.iter().map(|&(slot, value)| Write { slot, value, owner: plan.name.clone(), span: Span::default() }).collect(),
        outputs: vec![musicalqlang::ir::Output { name: "y".into(), node: plan.output }], delays: vec![], delay_writes: vec![], voices: vec![], param_info: BTreeMap::new(),
        tables: plan.tables.iter().enumerate().map(|(index, elements)| TableResource {
            id: index as u32, name: format!("resource{index}"), elements: elements.clone() }).collect(),
        completion: plan.completion.as_ref().map(|observation| IrCompletion {
            complete: observation.complete, on_token: observation.on_token, off_token: observation.off_token,
            on_parameter: observation.on_parameter, off_parameter: observation.off_parameter, span: Span::default() }) }
}

#[test]
fn core_v5_identity_and_descriptor_equal_complete_hand_words() {
    let mut plan = core();
    assert_eq!(module::identity(&plan).unwrap(), bytes(&golden::CORE_A_IDENTITY_WORDS));
    let mut expected = bytes(&golden::CORE_A_DESCRIPTOR_HEADER);
    expected.extend(bytes(&golden::CORE_A_IDENTITY_WORDS));
    assert_eq!(module::descriptor(&plan).unwrap(), expected);
    assert_eq!(plan.context_words(), golden::CORE_A_CANONICAL_CONTEXT_WORDS);
    plan.state_types = vec![ScalarType::F32];
    assert_eq!(module::descriptor(&plan).unwrap(), expected, "all-F32 shorthand must normalize in v5");
}

#[test]
fn typed_and_unused_resource_v5_identities_match_complete_hand_words() {
    let mut typed = core();
    typed.state_initial = vec![0x80000000, 0xffffffff, 1];
    typed.state_types = vec![ScalarType::F32, ScalarType::I32, ScalarType::Bool];
    assert_eq!(module::identity(&typed).unwrap(), bytes(&golden::TYPED_A_IDENTITY_WORDS));
    let mut expected = bytes(&golden::TYPED_A_DESCRIPTOR_HEADER);
    expected.extend(bytes(&golden::TYPED_A_IDENTITY_WORDS));
    assert_eq!(module::descriptor(&typed).unwrap(), expected);
    let mut resource = core(); resource.tables = resources();
    assert_eq!(module::identity(&resource).unwrap(), bytes(&golden::RESOURCE_A_IDENTITY_WORDS));
    let mut expected = bytes(&golden::RESOURCE_A_DESCRIPTOR_HEADER);
    expected.extend(bytes(&golden::RESOURCE_A_IDENTITY_WORDS));
    assert_eq!(module::descriptor(&resource).unwrap(), expected);
}

#[test]
fn all_five_semantic_bindings_affect_identity_while_spans_do_not() {
    let base = core();
    let cases = [
        (CompletionObservation { complete: 1, ..observation(0, 2, 3) }, golden::CORE_A_FALSE_COMPLETE_TAIL),
        (observation(0, 3, 2), golden::CORE_A_SWAPPED_TOKEN_ROOTS_TAIL),
        (CompletionObservation { on_parameter: 1, off_parameter: 0, ..observation(0, 2, 3) }, golden::CORE_A_SWAPPED_CONTROLS_TAIL),
        (observation(0, 2, 2), golden::CORE_A_SHARED_TOKEN_ROOT_TAIL),
    ];
    for (observation, tail) in cases {
        let mut changed = base.clone(); changed.completion = Some(observation);
        let mut expected = golden::CORE_A_IDENTITY_WORDS.to_vec(); expected[32..].copy_from_slice(&tail);
        assert_eq!(module::identity(&changed).unwrap(), bytes(&expected));
        assert_ne!(module::identity(&changed).unwrap(), bytes(&golden::CORE_A_IDENTITY_WORDS));
    }
    let mut changed = base.clone();
    for value in &mut changed.values { value.span = Span { start: 7, end: 19 }; }
    let mut source = program(&changed); source.completion.as_mut().unwrap().span = Span { start: 21, end: 97 };
    assert_eq!(module::descriptor(&Plan::lower(&source).unwrap()).unwrap(), module::descriptor(&base).unwrap());
}

#[test]
fn unused_resource_word_length_and_order_changes_cannot_hide_in_v5() {
    let mut base = core(); base.tables = resources();
    let original = module::identity(&base).unwrap();
    let mut changed = base.clone(); changed.tables[3][1] = 0x42000000;
    assert_ne!(module::identity(&changed).unwrap(), original);
    let mut changed = base.clone(); changed.tables[3].push(0x3f800000);
    assert_ne!(module::identity(&changed).unwrap(), original);
    let mut changed = base.clone(); changed.tables.swap(0, 3);
    assert_ne!(module::identity(&changed).unwrap(), original);
    for invalid in [1, 0x7fc12345, 0x7f800000] {
        let mut changed = base.clone(); changed.tables[3][0] = invalid;
        assert!(changed.verify().is_err(), "unused invalid resource word accepted: {invalid:08x}");
    }
}

#[test]
fn malformed_plan_observation_roots_and_controls_refuse_before_indexing() {
    let cases = [
        CompletionObservation { complete: usize::MAX, ..observation(0, 2, 3) },
        CompletionObservation { on_token: usize::MAX, ..observation(0, 2, 3) },
        CompletionObservation { off_token: usize::MAX, ..observation(0, 2, 3) },
        observation(2, 2, 3), observation(0, 1, 3), observation(0, 2, 0),
        CompletionObservation { off_parameter: 0, ..observation(0, 2, 3) },
        CompletionObservation { on_parameter: usize::MAX, ..observation(0, 2, 3) },
        CompletionObservation { off_parameter: 2, ..observation(0, 2, 3) },
    ];
    for observation in cases {
        let mut invalid = core(); invalid.completion = Some(observation);
        assert!(invalid.verify().is_err()); assert!(module::descriptor(&invalid).is_err());
        assert!(compact::Context::new(&invalid).is_err());
    }
}

#[test]
fn reference_captures_incoming_bool_before_deferred_commit() {
    let plan = incoming(false); let mut evaluator = reference::Evaluator::new(&plan);
    assert_eq!(evaluator.completion().words(), golden::FRESH_REPORT);
    for row in 0..2 {
        assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), golden::INCOMING_AUDIO_WORDS[row]);
        assert_eq!(evaluator.completion().words(), golden::INCOMING_REPORTS[row]);
        assert_eq!(state_words(&evaluator), [golden::INCOMING_STATE_WORDS[row]]);
    }
}

#[test]
fn reference_explicit_next_bool_can_complete_on_first_tick() {
    let plan = incoming(true); let mut evaluator = reference::Evaluator::new(&plan);
    assert_eq!(evaluator.completion().words(), golden::FRESH_REPORT);
    for row in 0..2 {
        assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), golden::INCOMING_AUDIO_WORDS[row]);
        assert_eq!(evaluator.completion().words(), golden::EXPLICIT_NEXT_REPORTS[row]);
        assert_eq!(state_words(&evaluator), [golden::INCOMING_STATE_WORDS[row]]);
    }
}

#[test]
fn silent_latched_report_preserves_negative_zero_nan_payload_and_query_frontier() {
    let plan = latched(); let mut evaluator = reference::Evaluator::new(&plan);
    assert_eq!(evaluator.completion().words(), golden::LATCHED_REPORTS[0]);
    assert_eq!(state_words(&evaluator), golden::LATCHED_STATE_WORDS[0]);
    for (slot, word) in evaluator.parameters_mut().iter_mut().zip(golden::LATCHED_CONTROLS_A) { *slot = f32::from_bits(word); }
    assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), golden::LATCHED_AUDIO_WORDS[0]);
    assert_eq!(evaluator.completion().words(), golden::LATCHED_REPORTS[1]);
    assert_eq!(state_words(&evaluator), golden::LATCHED_STATE_WORDS[1]);
    for (slot, word) in evaluator.parameters_mut().iter_mut().zip(golden::LATCHED_CONTROLS_B) { *slot = f32::from_bits(word); }
    for _ in 0..3 {
        assert_eq!(evaluator.completion().words(), golden::LATCHED_REPORTS[2]);
        assert_eq!(state_words(&evaluator), golden::LATCHED_STATE_WORDS[2]);
    }
    for row in 3..5 {
        assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), golden::LATCHED_AUDIO_WORDS[row - 2]);
        assert_eq!(evaluator.completion().words(), golden::LATCHED_REPORTS[row]);
        assert_eq!(state_words(&evaluator), golden::LATCHED_STATE_WORDS[row]);
    }
}

#[test]
fn compact_core_observation_roots_are_terminal_and_unused_bool_slot_is_reused() {
    let plan = core(); let context = compact::Context::new(&plan).unwrap();
    assert_eq!(context.last_uses, golden::CORE_A_COMPACT_LAST_USES);
    assert_eq!(context.offsets, golden::CORE_A_COMPACT_OFFSETS);
    assert_eq!(context.scratch_words, golden::CORE_A_COMPACT_SCRATCH_WORDS);
    assert_eq!(context.descriptor, module::descriptor(&plan).unwrap());
    let mut damaged = context.clone(); damaged.last_uses[2] = 2;
    assert!(damaged.verify(&plan).is_err());
    let mut damaged = context.clone(); damaged.offsets[3] = damaged.offsets[2];
    assert!(damaged.verify(&plan).is_err());
}

#[test]
fn compact_pressure_uses_closed_intervals_and_preserves_early_report_roots() {
    let plan = pressure(); let context = compact::Context::new(&plan).unwrap();
    assert_eq!(context.last_uses, golden::COMPACT_PRESSURE_LAST_USES);
    assert_eq!(context.offsets, golden::COMPACT_PRESSURE_OFFSETS);
    assert_eq!(context.scratch_words, golden::COMPACT_PRESSURE_SCRATCH_WORDS);
    let mut evaluator = reference::Evaluator::new(&plan);
    assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), golden::COMPACT_PRESSURE_AUDIO_WORD);
    assert_eq!(state_words(&evaluator), [golden::COMPACT_PRESSURE_STATE_WORD]);
    assert_eq!(evaluator.completion().words(), [3, 0x3f800000, 0x40000000, 0]);
}

#[test]
fn silent_observation_only_state_and_control_dependencies_remain_visible() {
    let plan = latched(); let facts = invariants::analyze(&plan).unwrap();
    let counts = [invariants::Scope::Static, invariants::Scope::EventInterval, invariants::Scope::Sample]
        .map(|scope| facts.values().iter().filter(|value| value.scope() == scope).count());
    assert_eq!(counts, golden::LATCHED_SCOPE_COUNTS_STATIC_EVENT_SAMPLE);
    assert_eq!(facts.written_states(), golden::LATCHED_WRITTEN_STATES);
    assert_eq!(facts.values()[0].states().collect::<Vec<_>>(), [0]);
    assert_eq!(facts.values()[1].states().collect::<Vec<_>>(), [1]);
    assert_eq!(facts.values()[2].parameters().collect::<Vec<_>>(), [0]);
    assert_eq!(facts.values()[3].parameters().collect::<Vec<_>>(), [1]);
    assert!(facts.json().contains("\"scheduling_permission\":\"none\""));
}

fn layouts(source: &Program, plan: &Plan) -> [Layout; 3] {
    [Layout::new(source, plan).unwrap(), Layout::new_compact(source, plan).unwrap(), Layout::new_ssa(source, plan).unwrap()]
}
#[test]
fn core_all_policy_layouts_keep_mxcsr_and_report_address_spaces_distinct() {
    let plan = core(); let source = program(&plan);
    for (row, layout) in layouts(&source, &plan).into_iter().enumerate() {
        layout.verify_program(&source, &plan).unwrap();
        assert!(layout.completion_binding.is_some());
        assert_eq!(layout.parameter_offset, golden::CORE_A_PUBLIC_PARAMETER_OFFSET);
        assert_eq!(layout.state_bytes, golden::CORE_A_PUBLIC_STATE_BYTES);
        assert_eq!(layout.fingerprint >> 20, golden::CORE_A_PUBLIC_FINGERPRINT_WORD_COUNT);
        assert_eq!(layout.completion_offset(&plan), Some(golden::CORE_A_PUBLIC_COMPLETION_OFFSET));
        assert_eq!(layout.context_words(&plan), golden::CORE_A_PRIVATE_CONTEXT_WORDS[row]);
        assert_eq!([layout.saved_mode_offset(&plan), layout.mode_offset(&plan)], golden::CORE_A_MXCSR_OFFSETS[row]);
        let first = layout.report_offset(&plan).unwrap();
        assert_eq!([first, first + 4, first + 8, first + 12], golden::CORE_A_PRIVATE_REPORT_OFFSETS[row]);
        assert_eq!([layout.frame_bytes, public::event_frame_bytes(&plan, &layout).unwrap()], golden::CORE_A_ORDINARY_EVENT_FRAMES[row]);
    }
}

#[test]
fn pressure_all_policy_frames_account_for_recomputed_compact_k() {
    let plan = pressure(); let source = program(&plan);
    assert_eq!(plan.context_words(), golden::PRESSURE_CANONICAL_CONTEXT_WORDS);
    for (row, layout) in layouts(&source, &plan).into_iter().enumerate() {
        assert_eq!(layout.context_words(&plan), golden::PRESSURE_PRIVATE_CONTEXT_WORDS[row]);
        assert_eq!([layout.saved_mode_offset(&plan), layout.mode_offset(&plan)], golden::PRESSURE_MXCSR_OFFSETS[row]);
        let first = layout.report_offset(&plan).unwrap();
        assert_eq!([first, first + 4, first + 8, first + 12], golden::PRESSURE_PRIVATE_REPORT_OFFSETS[row]);
        assert_eq!([layout.frame_bytes, public::event_frame_bytes(&plan, &layout).unwrap()], golden::PRESSURE_ORDINARY_EVENT_FRAMES[row]);
        assert_eq!(layout.state_bytes, golden::CORE_A_PUBLIC_STATE_BYTES);
    }
}

fn boundary(values: usize) -> Plan {
    let mut plan = core(); plan.state_initial.clear(); plan.state_types.clear();
    plan.values.remove(1); plan.output = 3; plan.completion = Some(observation(0, 1, 2));
    while plan.values.len() < values { plan.values.push(at(Instruction::Constant(0))); }
    plan
}
#[test]
fn legacy_bookkeeping_strict_page_boundaries_use_transport_extent() {
    for (index, row) in golden::LEGACY_BOUNDARY_ROWS.into_iter().enumerate() {
        let plan = boundary(row[0]); let source = program(&plan);
        assert_eq!(plan.context_words(), row[1]);
        let ordinary = Layout::new(&source, &plan);
        assert_eq!(ordinary.is_ok(), golden::LEGACY_BOUNDARY_ORDINARY_ADMITTED[index]);
        if let Ok(layout) = ordinary {
            assert_eq!(layout.frame_bytes, row[2]);
            let events = public::event_frame_bytes(&plan, &layout);
            assert_eq!(events.is_ok(), golden::LEGACY_BOUNDARY_EVENTS_ADMITTED[index]);
            if let Ok(frame) = events { assert_eq!(frame, row[3]); }
        }
    }
    let mut none = boundary(999); none.completion = None;
    assert_eq!(none.context_words(), golden::LEGACY_NONE_V999_CONTEXT_WORDS);
    let layout = Layout::new(&program(&none), &none).unwrap();
    assert_eq!(layout.frame_bytes, golden::LEGACY_NONE_V999_ORDINARY_FRAME);
}

#[test]
fn historical_none_v1_through_v4_complete_descriptors_remain_exact() {
    let gain = musicalqcompiler::compile(include_str!("../docs/development/C028/fixtures/gain.aud"), None).unwrap();
    let typed = Plan { delays: vec![], channels: None, name: "TypedDescriptor".into(), has_input: true,
        values: vec![Instruction::Constant(0), Instruction::Constant(0x3f800000), Instruction::Input,
            Instruction::Parameter(0), Instruction::Compare(Comparison::Lt, 2, 3), Instruction::BoolConstant(true),
            Instruction::BoolConstant(false), Instruction::Boolean(BooleanOp::And, 4, 5), Instruction::Not(4),
            Instruction::Select(7, 2, 3), Instruction::Select(4, 5, 6), Instruction::Select(10, 9, 1)]
            .into_iter().map(at).collect(), state_initial: vec![0], state_types: vec![], parameter_initial: vec![0x3e800000],
        writes: vec![(0, 9)], output: 11, tables: vec![], completion: None };
    let pulse = musicalqcompiler::compile(include_str!("../examples/integer_pulse.aud"), None).unwrap();
    let dynamic = musicalqcompiler::compile(include_str!("../docs/development/C029/fixtures/dynamic.aud"), None).unwrap();
    // The retained C029 descriptor is the explicit fold-and-DCE mode, not raw lowering.
    let mut folded_source = musicalqlang::compile(include_str!("../docs/development/C029/fixtures/folded.aud"), None).unwrap();
    folded_source.fold_constants().unwrap(); folded_source.eliminate_dead().unwrap();
    let folded = Plan::lower(&folded_source).unwrap();
    let retained: [&[u8]; 5] = [
        include_bytes!("../docs/development/V001/fixtures/v1-gain.descriptor.bin"),
        include_bytes!("../docs/development/V001/fixtures/v2-typed-descriptor.descriptor.bin"),
        include_bytes!("../docs/development/V001/fixtures/v3-integer-pulse.descriptor.bin"),
        include_bytes!("../docs/development/V001/fixtures/v4-dynamic-tables.descriptor.bin"),
        include_bytes!("../docs/development/V001/fixtures/v4-folded-tables.descriptor.bin"),
    ];
    for (index, plan) in [gain, typed, pulse, dynamic, folded].iter().enumerate() {
        assert!(plan.completion.is_none());
        assert_eq!(module::descriptor(plan).unwrap(), retained[index], "{}", golden::NONE_FIXTURE_NAMES[index]);
        assert_eq!(&words(retained[index])[..16], &golden::NONE_DESCRIPTOR_HEADERS[index]);
        assert_eq!(&words(retained[index])[16..23], &golden::NONE_IDENTITY_HEADERS[index]);
    }
    let mut none = core(); none.completion = None;
    let source = program(&none); let layout = Layout::new(&source, &none).unwrap();
    assert!(layout.completion_binding.is_none());
    assert_eq!(layout.completion_offset(&none), None); assert_eq!(layout.report_offset(&none), None);
    assert_eq!(layout.state_bytes, 28); assert_eq!(layout.parameter_offset, 20);
    assert_eq!(layout.context_words(&none), 8); assert_eq!(layout.frame_bytes, 104);
    assert_eq!([layout.saved_mode_offset(&none), layout.mode_offset(&none)], [24, 28]);
    let mut evaluator = reference::Evaluator::new(&none);
    assert_eq!(evaluator.completion().words(), golden::FRESH_REPORT);
    evaluator.tick(&none, 0.0, 48000.0);
    assert_eq!(evaluator.completion().words(), golden::FRESH_REPORT);
}

#[test]
fn program_eligibility_requires_root_owned_f32_unranged_unstepped_controls() {
    let base = program(&core());
    let mut cases = Vec::new();
    let mut source = base.clone(); source.params[0].owner = "Child".into(); source.params[0].name = "Child.control0".into(); source.nodes[2].owner = Some("Child".into()); cases.push(source);
    let mut source = base.clone(); source.params[0].initial = Value::I32(0); cases.push(source);
    let mut source = base.clone(); source.param_info.insert(0, ParamInfo { range: Some((-1.0, 1.0)), ..ParamInfo::default() }); cases.push(source);
    let mut source = base.clone(); source.param_info.insert(1, ParamInfo { range: Some((-1.0, 1.0)), steps: Some(2), ..ParamInfo::default() }); cases.push(source);
    let mut source = base.clone(); source.param_info.insert(0, ParamInfo { steps: Some(2), ..ParamInfo::default() }); cases.push(source);
    let mut source = base.clone(); source.nodes[2].rate = Rate::Constant; cases.push(source);
    let mut source = base.clone(); source.completion.as_mut().unwrap().off_parameter = 0; cases.push(source);
    let mut source = base.clone(); source.completion.as_mut().unwrap().on_parameter = usize::MAX; cases.push(source);
    for invalid in cases { assert!(Plan::lower(&invalid).is_err()); }
}

#[test]
fn valid_units_titles_ids_and_shared_token_root_keep_semantic_identity() {
    let plan = core(); let mut source = program(&plan);
    source.param_info.insert(0, ParamInfo { unit: Some("token".into()), title: Some("On".into()), id: Some(41), ..ParamInfo::default() });
    source.param_info.insert(1, ParamInfo { unit: Some("token".into()), title: Some("Off".into()), id: Some(42), ..ParamInfo::default() });
    assert_eq!(module::descriptor(&Plan::lower(&source).unwrap()).unwrap(), module::descriptor(&plan).unwrap());
    Layout::new(&source, &plan).unwrap().verify_program(&source, &plan).unwrap();
    source.completion.as_mut().unwrap().off_token = 2;
    let shared = Plan::lower(&source).unwrap();
    assert_eq!(&words(&module::identity(&shared).unwrap())[32..], &golden::CORE_A_SHARED_TOKEN_ROOT_TAIL);
    Layout::new(&source, &shared).unwrap().verify_program(&source, &shared).unwrap();
}

#[test]
fn completion_binding_cannot_be_removed_swapped_or_reused_after_metadata_change() {
    let plan = core(); let source = program(&plan); let layout = Layout::new(&source, &plan).unwrap();
    let mut absent = layout.clone(); absent.completion_binding = None; assert!(absent.verify(&plan).is_err());
    let mut other = plan.clone(); other.completion.as_mut().unwrap().on_token = 3;
    let other_source = program(&other); let other_layout = Layout::new(&other_source, &other).unwrap();
    let mut substituted = layout.clone(); substituted.completion_binding = other_layout.completion_binding.clone();
    assert!(substituted.verify(&plan).is_err());
    let mut policy = layout.clone(); policy.storage = Storage::Ssa; assert!(policy.verify(&plan).is_err());
    let mut changed_source = source.clone(); changed_source.param_info.insert(0, ParamInfo { range: Some((-1.0, 1.0)), ..ParamInfo::default() });
    assert!(layout.verify_program(&changed_source, &plan).is_err());
    let mut changed_source = source.clone(); changed_source.params[0].owner = "Foreign".into(); changed_source.params[0].name = "Foreign.control0".into(); changed_source.nodes[2].owner = Some("Foreign".into());
    assert!(layout.verify_program(&changed_source, &plan).is_err());
    assert!(layout.verify_program(&other_source, &plan).is_err());
}

#[test]
fn frozen_frontend_folding_and_dce_keep_incoming_completion_only_roots() {
    let source = "processor SourceCompletion { param on_id:f32=1.0; param off_id:f32=2.0; state quiet:bool=false; output y:sample; process { let dead=19.0; let next=true; quiet <- next; y=0.0; completion select(true,quiet,false),on_id,off_id using on_id,off_id; } }";
    let mut source = musicalqlang::compile(source, None).unwrap();
    source.fold_constants().unwrap(); source.eliminate_dead().unwrap(); source.verify().unwrap();
    let roots = source.completion.as_ref().unwrap().roots();
    assert_eq!(source.nodes[roots[0]].ty, Type::Bool);
    assert_eq!(source.nodes[roots[1]].ty, Type::F32); assert_eq!(source.nodes[roots[2]].ty, Type::F32);
    assert!(matches!(source.nodes[roots[0]].op, Op::State(0)));
    assert!(!source.nodes.iter().any(|node| matches!(node.op, Op::Constant(Value::F32(value)) if value.to_bits() == 19.0f32.to_bits())));
    let plan = Plan::lower(&source).unwrap(); let observation = plan.completion.as_ref().unwrap();
    assert_eq!(observation.roots(), roots);
    let mut evaluator = reference::Evaluator::new(&plan);
    assert_eq!(evaluator.tick(&plan, 0.0, 48000.0).to_bits(), 0);
    assert_eq!(evaluator.completion().words(), [1, 0x3f800000, 0x40000000, 0]);
    assert_eq!(state_words(&evaluator), [1]);
    // Select a legal generator Root. A rest-bearing processor is a library voice,
    // not the entry; otherwise entry classification rejects before completion admission.
    let declaration = "completion true,on,off using on,off;";
    for refused in [
        "processor V{output y:sample;process{y=0.0;}}processor Root{param on:f32=0.0;param off:f32=0.0;voices group:V[1];output y:sample;process{let ignored=group();y=0.0;completion true,on,off using on,off;}}",
        "processor RestVoice{output y:sample;rest when true;process{y=0.0;}}processor Root{param on:f32=0.0;param off:f32=0.0;voices group:RestVoice[1];output y:sample;process{let ignored=group();y=0.0;completion true,on,off using on,off;}}",
    ] {
        let otherwise_legal = refused.replace(declaration, "");
        let legal = musicalqlang::compile(&otherwise_legal, Some("Root"))
            .unwrap_or_else(|error| panic!("declaration-free generator fixture is invalid: {}", error.message));
        legal.verify().unwrap();
        assert_eq!(legal.name, "Root"); assert!(legal.completion.is_none());
        let error = musicalqlang::compile(refused, Some("Root")).unwrap_err();
        assert!(error.message.contains("completion root cannot contain voices or rest/skip"),
            "wrong completion-policy refusal: {}", error.message);
    }
    let conditional = "processor Root{param on:f32=0.0;param off:f32=0.0;output y:sample;process{y=0.0;when true{completion true,on,off using on,off;}}}";
    let error = musicalqlang::compile(conditional, Some("Root")).unwrap_err();
    assert!(error.message.contains("completion must be unconditional, outside when blocks"),
        "wrong conditional-completion refusal: {}", error.message);
}

#[test]
fn program_plan_and_observation_option_mismatches_cannot_mint_layout_certificates() {
    let plan = core(); let source = program(&plan);
    let mut none = plan.clone(); none.completion = None;
    assert!(Layout::new(&source, &none).is_err()); assert!(Layout::new(&program(&none), &plan).is_err());
    let mut renamed = plan.clone(); renamed.name = "DifferentRoot".into();
    assert!(Layout::new(&source, &renamed).is_err());
    let mut changed = plan.clone(); changed.completion.as_mut().unwrap().off_parameter = 0;
    assert!(Layout::new(&source, &changed).is_err());
}

#[test]
fn every_some_native_llvm_and_public_plan_emitter_refuses() {
    let mut plan = core();
    for resource in [false, true] {
        plan.tables = if resource { resources() } else { vec![] };
        expect_refusal(native::encode(&plan)); expect_refusal(native::encode_block(&plan));
        expect_refusal(native::allocation_report(&plan)); expect_refusal(native::encode_allocated(&plan));
        expect_refusal(native::encode_block_allocated(&plan));
        expect_refusal(native::encode_table_tick(&plan)); expect_refusal(native::encode_table_block(&plan));
        expect_refusal(native::coff_with_tables(&plan, &[], &[("mq_tick_v1", 0)], &[]));
        expect_refusal(llvm::emit(&plan)); expect_refusal(llvm::emit_with_literals(&plan, llvm::Literals::Interned));
        expect_refusal(llvm::emit_with_options(&plan, llvm::Options { literals: llvm::Literals::Legacy, tick_noimplicitfloat: true }));
        expect_refusal(llvm::emit_with_interval_divisions(&plan, llvm::Options::default(), llvm::IntervalDivisions::FirstFrame));
        let source = program(&plan);
        for layout in layouts(&source, &plan) {
            expect_refusal(native_public::encode(&plan, &layout)); expect_refusal(native_public::encode_with_events(&plan, &layout));
            expect_refusal(public::emit_llvm(&plan, &layout)); expect_refusal(public::emit_llvm_with_events(&plan, &layout));
            expect_refusal(public::emit_llvm_with_literals(&plan, &layout, llvm::Literals::Interned));
            expect_refusal(public::emit_llvm_with_events_and_literals(&plan, &layout, llvm::Literals::Interned));
            let options = public::LlvmOptions { literals: llvm::Literals::Interned, recompute_copy_pointers: true };
            expect_refusal(public::emit_llvm_with_options(&plan, &layout, options));
            expect_refusal(public::emit_llvm_with_events_and_options(&plan, &layout, options));
        }
    }
}

#[test]
fn canonical_v5_query_emission_refuses_before_mutating_output_bytes() {
    for resource in [false, true] {
        let mut plan = core(); if resource { plan.tables = resources(); }
        let descriptor = module::descriptor(&plan).unwrap();
        expect_refusal(module::llvm_query(&descriptor));
        let mut code = vec![0xcc, 0x7f, 0x00, 0xa5]; let before = code.clone();
        expect_refusal(module::append_native_query(&mut code, &descriptor)); assert_eq!(code, before);
    }
    let mut none = core(); none.completion = None;
    assert!(module::llvm_query(&module::descriptor(&none).unwrap()).is_ok());
}

fn test_root(name: &str) -> PathBuf {
    let base = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("artifacts/v001-foundation"));
    let root = base.join("v001-foundation").join(name);
    assert!(!root.exists(), "owned test namespace must be fresh: {}", root.display());
    fs::create_dir_all(&root).unwrap(); root
}
struct NoTools(Vec<(&'static str, Option<OsString>)>);
impl NoTools {
    fn enter(root: &Path) -> Self {
        let mut saved = Vec::new();
        for name in ["PATH", "MUSICALQ_LLVM_BIN"] {
            saved.push((name, std::env::var_os(name)));
            std::env::set_var(name, root.join("absent-tools"));
        }
        Self(saved)
    }
}
impl Drop for NoTools {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            match value { Some(value) => std::env::set_var(name, value), None => std::env::remove_var(name) }
        }
    }
}

#[test]
fn some_artifact_factories_refuse_absent_and_sentinel_paths_without_tools() {
    let root = test_root("factories"); let _without_tools = NoTools::enter(&root);
    let absent = root.join("absent-parent").join("module");
    let sentinel = root.join("sentinel"); fs::create_dir(&sentinel).unwrap();
    let preserved = b"C033 prior owned bytes: never replace";
    fs::write(sentinel.join("public-native.dll"), preserved).unwrap();
    for path in [&absent, &sentinel] {
        for resource in [false, true] {
            let mut plan = core(); if resource { plan.tables = resources(); }
            let source = program(&plan);
            for backend in [Backend::Native, Backend::NativeAllocated, Backend::Llvm] {
                expect_refusal(artifact::build(&plan, backend, path, 3));
                expect_refusal(artifact::build_with_literals(&plan, backend, path, 3, llvm::Literals::Interned));
                expect_refusal(artifact::build_with_llvm_options(&plan, backend, path, 3, llvm::Options::default()));
                expect_refusal(artifact::build_with_interval_divisions(&plan, backend, path, 3, llvm::Options::default(), llvm::IntervalDivisions::FirstFrame));
                expect_refusal(public::build(&source, backend, path, 3));
                expect_refusal(public::build_with_events(&source, backend, path, 3));
                for storage in [Storage::Legacy, Storage::Compact, Storage::Ssa] {
                    expect_refusal(public::build_with_options(&source, backend, path, 3, true, storage));
                    expect_refusal(public::build_with_literals(&source, backend, path, 3, false, storage, llvm::Literals::Interned));
                    expect_refusal(public::build_with_llvm_options(&source, backend, path, 3, true, storage,
                        public::LlvmOptions { literals: llvm::Literals::Interned, recompute_copy_pointers: true }));
                }
            }
            expect_refusal(artifact::build_table_native(&plan, path));
            assert!(!absent.parent().unwrap().exists());
            let entries = fs::read_dir(&sentinel).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>();
            assert_eq!(entries, [OsString::from("public-native.dll")]);
            assert_eq!(fs::read(sentinel.join("public-native.dll")).unwrap(), preserved);
        }
    }
}

#[test]
fn some_internal_loaders_refuse_before_missing_file_or_invalid_image_access() {
    let root = test_root("loaders");
    let absent = root.join("absent.dll"); let sentinel = root.join("sentinel.dll");
    let preserved = b"C033 non-PE sentinel; no native code"; fs::write(&sentinel, preserved).unwrap();
    for path in [&absent, &sentinel] {
        let plan = core();
        expect_refusal(unsafe { host::Instance::load(path, &plan, 48000.0) });
        expect_refusal(unsafe { host::Instance::load_prepared(path, &plan, 48000.0, 64) });
        expect_refusal(unsafe { host::Instance::load_prepared(path, &plan, 0.0, 0) });
        assert!(!absent.exists()); assert_eq!(fs::read(&sentinel).unwrap(), preserved);
    }
}

#[test]
fn c338_latched_release_retrigger_keeps_incoming_acknowledgements() {
    const SOURCE: &str = include_str!("../docs/development/C338/latched_release.aud");
    const ORACLE: &str = include_str!("../docs/development/C338/oracle.tsv");

    struct Row {
        bank: usize,
        frame: usize,
        events: Vec<(usize, f32)>,
        words: [u32; 11],
    }

    fn numbers<const N: usize>(field: &str) -> [u32; N] {
        field.split(',').map(|number| number.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap()
    }

    fn check_tick(plan: &Plan, evaluator: &mut reference::Evaluator, row: &Row) -> [u32; 11] {
        for &(parameter, value) in &row.events {
            evaluator.parameters_mut()[parameter] = value;
        }
        let audio = evaluator.tick(plan, 0.0, 48_000.0).to_bits();
        let mut words = [0; 11];
        words[0] = audio;
        for (word, value) in words[1..4].iter_mut().zip(evaluator.parameters_mut()) {
            *word = value.to_bits();
        }
        for (word, value) in words[4..7].iter_mut().zip(evaluator.state()) {
            *word = value.to_bits();
        }
        words[7..].copy_from_slice(&evaluator.completion().words());
        assert_eq!(words, row.words, "bank {} frame {}", row.bank, row.frame);
        words
    }

    let source = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = Plan::lower(&source).unwrap();
    let layout = Layout::new(&source, &plan).unwrap();
    layout.verify_program(&source, &plan).unwrap();
    assert_eq!(plan.state_initial, [0; 3]);
    assert_eq!(plan.state_types, [ScalarType::F32, ScalarType::F32, ScalarType::Bool]);
    assert_eq!(plan.parameter_initial, [0; 3]);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (56, 28, Some(40)));
    assert!(!plan.has_input && plan.tables.is_empty() && plan.delays.is_empty());

    let rows: Vec<_> = ORACLE.lines().filter(|line| !line.starts_with('#')).map(|line| {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [bank, frame, writes, controls, state, report, audio] = fields.try_into().unwrap();
        let [on, off, gate] = numbers(controls);
        let [ack_on, ack_off, released] = numbers(state);
        let [flags, report_on, report_off, reserved] = numbers(report);
        let bits = |token| (token as f32).to_bits();
        let events = writes.split(',').filter(|&event| event != "-").map(|event| {
            let (parameter, value) = event.split_once(':').unwrap();
            (parameter.parse().unwrap(), value.parse().unwrap())
        }).collect();
        Row {
            bank: match bank { "A" => 0, "B" => 1, _ => panic!("unknown oracle bank") },
            frame: frame.parse().unwrap(),
            events,
            words: [
                u32::from_str_radix(audio, 16).unwrap(), bits(on), bits(off), bits(gate),
                bits(ack_on), bits(ack_off), released, flags, bits(report_on), bits(report_off), reserved,
            ],
        }
    }).collect();

    let mut banks = [reference::Evaluator::new(&plan), reference::Evaluator::new(&plan)];
    assert!(banks.iter().all(|bank| bank.completion().words() == [0; 4]));
    let mut next = [0; 2];
    let mut trace = String::new();
    for row in &rows {
        assert_eq!(row.frame, next[row.bank]);
        next[row.bank] += 1;
        for word in check_tick(&plan, &mut banks[row.bank], row) {
            use std::fmt::Write as _;
            for byte in word.to_le_bytes() {
                write!(trace, "{byte:02x}").unwrap();
            }
        }
    }
    assert_eq!(next, [16, 7]);

    let partitions: [&[usize]; 2] = [&[3, 3, 4, 6], &[2, 2, 3]];
    for (bank, sizes) in partitions.iter().enumerate() {
        let mut partitioned = reference::Evaluator::new(&plan);
        let schedule: Vec<_> = rows.iter().filter(|row| row.bank == bank).collect();
        let mut start = 0;
        for size in *sizes {
            for row in &schedule[start..start + size] {
                check_tick(&plan, &mut partitioned, row);
            }
            start += size;
        }
        assert_eq!(start, schedule.len());
    }
    println!("C338 raw {trace}");
}
