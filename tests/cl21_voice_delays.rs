use musicalqcompiler::{artifact::{self, Backend}, host::{ExecutionMode, Instance}, lanes, llvm_lanes,
    plan::{DelayPolicy, Plan}, public::{self, Storage}, reference::Evaluator};
use musicalqlang::{host::{Event, Module}, ir::{Op, Program}};
use std::{fs, path::{Path, PathBuf}, process::Command};

const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL21"))
        .join("cl21").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

fn pluck(count: usize, literal: bool) -> String { plucked(count, literal, false) }

fn plucked(count: usize, literal: bool, notes: bool) -> String {
    let on: Vec<String> = (0..count).map(|k| format!("to_f32((t + {}) >> 12)", k * 1731 % 4096)).collect();
    let (on_member, call) = if notes { ("note on: f32 = 0.0;", String::new()) } else { ("input on: f32;", format!("on: [{}], ", on.join(", "))) };
    let pitch: Vec<String> = (0..count).map(|k| format!("{:.1}", 110.0 + 61.7 * k as f32)).collect();
    let distance = if literal { "37".to_string() } else { "sample_rate / pitch".to_string() };
    format!("processor Pluck {{
    {on_member}
    input pitch: f32;
    param decay: f32 = 0.996;
    state seen: f32 = 0.0;
    state left: i32 = 0;
    state phase: f32 = 0.0;
    delay line: sample[2048];
    output y: sample;
    process {{
        let started = on != seen;
        let remaining = select(started, 300, max(left - 1, 0));
        let saw = phase * 2.0 - 1.0;
        let back = tap(line, {distance});
        let x = select(remaining > 0, saw, back * decay);
        line <- x;
        y = x * 0.2;
        seen <- on;
        left <- remaining;
        let advanced = phase + 0.0137 * to_f32(voice_index() + 1);
        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);
    }}
}}
processor Strings {{
    state t: i32 = 0;
    voices v: Pluck[{count}];
    output y: sample;
    process {{
        t <- t + 1;
        y = v({call}pitch: [{}]);
    }}
}}
", pitch.join(", "))
}

const COMB: &str = "processor Comb {
    input x: sample;
    param fb: f32 = 0.5;
    state wob: f32 = 0.0;
    delay mem: sample[300];
    output y: sample;
    process {
        let w = wob + 1.3 / sample_rate;
        wob <- select(w >= 1.0, w - 1.0, w);
        let t = tap(mem, wob * 400.0 - 30.0);
        mem <- x + t * fb;
        y = x * 0.5 + t * 0.5;
    }
}
processor Plain {
    input on: f32;
    state seen: f32 = 0.0;
    state level: f32 = 0.0;
    state phase: f32 = 0.0;
    output y: sample;
    rest when level < 0.0001 && on == seen;
    process {
        let started = on != seen;
        seen <- on;
        let next = select(started, 1.0, level * 0.999);
        level <- next;
        let p = phase + 0.01 + to_f32(voice_index()) * 0.003;
        phase <- select(p >= 1.0, p - 1.0, p);
        y = next * (phase - 0.5);
    }
}
";

fn mixed(count: usize, stereo: bool, plain: bool) -> String {
    let on: Vec<String> = (0..count).map(|k| format!("to_f32((t + {}) >> 11)", k * 977 % 2048)).collect();
    let pitch: Vec<String> = (0..count).map(|k| format!("{:.1}", 180.0 + 47.3 * k as f32)).collect();
    let outputs = if stereo { "    output l: sample;\n    output r: sample;" } else { "    output y: sample;" };
    let mix = "(src * 0.25 + ta * 0.1 + tb * 0.3 + tn * 0.05 + tc * 0.2 + tk * 0.1 + tm * 0.2) * level";
    let tail = if stereo {
        format!("        let s = {mix};\n        let place = to_f32(voice_index()) / to_f32(max(voice_count() - 1, 1));\n        l = s * (1.0 - place);\n        r = s * place + tb * 0.1;")
    } else { format!("        y = {mix};") };
    let group = if plain { "    voices w: Plain[4];\n" } else { "" };
    let extra = if plain { " + w(on: [to_f32(t >> 10), to_f32((t + 300) >> 10), to_f32((t + 700) >> 10), to_f32((t + 900) >> 10)])" } else { "" };
    let (main_out, body) = if stereo {
        ("    output left: sample;\n    output right: sample;",
         format!("        let (a, b) = v(on: [{}], pitch: [{}]);\n        let back = tap(outer, to_f32(t & 1023) * 0.9);\n        outer <- a + back * 0.3;\n        left = a + back * 0.5{extra};\n        right = b;", on.join(", "), pitch.join(", ")))
    } else {
        ("    output y: sample;",
         format!("        let s = v(on: [{}], pitch: [{}]);\n        let back = tap(outer, to_f32(t & 1023) * 0.9);\n        outer <- s + back * 0.3;\n        y = s + back * 0.5{extra};", on.join(", "), pitch.join(", ")))
    };
    format!("{COMB}processor Voice {{
    input on: f32;
    input pitch: f32;
    note level: f32 = 0.5;
    state seen: f32 = 0.0;
    state phase: f32 = 0.0;
    state count: i32 = -7;
    delay a: sample[1];
    delay b: sample[64];
    delay c: sample[5000];
    node comb: Comb;
{outputs}
    process {{
        let started = on != seen;
        seen <- on;
        let p = phase + pitch / sample_rate;
        phase <- select(p >= 1.0, p - 1.0, p);
        count <- select(count >= 90, -11, count + 1);
        let src = select(started, 0.9, (phase * 2.0 - 1.0) * 0.3);
        let ta = tap(a, 1);
        let tb = tap(b, count + voice_index() * 3);
        let tn = tap(b, (phase - phase) / (phase - phase));
        let tc = tap(c, phase * 6000.0 + 0.5);
        let tk = tap(c, 37.5);
        let tm = comb(src + ta * 0.2);
        a <- src;
        b <- src + tb * 0.6;
        c <- tm + tc * -0.4;
{tail}
    }}
}}
processor Main {{
    state t: i32 = 0;
    delay outer: sample[777];
    voices v: Voice[{count}];
{group}{main_out}
    process {{
        t <- t + 1;
{body}
    }}
}}
")
}

fn ring_plan(source: &str) -> (Program, Plan) {
    let program = musicalqlang::compile(source, None).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap_or_else(|error| panic!("{error}"));
    (program, plan)
}

fn param(program: &Program, name: &str) -> usize {
    program.params.iter().position(|slot| slot.name == name).unwrap_or_else(|| panic!("no parameter {name}"))
}

const FRAMES: usize = 24_000;

type Changes<'a> = &'a [(usize, usize, f32)];

struct Run { samples: Vec<u32>, state: Vec<u32>, rings: Vec<u32> }

fn reference(plan: &Plan, channels: usize, changes: Changes) -> Run {
    let mut evaluator = Evaluator::new(plan);
    let mut out = vec![vec![0u32; FRAMES]; channels];
    let mut frame = vec![0.0f32; channels];
    for at in 0..FRAMES {
        for (when, index, value) in changes { if *when == at { evaluator.parameters_mut()[*index] = *value; } }
        if channels == 1 { frame[0] = evaluator.tick(plan, 0.0, 48000.0); } else { evaluator.tick_channels(plan, &[], 48000.0, &mut frame); }
        for (channel, value) in frame.iter().enumerate() { out[channel][at] = value.to_bits(); }
    }
    Run { samples: out.concat(), state: bits(evaluator.state()), rings: evaluator.rings() }
}

fn try_instance(name: &str, plan: &Plan, backend: Backend, opt: u8) -> Result<Instance, String> {
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{}-O{opt}", backend.name())), opt)?;
    Ok(unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() })
}

fn run(instance: &mut Instance, channels: usize, chunks: &[usize], changes: Changes) -> Run {
    let mut out = vec![vec![f32::from_bits(SENTINEL); FRAMES]; channels];
    let (mut at, mut turn) = (0, 0);
    while at < FRAMES {
        for (when, index, value) in changes { if *when == at { instance.parameters_mut()[*index] = *value; } }
        let next = changes.iter().map(|change| change.0).filter(|when| *when > at).min().unwrap_or(FRAMES);
        let count = chunks[turn % chunks.len()].min(next - at);
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
        if channels == 1 { instance.process(&[], slices.remove(0)).unwrap(); } else { instance.process_channels(&[], &mut slices).unwrap(); }
        at += count; turn += 1;
    }
    Run { samples: out.concat().iter().map(|sample| sample.to_bits()).collect(), state: instance.state().to_vec(), rings: instance.rings().to_vec() }
}

fn same(name: &str, got: &Run, want: &Run) {
    assert_eq!(got.samples.len(), want.samples.len(), "{name}: sample count");
    if let Some(at) = (0..want.samples.len()).find(|at| got.samples[*at] != want.samples[*at]) {
        panic!("{name}: samples first differ at word {at}: {:08x} against {:08x}", got.samples[at], want.samples[at]);
    }
    assert_eq!(got.state, want.state, "{name}: state");
    assert_eq!(got.rings.len(), want.rings.len(), "{name}: ring words");
    if let Some(at) = (0..want.rings.len()).find(|at| got.rings[*at] != want.rings[*at]) {
        panic!("{name}: ring words first differ at {at}: {:08x} against {:08x}", got.rings[at], want.rings[at]);
    }
}

fn every_internal_build(name: &str, plan: &Plan, channels: usize, changes: Changes) -> usize {
    let want = reference(plan, channels, changes);
    let loud = want.samples.iter().filter(|word| f32::from_bits(**word).abs() > 0.01).count();
    assert!(loud > FRAMES / 20, "{name}: {loud} loud samples check little");
    let mut wide = lanes::Options::WIDE;
    wide.probe_depth = 0;
    let mut built = 0;
    for (label, backend) in [("llvm", Backend::Llvm), ("lanes", LANES), ("wide", Backend::LlvmLanes(wide))] {
        if label == "wide" && !std::is_x86_feature_detected!("avx2") { continue; }
        for opt in [3u8, 0] {
            let mut instance = match try_instance(&format!("{name}-{label}"), plan, backend, opt) {
                Ok(instance) => instance,
                Err(error) => {
                    assert!(label == "llvm" && opt == 0 && error.contains("stack probe"), "{name} {label} O{opt}: {error}");
                    continue;
                }
            };
            built += 1;
            for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
                instance.reset();
                for (index, value) in plan.parameter_initial.iter().enumerate() { instance.parameters_mut()[index] = f32::from_bits(*value); }
                same(&format!("{name} {label} O{opt} {chunks:?}"), &run(&mut instance, channels, chunks, changes), &want);
            }
            if channels == 1 && label == "llvm" {
                instance.reset();
                for (index, value) in plan.parameter_initial.iter().enumerate() { instance.parameters_mut()[index] = f32::from_bits(*value); }
                instance.set_execution_mode(ExecutionMode::Tick);
                same(&format!("{name} tick O{opt}"), &run(&mut instance, 1, &[4096, 13], changes), &want);
            }
        }
    }
    assert!(built >= 3, "{name}: {built} builds");
    built
}

#[test]
fn voice_delays_lower_to_rings_and_the_fixed_lowering_still_refuses_them() {
    for (name, source) in [("pluck", pluck(4, false)), ("literal", pluck(4, true)), ("mixed", mixed(3, false, true)), ("stereo", mixed(3, true, true))] {
        let (program, plan) = ring_plan(&source);
        let voiced = program.voices[0].voices.iter().map(|voice| voice.delays.len()).sum::<usize>();
        assert!(voiced >= 4, "{name}: {voiced} voice delays");
        assert!(Plan::lower(&program).unwrap_err().contains("delay state is unsupported"), "{name}");
        assert_eq!(plan.delays.len(), program.delays.len(), "{name}: every delay is a ring");
        assert_eq!(plan.state_initial.len(), program.states.len(), "{name}: no shifting state words");
        assert_eq!(plan.dump(), Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap().dump(), "{name}");
        assert_eq!(plan.dump(), public::lower(&program).unwrap().dump(), "{name}: the public Plan");
        assert!(public::ring_state(&program), "{name}");
        for group in &program.voices { for voice in &group.voices { for delay in &voice.delays {
            let capacity = program.delays[*delay].capacity;
            assert_eq!(plan.delays[*delay].capacity, capacity, "{name}: ring {delay} keeps its declaration place");
            assert!(plan.delays[*delay].write.is_some(), "{name}: ring {delay} is written");
        }}}
    }
}

#[test]
fn every_internal_build_equals_the_reference_in_samples_state_and_every_ring_word() {
    for count in [1usize, 4, 5, 16] {
        let (_, plan) = ring_plan(&pluck(count, false));
        every_internal_build(&format!("pluck{count}"), &plan, 1, &[]);
    }
    let (_, plan) = ring_plan(&pluck(6, true));
    every_internal_build("literal6", &plan, 1, &[]);
    for (count, stereo) in [(1usize, false), (3, false), (5, true), (8, false)] {
        let source = mixed(count, stereo, count != 1);
        let (program, plan) = ring_plan(&source);
        let changes = [(9000, param(&program, "Main.v[0].level"), 1.5), (15000, param(&program, "Main.v.comb.fb"), -0.7)];
        every_internal_build(&format!("mixed{count}{}", if stereo { "s" } else { "" }), &plan, if stereo { 2 } else { 1 }, &changes);
    }
}

#[test]
fn voices_that_own_delays_stay_scalar_on_lanes_and_the_rest_still_packs() {
    let (_, plan) = ring_plan(&mixed(5, false, true));
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    let dump = lane.dump();
    assert!(dump.contains("lanes: fold of 4 voices") && dump.contains("4 voices in 1 vector(s) of 4"), "{dump}");
    assert_eq!(lane.vectors, 1, "{dump}");
    let taps: Vec<usize> = plan.values.iter().enumerate().filter(|(_, value)| matches!(value.instruction, musicalqcompiler::plan::Instruction::Tap { .. })).map(|(v, _)| v).collect();
    assert!(taps.len() >= 5 * 6 + 1, "{} taps", taps.len());
    for v in &taps { assert_eq!(lane.place[*v], lanes::Place::Scalar, "tap v{v}: {dump}"); }
    for class in &lane.classes { assert!(class.members.iter().all(|v| !taps.contains(v)), "{dump}"); }
    let without = mixed(5, false, true).replace("        let ta = tap(a, 1);", "        let ta = 0.0;")
        .replace("    delay a: sample[1];\n", "").replace("        a <- src;\n", "");
    let (_, other) = ring_plan(&without);
    let other = lanes::plan(&other, lanes::Options::ALL).unwrap();
    assert_eq!(other.vectors, lane.vectors, "{}", other.dump());
    for count in [4usize, 8] {
        let (_, plan) = ring_plan(&pluck(count, false));
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert_eq!(lane.vectors, 0, "{}", lane.dump());
        assert!(lane.dump().contains("ring delay tap, which stays scalar"), "{}", lane.dump());
        let silent = pluck(count, false).replace("let back = tap(line, sample_rate / pitch);", "let back = 0.0;")
            .replace("    delay line: sample[2048];\n", "").replace("        line <- x;\n", "");
        let (_, plain) = ring_plan(&silent);
        assert!(plain.delays.is_empty());
        assert!(lanes::plan(&plain, lanes::Options::ALL).unwrap().vectors >= 1, "the same voices without their delay pack");
    }
}

#[test]
fn a_note_plucks_one_voice_and_only_that_voices_ring_moves() {
    let (program, plan) = ring_plan(&plucked(4, false, true));
    let on = |k: usize| param(&program, &format!("Strings.v[{k}].on"));
    let silence = reference(&plan, 1, &[]);
    assert!(silence.samples.iter().all(|word| *word & 0x7fff_ffff == 0), "no note, no sound");
    let width = 2049;
    for k in 0..4 {
        let changes = [(1000, on(k), 1.0)];
        let want = reference(&plan, 1, &changes);
        for voice in 0..4 {
            let ring = &want.rings[voice * width + 1..(voice + 1) * width];
            let moved = ring.iter().any(|word| *word & 0x7fff_ffff != 0);
            assert_eq!(moved, voice == k, "note {k}: ring of voice {voice}");
            assert_eq!(want.rings[voice * width], (FRAMES % 2048) as u32, "note {k}: write index of voice {voice}");
        }
        every_internal_build(&format!("note{k}"), &plan, 1, &changes);
    }
}

const RELAY: &str = "processor Relay {
    input x: f32;
    delay p: sample[4];
    delay q: sample[8];
    output y: sample;
    process {
        let back = tap(q, 2);
        p <- back;
        q <- x;
        y = x + tap(p, 1);
    }
}
processor Two {
    state t: i32 = 0;
    voices v: Relay[3];
    output y: sample;
    process {
        t <- t + 1;
        y = v(x: [to_f32(t), to_f32(t) * 2.0, to_f32(t) * 3.0]);
    }
}
";

fn refused(program: &Program, want: &str) {
    program.verify().unwrap_or_else(|error| panic!("the language accepts it: {error:?}"));
    for policy in [DelayPolicy::Ring, DelayPolicy::RingAlways] {
        let error = Plan::lower_with_delays(program, policy).unwrap_err();
        assert!(error.contains(want), "{policy:?}: {error}");
    }
}

#[test]
fn the_voice_guard_checks_every_delay_a_voice_owns() {
    let (program, _) = ring_plan(&pluck(4, false));
    let group = program.voices[0].clone();
    let mut omitted = program.clone();
    for voice in &mut omitted.voices[0].voices { voice.delays.clear(); }
    refused(&omitted, "orphan indexed delay");
    let mut swapped = program.clone();
    let (first, second) = (group.voices[0].delays.clone(), group.voices[1].delays.clone());
    swapped.voices[0].voices[0].delays = second;
    swapped.voices[0].voices[1].delays = first;
    assert!(swapped.verify().unwrap_err().message.contains("voice state outside its voice"));
    for policy in [DelayPolicy::Ring, DelayPolicy::RingAlways] { assert!(Plan::lower_with_delays(&swapped, policy).unwrap_err().contains("voice state outside its voice")); }
    let mut twice = program.clone();
    twice.voices[0].voices[2].delays.push(group.voices[2].delays[0]);
    refused(&twice, "voice delay membership");
    let mut dropped = program.clone();
    dropped.voices[0].voices[3].delays.clear();
    refused(&dropped, "orphan indexed delay");
    let mut resting = program.clone();
    let mut gate = program.nodes[0].clone();
    gate.op = Op::Constant(musicalqlang::ir::Value::Bool(false));
    gate.ty = musicalqlang::ir::Type::Bool;
    gate.owner = None;
    gate.rate = musicalqlang::ir::Rate::Constant;
    resting.nodes.push(gate);
    resting.voices[0].voices[2].rest = Some(resting.nodes.len() - 1);
    refused(&resting, "a voice with a rest clause may not own delays");
    let tap_of = |program: &Program, delay: usize| program.nodes.iter().position(|node| matches!(node.op, Op::Tap(d, _) if d == delay)).unwrap();
    let mut sibling = program.clone();
    let node = tap_of(&program, group.voices[1].delays[0]);
    let Op::Tap(_, distance) = program.nodes[node].op else { unreachable!() };
    sibling.nodes[node].op = Op::Tap(group.voices[0].delays[0], distance);
    sibling.nodes[node].owner = Some(program.delays[group.voices[0].delays[0]].owner.clone());
    refused(&sibling, "voice reads sibling delay");

    let (relay, relay_plan) = ring_plan(RELAY);
    assert_eq!(relay.delays.iter().map(|delay| delay.capacity as u64).sum::<u64>(), 36);
    assert_eq!(relay_plan.delays.len(), relay.delays.len(), "literal taps of small voice delays are rings too");
    assert_eq!(relay_plan.state_initial.len(), relay.states.len(), "no voice delay becomes shifting state");
    assert_eq!(relay_plan.dump(), Plan::lower_with_delays(&relay, DelayPolicy::RingAlways).unwrap().dump());
    let frames: Vec<f32> = { let mut evaluator = Evaluator::new(&relay_plan); (0..12).map(|_| evaluator.tick(&relay_plan, 0.0, 48000.0)).collect() };
    let want: Vec<f32> = (1..=12).map(|t: i32| { let x = (t - 1) as f32; 6.0 * x + if t >= 4 { 6.0 * (t - 4) as f32 } else { 0.0 } }).collect();
    assert_eq!(bits(&frames), bits(&want), "each voice relays its own input through its two rings");
    let rings = &relay.voices[0];
    let node = tap_of(&relay, rings.voices[2].delays[1]);
    let Op::Tap(_, distance) = relay.nodes[node].op else { unreachable!() };
    let mut sibling = relay.clone();
    sibling.nodes[node].op = Op::Tap(rings.voices[0].delays[1], distance);
    sibling.nodes[node].owner = Some(relay.delays[rings.voices[0].delays[1]].owner.clone());
    refused(&sibling, "voice reads sibling delay");
    let mut fixed = program.clone();
    for voice in &mut fixed.voices[0].voices { voice.delays.clear(); }
    assert!(Plan::lower(&fixed).unwrap_err().contains("unsupported compiler feature: delay lowering"));
}

fn language_words(program: &Program, image: &public::Artifact, state: &[u32], parameters: &[u32], rings: &[u32], capacity: u32, rate: f32) -> Vec<u32> {
    let mut words = vec![public::MAGIC, capacity, rate.to_bits(), image.layout.fingerprint, program.state_bytes() as u32];
    words.extend(state);
    words.extend(parameters);
    let (mut heads, mut histories, mut at) = (Vec::new(), Vec::<u32>::new(), 0);
    for delay in &program.delays {
        heads.push(rings[at]);
        histories.extend(&rings[at + 1..at + 1 + delay.capacity as usize]);
        at += delay.capacity as usize + 1;
    }
    assert_eq!(at, rings.len());
    words.extend(heads);
    words.extend(histories);
    words
}

fn reference_parameters(plan: &Plan, changes: Changes, frames: usize) -> Vec<u32> {
    let mut parameters = plan.parameter_initial.clone();
    for (when, index, value) in changes { if *when < frames { parameters[*index] = value.to_bits(); } }
    parameters
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Body { Llvm, Lanes }

fn public_build(program: &Program, name: &str, body: Body, opt: u8, events: bool) -> Result<public::Artifact, String> {
    let root = directory(&format!("public-{name}-{body:?}-O{opt}{}", if events { "-events" } else { "" }));
    match body {
        Body::Llvm => public::build_with_options(program, Backend::Llvm, &root, opt, events, Storage::Ssa),
        Body::Lanes => llvm_lanes::build_public(program, lanes::Options::ALL, &root, opt, events, public::LlvmOptions::default()),
    }
}

fn public_run(instance: &mut musicalqlang::host::Instance, channels: usize, chunks: &[usize], changes: Changes, mode: u8) -> Vec<u32> {
    let mut out = vec![vec![f32::from_bits(SENTINEL); FRAMES]; channels];
    let (mut at, mut turn) = (0, 0);
    while at < FRAMES {
        let count = if mode == 0 {
            for (when, index, value) in changes { if *when == at { assert_eq!(instance.set_param(*index as u32, *value), 0); } }
            let next = changes.iter().map(|change| change.0).filter(|when| *when > at).min().unwrap_or(FRAMES);
            chunks[turn % chunks.len()].min(next - at)
        } else { chunks[turn % chunks.len()].min(FRAMES - at) };
        let events: Vec<Event> = changes.iter().filter(|change| mode != 0 && change.0 >= at && change.0 < at + count)
            .map(|change| Event { offset: (change.0 - at) as u32, index: change.1 as u32, value: change.2 }).collect();
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
        let status = match (channels, mode) {
            (1, 0) => instance.process(None, slices.remove(0)),
            (1, 1) => instance.process_events(None, slices.remove(0), &events),
            (1, _) => instance.process_events_by_splitting(None, slices.remove(0), &events),
            (_, 0) => instance.process_channels(&[], &mut slices),
            (_, 1) => instance.process_channels_events(&[], &mut slices, &events),
            (_, _) => instance.process_channels_events_by_splitting(&[], &mut slices, &events),
        };
        assert_eq!(status, 0, "mode {mode} at {at}");
        at += count; turn += 1;
    }
    out.concat().iter().map(|sample| sample.to_bits()).collect()
}

#[test]
fn public_modules_hold_every_voice_ring_where_the_language_lays_it_out() {
    let mut checked = 0;
    for (name, source, channels) in [("pluck4", pluck(4, false), 1usize), ("mixed3", mixed(3, false, true), 1), ("stereo3", mixed(3, true, true), 2), ("literal5", pluck(5, true), 1)] {
        let (program, plan) = ring_plan(&source);
        let changes: Vec<(usize, usize, f32)> = if name.starts_with("pluck") || name.starts_with("literal") {
            vec![(5000, param(&program, "Strings.v.decay"), 0.9), (5001, param(&program, "Strings.v.decay"), 0.999)]
        } else {
            vec![(9000, param(&program, "Main.v[0].level"), 1.5), (15000, param(&program, "Main.v.comb.fb"), -0.7), (15000, param(&program, "Main.v[2].level"), 0.0)]
        };
        let want = reference(&plan, channels, &changes);
        let evaluator = Evaluator::new(&plan);
        let initial = (bits(evaluator.state()), evaluator.rings());
        let parameters = reference_parameters(&plan, &changes, FRAMES);
        for body in [Body::Llvm, Body::Lanes] { for opt in [3u8, 0] { for events in [false, true] {
            let context = format!("{name} {body:?} O{opt} events={events}");
            let image = match public_build(&program, name, body, opt, events) {
                Ok(image) => image,
                Err(error) => { assert!(body == Body::Llvm && opt == 0 && error.contains("stack probe"), "{context}: {error}"); continue; }
            };
            assert_eq!((image.layout.state_bytes as usize, image.layout.fingerprint >> 20, image.layout.header_words()), (program.state_bytes(), public::EXACT_SIZE_TAG, 5), "{context}");
            let metadata = fs::read_to_string(image.dll.with_extension("metadata.json")).unwrap();
            assert!(metadata.contains("\"delay_storage\":\"rings-in-state\"") && metadata.contains(&format!("\"delay_count\":{}", program.delays.len())), "{context}: {metadata}");
            let module = unsafe { Module::load(&image.dll).unwrap() };
            assert_eq!(module.event_requirements().is_some(), events, "{context}");
            let modes: &[u8] = if events { &[1, 2] } else { &[0] };
            for &mode in modes { for chunks in [&[4096usize][..], &[1], &[64, 5, 300]] {
                let mut instance = module.instance(48000.0, 4096).unwrap();
                instance.check_identity(&program, &image.dll).unwrap();
                assert_eq!(instance.state_bits(), &language_words(&program, &image, &initial.0, &plan.parameter_initial, &initial.1, 4096, 48000.0)[..], "{context}: prepared");
                let samples = public_run(&mut instance, channels, chunks, &changes, mode);
                assert_eq!(samples, want.samples, "{context} mode {mode} {chunks:?}: samples");
                assert_eq!(instance.state_bits(), &language_words(&program, &image, &want.state, &parameters, &want.rings, 4096, 48000.0)[..], "{context} mode {mode} {chunks:?}: every state word");
                checked += 1;
                if chunks.len() == 1 && chunks[0] == 1 {
                    assert_eq!(instance.reset(), 0);
                    assert_eq!(instance.state_bits(), &language_words(&program, &image, &initial.0, &parameters, &initial.1, 4096, 48000.0)[..], "{context}: reset keeps the parameters and clears every ring");
                    assert_eq!(instance.prepare(44100.0, 32), 0);
                    assert_eq!(instance.state_bits(), &language_words(&program, &image, &initial.0, &plan.parameter_initial, &initial.1, 32, 44100.0)[..], "{context}: prepared again");
                }
            }}
        }}}
    }
    assert!(checked >= 40, "{checked} public runs");
}

#[test]
fn native_voice_delay_admission_depends_on_the_processing_route() {
    for (name, source) in [("computed", pluck(4, false)), ("literal", pluck(4, true)),
                           ("mono-mixed", mixed(3, false, false)), ("planar-mixed", mixed(3, true, false))] {
        let (program, plan) = ring_plan(&source);
        let channels = program.outputs.len();
        let want = reference(&plan, channels, &[]);
        for backend in [Backend::Native, Backend::NativeAllocated] {
            let output = directory(&format!("{name}-internal-{}", backend.name()));
            let built = artifact::build(&plan, backend, &output, 3);
            if backend == Backend::Native && plan.channels.is_none() {
                let error = built.err().expect("the generic scratch factory must refuse a mono ring");
                assert!(error.contains("ring delay emission is implemented only by the llvm and llvm-lanes backends"), "{}: {error}", backend.name());
                assert!(!output.exists());
            } else {
                let image = built.unwrap_or_else(|error| panic!("{name} {}: {error}", backend.name()));
                assert_eq!(image.plan.dump(), plan.dump());
                let mut instance = unsafe { Instance::load(&image.dll, &plan, 48000.0).unwrap() };
                same(&format!("{name} {}", backend.name()), &run(&mut instance, channels, &[4096, 7, 131], &[]), &want);
            }
            for storage in [Storage::Legacy, Storage::Compact, Storage::Ssa] { for events in [false, true] {
                let out = directory(&format!("{name}-public-{}-{storage:?}-{events}", backend.name()));
                let built = public::build_with_options(&program, backend, &out, 3, events, storage);
                if backend == Backend::Native && storage == Storage::Legacy && plan.channels.is_some() {
                    let artifact = built.unwrap();
                    assert_eq!(artifact.plan.dump(), plan.dump());
                    assert_eq!(artifact.layout.state_bytes as usize, program.state_bytes());
                    continue;
                }
                let error = built.err().unwrap();
                let want = match (backend, storage) {
                    (_, Storage::Ssa) => "SSA public storage requires llvm",
                    (Backend::Native, _) if plan.channels.is_some() => "multichannel emission is implemented only by the llvm and llvm-lanes backends",
                    (Backend::Native, _) => "ring delay emission is implemented only by the llvm and llvm-lanes backends",
                    (_, Storage::Compact) => "compact public storage requires native",
                    _ => "public native-allocated is unsupported",
                };
                assert!(error.contains(want), "{} {storage:?} events={events}: {error}", backend.name());
            }}
        }
        for storage in [Storage::Legacy, Storage::Compact] {
            let error = public::build_with_options(&program, Backend::Llvm, &directory("llvm-public-legacy"), 3, false, storage).err().unwrap();
            let want = if storage == Storage::Legacy { "SSA storage (--backend llvm or llvm-lanes with --public-storage ssa); no fallback" } else { "compact public storage requires native" };
            assert!(error.contains(want), "{storage:?}: {error}");
        }
    }
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_renders_and_builds_voices_with_delays() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let source = root.join("strings.aud");
    fs::write(&source, pluck(4, false)).unwrap();
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let mut renders = Vec::new();
    for (name, arguments, file) in [
        ("llvm", &["--backend", "llvm"][..], "llvm.wav"),
        ("native", &["--backend", "native"], "native-f32-ring.wav"),
        ("native-allocated", &["--backend", "native-allocated"], "native-allocated.wav"),
        ("tick", &["--backend", "llvm", "--kernel", "tick"], "llvm.wav"),
        ("o0", &["--backend", "llvm", "--llvm-opt", "0"], "llvm.wav"),
        ("lanes", &["--backend", "llvm-lanes"], "llvm-lanes.wav"),
        ("lanes-o0", &["--backend", "llvm-lanes", "--llvm-opt", "0"], "llvm-lanes.wav"),
    ] {
        let directory = out(name);
        let mut all = vec!["render", source, "--seconds", "1", "--out", &directory];
        all.extend(arguments);
        let (ok, text) = audioc(&all);
        assert!(ok, "{name}: {text}");
        let wav = fs::read(Path::new(&directory).join(file)).unwrap();
        renders.push((name, wav[wav.len() - 4 * 48000..].to_vec()));
    }
    let (program, plan) = ring_plan(&pluck(4, false));
    let mut evaluator = Evaluator::new(&plan);
    let want: Vec<u8> = (0..48000).flat_map(|_| evaluator.tick(&plan, 0.0, 48000.0).to_le_bytes()).collect();
    assert!(want.chunks(4).filter(|word| word != &[0, 0, 0, 0]).count() > 10_000);
    for (name, samples) in &renders { assert!(samples == &want, "{name}: the render equals the reference"); }
    for (name, arguments, file, events) in [
        ("public-llvm", &["--backend", "llvm"][..], "public-llvm.dll", false),
        ("public-llvm-events", &["--backend", "llvm", "--public-events", "on"], "public-llvm.dll", true),
        ("public-lanes", &["--backend", "llvm-lanes"], "public-llvm-lanes.dll", false),
        ("public-lanes-events", &["--backend", "llvm-lanes", "--public-events", "on"], "public-llvm-lanes.dll", true),
    ] {
        let directory = out(name);
        let mut all = vec!["build", source, "--abi", "public", "--public-storage", "ssa", "--out", &directory];
        all.extend(arguments);
        let (ok, text) = audioc(&all);
        assert!(ok, "{name}: {text}");
        let dll = Path::new(&directory).join(file);
        let module = unsafe { Module::load(&dll).unwrap() };
        assert_eq!(module.event_requirements().is_some(), events, "{name}");
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &dll).unwrap();
        let mut y = vec![f32::from_bits(SENTINEL); 48000];
        for block in y.chunks_mut(4096) { assert_eq!(instance.process(None, block), 0); }
        assert!(bits(&y).iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>() == want, "{name}");
    }
    let (ok, text) = audioc(&["render", source, "--delays", "fixed", "--out", &out("fixed")]);
    assert!(!ok && text.contains("delay state is unsupported"), "{text}");
    let (ok, text) = audioc(&["build", source, "--abi", "public", "--backend", "native", "--out", &out("public-native")]);
    assert!(!ok, "{text}");
    let (ok, text) = audioc(&["--help"]);
    assert!(ok && text.contains("Delays inside voices (CL21)"), "{text}");
}
