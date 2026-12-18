//! CL17 value-bound regressions, updated by C153 to the reviewed language frontier of 65,536 source nodes.
//! The lowered Plan has the same explicit value budget; fixed-delay expansion and backend limits remain separate.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, llvm::{self, IntervalDivisions, Literals, Options},
    module, plan::{Arithmetic, Instruction, Located, Plan, MAX_VALUES}, reference::Evaluator};
use musicalqlang::{ir::MAX_NODES, Span};
use std::{fmt::Write, fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL17"))
        .join("value-bound").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

/// A self-playing synth of `voices` voices, each a chain of `lines` operations over two ramps: about
/// `voices * lines * 4` operations after lowering.
fn synth(voices: usize, lines: usize) -> String {
    let mut s = String::from("processor Cell {\n    input freq: f32;\n    state phase: f32 = 0.0;\n    state wobble: f32 = 0.0;\n    output y: sample;\n    process {\n        let p = phase + freq / sample_rate;\n        phase <- select(p >= 1.0, p - 1.0, p);\n        let w = wobble + 0.37 / sample_rate;\n        wobble <- select(w >= 1.0, w - 1.0, w);\n        let a0 = phase * 2.0 - 1.0;\n        let b0 = wobble - 0.5;\n");
    for k in 1..lines {
        let constant = ["0.5", "0.25", "1.5", "-0.75", "0.125", "0.99"][k % 6];
        match k % 4 {
            0 => writeln!(s, "        let a{k} = a{} * {constant} + b0;", k - 1).unwrap(),
            1 => writeln!(s, "        let a{k} = select(a{} > {constant}, a{} * {constant}, b0);", k - 1, k - 1).unwrap(),
            2 => writeln!(s, "        let a{k} = a{} - b0 * {constant};", k - 1).unwrap(),
            _ => writeln!(s, "        let a{k} = (a{} + b0) * {constant};", k - 1).unwrap(),
        }
    }
    writeln!(s, "        y = select(a{0} > 4.0, 4.0, select(a{0} < -4.0, -4.0, a{0}));\n    }}\n}}\n", lines - 1).unwrap();
    let freqs: Vec<String> = (0..voices).map(|voice| format!("{:.3}", 55.0 * 2f64.powf(voice as f64 / 12.0))).collect();
    writeln!(s, "processor Big {{\n    param gain: f32 = 0.02;\n    voices v: Cell[{voices}];\n    output y: sample;\n    process {{\n        y = v(freq: [{}]) * gain;\n    }}\n}}", freqs.join(", ")).unwrap();
    s
}

/// What the reference evaluator computes for a Plan without an input, tick by tick.
fn reference(plan: &Plan, frames: usize) -> Vec<f32> {
    let mut evaluator = Evaluator::new(plan);
    (0..frames).map(|_| evaluator.tick(plan, 0.0, 48000.0)).collect()
}

fn played(dll: &Path, plan: &Plan, mode: ExecutionMode, frames: usize) -> Vec<f32> {
    let mut instance = unsafe { Instance::load(dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(mode);
    let mut output = vec![f32::NAN; frames];
    for block in output.chunks_mut(777) { instance.process(&[], block).unwrap(); }
    output
}

#[test]
fn a_synth_of_sixty_thousand_operations_packs_into_lanes_and_plays_the_reference() {
    // 64 voices of 245 lines: above the old bound of 16,384 several times over, and inside the new one.
    let source = synth(64, 245);
    let program = musicalqlang::compile(&source, Some("Big")).unwrap();
    let plan = compile(&source, Some("Big")).unwrap();
    assert_eq!(plan.values.len(), program.nodes.len());
    assert!(plan.values.len() > 55_000 && plan.values.len() <= MAX_VALUES, "{} values", plan.values.len());
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.dump().contains("64 voices in 16 vector(s) of 4"), "{}", lane.dump().lines().next().unwrap_or(""));
    let frames = 1500;
    let want = reference(&plan, frames);
    assert!(want.iter().any(|sample| *sample != 0.0));
    let root = directory("synth-lanes");
    let built = artifact::build(&plan, Backend::LlvmLanes(lanes::Options::ALL), &root, 3).unwrap();
    for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
        assert_eq!(bits(&played(&built.dll, &plan, mode, frames)), bits(&want), "{mode:?}");
    }
    // The module's identity covers every value: the descriptor holds one record per value.
    assert!(module::descriptor(&plan).unwrap().len() > plan.values.len() * 12);
}

#[test]
fn the_plain_llvm_backend_takes_a_program_above_the_old_bound_with_interned_literals() {
    // 20 voices of 250 lines: about 19,000 values. With one opaque literal per use the block's frame passes one
    // page and the build is refused, with the hint; with interned literals it builds and plays the reference.
    let source = synth(20, 250);
    let plan = compile(&source, Some("Big")).unwrap();
    assert!(plan.values.len() > 16_384 && plan.values.len() < 24_000, "{} values", plan.values.len());
    let refused = artifact::build(&plan, Backend::Llvm, &directory("plain-legacy"), 3).err().unwrap();
    assert!(refused.contains("generated kernel contains an unsupported call") && refused.contains("try --llvm-literals interned, or --backend llvm-lanes"), "{refused}");
    let frames = 1500;
    let want = reference(&plan, frames);
    let options = Options { literals: Literals::Interned, tick_noimplicitfloat: true };
    let built = artifact::build_with_llvm_options(&plan, Backend::Llvm, &directory("plain-interned"), 3, options).unwrap();
    for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
        assert_eq!(bits(&played(&built.dll, &plan, mode, frames)), bits(&want), "{mode:?}");
    }
}

/// A Plan of `count` values: one input and a chain of additions, each of the value before it to itself.
fn chain(count: usize) -> Plan {
    let mut plan = compile("processor Chain {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x + x;\n    }\n}\n", None).unwrap();
    assert!(matches!(plan.values[0].instruction, Instruction::Input) && plan.values.len() == 2);
    while plan.values.len() < count {
        let last = plan.values.len() - 1;
        plan.values.push(Located { instruction: Instruction::Binary(Arithmetic::Add, last, last), span: Span::default() });
    }
    plan.output = plan.values.len() - 1;
    plan
}

#[test]
fn the_bound_matches_the_reviewed_language_and_refuses_excess_values() {
    assert_eq!((MAX_VALUES, MAX_NODES), (65_536, 65_536));
    let mut program = musicalqlang::compile("processor Wide {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x * 0.5;\n    }\n}\n", None).unwrap();
    let filler = program.nodes.iter().find(|node| matches!(node.op, musicalqlang::ir::Op::Constant(_))).unwrap().clone();
    program.nodes.resize(MAX_VALUES, filler.clone());
    program.verify().unwrap();
    let plan = Plan::lower(&program).unwrap();
    assert_eq!(plan.values.len(), 65_536);
    plan.verify().unwrap();
    program.nodes.push(filler);
    assert!(program.verify().unwrap_err().to_string().contains("IR declared resource bound exceeded"));
    assert_eq!(Plan::lower(&program).unwrap_err(), "invalid compiler Program value/output bound: 65537 values exceed this compiler's limit of 65536 (the language admits up to 65536)");
    let mut hand = chain(MAX_VALUES);
    hand.verify().unwrap();
    assert!(module::descriptor(&hand).is_ok() && lanes::plan(&hand, lanes::Options::ALL).is_ok());
    hand.values.push(Located { instruction: Instruction::Constant(0), span: Span::default() });
    let error = hand.verify().unwrap_err();
    assert_eq!(error, "invalid plan value/output bound");
    assert_eq!(llvm::emit_with_interval_divisions(&hand, Options::default(), IntervalDivisions::Legacy).unwrap_err(), error);
    assert_eq!(module::descriptor(&hand).unwrap_err(), error);
    assert!(artifact::build(&hand, Backend::Llvm, &directory("too-many"), 3).is_err() && !directory("too-many").exists());
}

#[test]
fn a_chain_at_the_very_bound_builds_and_doubles_its_input_as_far_as_floats_go() {
    // 65,536 values: the input and 65,535 doublings. Every sample overflows to an infinity of its sign, a zero stays
    // a zero and a NaN stays a NaN; the reference evaluator says so and the kernel agrees, bit for bit.
    let plan = chain(MAX_VALUES);
    let input = [1.0f32, -1.0, 0.0, -0.0, f32::NAN, 1.0e-30, -3.5, f32::MIN_POSITIVE];
    let mut evaluator = Evaluator::new(&plan);
    let want: Vec<f32> = input.iter().map(|sample| evaluator.tick(&plan, *sample, 48000.0)).collect();
    assert_eq!(want[..4], [f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.0]);
    assert!(want[4].is_nan() && want[2].is_sign_positive() && want[3].is_sign_negative());
    let options = Options { literals: Literals::Interned, tick_noimplicitfloat: true };
    let built = artifact::build_with_llvm_options(&plan, Backend::Llvm, &directory("chain-at-the-bound"), 3, options).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
    for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
        instance.set_execution_mode(mode);
        let mut output = [f32::NAN; 8];
        instance.process(&input, &mut output).unwrap();
        // NaN payloads may differ between the evaluator and the machine; everything else is exact.
        for (got, want) in output.iter().zip(&want) { assert!(got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()), "{mode:?}: {got:?} and {want:?}"); }
    }
    let metadata = fs::read_to_string(built.dll.with_extension("metadata.json")).unwrap();
    assert!(metadata.contains("\"plan_values\": 65536"), "{metadata}");
}

#[test]
fn the_command_line_says_the_bound_and_builds_a_large_program_on_lanes() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("big.aud"), synth(64, 80)).unwrap();
    let source = root.join("big.aud");
    let source = source.to_str().unwrap();
    let audioc = |arguments: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
        (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
    };
    let (ok, text) = audioc(&["check", source]);
    let values: usize = text.split(": ").nth(1).and_then(|rest| rest.split(' ').next()).and_then(|count| count.parse().ok()).unwrap_or(0);
    assert!(ok && values > 16_384, "{text}");
    let out = root.join("lanes");
    let (ok, text) = audioc(&["render", source, "--backend", "llvm-lanes", "--out", out.to_str().unwrap(), "--seconds", "0.1"]);
    assert!(ok && text.contains("4800 frames"), "{text}");
    assert!(fs::read_to_string(out.join("llvm-lanes.lanes.txt")).unwrap().contains("64 voices in 16 vector(s) of 4"));
    let (ok, text) = audioc(&["render", source, "--out", root.join("plain").to_str().unwrap(), "--seconds", "0.1"]);
    assert!(!ok && text.contains("try --llvm-literals interned, or --backend llvm-lanes"), "{text}");
    let (ok, text) = audioc(&["--help"]);
    assert!(ok && text.contains("Program size (CL17)") && text.contains("source-node and lowered-value limits are each 65,536")
        && text.contains("Fixed-delay expansion") && text.contains("admission checks"), "{text}");
}
