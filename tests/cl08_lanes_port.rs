//! CL08 (Claude, 2026-11-11): `llvm-lanes` (CL01-CL06) ported onto this tree. The lane planner, emitter and their
//! own tests are in `tests/lanes.rs` and `tests/lanes_public.rs`; this file checks what the port itself had to get
//! right: the things the Plan gained since the planner was written, and the command line.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::Instance, lanes, llvm_lanes,
    plan::{CompletionObservation, DelayPolicy, Plan, ScalarType}};
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL08"))
        .join("lanes-port").join(name)
}

const RING: &str = "processor Ring {\n    state count: i32 = 0;\n    delay z: sample[4];\n    output y: sample;\n    process {\n        y = tap(z, count - 3);\n        z <- to_f32(count);\n        count <- count + 1;\n    }\n}\n";

#[test]
fn lanes_take_a_ring_delay_since_cl13_and_a_one_channel_public_body_takes_it_since_cl14() {
    // CL08 refused ring delays at every lanes entry: the planner did not know a ring write as a root. CL13 plans
    // them (tests/cl13_lanes_channels_rings.rs). CL14: a one-channel public body takes a ring too, in the public
    // state after the parameters (tests/cl14_public_mono_rings.rs).
    let plan = Plan::lower_with_delays(&musicalqlang::compile(RING, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert_eq!(plan.delays.len(), 1);
    lanes::plan(&plan, lanes::Options::ALL).unwrap();
    llvm_lanes::emit(&plan, lanes::Options::ALL).unwrap();
    let (body, _) = llvm_lanes::emit_public_body(&plan, lanes::Options::ALL).unwrap();
    assert!(body.contains("getelementptr i8, ptr %parameters, i64 0\n  %tap_head"), "the ring's write index follows the (zero) parameters");
    // The lanes kernel and the plain llvm block give the same samples. The delay receives the tick number; the tap
    // distance is the tick number minus 3, clamped to the delay's 1 to 4, so y reads tick t - clamp(t - 3, 1, 4),
    // or 0.0 before the delay has that much history: 0, 0, 1, 2, 3, 3, 3, 3, 4, 5, ...
    let want: Vec<f32> = (0..40i32).map(|t| { let read = t - (t - 3).clamp(1, 4); if read >= 0 { read as f32 } else { 0.0 } }).collect();
    for backend in [Backend::LlvmLanes(lanes::Options::ALL), Backend::Llvm] {
        let built = artifact::build(&plan, backend, &directory(&format!("ring-{}", backend.name())), 3).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
        let mut got = vec![f32::NAN; 40];
        instance.process(&[], &mut got).unwrap();
        assert_eq!(got, want, "{}", backend.name());
    }
}

#[test]
fn lanes_refuse_a_completion_observation() {
    // A completion observation reads three values after every tick. The planner's roots are the output and the
    // state commits, so it must not be handed a Plan that has one.
    let source = "processor Gate {\n    input x: sample;\n    param a: f32 = 0.5;\n    param b: f32 = 0.25;\n    output y: sample;\n    process {\n        let open = x > 0.0;\n        y = select(open, x * a, x * b);\n    }\n}\n";
    let mut plan = compile(source, None).unwrap();
    lanes::plan(&plan, lanes::Options::ALL).unwrap();
    let types = plan.value_types().unwrap();
    let flag = types.iter().position(|ty| *ty == ScalarType::Bool).unwrap();
    let token = types.iter().position(|ty| *ty == ScalarType::F32).unwrap();
    plan.completion = Some(CompletionObservation { complete: flag, on_token: token, off_token: token, on_parameter: 0, off_parameter: 1 });
    plan.verify().unwrap();
    assert!(lanes::plan(&plan, lanes::Options::ALL).is_err());
    assert!(llvm_lanes::emit(&plan, lanes::Options::ALL).is_err());
}

const CHORD: &str = "processor Tone {\n    input gate: f32;\n    input pitch: f32;\n    state phase: f32 = 0.0;\n    output y: sample;\n    rest when gate < 0.5;\n    process {\n        let next = phase + pitch / sample_rate;\n        phase <- select(next >= 1.0, next - 1.0, next);\n        y = (phase * 2.0 - 1.0) * 0.25;\n    }\n}\nprocessor Chord {\n    state clock: f32 = 0.0;\n    voices v: Tone[3];\n    output y: sample;\n    process {\n        let t = clock + 400.0 / sample_rate;\n        clock <- select(t >= 1.0, t - 1.0, t);\n        let gate = select(clock < 0.5, 1.0, 0.0);\n        y = v(gate: gate, pitch: [220.0, 277.18, 329.63]);\n    }\n}\n";

#[test]
fn a_d021_voice_group_packs_into_lanes_and_equals_llvm() {
    // The voice guard fix of CL07 and the lane planner meet here: a rest clause on a parent value, per-voice
    // pitches, three voices. The plan must really pack them, and the kernel must equal llvm's on every frame, in
    // one block, frame by frame, and in uneven blocks that cut through the gate's 60-frame half period.
    let plan = compile(CHORD, None).unwrap();
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    let record = lane.dump();
    assert!(record.contains("3 voices in 1 vector(s) of 4"), "{record}");
    assert!(record.contains("skip:"), "{record}");
    let scalar = artifact::build(&plan, Backend::Llvm, &directory("chord-llvm"), 3).unwrap();
    let mut want = vec![0.0f32; 4800];
    let mut reference = unsafe { Instance::load(&scalar.dll, &plan, 48000.0).unwrap() };
    for block in want.chunks_mut(4096) { reference.process(&[], block).unwrap(); }
    assert!(want.iter().filter(|value| **value != 0.0).count() > 2000);
    for opt in [0u8, 3] {
        let built = artifact::build(&plan, Backend::LlvmLanes(lanes::Options::ALL), &directory(&format!("chord-lanes-O{opt}")), opt).unwrap();
        assert!(fs::read_to_string(built.dll.with_extension("lanes.txt")).unwrap().contains("3 voices in 1 vector(s) of 4"));
        // Equal output alone would also hold if the artifact carried llvm's scalar block: the emitted text must
        // hold vector arithmetic, and llvm's own text must not.
        assert!(fs::read_to_string(built.dll.with_extension("ll")).unwrap().contains("<4 x float>"));
        assert!(!fs::read_to_string(scalar.dll.with_extension("ll")).unwrap().contains("<4 x float>"));
        for chunks in [&[4096usize, 704][..], &[1], &[7, 61, 3, 128]] {
            let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
            let mut got = vec![f32::NAN; want.len()];
            let (mut at, mut turn) = (0, 0);
            while at < got.len() {
                let frames = chunks[turn % chunks.len()].min(got.len() - at);
                instance.process(&[], &mut got[at..at + frames]).unwrap();
                at += frames; turn += 1;
            }
            for (frame, (got, want)) in got.iter().zip(&want).enumerate() {
                assert_eq!(got.to_bits(), want.to_bits(), "lanes O{opt} {chunks:?} frame {frame}");
            }
        }
    }
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_builds_lanes_and_refuses_what_lanes_do_not_take() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/parts")).unwrap();
    // The voice lives in an imported module, so CL07's import path and the lanes backend are used together.
    let (tone, chord) = CHORD.split_at(CHORD.find("processor Chord").unwrap());
    fs::write(root.join("src/parts/tone.aud"), tone.replace("processor Tone", "export processor Tone")).unwrap();
    fs::write(root.join("src/chord.aud"), format!("import \"parts/tone.aud\" as Parts;\n{}", chord.replace("voices v: Tone[3]", "voices v: Parts.Tone[3]"))).unwrap();
    fs::write(root.join("src/ring.aud"), RING).unwrap();
    let source = root.join("src/chord.aud");
    let source = source.to_str().unwrap();
    let ring = root.join("src/ring.aud");
    let ring = ring.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();

    let (ok, text) = audioc(&["render", source, "--backend", "llvm-lanes", "--out", &out("lanes"), "--seconds", "0.1"]);
    assert!(ok, "{text}");
    assert!(text.contains("via llvm-lanes (lane plan and any probe or fallback:"), "{text}");
    assert!(fs::read_to_string(root.join("lanes/llvm-lanes.lanes.txt")).unwrap().contains("3 voices in 1 vector(s) of 4"));
    let (ok, text) = audioc(&["render", source, "--out", &out("llvm"), "--seconds", "0.1"]);
    assert!(ok, "{text}");
    assert_eq!(fs::read(root.join("lanes/llvm-lanes.wav")).unwrap(), fs::read(root.join("llvm/llvm.wav")).unwrap());

    // The option ladder is part of the backend on the command line too: at -O0 the language's sweep.aud needs a
    // frame beyond one page, which llvm refuses and lanes builds with an inline stack probe, recorded beside it.
    let sweep = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lanes/sweep.aud");
    let sweep = sweep.to_str().unwrap();
    let (ok, text) = audioc(&["build", sweep, "--llvm-opt", "0", "--out", &out("sweep-llvm-O0")]);
    assert!(!ok && text.contains("generated kernel contains an unsupported call"), "{text}");
    let (ok, text) = audioc(&["build", sweep, "--backend", "llvm-lanes", "--llvm-opt", "0", "--out", &out("sweep-lanes-O0")]);
    assert!(ok, "{text}");
    let record = fs::read_to_string(root.join("sweep-lanes-O0/llvm-lanes.lanes.txt")).unwrap();
    assert!(record.contains("probe:") && record.contains("inline probe"), "{record}");

    let (ok, text) = audioc(&["build", source, "--backend", "llvm-lanes", "--abi", "public", "--public-storage", "ssa", "--out", &out("public")]);
    assert!(ok, "{text}");
    assert!(root.join("public/public-llvm-lanes.dll").is_file() && root.join("public/public-llvm-lanes.lanes.txt").is_file());

    // CL13: a program with a ring delay builds on lanes; CL08 refused it here.
    let (ok, text) = audioc(&["build", ring, "--backend", "llvm-lanes", "--out", &out("ring")]);
    assert!(ok && root.join("ring/llvm-lanes.dll").is_file(), "{text}");

    for (arguments, message) in [
        (vec!["build", source, "--backend", "llvm-lanes", "--abi", "public", "--out"], "public llvm-lanes requires --public-storage ssa"),
        (vec!["build", source, "--backend", "llvm-lanes", "--llvm-literals", "interned", "--out"], "--llvm-literals interned requires internal llvm"),
        (vec!["build", source, "--backend", "llvm-lanes", "--llvm-tick-noimplicitfloat", "on", "--out"], "--llvm-tick-noimplicitfloat on requires internal llvm"),
        (vec!["build", source, "--backend", "llvm-lanes", "--llvm-interval-divisions", "first-frame", "--out"], "--llvm-interval-divisions first-frame requires internal llvm"),
        (vec!["inspect", source, "--backend", "llvm-lanes", "--decision-report", "inspection", "--out"], "--decision-report does not describe llvm-lanes"),
    ] {
        let refused = out("refused");
        let mut arguments = arguments.clone();
        arguments.push(&refused);
        let (ok, text) = audioc(&arguments);
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
        assert!(!root.join("refused/llvm-lanes.dll").exists() && !root.join("refused/public-llvm-lanes.dll").exists());
    }
}
