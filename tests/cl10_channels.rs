//! CL10 (Claude, 2026-11-11): multichannel Programs (language D027) on the internal ABI: a multichannel Plan, the
//! reference evaluator, the LLVM block kernel `mq_process_channels_v1`, the host and the command line.
//!
//! Expectations are closed forms or plain f32 arithmetic written here from the programs' own text.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{Instance, ParameterEvent, ProcessError}, lanes, module,
    plan::{Channels, DelayPolicy, Instruction, Plan}, public, reference::Evaluator};
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL10"))
        .join("channels").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

/// Runs `plan` through the reference and through LLVM O0 and O3 in three block partitions, and requires every
/// output channel to equal `want[channel]` bit for bit. `inputs[channel]` are whole-run input buffers.
fn check(name: &str, plan: &Plan, inputs: &[Vec<f32>], want: &[Vec<f32>]) {
    let channels = plan.channels.as_ref().unwrap();
    let frames = want[0].len();
    assert_eq!((inputs.len(), want.len()), (channels.inputs as usize, channels.outputs.len()), "{name}");
    let mut reference = Evaluator::new(plan);
    let mut got = vec![vec![0.0f32; frames]; want.len()];
    for frame in 0..frames {
        let ins: Vec<f32> = inputs.iter().map(|channel| channel[frame]).collect();
        let mut outs = vec![0.0f32; want.len()];
        reference.tick_channels(plan, &ins, 48000.0, &mut outs);
        for (channel, value) in outs.iter().enumerate() { got[channel][frame] = *value; }
    }
    for channel in 0..want.len() { assert_eq!(bits(&got[channel]), bits(&want[channel]), "{name}: reference, output {channel}"); }
    for opt in [0u8, 3] {
        let built = artifact::build(plan, Backend::Llvm, &directory(&format!("{name}-O{opt}")), opt).unwrap();
        for chunks in [&[4096usize][..], &[1], &[7, 1, 64, 3]] {
            let mut instance = unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() };
            assert_eq!(instance.channels(), Some((inputs.len(), want.len())));
            let mut got = vec![vec![f32::NAN; frames]; want.len()];
            let (mut at, mut turn) = (0, 0);
            while at < frames {
                let count = chunks[turn % chunks.len()].min(frames - at);
                let ins: Vec<&[f32]> = inputs.iter().map(|channel| &channel[at..at + count]).collect();
                let mut outs: Vec<&mut [f32]> = got.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
                instance.process_channels(&ins, &mut outs).unwrap();
                at += count; turn += 1;
            }
            for channel in 0..want.len() {
                assert_eq!(bits(&got[channel]), bits(&want[channel]), "{name}: llvm O{opt} {chunks:?}, output {channel}");
            }
        }
    }
}

fn ramp(frames: usize, scale: f32, offset: f32) -> Vec<f32> { (0..frames).map(|frame| frame as f32 * scale + offset).collect() }

const WIDE: &str = "processor Wide {\n    input l: sample;\n    input r: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + r;\n        b = l - r;\n    }\n}\n";

#[test]
fn a_two_in_two_out_effect_follows_its_text() {
    let plan = compile(WIDE, None).unwrap();
    assert_eq!(plan.channels, Some(Channels { inputs: 2, outputs: plan.channels.as_ref().unwrap().outputs.clone() }));
    assert_eq!(module::identity_version(&plan), 7);
    assert!(plan.has_input && plan.output == plan.channels.as_ref().unwrap().outputs[0]);
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::InputChannel(1))));
    assert!(!plan.values.iter().any(|value| matches!(value.instruction, Instruction::Input)));
    assert!(plan.dump().contains("channels inputs=2 outputs="));
    let (l, r) = (ramp(300, 0.25, -3.0), ramp(300, -0.125, 7.5));
    let a: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l + r).collect();
    let b: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l - r).collect();
    check("wide", &plan, &[l, r], &[a, b]);
}

#[test]
fn every_channel_count_shape_lowers_and_matches() {
    // One input, two outputs.
    let plan = compile("processor Split {\n    input x: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = x;\n        b = 0.0 - x;\n    }\n}\n", None).unwrap();
    let x = ramp(200, 0.5, -20.0);
    check("split", &plan, &[x.clone()], &[x.clone(), x.iter().map(|x| 0.0 - x).collect()]);
    // Two inputs, one output.
    let plan = compile("processor Sum {\n    input l: sample;\n    input r: sample;\n    output y: sample;\n    process {\n        y = l * 0.5 + r;\n    }\n}\n", None).unwrap();
    let (l, r) = (ramp(200, 1.0, 0.0), ramp(200, -0.25, 3.0));
    check("sum", &plan, &[l.clone(), r.clone()], &[l.iter().zip(&r).map(|(l, r)| l * 0.5 + r).collect()]);
    // No input, three outputs, state and a parameter.
    let plan = compile("processor Three {\n    param gain: f32 = 0.5;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    process {\n        a = n;\n        b = n * gain;\n        c = 0.0 - n;\n        n <- n + 1.0;\n    }\n}\n", None).unwrap();
    let n = ramp(150, 1.0, 0.0);
    check("three", &plan, &[], &[n.clone(), n.iter().map(|n| n * 0.5).collect(), n.iter().map(|n| 0.0 - n).collect()]);
    // Eight inputs, eight outputs: output k is input 7 - k times k + 1.
    let ports: String = (0..8).map(|k| format!("    input i{k}: sample;\n")).chain((0..8).map(|k| format!("    output o{k}: sample;\n"))).collect();
    let body: String = (0..8).map(|k| format!("        o{k} = i{} * {}.0;\n", 7 - k, k + 1)).collect();
    let plan = compile(&format!("processor Eight {{\n{ports}    process {{\n{body}    }}\n}}\n"), None).unwrap();
    assert_eq!(plan.channels.as_ref().map(|channels| (channels.inputs, channels.outputs.len())), Some((8, 8)));
    let inputs: Vec<Vec<f32>> = (0..8).map(|k| ramp(120, 0.5 + k as f32, k as f32 * -3.0)).collect();
    let want: Vec<Vec<f32>> = (0..8).map(|k| inputs[7 - k].iter().map(|x| x * (k + 1) as f32).collect()).collect();
    check("eight", &plan, &inputs, &want);
}

#[test]
fn in_place_buffers_events_and_reset_behave() {
    // Eight in, eight out, in place: output k overwrites the buffer that input k arrived in, while output 7 - k
    // still needs it. Correct only if every input of a frame is read before any output of it is stored.
    let ports: String = (0..8).map(|k| format!("    input i{k}: sample;\n")).chain((0..8).map(|k| format!("    output o{k}: sample;\n"))).collect();
    let body: String = (0..8).map(|k| format!("        o{k} = i{} * {}.0;\n", 7 - k, k + 1)).collect();
    let plan = compile(&format!("processor Eight {{\n{ports}    process {{\n{body}    }}\n}}\n"), None).unwrap();
    let inputs: Vec<Vec<f32>> = (0..8).map(|k| ramp(90, 0.5 + k as f32, k as f32 * -3.0)).collect();
    let want: Vec<Vec<f32>> = (0..8).map(|k| inputs[7 - k].iter().map(|x| x * (k + 1) as f32).collect()).collect();
    for opt in [0u8, 3] {
        let built = artifact::build(&plan, Backend::Llvm, &directory(&format!("in-place-O{opt}")), opt).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
        let mut buffers = inputs.clone();
        let mut slices: Vec<&mut [f32]> = buffers.iter_mut().map(|buffer| buffer.as_mut_slice()).collect();
        instance.process_channels_in_place(&mut slices, &[]).unwrap();
        for k in 0..8 { assert_eq!(bits(&buffers[k]), bits(&want[k]), "in place O{opt}, channel {k}"); }
    }
    // A parameter event inside a block, and reset: b = n * gain with gain 0.5, then 2.0 from frame 40.
    let plan = compile("processor Three {\n    param gain: f32 = 0.5;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    process {\n        a = n;\n        b = n * gain;\n        n <- n + 1.0;\n    }\n}\n", None).unwrap();
    let built = artifact::build(&plan, Backend::Llvm, &directory("events-O3"), 3).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
    let render = |instance: &mut Instance| {
        let (mut a, mut b) = (vec![f32::NAN; 100], vec![f32::NAN; 100]);
        instance.process_channels_events(&[], &mut [a.as_mut_slice(), b.as_mut_slice()], &[ParameterEvent { offset: 40, parameter: 0, value: 2.0 }]).unwrap();
        (a, b)
    };
    let (a, b) = render(&mut instance);
    let n = ramp(100, 1.0, 0.0);
    assert_eq!(bits(&a), bits(&n));
    assert_eq!(bits(&b), bits(&n.iter().enumerate().map(|(frame, n)| n * if frame < 40 { 0.5 } else { 2.0 }).collect::<Vec<_>>()));
    // The event's value stays in the parameter; reset restores the state, so the count starts again.
    instance.reset();
    let (a, b) = render(&mut instance);
    assert_eq!(bits(&a), bits(&n));
    assert_eq!(bits(&b), bits(&n.iter().map(|n| n * 2.0).collect::<Vec<_>>()));
    // An event inside a block of a module WITH inputs: the segment after the event must read its inputs from the
    // event's frame on, not from the block's start. (Planted fault R04 did the latter and nothing noticed, because
    // the module above has no input.) a = l * gain, b = r - l, gain 0.5 then 3.0 from frame 33.
    let scaled = compile("processor Scaled {\n    input l: sample;\n    input r: sample;\n    param gain: f32 = 0.5;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l * gain;\n        b = r - l;\n    }\n}\n", None).unwrap();
    let (l, r) = (ramp(80, 1.0, 1.0), ramp(80, -2.0, 0.5));
    let want_a: Vec<f32> = l.iter().enumerate().map(|(frame, l)| l * if frame < 33 { 0.5 } else { 3.0 }).collect();
    let want_b: Vec<f32> = l.iter().zip(&r).map(|(l, r)| r - l).collect();
    for opt in [0u8, 3] {
        let built = artifact::build(&scaled, Backend::Llvm, &directory(&format!("scaled-O{opt}")), opt).unwrap();
        let mut module = unsafe { Instance::load(&built.dll, &scaled, 48000.0).unwrap() };
        let (mut a, mut b) = (vec![f32::NAN; 80], vec![f32::NAN; 80]);
        module.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()], &[ParameterEvent { offset: 33, parameter: 0, value: 3.0 }]).unwrap();
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "event with inputs, O{opt}");
        // The same split in place: buffer 0 is l and a, buffer 1 is r and b.
        let mut module = unsafe { Instance::load(&built.dll, &scaled, 48000.0).unwrap() };
        let (mut first, mut second) = (l.clone(), r.clone());
        module.process_channels_in_place(&mut [first.as_mut_slice(), second.as_mut_slice()], &[ParameterEvent { offset: 33, parameter: 0, value: 3.0 }]).unwrap();
        assert_eq!((bits(&first), bits(&second)), (bits(&want_a), bits(&want_b)), "event with inputs in place, O{opt}");
    }
    // Requests the host must refuse without calling the kernel.
    let (mut a, mut b, mut short) = (vec![0.0f32; 8], vec![0.0f32; 8], vec![0.0f32; 7]);
    assert_eq!(instance.process_channels(&[], &mut [a.as_mut_slice()]), Err(ProcessError::InvalidBuffers));
    assert_eq!(instance.process_channels(&[&[0.0f32; 8][..]], &mut [a.as_mut_slice(), b.as_mut_slice()]), Err(ProcessError::InvalidBuffers));
    assert_eq!(instance.process_channels(&[], &mut [a.as_mut_slice(), short.as_mut_slice()]), Err(ProcessError::InvalidBuffers));
    assert_eq!(instance.process_channels_events(&[], &mut [a.as_mut_slice(), b.as_mut_slice()], &[ParameterEvent { offset: 8, parameter: 0, value: 1.0 }]), Err(ProcessError::InvalidEvents));
    assert_eq!(instance.process(&[], &mut a), Err(ProcessError::InvalidBuffers));
    let mut too_long = (vec![0.0f32; 4097], vec![0.0f32; 4097]);
    assert_eq!(instance.process_channels(&[], &mut [too_long.0.as_mut_slice(), too_long.1.as_mut_slice()]), Err(ProcessError::InvalidBuffers));
}

#[test]
fn ring_delays_and_channels_work_together() {
    // Two rings, two outputs: ring l receives t and ring r receives 10 t; a taps l at 2 and b taps r at 4.
    let source = "processor Ping {\n    state count: i32 = 0;\n    delay l: sample[5];\n    delay r: sample[7];\n    output a: sample;\n    output b: sample;\n    process {\n        a = tap(l, select(count > -5, 2, 1));\n        b = tap(r, select(count > -5, 4, 1));\n        l <- to_f32(count);\n        r <- to_f32(count) * 10.0;\n        count <- count + 1;\n    }\n}\n";
    let plan = Plan::lower_with_delays(&musicalqlang::compile(source, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert_eq!((plan.delays.len(), module::identity_version(&plan)), (2, 7));
    let a: Vec<f32> = (0..60).map(|t| if t >= 2 { (t - 2) as f32 } else { 0.0 }).collect();
    let b: Vec<f32> = (0..60).map(|t| if t >= 4 { 10.0 * (t - 4) as f32 } else { 0.0 }).collect();
    check("ping", &plan, &[], &[a.clone(), b.clone()]);
    // Reset silences both rings.
    let built = artifact::build(&plan, Backend::Llvm, &directory("ping-reset"), 3).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
    for _ in 0..2 {
        let (mut x, mut y) = (vec![f32::NAN; 60], vec![f32::NAN; 60]);
        instance.process_channels(&[], &mut [x.as_mut_slice(), y.as_mut_slice()]).unwrap();
        assert_eq!((bits(&x), bits(&y)), (bits(&a), bits(&b)));
        instance.reset();
    }
}

#[test]
fn channels_use_the_same_plan_on_internal_native_and_llvm_routes() {
    let program = musicalqlang::compile(WIDE, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let allocated = artifact::build(&plan, Backend::NativeAllocated, &directory("native-allocated-planar"), 3).unwrap();
    assert_eq!(allocated.plan.dump(), plan.dump());
    let native = artifact::build(&plan, Backend::Native, &directory("native-planar"), 3).unwrap();
    assert_eq!(native.plan.dump(), plan.dump());
    lanes::plan(&plan, lanes::Options::ALL).unwrap();
    let error = public::build(&program, Backend::Llvm, &directory("refused-public-llvm-legacy"), 3).err().unwrap();
    assert!(error.contains("public multichannel modules need SSA storage"), "{error}");
    public::build(&program, Backend::Native, &directory("public-native-planar"), 3).unwrap();
    // A one-channel module refuses the channel entry, and its Plan carries no channels.
    let mono = compile("processor Mono {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x * 0.5;\n    }\n}\n", None).unwrap();
    assert!(mono.channels.is_none());
    let built = artifact::build(&mono, Backend::Llvm, &directory("mono"), 3).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &mono, 48000.0).unwrap() };
    let mut y = [0.0f32; 4];
    assert_eq!(instance.channels(), None);
    assert_eq!(instance.process_channels(&[&[1.0f32; 4][..]], &mut [&mut y[..]]), Err(ProcessError::InvalidBuffers));
    instance.process(&[1.0; 4], &mut y).unwrap();
    assert_eq!(y, [0.5; 4]);
    // Hand-built Plans: a one-channel shape may not be written as channels, the first output is the Plan
    // output, an input channel must exist, and a mono Plan may not hold a channel read.
    let mut bad = mono.clone();
    bad.channels = Some(Channels { inputs: 1, outputs: vec![bad.output] });
    assert!(bad.verify().is_err());
    // The same one-channel Plan with its input read rewritten as a channel read, so that nothing but the
    // one-spelling rule stands against it. (Planted fault R15 removed that rule and the case above still failed for
    // another reason, its `Input` instruction.)
    let mut bad = mono.clone();
    for value in &mut bad.values { if matches!(value.instruction, Instruction::Input) { value.instruction = Instruction::InputChannel(0); } }
    bad.channels = Some(Channels { inputs: 1, outputs: vec![bad.output] });
    assert!(bad.verify().unwrap_err().contains("invalid plan channels"));
    let mut bad = plan.clone();
    bad.channels.as_mut().unwrap().outputs.swap(0, 1);
    assert!(bad.verify().is_err());
    let mut bad = plan.clone();
    bad.channels.as_mut().unwrap().inputs = 1;
    assert!(bad.verify().is_err());
    let mut bad = plan.clone();
    bad.channels = None;
    assert!(bad.verify().is_err());
    let mut bad = plan.clone();
    bad.channels.as_mut().unwrap().outputs.push(bad.values.len());
    assert!(bad.verify().is_err());
    // The identity tells a two-output module from the one-output module with the same values.
    let mut other = plan.clone();
    other.channels.as_mut().unwrap().outputs[1] = other.output;
    other.verify().unwrap();
    assert_ne!(module::descriptor(&other).unwrap(), module::descriptor(&plan).unwrap());
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_renders_a_stereo_program_to_an_interleaved_wav() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    // No input: a counts up by one per frame and b by two.
    let source_text = "processor Count {\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    process {\n        a = n;\n        b = n + n;\n        n <- n + 1.0;\n    }\n}\n";
    fs::write(root.join("count.aud"), source_text).unwrap();
    let source = root.join("count.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let (ok, text) = audioc(&["render", source, "--out", &out("render"), "--seconds", "0.01"]);
    assert!(ok && text.contains("480 frames x 2 channels"), "{text}");
    let wav = fs::read(root.join("render/llvm.wav")).unwrap();
    // RIFF, 16-byte fmt: float, 2 channels, 48 kHz, 384000 bytes per second, 8-byte frames, 32 bits; a fact chunk
    // with the frame count; then data. This is the language's own layout for a stereo render.
    assert_eq!(&wav[20..36], &[3, 0, 2, 0, 0x80, 0xbb, 0, 0, 0, 0xdc, 5, 0, 8, 0, 32, 0]);
    assert_eq!((&wav[36..40], u32::from_le_bytes(wav[44..48].try_into().unwrap())), (&b"fact"[..], 480));
    assert_eq!((&wav[48..52], u32::from_le_bytes(wav[52..56].try_into().unwrap())), (&b"data"[..], 480 * 8));
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
    for frame in 0..480usize {
        let at = 56 + frame * 8;
        let a = f32::from_le_bytes(wav[at..at + 4].try_into().unwrap());
        let b = f32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap());
        assert_eq!((a, b), (frame as f32, 2.0 * frame as f32), "frame {frame}");
    }
    let metadata = fs::read_to_string(root.join("render/llvm.metadata.json")).unwrap();
    assert!(metadata.contains("\"channels\": {\"inputs\": 0, \"outputs\": 2}") && metadata.contains("\"channel_kernel\": \"mq_process_channels_v1\""), "{metadata}");
    let headers = fs::read_to_string(root.join("render/llvm.headers.txt")).unwrap();
    assert!(headers.contains("mq_process_channels_v1") && !headers.contains("mq_tick_v1") && !headers.contains("Name: mq_process_v1"), "{headers}");
    // More than two channels: the extensible format with the IEEE-float subformat, as the language writes it.
    fs::write(root.join("three.aud"), source_text.replace("    output b: sample;\n", "    output b: sample;\n    output c: sample;\n").replace("        b = n + n;\n", "        b = n + n;\n        c = 0.0 - n;\n")).unwrap();
    let (ok, text) = audioc(&["render", root.join("three.aud").to_str().unwrap(), "--out", &out("three"), "--seconds", "0.01"]);
    assert!(ok && text.contains("480 frames x 3 channels"), "{text}");
    let wav = fs::read(root.join("three/llvm.wav")).unwrap();
    assert_eq!(&wav[16..24], &[40, 0, 0, 0, 0xfe, 0xff, 3, 0]);
    assert_eq!(&wav[36..60], &[22, 0, 32, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
    assert_eq!((&wav[60..64], u32::from_le_bytes(wav[68..72].try_into().unwrap())), (&b"fact"[..], 480));
    assert_eq!((&wav[72..76], u32::from_le_bytes(wav[76..80].try_into().unwrap())), (&b"data"[..], 480 * 12));
    assert_eq!((u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len()), (wav.len() - 8, 80 + 480 * 12));
    let third = f32::from_le_bytes(wav[80 + 5 * 12 + 8..80 + 5 * 12 + 12].try_into().unwrap());
    assert_eq!(third.to_bits(), (-5.0f32).to_bits());
    for (arguments, message) in [
        (vec!["render", source, "--kernel", "tick", "--out"], "a multichannel module has no tick kernel"),
        (vec!["build", source, "--abi", "public", "--out"], "public multichannel modules need SSA storage"),
        (vec!["build", source, "--llvm-interval-divisions", "first-frame", "--out"], "do not apply to a multichannel Plan"),
    ] {
        let refused = out("refused");
        let mut arguments = arguments.clone();
        arguments.push(&refused);
        let (ok, text) = audioc(&arguments);
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
    }
}
