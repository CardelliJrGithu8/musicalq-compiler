//! CL13 (Claude, 2026-11-11): the `llvm-lanes` backend takes multichannel Plans and ring delays, on the internal ABI
//! (`mq_process_channels_v1`, rings after the context's MXCSR words) and as the body of a public multichannel module
//! (rings in the instance's state). Voices still pack into vectors; a delay tap is a per-frame scalar.
//!
//! Expectations are closed forms or plain arithmetic written from the programs' own text where the program is small,
//! and the plain `llvm` kernel of the same Plan, bit for bit, where it is not (that kernel equals the language's own
//! compiler on such programs: CL10, CL12). Public modules are loaded and run by the language's own host.
use musicalqcompiler::{artifact::{self, Backend}, host::{Instance, ParameterEvent}, lanes::{self, Item, Place}, llvm_lanes,
    plan::{DelayPolicy, Instruction, Plan}, public::{self, Storage}};
use musicalqlang::host::Module;
use std::{fs, path::{Path, PathBuf}, process::Command};

const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL13"))
        .join("lanes-channels-rings").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn ramp(frames: usize, scale: f32, offset: f32) -> Vec<f32> { (0..frames).map(|frame| frame as f32 * scale + offset).collect() }
fn sentinel(frames: usize) -> Vec<f32> { vec![f32::from_bits(SENTINEL); frames] }
fn ring(source: &str, entry: Option<&str>) -> Plan { Plan::lower_with_delays(&musicalqlang::compile(source, entry).unwrap(), DelayPolicy::Ring).unwrap() }

/// Runs `plan` through `backend` at `opt` in the block partition `chunks`: every output channel, for whole-run inputs.
fn run(name: &str, plan: &Plan, backend: Backend, opt: u8, chunks: &[usize], inputs: &[Vec<f32>], frames: usize) -> Vec<Vec<f32>> {
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{}-O{opt}", backend.name())), opt).unwrap_or_else(|error| panic!("{name} {} O{opt}: {error}", backend.name()));
    let mut instance = unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() };
    let outputs = plan.channels.as_ref().map_or(1, |channels| channels.outputs.len());
    let mut got = vec![sentinel(frames); outputs];
    let (mut at, mut turn) = (0, 0);
    while at < frames {
        let count = chunks[turn % chunks.len()].min(frames - at);
        if plan.channels.is_some() {
            let ins: Vec<&[f32]> = inputs.iter().map(|channel| &channel[at..at + count]).collect();
            let mut outs: Vec<&mut [f32]> = got.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
            instance.process_channels(&ins, &mut outs).unwrap();
        } else {
            let input: &[f32] = inputs.first().map_or(&[], |channel| &channel[at..at + count]);
            instance.process(input, &mut got[0][at..at + count]).unwrap();
        }
        at += count; turn += 1;
    }
    got
}

/// The lanes kernel of `plan` at O0 and O3, in three block partitions, against `want` (every channel, bit for bit).
fn lanes_equal(name: &str, plan: &Plan, inputs: &[Vec<f32>], want: &[Vec<f32>]) {
    for opt in [0u8, 3] { for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
        let got = run(name, plan, LANES, opt, chunks, inputs, want[0].len());
        for channel in 0..want.len() { assert_eq!(bits(&got[channel]), bits(&want[channel]), "{name}: lanes O{opt} {chunks:?}, output {channel}"); }
    }}
}

/// The plain `llvm` kernel's outputs at O3 in one partition: the reference for programs too large for a closed form.
fn llvm(name: &str, plan: &Plan, inputs: &[Vec<f32>], frames: usize) -> Vec<Vec<f32>> { run(name, plan, Backend::Llvm, 3, &[4096], inputs, frames) }

const PAIR: &str = "processor Tone {\n    input gate: f32;\n    input pitch: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    rest when gate < 0.5;\n    process {\n        let next = phase + pitch / sample_rate;\n        phase <- select(next >= 1.0, next - 1.0, next);\n        let y = (phase * 2.0 - 1.0) * 0.25;\n        left = y * (1.0 - pan);\n        right = y * pan;\n    }\n}\nprocessor Pair {\n    param width: f32 = 0.8 from 0.0 to 1.0;\n    state clock: f32 = 0.0;\n    voices v: Tone[3];\n    output left: sample;\n    output right: sample;\n    process {\n        let t = clock + 400.0 / sample_rate;\n        clock <- select(t >= 1.0, t - 1.0, t);\n        let gate = select(clock < 0.5, 1.0, 0.0);\n        let (l, r) = v(gate: gate, pitch: [220.0, 277.18, 329.63], pan: [0.5 - 0.5 * width, 0.5, 0.5 + 0.5 * width]);\n        left = l;\n        right = r;\n    }\n}\n";

/// Three two-output voices into a feedback pair of delays with moving fractional taps (the shape of the language's
/// stereo example).
const WASH: &str = "processor Voice {\n    input freq: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    process {\n        let y = sin2pi(phase);\n        left = y * (1.0 - pan);\n        right = y * pan;\n        let advanced = phase + freq / sample_rate;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n    }\n}\n\nprocessor Wash {\n    param feedback: f32 = 0.6 from 0.0 to 0.9;\n    param time: f32 = 0.01 from 0.001 to 0.02;\n    state slow: f32 = 0.0;\n    voices v: Voice[3];\n    delay to_left: sample[1200];\n    delay to_right: sample[900];\n    output left: sample;\n    output right: sample;\n    process {\n        let (l, r) = v(freq: [220.0, 277.18, 329.63], pan: [0.1, 0.5, 0.9]);\n        let s = slow + 0.7 / sample_rate;\n        slow <- select(s >= 1.0, s - 1.0, s);\n        let echo_left = tap(to_left, time * sample_rate + slow * 300.0);\n        let echo_right = tap(to_right, time * sample_rate * 1.5);\n        left = 0.3 * l + echo_left;\n        right = 0.3 * r + echo_right;\n        to_left <- 0.3 * l + feedback * echo_right;\n        to_right <- echo_left * feedback;\n    }\n}\n";

#[test]
fn a_stereo_voice_group_packs_into_lanes_and_equals_llvm() {
    let plan = ring(PAIR, Some("Pair"));
    assert_eq!(plan.channels.as_ref().map(|channels| (channels.inputs, channels.outputs.len())), Some((0, 2)));
    assert_eq!((lanes::outputs(&plan), lanes::ring_writes(&plan)), (plan.channels.as_ref().unwrap().outputs.clone(), vec![]));
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.dump().contains("3 voices in 1 vector(s) of 4"), "{}", lane.dump());
    let frames = 4800;
    let want = llvm("pair", &plan, &[], frames);
    assert!(want[0].iter().filter(|sample| **sample != 0.0).count() > 2000 && bits(&want[0]) != bits(&want[1]), "two different signals, and the gate's rests");
    lanes_equal("pair", &plan, &[], &want);
    // Equal output alone would also hold if the artifact carried llvm's scalar block: the lanes kernel has the
    // channel kernel's name and vector arithmetic, and llvm's text has none.
    let text = fs::read_to_string(directory("pair-llvm-lanes-O3").join("llvm-lanes.ll")).unwrap();
    assert!(text.contains("define void @mq_process_channels_v1(") && text.contains("<4 x float>") && !text.contains("@mq_tick_v1") && !text.contains("@mq_process_v1("), "the lanes channel kernel");
    assert!(!fs::read_to_string(directory("pair-llvm-O3").join("llvm.ll")).unwrap().contains("<4 x float>"));
    assert_eq!(llvm_lanes::kernel_name(&plan), "mq_process_channels_v1");
}

#[test]
fn channel_shapes_in_place_buffers_events_and_reset_follow_their_text() {
    // Two in, two out.
    let wide = ring("processor Wide {\n    input l: sample;\n    input r: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + r;\n        b = l - r;\n    }\n}\n", None);
    let (l, r) = (ramp(300, 0.25, -3.0), ramp(300, -0.125, 7.5));
    lanes_equal("wide", &wide, &[l.clone(), r.clone()], &[l.iter().zip(&r).map(|(l, r)| l + r).collect(), l.iter().zip(&r).map(|(l, r)| l - r).collect()]);
    // One in, two out; two in, one out.
    let split = ring("processor Split {\n    input x: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = x;\n        b = 0.0 - x;\n    }\n}\n", None);
    lanes_equal("split", &split, &[l.clone()], &[l.clone(), l.iter().map(|x| 0.0 - x).collect()]);
    let sum = ring("processor Sum {\n    input l: sample;\n    input r: sample;\n    output y: sample;\n    process {\n        y = l * 0.5 + r;\n    }\n}\n", None);
    lanes_equal("sum", &sum, &[l.clone(), r.clone()], &[l.iter().zip(&r).map(|(l, r)| l * 0.5 + r).collect()]);
    // Eight in, eight out, in place: output k overwrites the buffer input k arrived in while output 7 - k still
    // needs it. Correct only if the kernel loads every input of a frame before it stores any output of it.
    let ports: String = (0..8).map(|k| format!("    input i{k}: sample;\n")).chain((0..8).map(|k| format!("    output o{k}: sample;\n"))).collect();
    let body: String = (0..8).map(|k| format!("        o{k} = i{} * {}.0;\n", 7 - k, k + 1)).collect();
    let eight = ring(&format!("processor Eight {{\n{ports}    process {{\n{body}    }}\n}}\n"), None);
    let inputs: Vec<Vec<f32>> = (0..8).map(|k| ramp(90, 0.5 + k as f32, k as f32 * -3.0)).collect();
    let want: Vec<Vec<f32>> = (0..8).map(|k| inputs[7 - k].iter().map(|x| x * (k + 1) as f32).collect()).collect();
    lanes_equal("eight", &eight, &inputs, &want);
    for opt in [0u8, 3] {
        let built = artifact::build(&eight, LANES, &directory(&format!("eight-in-place-O{opt}")), opt).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &eight, 48000.0).unwrap() };
        let mut buffers = inputs.clone();
        let mut slices: Vec<&mut [f32]> = buffers.iter_mut().map(|buffer| buffer.as_mut_slice()).collect();
        instance.process_channels_in_place(&mut slices, &[]).unwrap();
        for k in 0..8 { assert_eq!(bits(&buffers[k]), bits(&want[k]), "in place O{opt}, channel {k}"); }
    }
    // A parameter event inside a block of a module with inputs, and reset: a = l * gain with gain 0.5 then 3.0 from
    // frame 33; b counts frames; c = r - l.
    let scaled = ring("processor Scaled {\n    input l: sample;\n    input r: sample;\n    param gain: f32 = 0.5;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    process {\n        a = l * gain;\n        b = n;\n        c = r - l;\n        n <- n + 1.0;\n    }\n}\n", None);
    let (l, r) = (ramp(80, 1.0, 1.0), ramp(80, -2.0, 0.5));
    let want_c: Vec<f32> = l.iter().zip(&r).map(|(l, r)| r - l).collect();
    for opt in [0u8, 3] {
        let built = artifact::build(&scaled, LANES, &directory(&format!("scaled-O{opt}")), opt).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &scaled, 48000.0).unwrap() };
        for round in 0..2 {
            let (mut a, mut b, mut c) = (sentinel(80), sentinel(80), sentinel(80));
            let events: &[ParameterEvent] = if round == 0 { &[ParameterEvent { offset: 33, parameter: 0, value: 3.0 }] } else { &[] };
            instance.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()], events).unwrap();
            // The event's value stays in the parameter; reset restores the state, so the count starts again.
            let want_a: Vec<f32> = l.iter().enumerate().map(|(frame, l)| l * if round == 0 && frame < 33 { 0.5 } else { 3.0 }).collect();
            assert_eq!((bits(&a), bits(&b), bits(&c)), (bits(&want_a), bits(&ramp(80, 1.0, 0.0)), bits(&want_c)), "O{opt}, round {round}");
            instance.reset();
        }
    }
}

#[test]
fn ring_delays_follow_the_language_rule_on_lanes() {
    // Two rings, two outputs: ring l receives t and ring r receives 10 t; a taps l at 2 and b taps r at 4, both
    // distances computed.
    let ping = ring("processor Ping {\n    state count: i32 = 0;\n    delay l: sample[5];\n    delay r: sample[7];\n    output a: sample;\n    output b: sample;\n    process {\n        a = tap(l, select(count > -5, 2, 1));\n        b = tap(r, select(count > -5, 4, 1));\n        l <- to_f32(count);\n        r <- to_f32(count) * 10.0;\n        count <- count + 1;\n    }\n}\n", None);
    assert_eq!(lanes::ring_writes(&ping).len(), 2);
    let a: Vec<f32> = (0..60).map(|t| if t >= 2 { (t - 2) as f32 } else { 0.0 }).collect();
    let b: Vec<f32> = (0..60).map(|t| if t >= 4 { 10.0 * (t - 4) as f32 } else { 0.0 }).collect();
    lanes_equal("ping", &ping, &[], &[a.clone(), b.clone()]);
    // Every tap is a per-frame scalar in the lane plan, never hoisted and never in a class.
    let lane = lanes::plan(&ping, lanes::Options::ALL).unwrap();
    for (i, value) in ping.values.iter().enumerate() {
        if matches!(value.instruction, Instruction::Tap { .. }) { assert!(lane.place[i] == Place::Scalar && !lane.invariant[i] && lane.live[i], "tap v{i}"); }
    }
    // Reset silences both rings.
    let built = artifact::build(&ping, LANES, &directory("ping-reset"), 3).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &ping, 48000.0).unwrap() };
    for _ in 0..2 {
        let (mut x, mut y) = (sentinel(60), sentinel(60));
        instance.process_channels(&[], &mut [x.as_mut_slice(), y.as_mut_slice()]).unwrap();
        assert_eq!((bits(&x), bits(&y)), (bits(&a), bits(&b)));
        instance.reset();
    }
    // A one-channel program: the input carries the tap distance, the delay receives the tick number, so a tap of
    // distance d at tick t reads t - d, or 0.0 before the delay has that much history. Distances below 1 give 1,
    // ties round to even, anything above the capacity gives 8, a NaN and a negative give 1.
    let var = ring("processor Var {\n    input x: sample;\n    state n: f32 = 0.0;\n    delay d: sample[8];\n    output y: sample;\n    process {\n        y = tap(d, x);\n        d <- n;\n        n <- n + 1.0;\n    }\n}\n", None);
    assert!(var.channels.is_none() && var.delays.len() == 1);
    let distances = vec![1.0f32, 0.4, 2.5, 3.5, 100.0, f32::NAN, -3.0, 8.0, 7.49, 7.5, 1.5, 6.0, 2.0, 0.0, 5.0, 4.5, 8.4, 3.0, 1.0, 8.0];
    let rounded = [1usize, 1, 2, 4, 8, 1, 1, 8, 7, 8, 2, 6, 2, 1, 5, 4, 8, 3, 1, 8];
    let want: Vec<f32> = (0..distances.len()).map(|t| if t >= rounded[t] { (t - rounded[t]) as f32 } else { 0.0 }).collect();
    lanes_equal("var", &var, &[distances], &[want]);
    // A sum of two taps written by hand from +0.0 has the shape of a voice group. A tap cannot be a lane (SSE2 has no
    // gather), so the planner must leave the group scalar and say why. d1 receives the tick number and d2 twice it.
    let twin = ring("processor Twin {\n    input x: sample;\n    state n: f32 = 0.0;\n    delay d1: sample[8];\n    delay d2: sample[8];\n    output y: sample;\n    process {\n        y = 0.0 + tap(d1, x) + tap(d2, x);\n        d1 <- n;\n        d2 <- n * 2.0;\n        n <- n + 1.0;\n    }\n}\n", None);
    let lane = lanes::plan(&twin, lanes::Options::ALL).unwrap();
    assert!(lane.classes.is_empty() && lane.dump().contains("is a ring delay tap, which stays scalar"), "{}", lane.dump());
    let distances = vec![1.0f32, 2.0, 1.0, 3.0, 8.0, 2.5, 4.0, 1.0, 6.0, 7.0, 5.0, 3.0];
    let rounded = [1usize, 2, 1, 3, 8, 2, 4, 1, 6, 7, 5, 3];
    let want: Vec<f32> = (0..distances.len()).map(|t| { let read = if t >= rounded[t] { (t - rounded[t]) as f32 } else { 0.0 }; 0.0 + read + read * 2.0 }).collect();
    lanes_equal("twin", &twin, &[distances], &[want]);
    // A clamp written as a select over a tap: LLVM may turn such a select into minss, which under this kernel's DAZ
    // mode returns a subnormal operand as zero, and a select must copy its arm's bits. The ring holds raw input
    // words, so a tap may be subnormal; the kernel keeps the select a select. y is the input of the tick before,
    // clamped to at most 0.5; the subnormal inputs must come back with every bit.
    let clamp = ring("processor Clamp {\n    input x: sample;\n    delay d: sample[4];\n    output y: sample;\n    process {\n        let e = tap(d, 1);\n        y = select(e > 0.5, 0.5, e);\n        d <- x;\n    }\n}\n", None);
    let input: Vec<f32> = [0x0000_0001u32, 0x0000_7fff, 0x8000_0001, 0x3f80_0000, 0x0080_0000, 0x0000_0100, 0x3e80_0000, 0x807f_ffff, 0x0000_0000, 0x0040_0000]
        .iter().map(|word| f32::from_bits(*word)).collect();
    let want: Vec<f32> = (0..input.len()).map(|t| if t == 0 { 0.0 } else if input[t - 1] > 0.5 { 0.5 } else { input[t - 1] }).collect();
    assert!(want.iter().filter(|value| value.is_subnormal()).count() >= 5);
    lanes_equal("clamp", &clamp, &[input], &[want]);
}

#[test]
fn a_tap_inside_a_guard_is_skipped_without_changing_anything() {
    // Three states take a new value only on the frames where `count` is 0, one in seven.
    // - `held` takes arithmetic on a tap that nothing else reads: with guards on, the tap runs only on those frames.
    // - `mark` takes `stamp`, which the ring also receives every frame: a guard must not skip `stamp`.
    // - `flag` takes `tag`, which the third output channel also plays every frame: a guard must not skip `tag`.
    // Tick t: the ring receives stamp = 3 t + 1; the tap reads the stamp of tick t - 5.
    let source = "processor Held {\n    state count: i32 = 0;\n    state held: f32 = 0.0;\n    state mark: f32 = 0.0;\n    state flag: f32 = 0.0;\n    state n: f32 = 0.0;\n    delay d: sample[16];\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    output e: sample;\n    process {\n        let fire = count == 0;\n        let read = tap(d, select(count > 100, 3, 5));\n        let stamp = n * 3.0 + 1.0;\n        let tag = n * 5.0 - 2.0;\n        held <- select(fire, read * 2.0 + 1.0, held);\n        mark <- select(fire, stamp, mark);\n        flag <- select(fire, tag, flag);\n        count <- select(count >= 6, 0, count + 1);\n        d <- stamp;\n        n <- n + 1.0;\n        a = held;\n        b = mark;\n        c = tag;\n        e = flag;\n    }\n}\n";
    let plan = ring(source, None);
    let (mut count, mut held, mut mark, mut flag) = (0, 0.0f32, 0.0f32, 0.0f32);
    let (mut a, mut b, mut c, mut e) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in 0..120usize {
        let read = if t >= 5 { (t - 5) as f32 * 3.0 + 1.0 } else { 0.0 };
        let (stamp, tag) = (t as f32 * 3.0 + 1.0, t as f32 * 5.0 - 2.0);
        a.push(held); b.push(mark); c.push(tag); e.push(flag);
        if count == 0 { held = read * 2.0 + 1.0; mark = stamp; flag = tag; }
        count = if count >= 6 { 0 } else { count + 1 };
    }
    let options = lanes::Options { guard_min: 1, ..lanes::Options::ALL };
    let lane = lanes::plan(&plan, options).unwrap();
    let tap = plan.values.iter().position(|value| matches!(value.instruction, Instruction::Tap { .. })).unwrap();
    assert!(lane.guards.iter().any(|guard| guard.items.contains(&Item::Scalar(tap))), "the tap is behind a guard:\n{}", lane.dump());
    for opt in [0u8, 3] { for chunks in [&[4096usize][..], &[1], &[5, 3]] {
        let got = run("held", &plan, Backend::LlvmLanes(options), opt, chunks, &[], 120);
        assert_eq!([bits(&got[0]), bits(&got[1]), bits(&got[2]), bits(&got[3])], [bits(&a), bits(&b), bits(&c), bits(&e)], "guarded tap, O{opt} {chunks:?}");
    }}
    // The ring write's value and the third output's value are computed on every frame: neither is behind a guard.
    for value in lanes::ring_writes(&plan).into_iter().chain([plan.channels.as_ref().unwrap().outputs[2]]) {
        assert!(!lane.guards.iter().any(|guard| guard.items.contains(&Item::Scalar(value))), "v{value} is read every frame:\n{}", lane.dump());
    }
    // Without guards the same kernel computes the tap every frame and gives the same samples.
    lanes_equal("held-all", &plan, &[], &[a, b, c, e]);
}

#[test]
fn voices_delays_and_channels_together_equal_llvm_and_one_channel_echoes_too() {
    let plan = ring(WASH, Some("Wash"));
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.dump().contains("3 voices in 1 vector(s) of 4"), "{}", lane.dump());
    assert_eq!((plan.delays.len(), lanes::ring_writes(&plan).len()), (2, 2));
    let frames = 30_000;
    let want = llvm("wash", &plan, &[], frames);
    assert!(want[0][20_000..].iter().any(|sample| *sample != 0.0) && bits(&want[0]) != bits(&want[1]));
    lanes_equal("wash", &plan, &[], &want);
    // A one-channel echo with a moving fractional tap and feedback, driven by its input.
    let echo = ring("processor Echo {\n    input x: sample;\n    param feedback: f32 = 0.5;\n    state lfo: f32 = 0.0;\n    delay d: sample[300];\n    output y: sample;\n    process {\n        let l = lfo + 3.0 / sample_rate;\n        lfo <- select(l >= 1.0, l - 1.0, l);\n        let e = tap(d, 100.5 + 80.0 * sin2pi(lfo));\n        y = x + e;\n        d <- x + feedback * e;\n    }\n}\n", None);
    assert!(echo.channels.is_none());
    let input: Vec<f32> = (0..6000).map(|t| if t % 500 < 20 { 1.0 - t as f32 * 0.0001 } else { 0.0 }).collect();
    let want = llvm("echo", &echo, &[input.clone()], 6000);
    assert!(want[0][3000..].iter().filter(|sample| **sample != 0.0).count() > 1000, "the echoes are heard");
    lanes_equal("echo", &echo, &[input], &want);
    assert_eq!(llvm_lanes::kernel_name(&echo), "mq_process_v1");
}

#[test]
fn a_hand_written_sum_over_two_input_channels_packs_with_one_channel_per_lane() {
    // Two filter nodes, one per input channel, summed by hand from +0.0: the lane planner packs the two filters into
    // one vector, and the class that reads the inputs has channel 0 in lane 0 and channel 1 in lane 1.
    let source = "processor Lp {\n    input x: sample;\n    state z: f32 = 0.0;\n    output y: sample;\n    output step: sample;\n    process {\n        let d = x - z;\n        let v = z + 0.25 * d;\n        z <- v;\n        y = v;\n        step = d;\n    }\n}\nprocessor Sides {\n    input l: sample;\n    input r: sample;\n    node a: Lp;\n    node b: Lp;\n    output mono: sample;\n    output diff: sample;\n    output solo: sample;\n    process {\n        let (fl, _) = a(l);\n        let (fr, step) = b(r);\n        mono = 0.0 + fl + fr;\n        diff = l - r;\n        solo = step;\n    }\n}\n";
    let plan = ring(source, Some("Sides"));
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    let class = lane.classes.iter().find(|class| matches!(plan.values[class.members[0]].instruction, Instruction::InputChannel(_)))
        .unwrap_or_else(|| panic!("no class reads the input channels:\n{}", lane.dump()));
    let channels: Vec<u32> = class.members[..class.real].iter().map(|member| match plan.values[*member].instruction { Instruction::InputChannel(channel) => channel, _ => unreachable!() }).collect();
    assert_eq!(channels, [0, 1]);
    // The third output is a value inside lane 1 that no scalar code reads: only its being an output makes the kernel
    // take it out of the vector. (Planted fault W03 dropped that rule. It went unnoticed while every output was a
    // scalar sum, and again when the output was a lane value the scalar sum also reads.)
    let solo = plan.channels.as_ref().unwrap().outputs[2];
    assert!(matches!(lane.place[solo], Place::Lane { lane: 1, .. }) && lane.extracts.contains(&solo), "the solo output is a lane member the kernel extracts");
    assert!(!plan.values.iter().enumerate().any(|(i, value)| lane.place[i] == Place::Scalar && lanes::operands(&value.instruction).contains(&solo)), "no scalar value reads it");
    // d = x - z; z' = z + 0.25 d per channel; mono = (0 + fl) + fr; solo = the right channel's d.
    let (l, r) = (ramp(200, 0.5, -20.0), ramp(200, -0.25, 9.0));
    let (mut zl, mut zr) = (0.0f32, 0.0f32);
    let (mut mono, mut diff, mut solo) = (Vec::new(), Vec::new(), Vec::new());
    for t in 0..200 {
        let step = r[t] - zr;
        zl = zl + 0.25 * (l[t] - zl);
        zr = zr + 0.25 * step;
        mono.push(0.0 + zl + zr);
        diff.push(l[t] - r[t]);
        solo.push(step);
    }
    lanes_equal("sides", &plan, &[l, r], &[mono, diff, solo]);
}

#[test]
fn a_packed_clamp_against_a_subnormal_tap_keeps_every_bit() {
    // Two nodes summed by hand pack into one vector. Each clamps its doubled input to a limit, and the limit is a tap:
    // the ring holds the left input's raw words, here subnormal. LLVM turns a vector `select(v > limit, limit, v)`
    // into minps, which under this kernel's DAZ mode returns a subnormal operand as zero, while a select must copy
    // its arm's bits. The kernel must know a tap may be subnormal and keep the select a select. (Planted fault W16
    // took that knowledge away; a scalar clamp over a tap, the first case written for it, never met the hazard.)
    // Each node keeps its clamp in a state word and shows last tick's word as a second output, so the right node's
    // clamp is observed one tick later with no arithmetic on its bits.
    let source = "processor Clip {\n    input x: sample;\n    input limit: f32;\n    state held: f32 = 0.0;\n    output y: sample;\n    output last: sample;\n    process {\n        let v = x + x;\n        let c = select(v > limit, limit, v);\n        y = c;\n        last = held;\n        held <- c;\n    }\n}\nprocessor Pair {\n    input l: sample;\n    input r: sample;\n    state count: i32 = 0;\n    node a: Clip;\n    node b: Clip;\n    delay d: sample[4];\n    output mono: sample;\n    output solo: sample;\n    process {\n        let e = tap(d, select(count > -5, 1, 2));\n        let (ya, _) = a(x: l, limit: e);\n        let (yb, lb) = b(x: r, limit: e);\n        mono = 0.0 + ya + yb;\n        solo = lb;\n        d <- l;\n        count <- count + 1;\n    }\n}\n";
    let plan = ring(source, Some("Pair"));
    assert_eq!(plan.delays.len(), 1, "the computed distance makes the delay a ring");
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.dump().contains("2 voices in 1 vector(s) of 4"), "{}", lane.dump());
    let clamp = lane.classes.iter().position(|class| matches!(plan.values[class.members[0]].instruction, Instruction::Select(..)))
        .unwrap_or_else(|| panic!("the clamp is not a class:\n{}", lane.dump()));
    let tap = plan.values.iter().position(|value| matches!(value.instruction, Instruction::Tap { .. })).unwrap();
    assert!(lane.operands[clamp].contains(&lanes::Operand::Uniform(tap)), "the clamp's limit is the tap, broadcast:\n{}", lane.dump());
    // l: positive subnormal words and zeros only. Then l + l is +0.0 under the kernel's mode, the left clamp gives
    // +0.0, the right clamp (v = 2.0 above any such limit) gives the limit itself, and their sum is +0.0.
    let l: Vec<f32> = [0x0000_0001u32, 0x0000_7fff, 0x007f_ffff, 0x0000_0000, 0x0000_0100, 0x0040_0000, 0x0000_0002, 0x0012_3456, 0x0000_0000, 0x0000_0040, 0x0000_0003, 0x0000_0000]
        .iter().map(|word| f32::from_bits(*word)).collect();
    let r = vec![1.0f32; l.len()];
    // The limit at tick t is the left input of tick t - 1; the right node holds it and shows it at tick t + 1.
    let solo: Vec<f32> = (0..l.len()).map(|t| if t < 2 { 0.0 } else { l[t - 2] }).collect();
    assert!(solo.iter().filter(|value| value.is_subnormal()).count() >= 6);
    lanes_equal("packed-clamp", &plan, &[l.clone(), r], &[vec![0.0f32; l.len()], solo]);
}

#[test]
fn lanes_are_the_body_of_a_public_multichannel_module() {
    // The language's host loads the module, checks its identity and runs it. With rings, every state word must be
    // what the language's layout holds (the same check as CL12's, with the lanes kernel as the body).
    let echo_source = "processor Echo {\n    input l: sample;\n    input r: sample;\n    param mix: f32 = 0.5;\n    state n: f32 = 0.0;\n    delay dl: sample[5];\n    delay dr: sample[7];\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + mix * tap(dl, 3);\n        b = r + tap(dr, 7) + n;\n        dl <- l;\n        dr <- r;\n        n <- n + 1.0;\n    }\n}\n";
    let program = musicalqlang::compile(echo_source, None).unwrap();
    let frames = 37;
    let (l, r) = (ramp(frames, 0.25, 1.0), ramp(frames, -0.5, 3.0));
    let want_a: Vec<f32> = (0..frames).map(|t| l[t] + 0.5 * if t >= 3 { l[t - 3] } else { 0.0 }).collect();
    let want_b: Vec<f32> = (0..frames).map(|t| r[t] + if t >= 7 { r[t - 7] } else { 0.0 } + t as f32).collect();
    for opt in [0u8, 3] {
        let image = llvm_lanes::build_public(&program, lanes::Options::ALL, &directory(&format!("public-echo-O{opt}")), opt, false, public::LlvmOptions::default()).unwrap();
        assert!(image.dll.file_name().unwrap().to_str().unwrap().starts_with("public-llvm-lanes"));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        for chunks in [&[4096usize][..], &[1], &[7, 1, 16, 3]] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &image.dll).unwrap();
            let (mut a, mut b) = (sentinel(frames), sentinel(frames));
            let (mut at, mut turn) = (0, 0);
            while at < frames {
                let count = chunks[turn % chunks.len()].min(frames - at);
                assert_eq!(instance.process_channels(&[&l[at..at + count], &r[at..at + count]], &mut [&mut a[at..at + count], &mut b[at..at + count]]), 0);
                at += count; turn += 1;
            }
            assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "public lanes echo O{opt} {chunks:?}");
            // 0-4 header, 5 n, 6 mix, 7 and 8 the write indexes, 9-13 dl's history, 14-20 dr's.
            let mut words = vec![public::MAGIC, 4096, 48000.0f32.to_bits(), image.layout.fingerprint, 84, (frames as f32).to_bits(), 0.5f32.to_bits(), (frames % 5) as u32, (frames % 7) as u32];
            for (input, size) in [(&l, 5usize), (&r, 7)] {
                let mut history = vec![0.0f32; size];
                for t in 0..frames { history[t % size] = input[t]; }
                words.extend(bits(&history));
            }
            assert_eq!(instance.state_bits(), &words[..], "public lanes echo O{opt} {chunks:?}: every state word");
            assert_eq!(instance.reset(), 0);
            assert!(instance.state_bits()[7..].iter().all(|word| *word == 0) && instance.state_bits()[5] == 0, "reset clears the rings");
        }
        // The wrapper is CL11's: the same refusals, whatever the body.
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 64).unwrap();
        let before = instance.state_bits().to_vec();
        assert_eq!(unsafe { process(instance.raw_state(), std::ptr::null(), std::ptr::null(), 0) }, 0);
        assert_eq!(unsafe { process(instance.raw_state(), std::ptr::null(), std::ptr::null(), 8) }, 3);
        assert_eq!(unsafe { process(instance.raw_state(), std::ptr::null(), std::ptr::null(), 65) }, 2);
        assert_eq!(unsafe { process(std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), 8) }, 1);
        assert_eq!(instance.state_bits(), &before[..]);
    }
    // What the build recorded: the lanes body, its option set, the rings.
    let root = directory("public-echo-O3");
    let metadata = fs::read_to_string(root.join("public-llvm-lanes.metadata.json")).unwrap();
    assert!(metadata.contains("\"backend\":\"llvm-lanes\"") && metadata.contains("\"llvm_lanes_options\"") && metadata.contains("\"delay_storage\":\"rings-in-state\"")
        && metadata.contains("\"process_export\":\"aud_process_channels\""), "{metadata}");
    assert!(root.join("public-llvm-lanes.lanes.txt").is_file());
    // Voices, delays and channels: the public lanes module equals the internal llvm kernel of the same Plan, and the
    // emitted body holds vector arithmetic.
    let program = musicalqlang::compile(WASH, Some("Wash")).unwrap();
    let plan = public::lower(&program).unwrap();
    let want = llvm("public-wash-reference", &plan, &[], 20_000);
    for opt in [0u8, 3] {
        let image = llvm_lanes::build_public(&program, lanes::Options::ALL, &directory(&format!("public-wash-O{opt}")), opt, false, public::LlvmOptions::default()).unwrap();
        assert!(fs::read_to_string(image.dll.with_extension("ll")).unwrap().contains("<4 x float>"), "O{opt}: a packed body");
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        let (mut left, mut right) = (sentinel(20_000), sentinel(20_000));
        for (l, r) in left.chunks_mut(777).zip(right.chunks_mut(777)) { assert_eq!(instance.process_channels(&[], &mut [l, r]), 0); }
        assert_eq!((bits(&left), bits(&right)), (bits(&want[0]), bits(&want[1])), "public lanes wash O{opt}");
    }
    // Lanes still requires SSA, and the planar Native route requires Legacy scratch.
    let refuse = |name: &str, built: Result<public::Artifact, String>, message: &str| {
        let error = built.err().unwrap_or_else(|| panic!("{name} built"));
        assert!(error.contains(message), "{name}: {error}");
    };
    public::build_with_options(&program, LANES, &directory("lanes-events"), 3, true, Storage::Ssa).unwrap();
    refuse("legacy", public::build(&program, LANES, &directory("refused-legacy"), 3), "public llvm-lanes requires --public-storage ssa");
    refuse("native-compact", public::build_with_options(&program, Backend::Native, &directory("refused-native-compact"), 3, false, Storage::Compact),
           "multichannel emission is implemented only by the llvm and llvm-lanes backends");
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_renders_and_builds_a_stereo_echo_synth_on_lanes() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("wash.aud"), WASH).unwrap();
    let source = root.join("wash.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    // The same WAV, byte for byte, from the lanes kernel and from the plain llvm kernel, at both levels.
    let (ok, text) = audioc(&["render", source, "--out", &out("llvm"), "--seconds", "0.25"]);
    assert!(ok && text.contains("12000 frames x 2 channels"), "{text}");
    let want = fs::read(root.join("llvm/llvm.wav")).unwrap();
    for opt in ["0", "3"] {
        let directory = out(&format!("lanes-O{opt}"));
        let (ok, text) = audioc(&["render", source, "--backend", "llvm-lanes", "--llvm-opt", opt, "--out", &directory, "--seconds", "0.25"]);
        assert!(ok && text.contains("via llvm-lanes (lane plan and any probe or fallback:") && text.contains("12000 frames x 2 channels"), "{text}");
        assert_eq!(fs::read(Path::new(&directory).join("llvm-lanes.wav")).unwrap(), want, "O{opt}");
        assert!(fs::read_to_string(Path::new(&directory).join("llvm-lanes.lanes.txt")).unwrap().contains("3 voices in 1 vector(s) of 4"));
        let headers = fs::read_to_string(Path::new(&directory).join("llvm-lanes.headers.txt")).unwrap();
        assert!(headers.contains("mq_process_channels_v1") && !headers.contains("mq_tick_v1"), "{headers}");
    }
    // The plug-in module with the lanes body, loaded by the language's host.
    let directory = out("public");
    let (ok, text) = audioc(&["build", source, "--backend", "llvm-lanes", "--abi", "public", "--public-storage", "ssa", "--out", &directory]);
    assert!(ok && text.contains("via llvm-lanes public aud v1 (six exports;"), "{text}");
    let dll = Path::new(&directory).join("public-llvm-lanes.dll");
    let module = unsafe { Module::load(&dll).unwrap() };
    let mut instance = module.instance(48000.0, 4096).unwrap();
    instance.check_identity(&musicalqlang::compile(WASH, None).unwrap(), &dll).unwrap();
    let (mut left, mut right) = (sentinel(4096), sentinel(4096));
    assert_eq!(instance.process_channels(&[], &mut [left.as_mut_slice(), right.as_mut_slice()]), 0);
    // The WAV is a 56-byte header (stereo float with a fact chunk) and then interleaved samples.
    let rendered: Vec<u32> = want[56..56 + 4096 * 8].chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    let interleaved: Vec<u32> = left.iter().zip(&right).flat_map(|(l, r)| [l.to_bits(), r.to_bits()]).collect();
    assert_eq!(interleaved, rendered, "the public lanes module plays what the internal kernels rendered");
    let (ok, text) = audioc(&["build", source, "--backend", "llvm-lanes", "--abi", "public", "--out", &out("refused")]);
    assert!(!ok && text.contains("public llvm-lanes requires --public-storage ssa"), "{text}");

    let native = out("native-allocated");
    let (ok, text) = audioc(&["build", source, "--backend", "native-allocated", "--out", &native]);
    assert!(ok && text.contains("via native-allocated (no fallback)"), "{text}");
    let headers = fs::read_to_string(Path::new(&native).join("native-allocated.headers.txt")).unwrap();
    assert!(headers.contains("mq_process_channels_v1") && !headers.contains("mq_tick_v1"), "{headers}");
    let render = out("native-allocated-render");
    let (ok, text) = audioc(&["render", source, "--backend", "native-allocated", "--out", &render, "--seconds", "0.25"]);
    assert!(ok && text.contains("12000 frames x 2 channels"), "{text}");
    assert_eq!(fs::read(Path::new(&render).join("native-allocated.wav")).unwrap(), want);
    let (ok, help) = audioc(&["--help"]);
    assert!(ok && help.contains("multichannel programs and ring delays are taken"), "{help}");
}
