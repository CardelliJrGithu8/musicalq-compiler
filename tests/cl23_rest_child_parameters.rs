use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, plan::Plan, reference::Evaluator};
use musicalqlang::ir::Op;
use std::path::{Path, PathBuf};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL23"))
        .join("cl23").join(name)
}

const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);
const FRAMES: usize = 30_000;

fn envelope(floor: &str) -> String {
    format!("processor Env {{
    input gate: bool;
    param floor: f32 = {floor};
    state level: f32 = 0.0;
    state open: bool = false;
    output y: f32;
    rest when !open && level < floor;
    process {{
        let next = select(gate, level + (1.0 - level) * 0.01, level * 0.995);
        y = next;
        level <- next;
        open <- gate;
    }}
}}
")
}

fn voices(count: usize, members: &str, rest: &str, level: &str, parent: &str) -> String {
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
    {parent}
    voices v: Voice[{count}];
    output y: sample;
    process {{
        t <- t + 1;
        y = v(on: [{}], pitch: [{}]);
    }}
}}
", on.join(", "), pitch.join(", "))
}

fn asking(count: usize, floor: &str) -> String {
    format!("{}{}", envelope(floor), voices(count, "node env: Env;", "rest when resting(env) && on == seen && left == 0;",
        "let amp = env(gate: remaining > 0);", "param gain: f32 = 0.5;"))
}

fn inlined(count: usize, floor: &str) -> String {
    voices(count, &format!("param floor: f32 = {floor};\n    state level: f32 = 0.0;\n    state open: bool = false;"),
        "rest when !open && level < floor && on == seen && left == 0;",
        "let gate = remaining > 0;\n        let amp = select(gate, level + (1.0 - level) * 0.01, level * 0.995);\n        level <- amp;\n        open <- gate;",
        "param gain: f32 = 0.5;")
}

fn instance(name: &str, plan: &Plan, backend: Backend, opt: u8) -> Instance {
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{}-O{opt}", backend.name())), opt)
        .unwrap_or_else(|error| panic!("{name} {} O{opt}: {error}", backend.name()));
    let mut instance = unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(ExecutionMode::Block);
    instance
}

fn reference(plan: &Plan) -> (Vec<u32>, Vec<u32>) {
    let mut evaluator = Evaluator::new(plan);
    let out: Vec<u32> = (0..FRAMES).map(|_| evaluator.tick(plan, 0.0, 48000.0).to_bits()).collect();
    (out, evaluator.state().iter().map(|word| word.to_bits()).collect())
}

fn run(instance: &mut Instance, chunks: &[usize]) -> (Vec<u32>, Vec<u32>) {
    let mut out = vec![f32::from_bits(0x7fc0_1545); FRAMES];
    let (mut at, mut turn) = (0, 0);
    while at < FRAMES {
        let count = chunks[turn % chunks.len()].min(FRAMES - at);
        instance.process(&[], &mut out[at..at + count]).unwrap();
        at += count; turn += 1;
    }
    (out.iter().map(|sample| sample.to_bits()).collect(), instance.state().to_vec())
}

fn every_build(name: &str, plan: &Plan, want: &(Vec<u32>, Vec<u32>)) {
    let mut wide = lanes::Options::WIDE;
    wide.probe_depth = 0;
    for (label, backend) in [("llvm", Backend::Llvm), ("lanes", LANES), ("wide", Backend::LlvmLanes(wide))] {
        if label == "wide" && !std::is_x86_feature_detected!("avx2") { continue; }
        for opt in [3u8, 0] { for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
            let got = run(&mut instance(&format!("{name}-{label}"), plan, backend, opt), chunks);
            assert_eq!(got.0, want.0, "{name} {label} O{opt} {chunks:?}: samples");
            assert_eq!(got.1, want.1, "{name} {label} O{opt} {chunks:?}: state");
        }}
    }
}

#[test]
fn a_voice_that_asks_a_child_resting_on_its_own_parameter_equals_the_reference_and_the_rule_written_in() {
    for count in [4usize, 8] {
        let plan = compile(&asking(count, "0.0001"), None).unwrap_or_else(|error| panic!("{count}: {error}"));
        let want = reference(&plan);
        let loud = want.0.iter().filter(|word| f32::from_bits(**word).abs() > 0.05).count();
        assert!(loud > 5_000, "{count}: {loud} loud samples");
        assert!(want.0.windows(500).any(|run| run.iter().all(|word| *word == 0)), "{count}: no frame where all rest");
        every_build(&format!("asking{count}"), &plan, &want);
        let by_hand = compile(&inlined(count, "0.0001"), None).unwrap();
        assert_eq!(reference(&by_hand).0, want.0, "{count}: the envelope written in");
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert!(lane.vectors >= 1, "{count}: the voices do not pack\n{}", lane.dump());
    }
}

#[test]
fn the_child_parameter_decides_when_the_voice_rests() {
    let low = compile(&asking(4, "0.0001"), None).unwrap();
    let high = compile(&asking(4, "0.2"), None).unwrap();
    let (low_out, high_out) = (reference(&low).0, reference(&high).0);
    assert_ne!(low_out, high_out, "the child's floor parameter changes nothing");
    assert_eq!(reference(&compile(&inlined(4, "0.2"), None).unwrap()).0, high_out, "the high floor written in");
    every_build("high4", &high, &reference(&high));

    let program = musicalqlang::compile(&asking(4, "0.0001"), None).unwrap();
    let floor = program.params.iter().position(|slot| slot.name == "Main.v.env.floor").expect("no Main.v.env.floor");
    assert!(program.voices[0].shared.contains(&floor), "the child's parameter is not shared by the group");
    let plan = Plan::lower(&program).unwrap();
    let mut evaluator = Evaluator::new(&plan);
    let mut mid: Vec<u32> = Vec::with_capacity(FRAMES);
    for at in 0..FRAMES {
        if at == FRAMES / 2 { evaluator.parameters_mut()[floor] = 0.2; }
        mid.push(evaluator.tick(&plan, 0.0, 48000.0).to_bits());
    }
    assert_eq!(&mid[..FRAMES / 2], &low_out[..FRAMES / 2], "before the change");
    assert_ne!(&mid[FRAMES / 2..], &low_out[FRAMES / 2..], "a parameter change reaches the rest");
    let mut built = instance("change4", &plan, Backend::Llvm, 3);
    let mut out = vec![0.0f32; FRAMES];
    for start in (0..FRAMES).step_by(1000) {
        if start == FRAMES / 2 { built.parameters_mut()[floor] = 0.2; }
        built.process(&[], &mut out[start..start + 1000]).unwrap();
    }
    assert_eq!(out.iter().map(|sample| sample.to_bits()).collect::<Vec<_>>(), mid, "llvm with the change");
}

fn two_groups() -> String {
    let source = asking(4, "0.0001");
    let call = source.lines().find(|line| line.trim_start().starts_with("y = v(")).unwrap().to_string();
    let sum = call.replacen("y = v(", "y = vv(", 1).replacen(";", &format!(" + {};", call.trim_start().trim_start_matches("y = ").trim_end_matches(';')), 1);
    source.replacen("voices v: Voice[4];", "voices v: Voice[4];\n    voices vv: Voice[4];", 1).replacen(&call, &sum, 1)
}

#[test]
fn a_rest_refuses_the_child_parameter_of_a_group_whose_name_begins_with_its_own() {
    let program = musicalqlang::compile(&two_groups(), None).unwrap();
    Plan::lower(&program).unwrap();
    let group = program.voices.iter().position(|group| group.name == "Main.v").expect("no group Main.v");
    let rest = program.voices[group].voices[1].rest.unwrap();
    let mut cone = vec![rest];
    let mut found = None;
    while let Some(id) = cone.pop() {
        if let Op::Parameter(slot) = program.nodes[id].op {
            if program.params[slot].name == "Main.v.env.floor" { found = Some(id); }
        }
        cone.extend(program.nodes[id].op.deps());
    }
    let node = found.expect("voice 1 of Main.v reads no Main.v.env.floor in its rest");
    let other = program.params.iter().position(|slot| slot.name == "Main.vv.env.floor").expect("no Main.vv.env.floor");
    assert_eq!(program.params[other].owner, "Main.vv.env");
    let mut bad = program.clone();
    bad.nodes[node].op = Op::Parameter(other);
    bad.nodes[node].owner = Some(program.params[other].owner.clone());
    bad.verify().unwrap_or_else(|error| panic!("Main.vv.env.floor: {error:?}"));
    let error = Plan::lower(&bad).unwrap_err();
    assert!(error.contains("rest reads foreign/child parameter"), "Main.vv.env.floor: {error}");
}

#[test]
fn a_rest_still_refuses_a_parameter_that_is_not_its_groups() {
    let program = musicalqlang::compile(&asking(4, "0.0001"), None).unwrap();
    Plan::lower(&program).unwrap();
    let rest = program.voices[0].voices[1].rest.unwrap();
    let mut cone = vec![rest];
    let mut reads = Vec::new();
    while let Some(id) = cone.pop() {
        if let Op::Parameter(slot) = program.nodes[id].op { reads.push((id, slot)); }
        cone.extend(program.nodes[id].op.deps());
    }
    let (node, slot) = *reads.iter().find(|(_, slot)| program.params[*slot].name == "Main.v.env.floor")
        .expect("voice 1's rest reads no Main.v.env.floor");
    assert_eq!(program.params[slot].owner, "Main.v.env");
    let gain = program.params.iter().position(|slot| slot.name == "Main.gain").expect("no Main.gain");
    let mut bad = program.clone();
    bad.nodes[node].op = Op::Parameter(gain);
    bad.nodes[node].owner = Some(program.params[gain].owner.clone());
    bad.verify().unwrap_or_else(|error| panic!("Main.gain: {error:?}"));
    let error = Plan::lower(&bad).unwrap_err();
    assert!(error.contains("rest reads foreign/child parameter"), "Main.gain: {error}");
}
