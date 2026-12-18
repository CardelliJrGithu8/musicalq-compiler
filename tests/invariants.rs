//! C021: handwritten dependency provenance controls only. No backend or evaluator.
use musicalqcompiler::{invariants::{self, Analysis, Scope}, module,
    plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, Located, Plan, ScalarType, MAX_VALUES}};
use musicalqlang::{ir::Rate, Span};
use std::{fs, path::{Path, PathBuf}};

fn make_plan(name: &str, instructions: Vec<Instruction>, output: usize) -> Plan {
    Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: name.into(), has_input: true,
        values: instructions.into_iter().enumerate().map(|(i, instruction)| Located {
            instruction, span: Span { start: i * 3, end: i * 3 + 2 },
        }).collect(), state_initial: vec![0, 0, 0],
        state_types: vec![ScalarType::F32, ScalarType::I32, ScalarType::Bool],
        parameter_initial: vec![0, 0], writes: vec![], output }
}

fn retained(name: &str, plan: &Plan, analysis: &Analysis) {
    let directory = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C021"))
        .join("invariants").join(name);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("plan.txt"), plan.dump()).unwrap();
    fs::write(directory.join("analysis.json"), analysis.json()).unwrap();
    fs::write(directory.join("descriptor.bin"), module::descriptor(plan).unwrap()).unwrap();
}

#[derive(Clone, Copy)]
struct Expected {
    scope: Scope, input: bool, rate: bool, parameters: &'static [usize], states: &'static [usize],
    local_fp: bool, inherited_fp: bool, storage: bool,
}
fn expected(scope: Scope, input: bool, rate: bool, parameters: &'static [usize], states: &'static [usize],
    local_fp: bool, inherited_fp: bool, storage: bool) -> Expected {
    Expected { scope, input, rate, parameters, states, local_fp, inherited_fp, storage }
}
fn check(analysis: &Analysis, id: usize, expected: Expected) {
    let actual = &analysis.values()[id];
    assert_eq!(actual.scope(), expected.scope, "v{id} scope");
    assert_eq!(actual.input(), expected.input, "v{id} input");
    assert_eq!(actual.sample_rate(), expected.rate, "v{id} sample rate");
    assert_eq!(actual.parameters().collect::<Vec<_>>(), expected.parameters, "v{id} parameters");
    assert_eq!(actual.states().collect::<Vec<_>>(), expected.states, "v{id} states");
    assert_eq!(actual.local_strict_fp(), expected.local_fp, "v{id} local strict FP");
    assert_eq!(actual.strict_fp_dependency(), expected.inherited_fp, "v{id} strict FP dependency");
    assert_eq!(actual.local_storage_read(), expected.storage, "v{id} local storage read");
}

fn handwritten() -> Plan {
    use Instruction::*;
    let mut result = make_plan("HandwrittenProvenance", vec![
        Constant(0), SampleRate, Parameter(0), Parameter(1), State(0), State(1), State(2), Input,
        Binary(Arithmetic::Div, 2, 1), Neg(8), Compare(Comparison::Lt, 2, 3), Not(10),
        Boolean(BooleanOp::And, 10, 6), Select(10, 8, 7), BoolConstant(false), Select(14, 0, 4),
        IntConstant(1), IntNeg(16), IntBinary(IntegerArithmetic::Add, 5, 16),
        IntCompare(Comparison::Gt, 18, 16), ToF32(18), Select(19, 8, 20),
        Binary(Arithmetic::Sub, 2, 2), Binary(Arithmetic::Mul, 7, 0), Select(10, 2, 2),
        Boolean(BooleanOp::Or, 14, 14), Select(25, 16, 17),
    ], 21);
    // This order also controls deterministic global written-slot reporting.
    result.writes = vec![(2, 12), (0, 21), (1, 18)];
    result
}

#[test]
fn handwritten_typed_dag_preserves_all_eager_operands_and_effect_provenance() {
    use Scope::{Static as C, EventInterval as E, Sample as S};
    let plan = handwritten();
    let analysis = invariants::analyze(&plan).unwrap();
    // Independent table in C021/ANALYSIS_DESIGN.md. No derived graph walk creates this oracle.
    let rows = [
        expected(C, false, false, &[], &[], false, false, false),
        expected(E, false, true, &[], &[], false, false, false),
        expected(E, false, false, &[0], &[], false, false, true),
        expected(E, false, false, &[1], &[], false, false, true),
        expected(S, false, false, &[], &[0], false, false, true),
        expected(S, false, false, &[], &[1], false, false, true),
        expected(S, false, false, &[], &[2], false, false, true),
        expected(S, true, false, &[], &[], false, false, false),
        expected(E, false, true, &[0], &[], true, true, false),
        expected(E, false, true, &[0], &[], false, true, false),
        expected(E, false, false, &[0, 1], &[], true, true, false),
        expected(E, false, false, &[0, 1], &[], false, true, false),
        expected(S, false, false, &[0, 1], &[2], false, true, false),
        expected(S, true, true, &[0, 1], &[], false, true, false),
        expected(C, false, false, &[], &[], false, false, false),
        expected(S, false, false, &[], &[0], false, false, false),
        expected(C, false, false, &[], &[], false, false, false),
        expected(C, false, false, &[], &[], false, false, false),
        expected(S, false, false, &[], &[1], false, false, false),
        expected(S, false, false, &[], &[1], false, false, false),
        expected(S, false, false, &[], &[1], true, true, false),
        expected(S, false, true, &[0], &[1], false, true, false),
        expected(E, false, false, &[0], &[], true, true, false),
        expected(S, true, false, &[], &[], true, true, false),
        expected(E, false, false, &[0, 1], &[], false, true, false),
        expected(C, false, false, &[], &[], false, false, false),
        expected(C, false, false, &[], &[], false, false, false),
    ];
    assert_eq!(analysis.values().len(), rows.len());
    for (id, row) in rows.into_iter().enumerate() { check(&analysis, id, row); }
    assert_eq!(analysis.written_states(), &[0, 1, 2]);
    retained("handwritten", &plan, &analysis);
}

#[test]
fn slot_bitset_boundaries_and_maximum_dag_keep_exact_distinct_indices() {
    use Instruction::*;
    let mut plan = make_plan("BitsetBoundaries", vec![
        Parameter(63), Parameter(64), Parameter(1023), State(63), State(64), State(1023),
        Binary(Arithmetic::Add, 0, 1), Binary(Arithmetic::Add, 6, 2),
        Binary(Arithmetic::Add, 3, 4), Binary(Arithmetic::Add, 8, 5),
        Binary(Arithmetic::Add, 7, 9), Parameter(63), Binary(Arithmetic::Add, 10, 11),
    ], 12);
    plan.has_input = false;
    plan.state_initial = vec![0; 1024];
    plan.state_types.clear();
    plan.parameter_initial = vec![0; 1024];
    while plan.values.len() < MAX_VALUES {
        let id = plan.values.len();
        plan.values.push(Located { instruction: Neg(id - 1), span: Span { start: id, end: id + 1 } });
    }
    plan.output = MAX_VALUES - 1;
    let analysis = invariants::analyze(&plan).unwrap();
    assert_eq!(analysis.values().len(), MAX_VALUES);
    assert_eq!(analysis.written_states(), &[]);
    for (id, slot) in [(0, 63), (1, 64), (2, 1023), (11, 63)] {
        assert_eq!(analysis.values()[id].parameters().collect::<Vec<_>>(), vec![slot]);
        assert_eq!(analysis.values()[id].states().count(), 0);
    }
    for (id, slot) in [(3, 63), (4, 64), (5, 1023)] {
        assert_eq!(analysis.values()[id].states().collect::<Vec<_>>(), vec![slot]);
        assert_eq!(analysis.values()[id].parameters().count(), 0);
    }
    for id in [10, 12, 64, 1023, MAX_VALUES - 1] {
        let value = &analysis.values()[id];
        assert_eq!(value.scope(), Scope::Sample, "v{id}");
        assert_eq!(value.parameters().collect::<Vec<_>>(), vec![63, 64, 1023], "v{id}");
        assert_eq!(value.states().collect::<Vec<_>>(), vec![63, 64, 1023], "v{id}");
        assert!(!value.input() && !value.sample_rate());
        assert!(value.strict_fp_dependency());
    }
    assert!(!analysis.values()[MAX_VALUES - 1].local_strict_fp());
    assert!(!analysis.values()[MAX_VALUES - 1].local_storage_read());
    retained("slot-boundaries", &plan, &analysis);
}

#[test]
fn invalid_plans_reject_and_written_self_held_unwritten_state_all_stays_sample_scoped() {
    let base = handwritten();
    let mut cases = Vec::new();
    let mut bad = base.clone(); bad.values[8].instruction = Instruction::Binary(Arithmetic::Div, 2, 8); cases.push(("forward", bad));
    let mut bad = base.clone(); bad.values[2].instruction = Instruction::Parameter(2); cases.push(("parameter extent", bad));
    let mut bad = base.clone(); bad.values[4].instruction = Instruction::State(3); cases.push(("state extent", bad));
    let mut bad = base.clone(); bad.has_input = false; cases.push(("generator input", bad));
    let mut bad = base.clone(); bad.output = 14; cases.push(("output type", bad));
    let mut bad = base.clone(); bad.output = bad.values.len(); cases.push(("output extent", bad));
    let mut bad = base.clone(); bad.values[15].instruction = Instruction::Select(14, 0, 6); cases.push(("mixed select", bad));
    let mut bad = base.clone(); bad.state_types.pop(); cases.push(("state type extent", bad));
    let mut bad = base.clone(); bad.state_initial[2] = 2; cases.push(("noncanonical Bool", bad));
    let mut bad = base.clone(); bad.writes.push((0, 0)); cases.push(("duplicate commit", bad));
    let mut bad = base.clone(); bad.writes[0] = (2, 0); cases.push(("commit type", bad));
    let mut bad = base.clone(); bad.values.clear(); cases.push(("empty DAG", bad));
    let mut bad = base.clone(); bad.state_initial = vec![0; 1025]; bad.state_types.clear(); cases.push(("storage bound", bad));
    let mut bad = base.clone(); bad.parameter_initial = vec![0; 1025]; cases.push(("parameter bound", bad));
    let mut bad = base.clone(); bad.values = vec![Located { instruction: Instruction::Constant(0), span: Span::default() }; MAX_VALUES + 1]; cases.push(("DAG bound", bad));
    for (name, plan) in cases {
        let expected = plan.verify().unwrap_err();
        let actual = match invariants::analyze(&plan) { Err(error) => error, Ok(_) => panic!("accepted {name}") };
        assert_eq!(actual, expected, "verifier preflight: {name}");
    }
    let mut plan = make_plan("ConservativeStates", vec![Instruction::Constant(0), Instruction::State(0),
        Instruction::State(1), Instruction::State(2), Instruction::BoolConstant(false),
        Instruction::Select(4, 2, 2)], 3);
    plan.has_input = false;
    plan.state_types.clear();
    plan.parameter_initial.clear();
    plan.writes = vec![(1, 5), (0, 0)];
    let analysis = invariants::analyze(&plan).unwrap();
    assert_eq!(analysis.written_states(), &[0, 1]);
    for (id, slot) in [(1, 0), (2, 1), (3, 2), (5, 1)] {
        check(&analysis, id, expected(Scope::Sample, false, false, &[], match slot { 0 => &[0], 1 => &[1], _ => &[2] }, false, false, id != 5));
    }
    retained("conservative-states", &plan, &analysis);
}

#[test]
fn report_is_repeatable_immutable_and_retains_unused_strict_source_work() {
    const SOURCE: &str = "processor SourceProvenance { input x:f32; param p:f32=4000.0; param ignored:f32=0.0;\n\
        state accumulator:f32=0.0; state unwritten:f32=0.0; output y:f32; process {\n\
        let coefficient=p/sample_rate; let unused=1.0/0.0; let dormant=select(false,x,unwritten);\n\
        let next=accumulator+coefficient; y=next; accumulator <- next; } }\n";
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let before = (plan.dump(), module::descriptor(&plan).unwrap());
    let first = invariants::analyze(&plan).unwrap();
    let second = invariants::analyze(&plan).unwrap();
    assert_eq!(first.json(), second.json());
    assert_eq!(before, (plan.dump(), module::descriptor(&plan).unwrap()));
    assert_eq!(first.values().len(), program.nodes.len());
    assert_eq!(first.written_states(), &[0]);
    // Independent preexisting frontend annotations are a supplementary differential;
    // the first test's explicit table is the separate dependency oracle.
    for (id, node) in program.nodes.iter().enumerate() {
        assert_eq!(first.values()[id].scope(), match node.rate {
            Rate::Constant => Scope::Static, Rate::Prepare | Rate::Parameter => Scope::EventInterval,
            Rate::Sample => Scope::Sample,
        }, "frontend rate at v{id}");
    }
    let coefficient = plan.values.iter().position(|value| match value.instruction {
        Instruction::Binary(Arithmetic::Div, a, b) => matches!(plan.values[a].instruction, Instruction::Parameter(0))
            && matches!(plan.values[b].instruction, Instruction::SampleRate), _ => false,
    }).unwrap();
    check(&first, coefficient, expected(Scope::EventInterval, false, true, &[0], &[], true, true, false));
    let unused = plan.values.iter().position(|value| match value.instruction {
        Instruction::Binary(Arithmetic::Div, a, b) => matches!(plan.values[a].instruction, Instruction::Constant(0x3f800000))
            && matches!(plan.values[b].instruction, Instruction::Constant(0)), _ => false,
    }).unwrap();
    check(&first, unused, expected(Scope::Static, false, false, &[], &[], true, true, false));
    let dormant = plan.values.iter().position(|value| match value.instruction {
        Instruction::Select(c, a, b) => matches!(plan.values[c].instruction, Instruction::BoolConstant(false))
            && matches!(plan.values[a].instruction, Instruction::Input)
            && matches!(plan.values[b].instruction, Instruction::State(1)), _ => false,
    }).unwrap();
    check(&first, dormant, expected(Scope::Sample, true, false, &[], &[1], false, false, false));
    retained("source", &plan, &first);
    let directory = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C021"))
        .join("invariants").join("source");
    fs::write(directory.join("source.aud"), SOURCE).unwrap();

    // Analysis never needs to interpret these words as floating-point values.
    let mut words = make_plan("Quoted \"name\"\n\t\\\u{0001}", vec![Instruction::Constant(0x80000000),
        Instruction::Constant(1), Instruction::Constant(0x7f800001), Instruction::Neg(2)], 3);
    words.has_input = false; words.state_initial.clear(); words.state_types.clear(); words.parameter_initial.clear();
    let original = module::descriptor(&words).unwrap();
    let words_analysis = invariants::analyze(&words).unwrap();
    for id in 0..4 { check(&words_analysis, id, expected(Scope::Static, false, false, &[], &[], false, false, false)); }
    assert_eq!(original, module::descriptor(&words).unwrap());
    let json = words_analysis.json();
    assert!(json.contains("\"processor\":\"Quoted \\\"name\\\"\\u000a\\u0009\\\\\\u0001\""));
    assert!(!json.contains('\u{0001}'));
    assert_eq!(json, invariants::analyze(&words).unwrap().json());
    retained("raw-words", &words, &words_analysis);
}
