//! C028 foundation only: admission, raw reference words, exact identity and
//! dependencies. Every table-bearing machine path must refuse before writes.
use musicalqcompiler::{artifact::{self, Backend}, compact, compile, invariants::{self, Scope},
    llvm::{self, IntervalDivisions, Literals, Options}, module, native, native_public,
    plan::{Comparison, Instruction, IntegerArithmetic, Located, Plan, ScalarType,
        MAX_TABLES, MAX_TABLE_ELEMENTS, MAX_TABLE_BYTES, MAX_VALUES},
    public::{self, Layout, LlvmOptions, Storage}, reference::Evaluator};
use musicalqlang::{ir::{Node, Op, Program, Rate, Slot, TableResource, Type, Value, Voice, VoiceGroup}, Span};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const ORACLE: &str = include_str!("../docs/development/C028/fixtures/raw-oracle.json");
const REFUSAL: &str = "table-bearing machine emission is unsupported in C028; immutable storage and address qualification are pending; no fallback";
const STEPS: [u32; 3] = [0x80000000, 0x3f800000, 0xc0000000];

// Restricted reader for the frozen literal-array fixture, not a DSP oracle.
fn array<'a>(source: &'a str, key: &str) -> &'a str {
    let marker = format!("\"{key}\": [");
    source.split_once(marker.as_str()).expect("frozen oracle key").1.split_once(']').expect("array end").0
}
fn words(source: &str, key: &str) -> Vec<u32> {
    array(source, key).split(',').filter(|v| !v.trim().is_empty())
        .map(|v| u32::from_str_radix(v.trim().trim_matches('"'), 16).unwrap()).collect()
}
fn integers(source: &str, key: &str) -> Vec<i32> {
    array(source, key).split(',').filter(|v| !v.trim().is_empty()).map(|v| v.trim().parse().unwrap()).collect()
}
fn boundary(count: usize) -> &'static str {
    let marker = format!("\"count\": {count},");
    ORACLE.split_once(marker.as_str()).unwrap().1.split_once('}').unwrap().0
}
fn located(instruction: Instruction) -> Located { Located { instruction, span: Span::default() } }
fn plan(instructions: Vec<Instruction>, output: usize) -> Plan {
    Plan { delays: vec![], channels: None, name: "TableFoundation".into(), has_input: false,
        values: instructions.into_iter().map(located).collect(),
        state_initial: vec![], state_types: vec![], parameter_initial: vec![],
        completion: None, tables: vec![STEPS.to_vec()], writes: vec![], output }
}
fn indexed(index: i32, table: Vec<u32>) -> Plan {
    let mut p = plan(vec![Instruction::State(0), Instruction::TableRead { resource: 0, index: 0 }], 1);
    p.state_initial = vec![index as u32]; p.state_types = vec![ScalarType::I32]; p.tables = vec![table]; p
}
fn node(op: Op, ty: Type, rate: Rate, owner: Option<&str>) -> Node {
    Node { op, ty, rate, span: Span::default(), owner: owner.map(str::to_owned) }
}
fn program() -> Program {
    Program { host_time: Default::default(), sample_bank: None, sample_lanes: Vec::new(),
        scratch: Vec::new(), scratch_writes: Vec::new(), name: "TableFoundation".into(), inputs: vec![],
        nodes: vec![node(Op::State(0), Type::I32, Rate::Sample, Some("TableFoundation")),
            node(Op::TableRead { resource: 0, index: 0 }, Type::F32, Rate::Sample, None)],
        states: vec![Slot { name: "TableFoundation.index".into(), owner: "TableFoundation".into(),
            initial: Value::I32(-2), span: Span::default() }], params: vec![], writes: vec![], outputs: vec![musicalqlang::ir::Output { name: "y".into(), node: 1 }],
        delays: vec![], delay_writes: vec![], voices: vec![], param_info: BTreeMap::new(),
        completion: None, tables: vec![TableResource { id: 0, name: "steps".into(), elements: STEPS.to_vec() }] }
}
fn program_refuses(p: &Program, label: &str) {
    assert!(p.verify().is_err(), "frontend unexpectedly admitted {label}");
    assert!(Plan::lower(p).is_err(), "compiler unexpectedly admitted {label}");
}
fn plan_refuses(p: &Plan, label: &str) {
    assert!(p.verify().is_err(), "Plan admitted {label}");
    assert!(p.value_types().is_err(), "value types admitted {label}");
    assert!(module::descriptor(p).is_err(), "identity admitted {label}");
    assert!(compact::Context::new(p).is_err(), "compact certificate admitted {label}");
    assert!(invariants::analyze(p).is_err(), "invariant analysis admitted {label}");
}
fn little_endian(words: &[u32]) -> Vec<u8> { words.iter().flat_map(|word| word.to_le_bytes()).collect() }
fn refusal<T>(result: musicalqcompiler::Result<T>, label: &str) {
    match result { Err(message) => assert_eq!(message, REFUSAL, "{label}"), Ok(_) => panic!("machine emission admitted {label}") }
}
fn refused_directory() -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C028"))
        .join("table-refusal-must-not-exist")
}

#[test]
fn signed_boundary_reads_match_frozen_raw_words_for_single_and_three_elements() {
    for (count, table) in [(1, vec![0x80000000]), (3, STEPS.to_vec())] {
        let row = boundary(count); let indices = integers(row, "indices"); let expected = words(row, "words");
        assert_eq!(indices.len(), expected.len());
        for (index, expected) in indices.into_iter().zip(expected) {
            let p = indexed(index, table.clone()); p.verify().unwrap();
            for rate in [8000.0, 48000.0, 192000.0] {
                let mut evaluator = Evaluator::new(&p);
                assert_eq!(evaluator.tick(&p, 123.0, rate).to_bits(), expected, "N={count} index={index}");
                assert_eq!(evaluator.state()[0].to_bits(), index as u32);
            }
        }
    }
    // The singleton fixture has no special storage/end-case exception for 2/3.
    for index in [2, 3] {
        let p = indexed(index, vec![0x80000000]);
        assert_eq!(Evaluator::new(&p).tick(&p, 0.0, 48000.0).to_bits(), 0x80000000);
    }
}

#[test]
fn dynamic_index_reads_precommit_state_and_keeps_resources_and_instances_independent() {
    let mut p = plan(vec![Instruction::State(0), Instruction::IntConstant(1),
        Instruction::IntBinary(IntegerArithmetic::Add, 0, 1),
        Instruction::TableRead { resource: 0, index: 0 }], 3);
    p.state_initial = vec![(-2i32) as u32]; p.state_types = vec![ScalarType::I32]; p.writes = vec![(0, 2)];
    p.verify().unwrap();
    let original = p.tables.clone(); let expected = words(ORACLE, "stepped_words");
    let indices = integers(ORACLE, "stepped_indices"); let after = integers(ORACLE, "state_after_tick");
    assert_eq!(expected.len(), 10); assert_eq!(indices.len(), 10); assert_eq!(after.len(), 10);
    for rate in [8000.0, 48000.0, 192000.0] {
        let mut first = Evaluator::new(&p); let mut second = Evaluator::new(&p);
        for frame in 0..10 {
            assert_eq!(first.state()[0].to_bits(), indices[frame] as u32);
            assert_eq!(first.tick(&p, -99.0, rate).to_bits(), expected[frame], "frame {frame}");
            assert_eq!(first.state()[0].to_bits(), after[frame] as u32);
            assert_eq!(second.state()[0].to_bits(), (-2i32) as u32);
            assert_eq!(p.tables, original);
        }
        assert_eq!(second.tick(&p, 0.0, rate).to_bits(), 0x80000000);
        assert_eq!(second.state()[0].to_bits(), (-1i32) as u32);
        assert_eq!(Evaluator::new(&p).tick(&p, 0.0, rate).to_bits(), 0x80000000);
    }
}

#[test]
fn actual_table_source_lowers_index_state_and_parameter_selection_without_resource_mutation() {
    let source = "table steps: f32[3] = [-0.0, 1.0, -2.0];\n\
        table single: f32[1] = [-0.0];\n\
        processor TableSource {\n\
        param pick: f32 = 1.0; state index: i32 = -2; output y: sample;\n\
        process { y = select(pick > 0.0, table_read(steps, index), table_read(single, index)); index <- index + 1; } }";
    let frontend = musicalqlang::compile(source, None).unwrap(); frontend.verify().unwrap();
    let p = compile(source, None).unwrap();
    assert_eq!(p.tables, [STEPS.to_vec(), vec![0x80000000]]);
    assert_eq!(p.state_types, [ScalarType::I32]); assert_eq!(p.parameter_initial, [0x3f800000]);
    assert_eq!(p.values.iter().filter(|v| matches!(v.instruction, Instruction::TableRead { .. })).count(), 2);
    let original = p.tables.clone(); let descriptor = module::descriptor(&p).unwrap();
    let mut evaluator = Evaluator::new(&p);
    let expected = [0x80000000, 0x80000000, 0x80000000, 0x3f800000,
        0x80000000, 0x80000000, 0x80000000, 0x80000000, 0xc0000000, 0xc0000000];
    for (frame, word) in expected.into_iter().enumerate() {
        if frame == 4 { evaluator.parameters_mut()[0] = 0.0; }
        if frame == 8 { evaluator.parameters_mut()[0] = 1.0; }
        assert_eq!(evaluator.tick(&p, 0.0, 48000.0).to_bits(), word, "selected frame {frame}");
        assert_eq!(evaluator.state()[0].to_bits(), ((frame as i32) - 1) as u32);
        assert_eq!(p.tables, original); assert_eq!(module::descriptor(&p).unwrap(), descriptor);
    }
}

#[test]
fn admission_checks_all_resource_words_including_unreferenced_resources() {
    for word in words(ORACLE, "accepted_words") {
        let mut p = program(); p.tables.push(TableResource { id: 1, name: "unused".into(), elements: vec![word] });
        p.verify().unwrap(); let lowered = Plan::lower(&p).unwrap(); lowered.verify().unwrap();
        assert_eq!(lowered.tables[1], [word]);
        let selected = indexed(0, vec![word]);
        assert_eq!(Evaluator::new(&selected).tick(&selected, 0.0, 48000.0).to_bits(), word);
    }
    for word in words(ORACLE, "refused_words") {
        let mut p = program(); p.tables.push(TableResource { id: 1, name: "unused".into(), elements: vec![word] });
        program_refuses(&p, &format!("unused word {word:08x}"));
        let mut hand = indexed(0, STEPS.to_vec()); hand.tables.push(vec![word]);
        plan_refuses(&hand, &format!("unused hand word {word:08x}"));
    }
}

#[test]
fn resource_id_name_length_count_and_aggregate_budget_admission_is_independent() {
    assert_eq!((MAX_TABLES, MAX_TABLE_ELEMENTS, MAX_TABLE_BYTES), (256, 65536, 1048576));
    let base = program();
    for id in [1, u32::MAX] {
        let mut p = base.clone(); p.tables[0].id = id; program_refuses(&p, "non-dense table ID");
    }
    let mut p = base.clone(); p.tables.push(p.tables[0].clone()); program_refuses(&p, "duplicate resource ID");
    for name in ["", "7first", "two.names", "slash/name", "é", "white space"] {
        let mut p = base.clone(); p.tables[0].name = name.into(); program_refuses(&p, "invalid resource name");
    }
    let mut p = base.clone(); p.tables.push(TableResource { id: 1, name: "steps".into(), elements: vec![0] });
    program_refuses(&p, "duplicate resource name");
    for length in [0, MAX_TABLE_ELEMENTS + 1] {
        let mut p = base.clone(); p.tables[0].elements = vec![0; length]; program_refuses(&p, "resource length");
        let mut hand = indexed(0, STEPS.to_vec()); hand.tables[0] = vec![0; length]; plan_refuses(&hand, "resource length");
    }
    for (count, length) in [(MAX_TABLES + 1, 1), (5, MAX_TABLE_ELEMENTS)] {
        let mut p = base.clone();
        p.tables = (0..count).map(|id| TableResource { id: id as u32, name: format!("table_{id}"), elements: vec![0; length] }).collect();
        program_refuses(&p, "resource count/aggregate bytes");
        let mut hand = indexed(0, vec![0]); hand.tables = vec![vec![0; length]; count]; plan_refuses(&hand, "resource count/aggregate bytes");
    }
    // Exact admitted upper bounds are hand-built IR: no claim that the source
    // tokenizer permits a 65536-literal declaration in its smaller token budget.
    for (count, length) in [(MAX_TABLES, 1), (1, MAX_TABLE_ELEMENTS), (4, MAX_TABLE_ELEMENTS)] {
        let mut p = base.clone();
        p.tables = (0..count).map(|id| TableResource { id: id as u32, name: format!("table_{id}"), elements: vec![0; length] }).collect();
        p.verify().unwrap(); let lowered = Plan::lower(&p).unwrap(); lowered.verify().unwrap();
        assert_eq!(lowered.tables.len(), count); assert_eq!(lowered.tables[0].len(), length);
    }
    let mut last = vec![0; MAX_TABLE_ELEMENTS]; last[0] = 0x80000000; last[MAX_TABLE_ELEMENTS - 1] = 0x41000000;
    for (index, expected) in [(i32::MIN, 0x80000000), (0, 0x80000000), (65535, 0x41000000), (65536, 0x41000000), (i32::MAX, 0x41000000)] {
        let p = indexed(index, last.clone()); p.verify().unwrap();
        assert_eq!(Evaluator::new(&p).tick(&p, 0.0, 48000.0).to_bits(), expected);
    }
}

#[test]
fn malformed_table_dependencies_types_and_program_bounds_are_refused() {
    for (resource, index) in [(1, 0), (u32::MAX, 0), (0, 1), (0, 2), (0, usize::MAX)] {
        let mut p = program(); p.nodes[1].op = Op::TableRead { resource, index }; program_refuses(&p, "table resource/dependency");
        let mut hand = indexed(0, STEPS.to_vec()); hand.values[1].instruction = Instruction::TableRead { resource, index };
        plan_refuses(&hand, "table resource/dependency");
    }
    for (value, ty, instruction) in [(Value::F32(0.0), Type::F32, Instruction::Constant(0)),
        (Value::Bool(false), Type::Bool, Instruction::BoolConstant(false))] {
        let mut p = program(); p.nodes[0] = node(Op::Constant(value), ty, Rate::Constant, None);
        p.nodes[1].rate = Rate::Constant; program_refuses(&p, "non-I32 index");
        let mut hand = indexed(0, STEPS.to_vec()); hand.values[0].instruction = instruction; plan_refuses(&hand, "non-I32 index");
    }
    let mut p = program(); p.nodes[1].ty = Type::I32; program_refuses(&p, "non-F32 read result");
    let mut p = program(); p.nodes[1].rate = Rate::Constant; program_refuses(&p, "incorrect read rate");
    let mut p = program(); p.tables.clear(); program_refuses(&p, "missing resource");
    let mut hand = indexed(0, STEPS.to_vec()); hand.tables.clear(); plan_refuses(&hand, "missing resource");
    for missing in [false, true] {
        let mut p = program(); if missing { p.nodes.clear(); } else { p.outputs[0].node = p.nodes.len(); }
        program_refuses(&p, "empty/missing output");
        let mut hand = indexed(0, STEPS.to_vec()); if missing { hand.values.clear(); } else { hand.output = hand.values.len(); }
        plan_refuses(&hand, "empty/missing output");
    }
    let mut large = program(); large.nodes.resize(MAX_VALUES, node(Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None));
    large.verify().unwrap(); Plan::lower(&large).unwrap().verify().unwrap();
    large.nodes.push(node(Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None));
    assert!(large.verify().unwrap_err().to_string().contains("IR declared resource bound exceeded"));
    assert!(Plan::lower(&large).unwrap_err().contains("invalid compiler Program value/output bound"));
    let mut hand = indexed(0, STEPS.to_vec()); hand.values.resize(MAX_VALUES, located(Instruction::Constant(0)));
    hand.verify().unwrap(); hand.values.push(located(Instruction::Constant(0))); plan_refuses(&hand, "compiler value bound");
    let mut admitted_storage = program();
    admitted_storage.states = (0..1024).map(|id| Slot { name: format!("TableFoundation.state_{id}"), owner: "TableFoundation".into(),
        initial: Value::I32(0), span: Span::default() }).collect();
    admitted_storage.params = (0..1024).map(|id| Slot { name: format!("TableFoundation.param_{id}"), owner: "TableFoundation".into(),
        initial: Value::F32(0.0), span: Span::default() }).collect();
    admitted_storage.verify().unwrap(); Plan::lower(&admitted_storage).unwrap().verify().unwrap();
    for parameters in [false, true] {
        let mut p = program();
        let slots: Vec<_> = (0..1025).map(|id| Slot { name: format!("TableFoundation.slot_{id}"), owner: "TableFoundation".into(),
            initial: if parameters { Value::F32(0.0) } else { Value::I32(0) }, span: Span::default() }).collect();
        if parameters { p.params = slots; } else { p.states = slots; }
        program_refuses(&p, "storage bound");
        let mut hand = indexed(0, STEPS.to_vec());
        if parameters { hand.parameter_initial = vec![0; 1025]; }
        else { hand.state_initial = vec![0; 1025]; hand.state_types = vec![ScalarType::I32; 1025]; }
        plan_refuses(&hand, "storage bound");
    }
}

#[test]
fn v4_all_f32_state_identity_matches_independent_complete_word_sequence() {
    let mut p = plan(vec![Instruction::IntConstant(-1), Instruction::TableRead { resource: 0, index: 0 }], 1);
    p.state_initial = vec![0x80000000]; p.parameter_initial = vec![0x3f000000]; p.writes = vec![(0, 1)];
    p.tables.push(vec![0x41000000]);
    let expected = little_endian(&[
        4, 0, 2, 1, 1, 1, 1,
        23, 0xffffffff, 0, 0, 35, 0, 0, 0,
        0, 0x80000000, 0x3f000000, 0, 1,
        2, 3, 0x80000000, 0x3f800000, 0xc0000000, 1, 0x41000000,
    ]);
    let header = little_endian(&[0x3143514d, 172, 1, 0, 5, 1, 1, 4096, 1024, 0x9fc0, 0, 1, 1, 108, 0, 0]);
    let full: Vec<u8> = header.into_iter().chain(expected.iter().copied()).collect();
    assert_eq!(module::identity(&p).unwrap(), expected); assert_eq!(module::descriptor(&p).unwrap(), full);
    assert!(p.dump().contains("scalar-tick-v4")); assert!(p.dump().contains("state_types [F32]"));
    assert!(p.dump().contains("tables [[2147483648, 1065353216, 3221225472], [1090519040]]"));
    let mut explicit = p.clone(); explicit.state_types = vec![ScalarType::F32];
    assert_eq!(module::descriptor(&explicit).unwrap(), full);
}

#[test]
fn v4_mixed_persistent_kinds_and_deferred_writes_match_independent_words() {
    let mut p = plan(vec![Instruction::State(1), Instruction::TableRead { resource: 0, index: 0 },
        Instruction::State(2), Instruction::Not(2), Instruction::IntConstant(1)], 1);
    p.state_initial = vec![0x80000000, i32::MIN as u32, 1]; p.state_types = vec![ScalarType::F32, ScalarType::I32, ScalarType::Bool];
    p.parameter_initial = vec![0x3f800000]; p.writes = vec![(0, 1), (1, 4), (2, 3)];
    let expected = little_endian(&[
        4, 0, 5, 3, 1, 3, 1,
        4, 1, 0, 0, 35, 0, 0, 0, 4, 2, 0, 0, 17, 2, 0, 0, 23, 1, 0, 0,
        0, 1, 2, 0x80000000, 0x80000000, 1, 0x3f800000, 0, 1, 1, 4, 2, 3,
        1, 3, 0x80000000, 0x3f800000, 0xc0000000,
    ]);
    let header = little_endian(&[0x3143514d, 244, 1, 0, 10, 3, 1, 4096, 1024, 0x9fc0, 0, 1, 1, 180, 0, 0]);
    assert_eq!(module::identity(&p).unwrap(), expected);
    assert_eq!(module::descriptor(&p).unwrap(), header.into_iter().chain(expected).collect::<Vec<_>>());
    let mut evaluator = Evaluator::new(&p);
    assert_eq!(evaluator.tick(&p, 0.0, 48000.0).to_bits(), 0x80000000);
    assert_eq!(evaluator.state().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), [0x80000000, 1, 0]);
    assert_eq!(evaluator.tick(&p, 0.0, 48000.0).to_bits(), 0x3f800000);
    assert_eq!(evaluator.state().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), [0x3f800000, 1, 1]);
}

#[test]
fn v4_persistent_kind_initial_word_and_table_read_commit_mismatches_are_refused() {
    let base = indexed(-1, STEPS.to_vec());
    for mutation in 0..6 {
        let mut p = base.clone();
        match mutation {
            0 => p.state_types = vec![ScalarType::I32, ScalarType::F32],
            1 => { p.state_types = vec![ScalarType::Bool]; p.state_initial = vec![2]; },
            2 => p.writes = vec![(0, 1)], // F32 table result into an I32 slot.
            3 => p.writes = vec![(1, 0)],
            4 => p.writes = vec![(0, p.values.len())],
            _ => p.writes = vec![(0, 0), (0, 0)],
        }
        plan_refuses(&p, "v4 persistent kind/commit");
    }
}

#[test]
fn empty_resources_preserve_frozen_v1_v3_and_handwritten_v2_full_descriptors() {
    for (source, descriptor, version) in [
        (include_str!("../docs/development/C028/fixtures/gain.aud"), include_bytes!("../docs/development/C028/fixtures/gain.descriptor.bin").as_slice(), 1u32),
        (include_str!("../docs/development/C028/fixtures/pulse.aud"), include_bytes!("../docs/development/C028/fixtures/pulse.descriptor.bin").as_slice(), 3u32),
    ] {
        let p = compile(source, None).unwrap(); assert!(p.tables.is_empty());
        assert_eq!(module::identity_version(&p), version); assert_eq!(module::descriptor(&p).unwrap(), descriptor);
    }
    let mut p = plan(vec![Instruction::BoolConstant(false), Instruction::Constant(0x80000000),
        Instruction::Constant(0x3f800000), Instruction::Select(0, 1, 2)], 3);
    p.tables.clear(); p.state_initial = vec![0xbf000000]; p.parameter_initial = vec![0x3f000000]; p.writes = vec![(0, 3)];
    let expected = little_endian(&[
        2, 0, 4, 1, 1, 1, 3,
        10, 0, 0, 0, 0, 0x80000000, 0, 0, 0, 0x3f800000, 0, 0, 22, 0, 1, 2,
        0xbf000000, 0x3f000000, 0, 3,
    ]);
    let header = little_endian(&[0x3143514d, 172, 1, 0, 7, 1, 1, 4096, 1024, 0x9fc0, 0, 1, 1, 108, 0, 0]);
    assert_eq!(module::identity_version(&p), 2); assert_eq!(module::identity(&p).unwrap(), expected);
    assert_eq!(module::descriptor(&p).unwrap(), header.into_iter().chain(expected).collect::<Vec<_>>());
}

#[test]
fn folded_unused_resources_still_bind_complete_identity_and_exact_program_admission() {
    let mut source = program(); source.nodes[0] = node(Op::Constant(Value::I32(i32::MIN)), Type::I32, Rate::Constant, None);
    source.nodes[1].rate = Rate::Constant;
    source.tables.push(TableResource { id: 1, name: "unused".into(), elements: vec![0x41000000] });
    let resources: Vec<_> = source.tables.iter().map(|t| t.elements.clone()).collect();
    source.fold_constants().unwrap(); source.eliminate_dead().unwrap();
    assert!(!source.nodes.iter().any(|n| matches!(n.op, Op::TableRead { .. })));
    assert_eq!(source.tables.iter().map(|t| t.elements.clone()).collect::<Vec<_>>(), resources);
    let p = Plan::lower(&source).unwrap(); assert_eq!(p.tables, resources); assert_eq!(module::identity_version(&p), 4);
    let original = module::descriptor(&p).unwrap(); let certificate = compact::Context::new(&p).unwrap();
    let layout = Layout::new(&source, &p).unwrap(); assert_eq!(layout.state_bytes, 20);
    for mutation in 0..3 {
        let mut changed = source.clone();
        match mutation { 0 => changed.tables[1].elements[0] = 0x41800000,
            1 => changed.tables[1].elements.push(0), _ => { changed.tables.swap(0, 1); changed.tables[0].id = 0; changed.tables[1].id = 1; } }
        let different = Plan::lower(&changed).unwrap(); assert_ne!(module::descriptor(&different).unwrap(), original);
        assert!(certificate.verify(&different).is_err()); assert!(Layout::new(&source, &different).is_err());
        let other_layout = Layout::new(&changed, &different).unwrap();
        assert_eq!(other_layout.state_bytes, layout.state_bytes); assert_eq!(other_layout.fingerprint, layout.fingerprint);
        assert_eq!(different.context_words(), p.context_words());
    }
    let mut renamed = source.clone(); renamed.tables[0].name = "renamed".into();
    assert_eq!(module::descriptor(&Plan::lower(&renamed).unwrap()).unwrap(), original);
    Layout::new(&renamed, &p).unwrap();
}

#[test]
fn compact_liveness_retains_index_through_the_table_read_definition() {
    let mut p = plan(vec![Instruction::State(0), Instruction::IntConstant(1),
        Instruction::IntBinary(IntegerArithmetic::Add, 0, 1), Instruction::Constant(0x3f800000),
        Instruction::TableRead { resource: 0, index: 0 }, Instruction::TableRead { resource: 0, index: 2 }], 5);
    p.state_initial = vec![0]; p.state_types = vec![ScalarType::I32];
    let context = compact::Context::new(&p).unwrap();
    assert_eq!(context.last_uses, [4, 2, 5, 3, 4, 6]);
    for value in 1..=4 { assert_ne!(context.offsets[0], context.offsets[value]); }
    assert_ne!(context.offsets[2], context.offsets[5]);
    let mut shortened = context.clone(); shortened.last_uses[0] = 2; assert!(shortened.verify(&p).is_err());
    let mut aliased = context.clone(); aliased.offsets[4] = aliased.offsets[0]; assert!(aliased.verify(&p).is_err());
}

#[test]
fn table_read_inherits_index_scope_and_eager_dependency_facts_without_mutable_storage() {
    let mut p = plan(vec![Instruction::IntConstant(0), Instruction::TableRead { resource: 0, index: 0 },
        Instruction::State(0), Instruction::TableRead { resource: 0, index: 2 },
        Instruction::Parameter(0), Instruction::Constant(0), Instruction::Compare(Comparison::Gt, 4, 5),
        Instruction::IntConstant(1), Instruction::Select(6, 7, 0), Instruction::TableRead { resource: 0, index: 8 },
        Instruction::Input, Instruction::SampleRate, Instruction::Binary(musicalqcompiler::plan::Arithmetic::Add, 10, 11),
        Instruction::Compare(Comparison::Gt, 12, 4), Instruction::Select(13, 2, 8),
        Instruction::TableRead { resource: 0, index: 14 }], 15);
    p.has_input = true; p.state_initial = vec![0]; p.state_types = vec![ScalarType::I32]; p.parameter_initial = vec![0];
    let analysis = invariants::analyze(&p).unwrap();
    for (id, scope, input, rate, parameters, states, strict) in [
        (1, Scope::Static, false, false, vec![], vec![], false),
        (3, Scope::Sample, false, false, vec![], vec![0], false),
        (9, Scope::EventInterval, false, false, vec![0], vec![], true),
        (15, Scope::Sample, true, true, vec![0], vec![0], true),
    ] {
        let fact = &analysis.values()[id]; assert_eq!(fact.scope(), scope); assert_eq!(fact.input(), input);
        assert_eq!(fact.sample_rate(), rate); assert_eq!(fact.parameters().collect::<Vec<_>>(), parameters);
        assert_eq!(fact.states().collect::<Vec<_>>(), states); assert_eq!(fact.strict_fp_dependency(), strict);
        assert!(!fact.local_strict_fp()); assert!(!fact.local_storage_read());
    }
    assert!(analysis.written_states().is_empty());
}

// Both voice bodies share declaration resource 0. Nodes 1..6 are an unused,
// valid input-to-I32 cone used only to plant the forbidden-rest counterexample.
fn table_voices(rest: bool) -> Program {
    let mut p = program(); p.inputs = vec!["x".into()];
    let group = "TableFoundation.bank";
    let owners = [format!("{group}[0]"), format!("{group}[1]")];
    p.states = owners.iter().map(|owner| Slot { name: format!("{owner}.index"), owner: owner.clone(),
        initial: Value::I32(1), span: Span::default() }).collect();
    p.params = owners.iter().map(|owner| Slot { name: format!("{owner}.note"), owner: owner.clone(),
        initial: Value::F32(1.0), span: Span::default() }).collect();
    p.nodes = vec![
        node(Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None), // 0 fold seed
        node(Op::Input(0), Type::F32, Rate::Sample, None), // 1
        node(Op::Constant(Value::F32(0.0)), Type::F32, Rate::Constant, None), // 2
        node(Op::Binary(">".into(), 1, 2), Type::Bool, Rate::Sample, None), // 3
        node(Op::Constant(Value::I32(0)), Type::I32, Rate::Constant, None), // 4
        node(Op::Constant(Value::I32(1)), Type::I32, Rate::Constant, None), // 5
        node(Op::Select(3, 5, 4), Type::I32, Rate::Sample, None), // 6 unused input index
        node(Op::State(0), Type::I32, Rate::Sample, Some(&owners[0])), // 7
        node(Op::Parameter(0), Type::F32, Rate::Parameter, Some(&owners[0])), // 8
        node(Op::Binary(">".into(), 8, 2), Type::Bool, Rate::Parameter, None), // 9
        node(Op::Select(9, 7, 4), Type::I32, Rate::Sample, None), // 10 own state/note index
        node(Op::TableRead { resource: 0, index: 10 }, Type::F32, Rate::Sample, None), // 11 voice0 output
        node(Op::Binary("<".into(), 11, 2), Type::Bool, Rate::Sample, None), // 12 voice0 rest
        node(Op::Binary("+".into(), 0, 11), Type::F32, Rate::Sample, None), // 13 first addition
        node(Op::Select(12, 0, 13), Type::F32, Rate::Sample, None), // 14 gated first sum
        node(Op::State(1), Type::I32, Rate::Sample, Some(&owners[1])), // 15
        node(Op::Parameter(1), Type::F32, Rate::Parameter, Some(&owners[1])), // 16
        node(Op::Binary(">".into(), 16, 2), Type::Bool, Rate::Parameter, None), // 17
        node(Op::Select(17, 15, 4), Type::I32, Rate::Sample, None), // 18 own state/note index
        node(Op::TableRead { resource: 0, index: 18 }, Type::F32, Rate::Sample, None), // 19 voice1 output
        node(Op::Binary("<".into(), 19, 2), Type::Bool, Rate::Sample, None), // 20 voice1 rest
        node(Op::Binary("+".into(), if rest { 14 } else { 13 }, 19), Type::F32, Rate::Sample, None), // 21
        node(Op::Select(20, 14, 21), Type::F32, Rate::Sample, None), // 22 gated final sum
    ];
    p.outputs[0].node = if rest { 22 } else { 21 };
    p.voices = vec![VoiceGroup { name: group.into(), processor: "TableVoice".into(), notes: vec![vec![0], vec![1]], shared: vec![],
        voices: vec![Voice { owner: owners[0].clone(), completion: None, states: vec![0], delays: vec![], outputs: vec![11], rest: rest.then_some(12) },
            Voice { owner: owners[1].clone(), completion: None, states: vec![1], delays: vec![], outputs: vec![19], rest: rest.then_some(20) }],
        sums: vec![p.outputs[0].node], span: Span::default() }];
    p
}

#[test]
fn table_index_dependency_walk_preserves_voice_state_note_and_rest_ownership() {
    for rest in [false, true] {
        let p = table_voices(rest); p.verify().unwrap(); let lowered = Plan::lower(&p).unwrap();
        assert_eq!(lowered.tables, [STEPS.to_vec()]);
        assert_eq!(lowered.values.iter().filter(|v| matches!(v.instruction, Instruction::TableRead { resource: 0, .. })).count(), 2);
        assert_eq!(Evaluator::new(&lowered).tick(&lowered, 9.0, 48000.0).to_bits(), 0x40000000);
    }
    for note in [false, true] {
        let mut p = table_voices(false);
        let (id, op, owner, message) = if note {
            (16, Op::Parameter(0), p.params[0].owner.clone(), "voice reads sibling note")
        } else { (15, Op::State(0), p.states[0].owner.clone(), "voice reads sibling state") };
        p.nodes[id].op = op; p.nodes[id].owner = Some(owner);
        // Typed IR/read ownership remains valid. Only the compiler's complete
        // voice graph walk can reject the foreign dependency behind TableRead.
        p.verify().unwrap();
        let error = Plan::lower(&p).err().expect("sibling table index must be rejected");
        assert!(error.contains(message), "wrong refusal: {error}");
    }
    let mut p = table_voices(true); p.nodes[19].op = Op::TableRead { resource: 0, index: 6 };
    p.verify().unwrap();
    let error = Plan::lower(&p).err().expect("input-derived table index must not enter rest");
    assert!(error.contains("rest reads input/delay"), "wrong refusal: {error}");
    for note in [false, true] {
        let mut p = table_voices(true);
        let (id, op, owner, message) = if note {
            (16, Op::Parameter(0), p.params[0].owner.clone(), "rest reads foreign/child parameter")
        } else { (15, Op::State(0), p.states[0].owner.clone(), "rest reads foreign/child state") };
        p.nodes[id].op = op; p.nodes[id].owner = Some(owner); p.verify().unwrap();
        let error = Plan::lower(&p).err().expect("foreign table index must not enter rest");
        assert!(error.contains(message), "wrong refusal: {error}");
    }
}

#[test]
fn every_table_bearing_emitter_refuses_dynamic_and_folded_unused_resources() {
    let dynamic = program(); let mut folded = dynamic.clone();
    folded.nodes[0] = node(Op::Constant(Value::I32(1)), Type::I32, Rate::Constant, None);
    folded.nodes[1].rate = Rate::Constant; folded.fold_constants().unwrap(); folded.eliminate_dead().unwrap();
    for source in [&dynamic, &folded] {
        let p = Plan::lower(source).unwrap();
        refusal(native::encode(&p), "native tick"); refusal(native::encode_block(&p), "native block");
        refusal(native::encode_allocated(&p), "allocated native tick"); refusal(native::encode_block_allocated(&p), "allocated native block");
        refusal(native::allocation_report(&p), "native allocation report"); refusal(llvm::emit(&p), "default LLVM");
        for literals in [Literals::Legacy, Literals::Interned] {
            refusal(llvm::emit_with_literals(&p, literals), "LLVM literals");
            for tick_noimplicitfloat in [false, true] {
                let options = Options { literals, tick_noimplicitfloat };
                refusal(llvm::emit_with_options(&p, options), "LLVM tick options");
                for policy in [IntervalDivisions::Legacy, IntervalDivisions::FirstFrame] {
                    refusal(llvm::emit_with_interval_divisions(&p, options, policy), "LLVM interval policy");
                }
            }
        }
        for layout in [Layout::new(source, &p).unwrap(), Layout::new_compact(source, &p).unwrap(), Layout::new_ssa(source, &p).unwrap()] {
            layout.verify(&p).unwrap();
            refusal(native_public::encode(&p, &layout), "native public ordinary");
            refusal(native_public::encode_with_events(&p, &layout), "native public events");
            refusal(public::emit_llvm(&p, &layout), "public LLVM ordinary");
            refusal(public::emit_llvm_with_events(&p, &layout), "public LLVM events");
            for literals in [Literals::Legacy, Literals::Interned] {
                refusal(public::emit_llvm_with_literals(&p, &layout, literals), "public LLVM literals");
                refusal(public::emit_llvm_with_events_and_literals(&p, &layout, literals), "public LLVM events literals");
                for recompute_copy_pointers in [false, true] {
                    let options = LlvmOptions { literals, recompute_copy_pointers };
                    refusal(public::emit_llvm_with_options(&p, &layout, options), "public LLVM pointer options");
                    refusal(public::emit_llvm_with_events_and_options(&p, &layout, options), "public LLVM event pointer options");
                }
            }
        }
    }
}

#[test]
fn table_artifact_entrypoints_refuse_before_claiming_output_namespace_or_resolving_tools() {
    let dynamic = program(); let mut folded = dynamic.clone();
    folded.nodes[0] = node(Op::Constant(Value::I32(1)), Type::I32, Rate::Constant, None);
    folded.nodes[1].rate = Rate::Constant; folded.fold_constants().unwrap(); folded.eliminate_dead().unwrap();
    let directory = refused_directory(); assert!(!directory.exists(), "refusal namespace must begin absent");
    for source in [&dynamic, &folded] {
        let p = Plan::lower(source).unwrap();
        for backend in [Backend::Native, Backend::NativeAllocated, Backend::Llvm] {
            for opt in [0, 3] {
                refusal(artifact::build(&p, backend, &directory, opt), "internal build");
                refusal(artifact::build_with_literals(&p, backend, &directory, opt, Literals::Legacy), "internal literal build");
                refusal(artifact::build_with_llvm_options(&p, backend, &directory, opt, Options::default()), "internal options build");
                refusal(artifact::build_with_interval_divisions(&p, backend, &directory, opt, Options::default(), IntervalDivisions::Legacy), "internal interval build");
                refusal(public::build(source, backend, &directory, opt), "public build");
                refusal(public::build_with_events(source, backend, &directory, opt), "public events build");
                assert!(!directory.exists(), "refusal wrote namespace");
            }
        }
        for (backend, storage, literals, recompute_copy_pointers) in [
            (Backend::Native, Storage::Legacy, Literals::Legacy, false),
            (Backend::Native, Storage::Compact, Literals::Legacy, false),
            (Backend::Llvm, Storage::Legacy, Literals::Legacy, false),
            (Backend::Llvm, Storage::Ssa, Literals::Legacy, false),
            (Backend::Llvm, Storage::Ssa, Literals::Interned, false),
            (Backend::Llvm, Storage::Ssa, Literals::Interned, true),
        ] {
            for events in [false, true] {
                refusal(public::build_with_options(source, backend, &directory, 3, events, storage), "public storage build");
                refusal(public::build_with_literals(source, backend, &directory, 3, events, storage, literals), "public literal build");
                refusal(public::build_with_llvm_options(source, backend, &directory, 3, events, storage,
                    LlvmOptions { literals, recompute_copy_pointers }), "public complete options build");
                assert!(!directory.exists(), "refusal wrote namespace");
            }
        }
    }
}
