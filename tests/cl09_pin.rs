//! CL09 (Claude, 2026-11-11): the frontend pin moved to the language's `main`. What the new Program can say that
//! the old one could not, and what this compiler does with each: voice groups with several sums are admitted;
//! more than one input or output, and the three periodic table operations, are refused by name.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::Instance, lanes, plan::{DelayPolicy, Plan},
    public, reference::Evaluator, LANGUAGE_REVISION};
use std::path::{Path, PathBuf};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL09"))
        .join("pin").join(name)
}

#[test]
fn the_frontend_contract_preserves_the_accepted_revision_and_relative_transport() {
    let revision = "92a9a07c04f36af034839e90415157a72ad70714";
    let export_manifest_sha256 = "9a502dc0684664947052a2213f01108ddc030b9aa5693da589291e880a193037";
    let source_content_id = "975436922a17d06083b250f033d313f4a9a0ba3689abb5fe96e78c6633442830";
    assert_eq!(LANGUAGE_REVISION, revision);
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("musicalqlang = { path = \"vendor/musicalqlang-92a9a07c/crate\" }"));
    assert!(manifest.contains("[package.metadata.musicalqlang]"));
    assert!(manifest.contains(&format!("revision = \"{revision}\"")));
    assert!(manifest.contains(&format!("export-manifest-sha256 = \"{export_manifest_sha256}\"")));
    assert!(manifest.contains("export-path = \"vendor/musicalqlang-92a9a07c\""));
    assert!(manifest.contains(&format!("source-content-id = \"{source_content_id}\"")));
    assert_eq!(musicalqlang::table_resource::sha256(include_bytes!(
        "../vendor/musicalqlang-92a9a07c/source-export.json")), export_manifest_sha256);
    let lock = include_str!("../Cargo.lock");
    assert_eq!(lock.matches("[[package]]").count(), 2);
    assert!(lock.contains("name = \"musicalqcompiler\"\nversion = \"0.1.0\""));
    assert!(lock.contains("name = \"musicalqlang\"\nversion = \"0.1.0\""));
    assert!(!lock.lines().any(|line| line.starts_with("source = ") || line.starts_with("checksum = ")));
}

#[test]
fn programs_with_more_than_one_input_or_output_lower_to_a_multichannel_plan() {
    // CL09 refused these by count. CL10 lowers them: `Plan::channels` carries the counts, the internal LLVM
    // backend builds them internally (tests/cl10_channels.rs), and Native accepts the public Legacy form.
    for (source, inputs, outputs) in [
        ("processor Wide {\n    input l: sample;\n    input r: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + r;\n        b = l - r;\n    }\n}\n", 2, 2),
        ("processor Split {\n    input x: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = x;\n        b = 0.0 - x;\n    }\n}\n", 1, 2),
        ("processor Twin {\n    state phase: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    process {\n        phase <- phase + 0.01;\n        a = phase;\n        b = phase * 0.5;\n    }\n}\n", 0, 2),
        ("processor Sum {\n    input l: sample;\n    input r: sample;\n    output y: sample;\n    process {\n        y = l + r;\n    }\n}\n", 2, 1),
    ] {
        // The language accepts each of these.
        let program = musicalqlang::compile(source, None).unwrap();
        assert_eq!((program.inputs.len(), program.outputs.len()), (inputs, outputs));
        // CL11: the llvm backend builds these in the public ABI with SSA storage; `public::build` asks for legacy.
        let message = "multichannel";
        for policy in [DelayPolicy::Fixed, DelayPolicy::Ring] {
            let plan = Plan::lower_with_delays(&program, policy).unwrap();
            let channels = plan.channels.as_ref().unwrap();
            assert_eq!((channels.inputs as usize, channels.outputs.len()), (inputs, outputs));
        }
        compile(source, None).unwrap();
        let error = public::build(&program, Backend::Llvm, &directory(&format!("refused-{inputs}-{outputs}-llvm")), 3).err().unwrap();
        assert!(error.contains(message), "{error}");
        let native = public::build(&program, Backend::Native, &directory(&format!("native-{inputs}-{outputs}")), 3).unwrap();
        let channels = native.plan.channels.as_ref().unwrap();
        assert_eq!((channels.inputs as usize, channels.outputs.len()), (inputs, outputs));
    }
    // One input or none, and one output, lower as before, with no channels.
    assert!(compile("processor Mono {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x;\n    }\n}\n", None).unwrap().channels.is_none());
    compile("processor Mono {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x * 0.5;\n    }\n}\n", None).unwrap();
    compile("processor Source {\n    state phase: f32 = 0.0;\n    output y: sample;\n    process {\n        phase <- phase + 0.01;\n        y = phase;\n    }\n}\n", None).unwrap();
}

#[test]
fn periodic_table_operations_lower_to_the_plan_since_cl16() {
    // CL09 refused the three periodic table operations by name; CL16 lowers them (tests/cl16_tables.rs checks their
    // values against the language's definitions).
    let table = "table shape: f32[4] = [0.0, 1.0, 0.0, -1.0];\n";
    for (read, instruction) in [
        ("table_read_wrap(shape, n)", "TableReadWrap"),
        ("table_lerp_wrap(shape, n, phase)", "TableLerpWrap"),
        ("table_cycle(shape, phase)", "TableCycle"),
    ] {
        let source = format!("{table}processor Wave {{\n    state n: i32 = 0;\n    state phase: f32 = 0.0;\n    output y: sample;\n    process {{\n        y = {read};\n        n <- n + 1;\n        phase <- phase + 0.01;\n    }}\n}}\n");
        musicalqlang::compile(&source, None).unwrap();
        let plan = compile(&source, None).unwrap();
        assert!(plan.dump().contains(instruction) && plan.dump().starts_with("scalar-tick-v8 "), "{}", plan.dump());
    }
    // The clamped read the old pin had still lowers to a Plan.
    let source = format!("{table}processor Wave {{\n    state n: i32 = 0;\n    output y: sample;\n    process {{\n        y = table_read(shape, n);\n        n <- n + 1;\n    }}\n}}\n");
    let plan = compile(&source, None).unwrap();
    let mut reference = Evaluator::new(&plan);
    let got: Vec<f32> = (0..6).map(|_| reference.tick(&plan, 0.0, 48000.0)).collect();
    assert_eq!(got, [0.0, 1.0, 0.0, -1.0, -1.0, -1.0]);
}

/// Three voices, two outputs each (language D028): the group gives one sum per output, each the ordered left fold
/// of that output from the +0.0 the group shares. `gate` is the parent's value, so all three rest together.
fn duo(left: &str, right: &str) -> String {
    format!("processor Pair {{\n    input gate: f32;\n    input pitch: f32;\n    state phase: f32 = 0.0;\n    output l: sample;\n    output r: sample;\n    rest when gate < 0.5;\n    process {{\n        let next = phase + pitch / sample_rate;\n        phase <- select(next >= 1.0, next - 1.0, next);\n        l = {left};\n        r = {right};\n    }}\n}}\nprocessor Duo {{\n    state clock: f32 = 0.0;\n    voices v: Pair[3];\n    output y: sample;\n    process {{\n        let t = clock + 400.0 / sample_rate;\n        clock <- select(t >= 1.0, t - 1.0, t);\n        let gate = select(clock < 0.5, 1.0, 0.0);\n        let (l, r) = v(gate: gate, pitch: [220.0, 277.18, 329.63]);\n        y = l - r * 0.5;\n    }}\n}}\n")
}

/// The same program computed here in plain f32 arithmetic, written from the language's rules and not from the
/// compiler: voices in order, each sum a left fold from +0.0, a resting voice frozen and adding nothing.
fn duo_model(frames: usize, left: fn(f32) -> f32, right: fn(f32) -> f32) -> Vec<f32> {
    let rate = 48000.0f32;
    let pitches = [220.0f32, 277.18, 329.63];
    let (mut clock, mut phases) = (0.0f32, [0.0f32; 3]);
    let mut output = Vec::with_capacity(frames);
    for _ in 0..frames {
        let playing = clock < 0.5;
        let (mut l, mut r) = (0.0f32, 0.0f32);
        if playing {
            for (phase, pitch) in phases.iter_mut().zip(pitches) {
                l += left(*phase);
                r += right(*phase);
                let next = *phase + pitch / rate;
                *phase = if next >= 1.0 { next - 1.0 } else { next };
            }
        }
        output.push(l - r * 0.5);
        let t = clock + 400.0 / rate;
        clock = if t >= 1.0 { t - 1.0 } else { t };
    }
    output
}

#[test]
fn a_voice_group_with_two_sums_is_admitted_and_matches_the_language_rule_in_every_backend() {
    let cases: [(&str, &str, &str, fn(f32) -> f32, fn(f32) -> f32); 2] = [
        ("distinct", "phase * 0.25", "(1.0 - phase) * 0.25", |p| p * 0.25, |p| (1.0 - p) * 0.25),
        // Both outputs are one value: the two folds add the same node.
        ("shared", "phase", "phase", |p| p, |p| p),
    ];
    for (name, left, right, left_model, right_model) in cases {
        let source = duo(left, right);
        let program = musicalqlang::compile(&source, None).unwrap();
        assert_eq!(program.voices.len(), 1);
        assert_eq!(program.voices[0].sums.len(), 2, "{name}");
        assert!(program.voices[0].voices.iter().all(|voice| voice.outputs.len() == 2 && voice.rest.is_some()));
        let plan = Plan::lower(&program).unwrap();
        let want = duo_model(600, left_model, right_model);
        assert!(want.iter().filter(|value| **value != 0.0).count() > 200, "{name}: the model is silent");
        let mut reference = Evaluator::new(&plan);
        let got: Vec<f32> = (0..want.len()).map(|_| reference.tick(&plan, 0.0, 48000.0)).collect();
        assert_eq!(got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "{name}: reference");
        let lane_record = lanes::plan(&plan, lanes::Options::ALL).unwrap().dump();
        println!("CL09_LANES {name}: {}", lane_record.lines().next().unwrap_or(""));
        for (label, backend, opt) in [("llvm-O0", Backend::Llvm, 0u8), ("llvm-O3", Backend::Llvm, 3), ("native", Backend::Native, 3),
            ("lanes-O3", Backend::LlvmLanes(lanes::Options::ALL), 3), ("lanes-O0", Backend::LlvmLanes(lanes::Options::ALL), 0)] {
            let built = artifact::build(&plan, backend, &directory(&format!("duo-{name}-{label}")), opt).unwrap();
            for chunks in [&[600usize][..], &[1], &[7, 59, 3]] {
                let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
                let mut got = vec![f32::NAN; want.len()];
                let (mut at, mut turn) = (0, 0);
                while at < got.len() {
                    let frames = chunks[turn % chunks.len()].min(got.len() - at);
                    instance.process(&[], &mut got[at..at + frames]).unwrap();
                    at += frames; turn += 1;
                }
                for (frame, (got, want)) in got.iter().zip(&want).enumerate() {
                    assert_eq!(got.to_bits(), want.to_bits(), "{name} {label} {chunks:?} frame {frame}");
                }
            }
        }
    }
}

#[test]
fn the_voice_guard_checks_every_sum_of_a_group() {
    let program = musicalqlang::compile(&duo("phase * 0.25", "(1.0 - phase) * 0.25"), None).unwrap();
    Plan::lower(&program).unwrap();
    // The two sums exchanged: each chain now adds the other output.
    let mut swapped = program.clone();
    swapped.voices[0].sums.swap(0, 1);
    assert!(Plan::lower(&swapped).unwrap_err().contains("voice mix must be ordered left addition"));
    // A voice with one output fewer than the group has sums.
    let mut short = program.clone();
    short.voices[0].voices[1].outputs.pop();
    assert!(Plan::lower(&short).is_err());
    // A second sum that is not a fold at all.
    let mut loose = program.clone();
    loose.voices[0].sums[1] = loose.voices[0].voices[0].outputs[1];
    assert!(Plan::lower(&loose).is_err());
    // No sums.
    let mut none = program.clone();
    none.voices[0].sums.clear();
    assert!(Plan::lower(&none).is_err());
    // The second sum folded from a +0.0 of its own instead of the one the group shares. (Planted fault Q13 removed
    // that check and nothing noticed, so this case was added.) The first voice's gate and addition for sum 1 are
    // repointed at another +0.0 constant of the Program; every other link of the chain is left as it was.
    use musicalqlang::ir::{Op, Value};
    let mut split = program.clone();
    let group = split.voices[0].clone();
    let rest = group.voices[0].rest.unwrap();
    // Walk sum 1 back to the first voice's gate.
    let mut gate = group.sums[1];
    for _ in 1..group.voices.len() {
        gate = match split.nodes[gate].op { Op::Select(_, prior, _) => prior, ref other => panic!("chain shape {other:?}") };
    }
    let (zero, added) = match split.nodes[gate].op { Op::Select(c, prior, added) if c == rest => (prior, added), ref other => panic!("gate shape {other:?}") };
    let is_zero = |op: &Op| matches!(op, Op::Constant(Value::F32(value)) if value.to_bits() == 0);
    assert!(is_zero(&split.nodes[zero].op));
    let other = (0..added).find(|id| *id != zero && is_zero(&split.nodes[*id].op))
        .expect("the Program needs a second +0.0 constant for this case");
    split.nodes[gate].op = Op::Select(rest, other, added);
    split.nodes[added].op = Op::Binary("+".into(), other, group.voices[0].outputs[1]);
    split.verify().unwrap();
    let error = Plan::lower(&split).unwrap_err();
    assert!(error.contains("every sum of a group must fold from the one positive zero the group shares"), "{error}");
}
