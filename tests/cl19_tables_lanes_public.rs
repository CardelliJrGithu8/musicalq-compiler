//! CL19 (Claude, 2026-11-15): tables on the `llvm-lanes` backend and in public modules. A voice that reads a table
//! packs into lanes: the index, phase and interpolation arithmetic of a table operation runs on vectors, and only
//! the table words themselves are fetched lane by lane. A Program with tables builds as a public module, with the
//! `llvm` block or the lanes kernel as its body, with or without the event pair, for one channel or several. Both
//! go through factories of their own (`artifact::build_lanes_tables`, `public::build_tables`,
//! `llvm_lanes::build_public_tables`); every entry point that existed keeps refusing a table-bearing Plan.
//!
//! Expectations are the reference evaluator, whose table operations are the LANGUAGE's own functions
//! (`musicalqlang::table_resource`, checked word for word by `tests/cl16_tables.rs`), and public modules are loaded
//! and run by the language's own host.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, llvm, llvm_lanes,
    plan::{Instruction, Plan}, public::{self, Storage}, reference::Evaluator};
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL19"))
        .join("tables").join(name)
}

const C028: &str = "table-bearing machine emission is unsupported in C028";

/// A table declaration of `length` words: multiples of 1/8 in a scrambled order, with a negative zero, two equal
/// neighbours, a large value beside a small one and two neighbouring negative zeros among them (the table of
/// `tests/cl16_tables.rs`).
fn table(name: &str, length: usize) -> String {
    let mut words: Vec<String> = (0..length).map(|k| format!("{:.3}", ((k * 37 + 11) % 101) as f32 * 0.125 - 6.25)).collect();
    for (at, text) in [(1usize, "-0.0"), (3, "3.5"), (4, "3.5"), (5, "16777216.0"), (6, "0.000001"), (9, "-0.0"), (10, "-0.0")] { if at < length { words[at] = text.into(); } }
    if length == 1 { words[0] = "-0.0".into(); }
    format!("table {name}: f32[{length}] = [{}];\n", words.join(", "))
}

/// A voice that reads one table all four ways, at a phase and indexes of its own. The phase grows without bound at
/// a rate the voice is handed (so it passes 2^23, where a cycle reads phase 0), is scaled by another value it is
/// handed (negative, huge enough to overflow to infinity, zero), and the indexes run through the whole i32 range.
fn voices(length: usize, count: usize) -> String {
    let rates = ["0.001", "0.37", "-2.5", "3000.0", "0.0625", "-0.011", "17.25", "1e-30", "250000.0"];
    let scales = ["1.0", "-1.0", "0.5", "1e30", "0.0", "3.0", "-0.25", "1e20", "1.0"];
    format!("{}processor Voice {{\n    input rate: f32;\n    input scale: f32;\n    state phase: f32 = 0.0;\n    state count: i32 = 5;\n    state held: f32 = 0.0;\n    output y: sample;\n    process {{\n        phase <- phase + rate;\n        count <- count * 1664525 + 1013904223;\n        let a = table_cycle(wave, phase * scale);\n        let b = table_lerp_wrap(wave, count >> 20, phase - scale);\n        let c = table_read_wrap(wave, count);\n        let d = table_read(wave, (count >> 24) + 3);\n        held <- a - b;\n        y = a + b * 0.5 + c * 0.25 + d * 0.125;\n    }}\n}}\n\nprocessor Group {{\n    voices v: Voice[{count}];\n    output y: sample;\n    process {{\n        y = v(rate: [{}], scale: [{}]);\n    }}\n}}\n",
        table("wave", length), rates[..count].join(", "), scales[..count].join(", "))
}

fn reference(plan: &Plan, frames: usize) -> (Vec<u32>, Vec<u32>) {
    let mut evaluator = Evaluator::new(plan);
    let output = (0..frames).map(|_| evaluator.tick(plan, 0.0, 48000.0).to_bits()).collect();
    (output, evaluator.state().iter().map(|word| word.to_bits()).collect())
}

fn played(instance: &mut Instance, frames: usize, chunks: &[usize]) -> Vec<u32> {
    instance.reset();
    let mut got = vec![f32::from_bits(0x7fc0_1545); frames];
    let (mut at, mut turn) = (0, 0);
    while at < frames {
        let count = chunks[turn % chunks.len()].min(frames - at);
        instance.process(&[], &mut got[at..at + count]).unwrap();
        at += count; turn += 1;
    }
    got.iter().map(|sample| sample.to_bits()).collect()
}

#[test]
fn voices_that_read_a_table_pack_into_lanes_and_equal_the_reference() {
    for (length, count) in [(1usize, 4usize), (3, 5), (64, 8), (1000, 9)] {
        let name = format!("voices-{length}x{count}");
        let source = voices(length, count);
        let plan = compile(&source, Some("Group")).unwrap_or_else(|error| panic!("{name}: {error}"));
        let frames = 6000;
        let (want, want_state) = reference(&plan, frames);
        assert!(want.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > frames / 4 || length == 1, "{name}: a silent program checks little");
        // The lane plan packs the voices, and each of the four table operations is a lane class.
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert!(lane.vectors >= 1, "{name}: {}", lane.dump());
        let packed = |op: fn(&Instruction) -> bool| lane.classes.iter().any(|class| op(&plan.values[class.members[0]].instruction));
        assert!(packed(|i| matches!(i, Instruction::TableCycle { .. })) && packed(|i| matches!(i, Instruction::TableLerpWrap { .. }))
            && packed(|i| matches!(i, Instruction::TableReadWrap { .. })) && packed(|i| matches!(i, Instruction::TableRead { .. })), "{name}: {}", lane.dump());
        for opt in [3u8, 0] {
            let built = artifact::build_lanes_tables(&plan, lanes::Options::ALL, &directory(&format!("{name}-lanes-O{opt}")), opt)
                .unwrap_or_else(|error| panic!("{name} lanes O{opt}: {error}"));
            let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
            for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
                assert_eq!(played(&mut instance, frames, chunks), want, "{name}: lanes O{opt} {chunks:?}");
                assert_eq!(instance.state(), &want_state[..], "{name}: lanes O{opt} {chunks:?}: state");
            }
            // The borrowed scalar tick of the same module.
            instance.set_execution_mode(ExecutionMode::Tick);
            assert_eq!(played(&mut instance, frames, &[4096]), want, "{name}: lanes module's tick O{opt}");
            // The tables are where the audit found them, and the record says so.
            let metadata = fs::read_to_string(built.dll.with_extension("metadata.json")).unwrap();
            assert!(metadata.contains("\"table_storage\": \"read-only constants of the module; audited in the object and in the linked image\"") && metadata.contains("\"tables\": 1"), "{name}: {metadata}");
        }
        // The kernel's text has the vector forms: the lanes kernel computes the cycle on vectors and loads per lane.
        let text = fs::read_to_string(directory(&format!("{name}-lanes-O3")).join("llvm-lanes.ll")).unwrap();
        for form in ["constrained.fptosi.v4i32.v4f32", "srem <4 x i32>", "@aud_table_0 = internal constant", "extractelement <4 x i32> %tc"] {
            assert!(text.contains(form), "{name}: the lanes text has no `{form}`");
        }
        // The plain llvm table route gives the same samples.
        let plain = artifact::build_llvm_tables(&plan, &directory(&format!("{name}-llvm-O3")), 3, llvm::Options::default(), llvm::IntervalDivisions::Legacy).unwrap();
        let mut instance = unsafe { Instance::load(&plain.dll, &plan, 48000.0).unwrap() };
        assert_eq!(played(&mut instance, frames, &[4096]), want, "{name}: llvm");
        // The entry point that existed refuses the Plan as before.
        let error = artifact::build(&plan, Backend::LlvmLanes(lanes::Options::ALL), &directory(&format!("{name}-refused")), 3).err().unwrap();
        assert!(error.contains(C028), "{name}: {error}");
    }
}

#[test]
fn eight_voices_per_avx2_vector_read_tables_too() {
    if !std::is_x86_feature_detected!("avx2") { return; }
    let source = voices(64, 9);
    let plan = compile(&source, Some("Group")).unwrap();
    let frames = 3000;
    let (want, want_state) = reference(&plan, frames);
    for opt in [3u8, 0] {
        let built = artifact::build_lanes_tables(&plan, lanes::Options::WIDE, &directory(&format!("wide-O{opt}")), opt).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
        for chunks in [&[4096usize][..], &[5, 64]] {
            assert_eq!(played(&mut instance, frames, chunks), want, "wide O{opt} {chunks:?}");
            assert_eq!(instance.state(), &want_state[..], "wide O{opt} {chunks:?}: state");
        }
    }
    let text = fs::read_to_string(directory("wide-O3").join("llvm-lanes.ll")).unwrap();
    assert!(text.contains("constrained.fptosi.v8i32.v8f32") && text.contains("extractelement <8 x i32> %tc"), "the wide kernel's table forms");
}

/// A one-channel wavetable effect: the input moves the phase of one table read and scales another, a parameter
/// chooses the mix, and a state counts.
fn effect() -> String {
    format!("{}processor Shape {{\n    input x: sample;\n    param mix: f32 = 0.5;\n    state phase: f32 = 0.0;\n    state n: i32 = 0;\n    output y: sample;\n    process {{\n        let advanced = phase + 0.013;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n        n <- n + 7;\n        y = table_cycle(wave, phase + x * 0.25) * mix + table_lerp_wrap(wave, n, x) * (1.0 - mix) + table_read(wave, n >> 3) * 0.01;\n    }}\n}}\n", table("wave", 257))
}

/// Two outputs from a group of table-reading voices, panned.
fn stereo() -> String {
    format!("{}processor Voice {{\n    input rate: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    process {{\n        phase <- phase + rate;\n        let s = table_cycle(wave, phase);\n        left = s * (1.0 - pan);\n        right = s * pan;\n    }}\n}}\n\nprocessor Wide {{\n    voices v: Voice[5];\n    output left: sample;\n    output right: sample;\n    process {{\n        let (l, r) = v(rate: [0.001, 0.0021, 0.0033, 0.0047, 0.0071], pan: [0.1, 0.3, 0.5, 0.7, 0.9]);\n        left = l * 0.2;\n        right = r * 0.2;\n    }}\n}}\n", table("wave", 64))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Body { Llvm, Lanes }

fn public_build(program: &musicalqlang::ir::Program, name: &str, body: Body, opt: u8, events: bool) -> public::Artifact {
    let root = directory(&format!("{name}-{body:?}-O{opt}{}", if events { "-events" } else { "" }));
    match body {
        Body::Llvm => public::build_tables(program, Backend::Llvm, &root, opt, events, public::LlvmOptions::default()),
        Body::Lanes => llvm_lanes::build_public_tables(program, lanes::Options::ALL, &root, opt, events, public::LlvmOptions::default()),
    }.unwrap_or_else(|error| panic!("{name} {body:?} O{opt} events={events}: {error}"))
}

#[test]
fn a_public_module_with_tables_equals_the_reference_through_the_languages_host() {
    let source = effect();
    let program = musicalqlang::compile(&source, None).unwrap();
    let plan = compile(&source, None).unwrap();
    let input: Vec<f32> = (0..2500).map(|frame| ((frame * 37 % 211) as f32 / 105.0 - 1.0) * 1.7).collect();
    let mut evaluator = Evaluator::new(&plan);
    let want: Vec<u32> = input.iter().map(|x| evaluator.tick(&plan, *x, 48000.0).to_bits()).collect();
    let want_state: Vec<u32> = evaluator.state().iter().map(|word| word.to_bits()).collect();
    assert!(want.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > 2000);
    for body in [Body::Llvm, Body::Lanes] { for opt in [3u8, 0] { for events in [false, true] {
        let artifact = public_build(&program, "effect", body, opt, events);
        let label = format!("{body:?} O{opt} events={events}");
        let metadata = fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
        assert!(metadata.contains("\"table_storage\": \"read-only constants of the module; audited in the object and in the linked image\"") && metadata.contains("\"tables\": 1"), "{label}: {metadata}");
        let module = unsafe { musicalqlang::host::Module::load(&artifact.dll).unwrap() };
        assert_eq!(module.event_requirements().is_some(), events, "{label}");
        for chunks in [&[2500usize][..], &[1], &[64, 5, 300]] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            // The language's identity of the Program: a table is not state, so it is the identity without tables.
            instance.check_identity(&program, &artifact.dll).unwrap();
            let mut got = vec![f32::from_bits(0x7fc0_1545); input.len()];
            let (mut at, mut turn) = (0, 0);
            while at < input.len() {
                let count = chunks[turn % chunks.len()].min(input.len() - at);
                assert_eq!(instance.process(Some(&input[at..at + count]), &mut got[at..at + count]), 0, "{label}");
                at += count; turn += 1;
            }
            let got: Vec<u32> = got.iter().map(|sample| sample.to_bits()).collect();
            assert_eq!(got, want, "{label} {chunks:?}");
            let header = instance.state_bits().len() - plan.state_initial.len() - plan.parameter_initial.len();
            assert_eq!(&instance.state_bits()[header..header + want_state.len()], &want_state[..], "{label} {chunks:?}: state");
        }
    }}}
    // The entry points that existed refuse the Program as before, whatever the storage.
    for storage in [Storage::Legacy, Storage::Ssa] {
        let error = public::build_with_options(&program, Backend::Llvm, &directory(&format!("effect-refused-{storage:?}")), 3, false, storage).err().unwrap();
        assert!(error.contains(C028), "{storage:?}: {error}");
    }
    let error = llvm_lanes::build_public(&program, lanes::Options::ALL, &directory("effect-refused-lanes"), 3, false, public::LlvmOptions::default()).err().unwrap();
    assert!(error.contains(C028), "{error}");
    // The factory builds only the SSA wrapper's two bodies.
    let error = public::build_tables(&program, Backend::Native, &directory("effect-refused-native"), 3, false, public::LlvmOptions::default()).err().unwrap();
    assert!(error.contains("--public-storage ssa"), "{error}");
}

#[test]
fn a_public_stereo_module_of_table_voices_equals_the_reference() {
    let source = stereo();
    let program = musicalqlang::compile(&source, Some("Wide")).unwrap();
    let plan = public::lower(&program).unwrap();
    let frames = 3000;
    let mut evaluator = Evaluator::new(&plan);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        let mut out = [0.0f32; 2];
        evaluator.tick_channels(&plan, &[], 48000.0, &mut out);
        left.push(out[0].to_bits()); right.push(out[1].to_bits());
    }
    assert!(left != right && left.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > frames / 2);
    for body in [Body::Llvm, Body::Lanes] { for events in [false, true] {
        let artifact = public_build(&program, "stereo", body, 3, events);
        let label = format!("{body:?} events={events}");
        let module = unsafe { musicalqlang::host::Module::load(&artifact.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &artifact.dll).unwrap();
        assert_eq!(instance.channels(), (0, 2), "{label}");
        let (mut l, mut r) = (vec![0.0f32; frames], vec![0.0f32; frames]);
        let mut at = 0;
        for count in [1000usize, 1, 999, 1000] {
            let mut outs: Vec<&mut [f32]> = vec![&mut l[at..at + count], &mut r[at..at + count]];
            assert_eq!(instance.process_channels(&[], &mut outs), 0, "{label}");
            at += count;
        }
        assert_eq!(l.iter().map(|s| s.to_bits()).collect::<Vec<_>>(), left, "{label}: left");
        assert_eq!(r.iter().map(|s| s.to_bits()).collect::<Vec<_>>(), right, "{label}: right");
        if body == Body::Lanes {
            let record = fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
            assert!(record.contains("5 voices in 1 vector(s) of 4"), "{record}");
        }
    }}
}

#[test]
fn the_command_line_builds_table_programs_on_lanes_and_as_public_modules() {
    let audioc = env!("CARGO_BIN_EXE_audioc");
    let root = directory("cli");
    fs::create_dir_all(&root).unwrap();
    let (voice_source, effect_source) = (root.join("voices.aud"), root.join("effect.aud"));
    fs::write(&voice_source, voices(64, 5)).unwrap();
    fs::write(&effect_source, effect()).unwrap();
    let run = |arguments: &[&str], out: &str| {
        let output = Command::new(audioc).args(arguments).arg("--out").arg(root.join(out)).output().unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    let (voice, effect) = (voice_source.to_str().unwrap(), effect_source.to_str().unwrap());
    for (out, arguments) in [
        ("lanes", vec!["build", voice, "--processor", "Group", "--backend", "llvm-lanes"]),
        ("render", vec!["render", voice, "--processor", "Group", "--backend", "llvm-lanes", "--seconds", "0.1"]),
        ("public-llvm", vec!["build", effect, "--abi", "public", "--public-storage", "ssa"]),
        ("public-lanes", vec!["build", effect, "--abi", "public", "--public-storage", "ssa", "--backend", "llvm-lanes", "--public-events", "on"]),
    ] {
        let (ok, text) = run(&arguments, out);
        assert!(ok, "{out}: {text}");
    }
    assert!(fs::read_to_string(root.join("lanes").join("llvm-lanes.lanes.txt")).unwrap().contains("vector(s) of 4"));
    for (out, arguments, expected) in [
        ("public-legacy", vec!["build", effect, "--abi", "public"], "--public-storage ssa"),
        ("public-native", vec!["build", effect, "--abi", "public", "--public-storage", "ssa", "--backend", "native"], "SSA public storage requires llvm"),
        ("public-native-legacy", vec!["build", effect, "--abi", "public", "--backend", "native"], "--public-storage ssa"),
        ("native", vec!["build", effect, "--backend", "native"], "C028"),
    ] {
        let (ok, text) = run(&arguments, out);
        assert!(!ok && text.contains(expected), "{out}: {text}");
    }
}
