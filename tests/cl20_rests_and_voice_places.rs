//! CL20 (Claude, 2026-11-15): the pin moved to a snapshot of the language's D029 to D040. Two of the new slices reach
//! this compiler's voice groups:
//! - D039, `resting(node)`: a voice's rest clause may ask its own modules whether they rest, so the rest cone reads
//!   the states of the voice's child modules. The voice guard (`src/voice.rs`) admits those and still refuses any
//!   other voice's or the parent's state.
//! - D040, `voice_index()` and `voice_count()`: the index is one i32 constant per voice made in the parent, which the
//!   voice reads as a parent value, so the voices keep one shape and still pack into lanes.
//! Expectations come from the reference evaluator, and for D039 also from the same voice with its envelope written
//! in by hand, which needs no `resting`.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, llvm_lanes,
    plan::Plan, public::{self, Storage}, reference::Evaluator};
use musicalqlang::ir::Op;
use std::path::{Path, PathBuf};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL20"))
        .join("cl20").join(name)
}

const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);
const FRAMES: usize = 30_000;

const ENVELOPE: &str = "processor Env {
    input gate: bool;
    state level: f32 = 0.0;
    state open: bool = false;
    output y: f32;
    rest when !open && level < 0.0001;
    process {
        let next = select(gate, level + (1.0 - level) * 0.01, level * 0.995);
        y = next;
        level <- next;
        open <- gate;
    }
}
";

/// A voice that plays a 2,000-frame note whenever its `on` input changes and then decays. `members`, `rest` and
/// `level` choose how the envelope is written. The parent's counter changes each voice's `on` every 8,192 frames,
/// at an offset of its own, so every voice rests between its notes.
fn voices(count: usize, members: &str, rest: &str, level: &str) -> String {
    let on: Vec<String> = (0..count).map(|k| format!("to_f32((t + {}) >> 13)", k * 1500 % 8192)).collect();
    let pitch: Vec<String> = (0..count).map(|k| format!("{:.1}", 220.0 + 55.5 * k as f32)).collect();
    format!("processor Voice {{
    input on: f32;
    input pitch: f32;
    state seen: f32 = 0.0;
    state left: i32 = 0;
    state phase: f32 = 0.0;
    {members}
    output y: sample;
    {rest}
    process {{
        let started = on != seen;
        let remaining = select(started, 2_000, max(left - 1, 0));
        {level}
        y = amp * sin2pi(phase);
        let advanced = phase + pitch / sample_rate;
        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);
        seen <- on;
        left <- remaining;
    }}
}}
processor Main {{
    state t: i32 = 0;
    voices v: Voice[{count}];
    output y: sample;
    process {{
        t <- t + 1;
        y = v(on: [{}], pitch: [{}]);
    }}
}}
", on.join(", "), pitch.join(", "))
}

fn asking(count: usize) -> String {
    format!("{ENVELOPE}{}", voices(count, "node env: Env;", "rest when resting(env) && on == seen && left == 0;", "let amp = env(gate: remaining > 0);"))
}

fn inlined(count: usize, rest: &str) -> String {
    voices(count, "state level: f32 = 0.0;\n    state open: bool = false;", rest,
        "let gate = remaining > 0;\n        let amp = select(gate, level + (1.0 - level) * 0.01, level * 0.995);\n        level <- amp;\n        open <- gate;")
}

fn instance(name: &str, plan: &Plan, backend: Backend, opt: u8) -> Instance {
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{}-O{opt}", backend.name())), opt)
        .unwrap_or_else(|error| panic!("{name} {} O{opt}: {error}", backend.name()));
    let mut instance = unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(ExecutionMode::Block);
    instance
}

/// Every output word, channel after channel, and every state word: from the reference evaluator.
fn reference(plan: &Plan, channels: usize) -> (Vec<u32>, Vec<u32>) {
    let mut evaluator = Evaluator::new(plan);
    let mut out = vec![vec![0u32; FRAMES]; channels];
    let mut frame = vec![0.0f32; channels];
    for at in 0..FRAMES {
        if channels == 1 { frame[0] = evaluator.tick(plan, 0.0, 48000.0); } else { evaluator.tick_channels(plan, &[], 48000.0, &mut frame); }
        for (channel, value) in frame.iter().enumerate() { out[channel][at] = value.to_bits(); }
    }
    (out.concat(), evaluator.state().iter().map(|word| word.to_bits()).collect())
}

/// The same from a compiled build, in the block partition `chunks`.
fn run(instance: &mut Instance, channels: usize, chunks: &[usize]) -> (Vec<u32>, Vec<u32>) {
    let mut out = vec![vec![f32::from_bits(0x7fc0_1545); FRAMES]; channels];
    let (mut at, mut turn) = (0, 0);
    while at < FRAMES {
        let count = chunks[turn % chunks.len()].min(FRAMES - at);
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
        if channels == 1 { instance.process(&[], slices.remove(0)).unwrap(); } else { instance.process_channels(&[], &mut slices).unwrap(); }
        at += count; turn += 1;
    }
    (out.concat().iter().map(|sample| sample.to_bits()).collect(), instance.state().to_vec())
}

/// Every internal build: the `llvm` block and the lanes kernel at -O3 and -O0, eight lanes where the processor has
/// AVX2, each in three block partitions, against `want`.
fn every_build(name: &str, plan: &Plan, channels: usize, want: &(Vec<u32>, Vec<u32>)) {
    let mut wide = lanes::Options::WIDE;
    wide.probe_depth = 0;
    for (label, backend) in [("llvm", Backend::Llvm), ("lanes", LANES), ("wide", Backend::LlvmLanes(wide))] {
        if label == "wide" && !std::is_x86_feature_detected!("avx2") { continue; }
        for opt in [3u8, 0] { for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
            let got = run(&mut instance(&format!("{name}-{label}"), plan, backend, opt), channels, chunks);
            assert_eq!(got.0, want.0, "{name} {label} O{opt} {chunks:?}: samples");
            assert_eq!(got.1, want.1, "{name} {label} O{opt} {chunks:?}: state");
        }}
    }
}

#[test]
fn a_voice_that_asks_its_envelope_equals_the_reference_and_the_envelope_written_in() {
    for count in [4usize, 8] {
        let plan = compile(&asking(count), None).unwrap_or_else(|error| panic!("{count}: {error}"));
        let want = reference(&plan, 1);
        let loud = want.0.iter().filter(|word| f32::from_bits(**word).abs() > 0.05).count();
        assert!(loud > 5_000, "{count}: {loud} loud samples");
        // Every voice rests between its notes, so there are runs where the sum is exactly +0.0.
        assert!(want.0.windows(500).any(|run| run.iter().all(|word| *word == 0)), "{count}: no frame where all rest");
        every_build(&format!("asking{count}"), &plan, 1, &want);
        // The same voice with its envelope written in, resting on the same condition by hand, gives the same samples.
        let by_hand = compile(&inlined(count, "rest when !open && level < 0.0001 && on == seen && left == 0;"), None).unwrap();
        assert_eq!(reference(&by_hand, 1).0, want.0, "{count}: the envelope written in");
        // And resting is observable: a voice that never rests runs its oscillator on, so its next note starts elsewhere.
        let never = compile(&inlined(count, ""), None).unwrap();
        assert_ne!(reference(&never, 1).0, want.0, "{count}: a voice that never rests");
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert!(lane.vectors >= 1, "{count}: the voices do not pack\n{}", lane.dump());
    }
}

#[test]
fn a_rest_may_ask_only_its_own_modules() {
    let program = musicalqlang::compile(&asking(4), None).unwrap();
    Plan::lower(&program).unwrap();
    let rest = program.voices[0].voices[1].rest.unwrap();
    let own = program.voices[0].voices[1].states.clone();
    // The state reads in voice 1's rest cone, by the name of the slot read.
    let mut cone = vec![rest];
    let mut reads = Vec::new();
    while let Some(id) = cone.pop() {
        if let Op::State(slot) = program.nodes[id].op { reads.push((id, slot)); }
        cone.extend(program.nodes[id].op.deps());
    }
    let read = |suffix: &str| *reads.iter().find(|(_, slot)| program.states[*slot].name.ends_with(suffix))
        .unwrap_or_else(|| panic!("voice 1's rest reads no {suffix}"));
    let state = |name: &str| program.states.iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no state {name}"));
    let (env_node, env_slot) = read("v[1].env.level");
    assert!(own.contains(&env_slot) && program.states[env_slot].owner.ends_with("v[1].env"));
    let (left_node, _) = read("v[1].left");
    // Voice 1's rest made to read voice 0's envelope in place of its own, and then the parent's counter in place of
    // its own `left`; each swap keeps the word's type.
    for (node, other) in [(env_node, state("Main.v[0].env.level")), (left_node, state("Main.t"))] {
        let mut bad = program.clone();
        bad.nodes[node].op = Op::State(other);
        bad.nodes[node].owner = Some(program.states[other].owner.clone());
        bad.verify().unwrap_or_else(|error| panic!("{}: {error:?}", program.states[other].name));
        let error = Plan::lower(&bad).unwrap_err();
        assert!(error.contains("rest reads foreign/child state"), "{}: {error}", program.states[other].name);
    }
}

/// Language D040's own example: a stereo spread whose voices place themselves by `voice_index()`.
fn spread(count: usize) -> String {
    format!("processor Saw {{
    input dt: f32;
    input start: f32;
    state phase: f32 = 0.0;
    state begun: bool = false;
    output y: f32;
    process {{
        let p = select(begun, phase, start);
        y = p * 2.0 - 1.0;
        let advanced = p + dt;
        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);
        begun <- true;
    }}
}}
processor Voice {{
    input pitch: f32;
    input spread: f32;
    state level: f32 = 0.5 + 0.1 * to_f32(voice_index());
    state step: i32 = voice_count() * 10 + voice_index();
    node saw: Saw;
    output left: sample;
    output right: sample;
    rest when voice_index() >= 3 && level > 2.0;
    process {{
        let place = to_f32(voice_index()) / to_f32(voice_count() - 1);
        let detune = exp2((place - 0.5) * spread / 12.0);
        let y = saw(dt: pitch * detune / sample_rate, start: place) * level;
        left = y * (1.0 - place) + to_f32(step) * 0.0001;
        right = y * place;
        level <- level * 0.99995;
        step <- step + 1;
    }}
}}
processor Main {{
    param spread: f32 = 0.2;
    voices v: Voice[{count}];
    output left: sample;
    output right: sample;
    process {{
        let (l, r) = v(pitch: 110.0, spread: spread);
        left = l;
        right = r;
    }}
}}
")
}

#[test]
fn voices_that_know_their_place_keep_one_shape_and_pack_into_lanes() {
    for count in [4usize, 8] {
        let program = musicalqlang::compile(&spread(count), None).unwrap();
        // One shape: every voice has as many states, and the index reaches each as a parent value below the fold.
        let group = &program.voices[0];
        assert!(group.voices.iter().all(|voice| voice.states.len() == group.voices[0].states.len()));
        let plan = compile(&spread(count), None).unwrap_or_else(|error| panic!("{count}: {error}"));
        let want = reference(&plan, 2);
        // Each voice's initializers differ: the initial state words are not all alike.
        let level = |k: usize| program.states.iter().find(|s| s.name.ends_with(&format!("v[{k}].level"))).unwrap().initial.clone();
        assert_ne!(format!("{:?}", level(0)), format!("{:?}", level(count - 1)));
        every_build(&format!("spread{count}"), &plan, 2, &want);
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert!(lane.vectors >= 1, "{count}: the voices do not pack\n{}", lane.dump());
    }
}

/// The language's own D039 example (`examples/selfplay/rests.aud` at the pin, copied unchanged).
const RESTS: &str = include_str!("fixtures/cl20/rests.aud");

#[test]
fn the_native_compact_module_of_a_resting_program_equals_the_reference_where_it_builds() {
    // CL20's widened rest check is in the Plan, which Codex's Native backend shares: `rests.aud` was refused there
    // until now and builds as a compact public module. Whatever builds must equal the evaluator through the
    // language's host; whatever does not must be refused, not crash.
    let mut built = 0;
    for (name, source) in [("rests", RESTS.to_string()), ("asking", asking(4))] {
        let program = musicalqlang::compile(&source, None).unwrap();
        let plan = compile(&source, None).unwrap();
        let want = reference(&plan, 1);
        assert!(want.0.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > FRAMES / 4, "{name}: a silent program checks little");
        for events in [false, true] {
            let tag = format!("native-compact-{name}{}", if events { "-events" } else { "" });
            let artifact = match public::build_with_options(&program, Backend::Native, &directory(&tag), 3, events, Storage::Compact) {
                Ok(artifact) => artifact,
                Err(error) => { eprintln!("{tag}: refused: {error}"); continue; }
            };
            built += 1;
            let module = unsafe { musicalqlang::host::Module::load(&artifact.dll).unwrap() };
            for chunks in [&[4096usize][..], &[1], &[64, 5, 300]] {
                let mut instance = module.instance(48000.0, 4096).unwrap();
                instance.check_identity(&program, &artifact.dll).unwrap();
                let mut out = vec![f32::from_bits(0x7fc0_1545); FRAMES];
                let (mut at, mut turn) = (0, 0);
                while at < FRAMES {
                    let count = chunks[turn % chunks.len()].min(FRAMES - at);
                    assert_eq!(instance.process(None, &mut out[at..at + count]), 0, "{tag}");
                    at += count; turn += 1;
                }
                let got: Vec<u32> = out.iter().map(|sample| sample.to_bits()).collect();
                assert_eq!(got, want.0, "{tag} {chunks:?}");
            }
        }
    }
    assert!(built >= 1, "rests.aud no longer builds on the native compact route");
}

#[test]
fn public_modules_of_both_slices_equal_the_reference_through_the_languages_host() {
    for (name, source, channels) in [("asking", asking(4), 1usize), ("spread", spread(4), 2)] {
        let program = musicalqlang::compile(&source, None).unwrap();
        let plan = compile(&source, None).unwrap();
        let want = reference(&plan, channels);
        let mut built = Vec::new();
        for opt in [3u8, 0] { for events in [false, true] {
            let tag = format!("{name}-O{opt}{}", if events { "-events" } else { "" });
            built.push((format!("llvm ssa {tag}"), public::build_with_options(&program, Backend::Llvm, &directory(&format!("public-ssa-{tag}")), opt, events, Storage::Ssa).unwrap()));
            built.push((format!("lanes {tag}"), llvm_lanes::build_public(&program, lanes::Options::ALL, &directory(&format!("public-lanes-{tag}")), opt, events, public::LlvmOptions::default()).unwrap()));
        }}
        for (label, artifact) in &built {
            let module = unsafe { musicalqlang::host::Module::load(&artifact.dll).unwrap() };
            for chunks in [&[4096usize][..], &[1], &[64, 5, 300]] {
                let mut instance = module.instance(48000.0, 4096).unwrap();
                instance.check_identity(&program, &artifact.dll).unwrap();
                let mut out = vec![vec![f32::from_bits(0x7fc0_1545); FRAMES]; channels];
                let (mut at, mut turn) = (0, 0);
                while at < FRAMES {
                    let count = chunks[turn % chunks.len()].min(FRAMES - at);
                    let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
                    let status = if channels == 1 { instance.process(None, slices[0]) } else { instance.process_channels(&[], &mut slices) };
                    assert_eq!(status, 0, "{label}");
                    at += count; turn += 1;
                }
                let got: Vec<u32> = out.concat().iter().map(|sample| sample.to_bits()).collect();
                assert_eq!(got, want.0, "{label} {chunks:?}");
                let header = instance.state_bits().len() - plan.state_initial.len() - plan.parameter_initial.len();
                assert_eq!(&instance.state_bits()[header..header + want.1.len()], &want.1[..], "{label} {chunks:?}: state");
            }
        }
    }
}
