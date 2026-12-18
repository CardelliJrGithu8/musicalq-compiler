//! CL11 (Claude, 2026-11-11): multichannel Programs in the public ABI. A Program with more than one input or output
//! builds, through `--backend llvm --public-storage ssa`, to the language's six-export multichannel module:
//! `aud_process_channels` in place of `aud_process`, the two channel counts in `aud_query` (the language's
//! `docs/abi.md`, section CH001).
//!
//! Every module here is loaded and driven by the LANGUAGE's own host (`musicalqlang::host`), which refuses a module
//! whose export family does not match its channel counts. Expectations are closed forms written from the programs'
//! own text; the refusal cases call the export directly with the pointers the ABI says it must refuse.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::Instance as InternalInstance, lanes,
    plan::Plan, public::{self, Storage}};
use musicalqlang::{host::{Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command};

const MODES: [u32; 4] = [0x1f80, 0x9fc0, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL11"))
        .join("public-channels").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn ramp(frames: usize, scale: f32, offset: f32) -> Vec<f32> { (0..frames).map(|frame| frame as f32 * scale + offset).collect() }
fn sentinel(frames: usize) -> Vec<f32> { vec![f32::from_bits(SENTINEL); frames] }

fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode { fn install(value: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(value); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

fn lower(source: &str) -> (Program, Plan) {
    let program = musicalqlang::compile(source, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    (program, plan)
}

fn build(program: &Program, name: &str, opt: u8) -> public::Artifact {
    public::build_with_options(program, Backend::Llvm, &directory(&format!("{name}-O{opt}")), opt, false, Storage::Ssa)
        .unwrap_or_else(|error| panic!("{name} O{opt}: {error}"))
}

/// Builds `source` as a public module at O0 and O3, loads each in the language's host and requires every output
/// channel to equal `want[channel]` bit for bit in three block partitions and under four caller MXCSR words.
fn check(name: &str, source: &str, inputs: &[Vec<f32>], want: &[Vec<f32>]) {
    let (program, plan) = lower(source);
    let frames = want[0].len();
    for opt in [0u8, 3] {
        let image = build(&program, name, opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let requirements = module.requirements();
        assert_eq!((requirements.input_count as usize, requirements.output_count as usize), (inputs.len(), want.len()), "{name}");
        assert_eq!((requirements.state_bytes, requirements.parameter_count as usize), (image.layout.state_bytes, plan.parameter_initial.len()), "{name}");
        assert!(module.event_requirements().is_none(), "{name}: the six-export form has no event pair");
        for mode in MODES { for chunks in [&[4096usize][..], &[1], &[7, 1, 64, 3]] {
            let context = format!("{name} O{opt} {mode:#x} {chunks:?}");
            let mut instance = module.instance(48000.0, 4096).unwrap();
            assert_eq!(instance.channels(), (inputs.len(), want.len()), "{context}");
            // The language computes the same header word 3 for this Program as this compiler did.
            instance.check_identity(&program, &image.dll).unwrap();
            assert_eq!(&instance.state_bits()[..4], &[public::MAGIC, 4096, 48000.0f32.to_bits(), image.layout.fingerprint], "{context}");
            assert_eq!(&instance.state_bits()[4..4 + plan.state_initial.len()], &plan.state_initial[..], "{context}");
            let mut got = vec![sentinel(frames); want.len()];
            let (mut at, mut turn) = (0, 0);
            while at < frames {
                let count = chunks[turn % chunks.len()].min(frames - at);
                let ins: Vec<&[f32]> = inputs.iter().map(|channel| &channel[at..at + count]).collect();
                let mut outs: Vec<&mut [f32]> = got.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
                let guard = CallerMode::install(mode);
                let status = instance.process_channels(&ins, &mut outs);
                let restored = mxcsr();
                drop(guard);
                assert_eq!((status, restored), (0, mode), "{context}: status and the caller's complete MXCSR at frame {at}");
                at += count; turn += 1;
            }
            for channel in 0..want.len() { assert_eq!(bits(&got[channel]), bits(&want[channel]), "{context}: output {channel}"); }
        }}
    }
}

const WIDE: &str = "processor Wide {\n    input l: sample;\n    input r: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + r;\n        b = l - r;\n    }\n}\n";
const THREE: &str = "processor Three {\n    param gain: f32 = 0.5;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    process {\n        a = n;\n        b = n * gain;\n        c = 0.0 - n;\n        n <- n + 1.0;\n    }\n}\n";

fn eight() -> String {
    // Output k is input 7 - k times k + 1.
    let ports: String = (0..8).map(|k| format!("    input i{k}: sample;\n")).chain((0..8).map(|k| format!("    output o{k}: sample;\n"))).collect();
    let body: String = (0..8).map(|k| format!("        o{k} = i{} * {}.0;\n", 7 - k, k + 1)).collect();
    format!("processor Eight {{\n{ports}    process {{\n{body}    }}\n}}\n")
}

#[test]
fn a_stereo_effect_is_a_public_module_the_language_host_loads_and_runs() {
    let (l, r) = (ramp(300, 0.25, -3.0), ramp(300, -0.125, 7.5));
    let a: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l + r).collect();
    let b: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l - r).collect();
    check("wide", WIDE, &[l, r], &[a, b]);
    // What the build recorded: the channel export in place of aud_process, and the counts.
    let root = directory("wide-O3");
    let headers = fs::read_to_string(root.join("public-llvm.headers.txt")).unwrap();
    assert!(headers.contains("Name: aud_process_channels") && !headers.contains("Name: aud_process\n") && !headers.contains("Name: aud_process\r")
        && !headers.contains("aud_process_events") && !headers.contains("aud_query_events"), "{headers}");
    let metadata = fs::read_to_string(root.join("public-llvm.metadata.json")).unwrap();
    assert!(metadata.contains("\"abi\":\"aud-v1-six-exports-channels\"") && metadata.contains("\"input_channels\":2")
        && metadata.contains("\"output_channels\":2") && metadata.contains("\"process_export\":\"aud_process_channels\"")
        && metadata.contains("\"input_names\":[\"l\",\"r\"]") && metadata.contains("\"output_names\":[\"a\",\"b\"]")
        && metadata.contains("\"public_storage\":\"ssa\"") && metadata.contains("\"fallback\":false"), "{metadata}");
    let ir = fs::read_to_string(root.join("public-llvm.ll")).unwrap();
    assert!(ir.contains("define i32 @aud_process_channels(") && !ir.contains("@aud_process(") && !ir.contains("@mq_process_v1")
        && ir.contains("define internal void @mq_public_body_v1"), "the wrapper's shape");
}

#[test]
fn every_channel_count_shape_builds_and_matches() {
    // One input, two outputs.
    let x = ramp(200, 0.5, -20.0);
    check("split", "processor Split {\n    input x: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = x;\n        b = 0.0 - x;\n    }\n}\n",
        &[x.clone()], &[x.clone(), x.iter().map(|x| 0.0 - x).collect()]);
    // Two inputs, one output.
    let (l, r) = (ramp(200, 1.0, 0.0), ramp(200, -0.25, 3.0));
    check("sum", "processor Sum {\n    input l: sample;\n    input r: sample;\n    output y: sample;\n    process {\n        y = l * 0.5 + r;\n    }\n}\n",
        &[l.clone(), r.clone()], &[l.iter().zip(&r).map(|(l, r)| l * 0.5 + r).collect()]);
    // No input, three outputs, a state and a parameter.
    let n = ramp(150, 1.0, 0.0);
    check("three", THREE, &[], &[n.clone(), n.iter().map(|n| n * 0.5).collect(), n.iter().map(|n| 0.0 - n).collect()]);
    // Eight inputs, eight outputs.
    let inputs: Vec<Vec<f32>> = (0..8).map(|k| ramp(120, 0.5 + k as f32, k as f32 * -3.0)).collect();
    let want: Vec<Vec<f32>> = (0..8).map(|k| inputs[7 - k].iter().map(|x| x * (k + 1) as f32).collect()).collect();
    check("eight", &eight(), &inputs, &want);
}

#[test]
fn parameters_events_by_splitting_reset_and_state_follow_the_abi() {
    let (program, plan) = lower(THREE);
    let n = ramp(100, 1.0, 0.0);
    for opt in [0u8, 3] {
        let image = build(&program, "three-events", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(44100.0, 128).unwrap();
        let render = |instance: &mut musicalqlang::host::Instance<'_>, events: &[Event]| {
            let (mut a, mut b, mut c) = (sentinel(100), sentinel(100), sentinel(100));
            let status = instance.process_channels_events_by_splitting(&[], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()], events);
            assert_eq!(status, 0);
            (a, b, c)
        };
        // gain is 0.5, then 2.0 from frame 40: the host sets the parameter and calls the export once per segment.
        let (a, b, c) = render(&mut instance, &[Event { offset: 40, index: 0, value: 2.0 }]);
        assert_eq!(bits(&a), bits(&n), "O{opt}");
        assert_eq!(bits(&b), bits(&n.iter().enumerate().map(|(frame, n)| n * if frame < 40 { 0.5 } else { 2.0 }).collect::<Vec<_>>()), "O{opt}");
        assert_eq!(bits(&c), bits(&n.iter().map(|n| 0.0 - n).collect::<Vec<_>>()), "O{opt}");
        // The state word holds the count and the parameter word the event's value.
        assert_eq!(&instance.state_bits()[4..], &[100.0f32.to_bits(), 2.0f32.to_bits()], "O{opt}");
        // Reset restores the state and keeps the parameter.
        assert_eq!(instance.reset(), 0);
        assert_eq!(&instance.state_bits()[4..], &[0.0f32.to_bits(), 2.0f32.to_bits()], "O{opt}");
        let (a, b, _) = render(&mut instance, &[]);
        assert_eq!((bits(&a), bits(&b)), (bits(&n), bits(&n.iter().map(|n| n * 2.0).collect::<Vec<_>>())), "O{opt}");
        // set_param: index 0 exists, index 1 does not.
        assert_eq!((instance.set_param(0, 0.25), instance.set_param(1, 0.25)), (0, 2));
        // Without the event pair the language host answers 1 for the direct event call and leaves everything alone.
        let before = instance.state_bits().to_vec();
        let (mut a, mut b, mut c) = (sentinel(8), sentinel(8), sentinel(8));
        assert_eq!(instance.process_channels_events(&[], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()], &[]), 1);
        assert_eq!((instance.state_bits(), bits(&a)), (&before[..], bits(&sentinel(8))));
        // A block longer than the prepared 128 frames is status 2, from the host and from the export itself.
        let (mut a, mut b, mut c) = (sentinel(129), sentinel(129), sentinel(129));
        assert_eq!(instance.process_channels(&[], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()]), 2);
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let outs = [a.as_mut_ptr(), b.as_mut_ptr(), c.as_mut_ptr()];
        assert_eq!(unsafe { process(instance.raw_state(), std::ptr::null(), outs.as_ptr(), 129) }, 2);
        assert_eq!((instance.state_bits(), bits(&a)), (&before[..], bits(&sentinel(129))));
        // The sample rate the instance was prepared at reaches the program: nothing here reads it, so only the header.
        assert_eq!(instance.state_bits()[2], 44100.0f32.to_bits());
    }
}

#[test]
fn in_place_and_crossed_buffers_are_accepted_and_correct() {
    // Eight in, eight out, in place: output k overwrites the buffer input k arrived in, while output 7 - k still
    // needs it. Correct only if every input of a frame is read before any output of it is stored.
    let (program, _) = lower(&eight());
    let inputs: Vec<Vec<f32>> = (0..8).map(|k| ramp(90, 0.5 + k as f32, k as f32 * -3.0)).collect();
    let want: Vec<Vec<f32>> = (0..8).map(|k| inputs[7 - k].iter().map(|x| x * (k + 1) as f32).collect()).collect();
    for opt in [0u8, 3] {
        let image = build(&program, "eight-in-place", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 4096).unwrap();
        let mut buffers = inputs.clone();
        let outs: Vec<*mut f32> = buffers.iter_mut().map(|buffer| buffer.as_mut_ptr()).collect();
        let ins: Vec<*const f32> = outs.iter().map(|pointer| pointer.cast_const()).collect();
        assert_eq!(unsafe { process(instance.raw_state(), ins.as_ptr(), outs.as_ptr(), 90) }, 0, "O{opt}");
        for k in 0..8 { assert_eq!(bits(&buffers[k]), bits(&want[k]), "in place O{opt}, channel {k}"); }
    }
    // Crossed: output a is written into the buffer r arrived in, and b into l's. An input and an output may be one
    // buffer whichever their positions are.
    let (program, _) = lower(WIDE);
    let (l, r) = (ramp(70, 0.25, -3.0), ramp(70, -0.125, 7.5));
    let a: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l + r).collect();
    let b: Vec<f32> = l.iter().zip(&r).map(|(l, r)| l - r).collect();
    for opt in [0u8, 3] {
        let image = build(&program, "wide-crossed", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 4096).unwrap();
        let (mut first, mut second) = (l.clone(), r.clone());
        let ins = [first.as_ptr(), second.as_ptr()];
        let outs = [second.as_mut_ptr(), first.as_mut_ptr()];
        assert_eq!(unsafe { process(instance.raw_state(), ins.as_ptr(), outs.as_ptr(), 70) }, 0, "O{opt}");
        assert_eq!((bits(&second), bits(&first)), (bits(&a), bits(&b)), "crossed O{opt}");
        // Both inputs one buffer: inputs are not checked against each other. a = x + x, b = x - x.
        let x = ramp(70, 0.5, 1.0);
        let (mut a, mut b) = (sentinel(70), sentinel(70));
        let ins = [x.as_ptr(), x.as_ptr()];
        let outs = [a.as_mut_ptr(), b.as_mut_ptr()];
        assert_eq!(unsafe { process(instance.raw_state(), ins.as_ptr(), outs.as_ptr(), 70) }, 0, "O{opt}");
        assert_eq!((bits(&a), bits(&b)), (bits(&x.iter().map(|x| x + x).collect::<Vec<_>>()), bits(&vec![0.0f32; 70])), "shared input O{opt}");
    }
}

#[test]
fn every_channel_pointer_is_fetched_once_before_anything_is_stored() {
    // The ABI does not check the two pointer arrays against the channel buffers. Here output channel 0 IS the
    // memory holding the output pointer array: its first four samples overwrite both pointers. The call must still
    // finish correctly, which it does only if the export read both pointers before it stored a sample.
    let source = "processor Pair {\n    state n: f32 = 1.0;\n    output a: sample;\n    output b: sample;\n    process {\n        a = n;\n        b = n * 3.0;\n        n <- n + 1.0;\n    }\n}\n";
    let (program, _) = lower(source);
    for opt in [0u8, 3] {
        let image = build(&program, "pair-fetch-once", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 4096).unwrap();
        let mut memory = vec![0u64; 32];
        let mut b = sentinel(40);
        let array = memory.as_mut_ptr().cast::<*mut f32>();
        unsafe { array.write(memory.as_mut_ptr().cast::<f32>()); array.add(1).write(b.as_mut_ptr()); }
        assert_eq!(unsafe { process(instance.raw_state(), std::ptr::null(), array.cast_const(), 40) }, 0, "O{opt}");
        let a: Vec<f32> = (0..40).map(|frame| unsafe { memory.as_ptr().cast::<f32>().add(frame).read() }).collect();
        assert_eq!(bits(&a), bits(&ramp(40, 1.0, 1.0)), "O{opt}: channel 0, written over the pointer array");
        assert_eq!(bits(&b), bits(&ramp(40, 3.0, 3.0)), "O{opt}: channel 1, whose pointer was overwritten during the call");
    }
}

#[test]
fn the_export_refuses_what_the_abi_says_it_must_and_touches_nothing() {
    let (program, _) = lower(WIDE);
    // A one-channel Program of the same name and layout: another module, so another header word 3.
    let mono_source = "processor Wide {\n    input l: sample;\n    output a: sample;\n    process {\n        a = l;\n    }\n}\n";
    let (mono_program, mono_plan) = lower(mono_source);
    let mono_layout = public::Layout::new_ssa(&mono_program, &mono_plan).unwrap();
    for opt in [0u8, 3] {
        let image = build(&program, "wide-refusals", opt);
        assert_ne!(image.layout.fingerprint, mono_layout.fingerprint, "channel counts are part of header word 3");
        assert_eq!(image.layout.state_bytes, mono_layout.state_bytes);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 64).unwrap();
        let state = instance.raw_state();
        let before = instance.state_bits().to_vec();
        let (l, r) = (ramp(64, 1.0, 0.0), ramp(64, 2.0, 1.0));
        let (mut a, mut b) = (sentinel(64), sentinel(64));
        let ins = [l.as_ptr(), r.as_ptr()];
        let outs = [a.as_mut_ptr(), b.as_mut_ptr()];
        let call = |state: *mut u32, ins: *const *const f32, outs: *const *mut f32, frames: u32| unsafe { process(state, ins, outs, frames) };
        let low = 0x1000usize;                       // below 64 KiB
        let high = 0x0000_7fff_ffff_fff8usize;       // aligned and below 2^47, but its 16 bytes end above it
        // Status 1: the state.
        let mut unprepared = vec![0u32; before.len()];
        let mut foreign = before.clone();
        foreign[3] = mono_layout.fingerprint;
        assert_eq!(call(std::ptr::null_mut(), ins.as_ptr(), outs.as_ptr(), 8), 1, "null state");
        assert_eq!(call(unprepared.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), 8), 1, "unprepared state");
        assert_eq!(call(foreign.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), 8), 1, "the one-channel module's state");
        assert_eq!(call(unsafe { state.cast::<u8>().add(2).cast() }, ins.as_ptr(), outs.as_ptr(), 8), 1, "misaligned state");
        // Status 1 comes before 2, and 2 before 3.
        assert_eq!(call(unprepared.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 5000), 1);
        assert_eq!(call(state, std::ptr::null(), std::ptr::null(), 65), 2, "above the prepared 64 frames");
        assert_eq!(call(state, std::ptr::null(), std::ptr::null(), 4097), 2, "above 4096 frames");
        assert_eq!(call(state, std::ptr::null(), std::ptr::null(), u32::MAX), 2);
        // Zero frames: status 0 without reading either array.
        assert_eq!(call(state, std::ptr::null(), std::ptr::null(), 0), 0);
        assert_eq!(call(state, low as *const *const f32, low as *const *mut f32, 0), 0);
        // Status 3: the pointer arrays. None of these is dereferenced.
        // The misaligned arrays hold the same four valid pointers at an address that is 4 modulo 8, so the only
        // thing against them is the 8-byte alignment rule. (Planted fault S07 relaxed that rule to 4 bytes.)
        let mut odd_ins = [0u64; 3];
        let mut odd_outs = [0u64; 3];
        let misaligned_ins = unsafe { odd_ins.as_mut_ptr().cast::<u8>().add(4).cast::<*const f32>() };
        let misaligned_outs = unsafe { odd_outs.as_mut_ptr().cast::<u8>().add(4).cast::<*mut f32>() };
        unsafe {
            misaligned_ins.write_unaligned(ins[0]); misaligned_ins.add(1).write_unaligned(ins[1]);
            misaligned_outs.write_unaligned(outs[0]); misaligned_outs.add(1).write_unaligned(outs[1]);
        }
        let misaligned_ins = misaligned_ins.cast_const();
        let misaligned_outs = misaligned_outs.cast_const();
        for (what, i, o) in [
            ("null outputs array", ins.as_ptr(), std::ptr::null()),
            ("null inputs array", std::ptr::null(), outs.as_ptr()),
            ("misaligned outputs array", ins.as_ptr(), misaligned_outs),
            ("misaligned inputs array", misaligned_ins, outs.as_ptr()),
            ("outputs array below 64 KiB", ins.as_ptr(), low as *const *mut f32),
            ("inputs array below 64 KiB", low as *const *const f32, outs.as_ptr()),
            ("outputs array past 2^47", ins.as_ptr(), high as *const *mut f32),
            ("inputs array past 2^47", high as *const *const f32, outs.as_ptr()),
        ] { assert_eq!(call(state, i, o, 8), 3, "O{opt}: {what}"); }
        // Status 3: one channel pointer. Each case replaces one of the four with a pointer the ABI refuses.
        // This module's state is its 16-byte header alone: word 1 is inside it, and the word after word 3 is not.
        let state_as_channel = unsafe { state.add(1).cast::<f32>() };
        let last_frames = (0x0000_8000_0000_0000usize - 16) as *mut f32;     // aligned, in range, its 8 frames are not
        let bad: [(&str, *mut f32); 6] = [
            ("null", std::ptr::null_mut()),
            ("misaligned", unsafe { a.as_mut_ptr().cast::<u8>().add(2).cast() }),
            ("below 64 KiB", low as *mut f32),
            ("extent past 2^47", last_frames),
            ("inside the state", state_as_channel),
            ("ending inside the state", state.cast::<f32>().wrapping_sub(7)),
        ];
        for (what, pointer) in bad {
            for position in 0..4 {
                let mut i = ins; let mut o = outs;
                if position < 2 { i[position] = pointer.cast_const(); } else { o[position - 2] = pointer; }
                assert_eq!(call(state, i.as_ptr(), o.as_ptr(), 8), 3, "O{opt}: channel {position} {what}");
            }
        }
        // Status 3: aliasing. Two outputs must be disjoint; an input and an output must be one buffer or disjoint.
        let mut wide = sentinel(64);
        let shifted = unsafe { wide.as_mut_ptr().add(1) };
        for (what, i, o) in [
            ("two outputs one buffer", ins, [a.as_mut_ptr(), a.as_mut_ptr()]),
            ("two outputs overlapping", ins, [wide.as_mut_ptr(), shifted]),
            ("input 0 overlapping output 0", [shifted.cast_const(), r.as_ptr()], [wide.as_mut_ptr(), b.as_mut_ptr()]),
            ("input 1 overlapping output 0", [l.as_ptr(), wide.as_ptr()], [shifted, b.as_mut_ptr()]),
            ("input 0 overlapping output 1", [wide.as_ptr(), r.as_ptr()], [a.as_mut_ptr(), shifted]),
            ("input 1 overlapping output 1", [l.as_ptr(), shifted.cast_const()], [a.as_mut_ptr(), wide.as_mut_ptr()]),
        ] { assert_eq!(call(state, i.as_ptr(), o.as_ptr(), 8), 3, "O{opt}: {what}"); }
        // Buffers that merely touch are disjoint: output 1 starts where output 0's eight frames end.
        let mut joined = sentinel(16);
        let touching = [joined.as_mut_ptr(), unsafe { joined.as_mut_ptr().add(8) }];
        // Nothing above changed the state, a sample, or the caller's buffers.
        assert_eq!(instance.state_bits(), &before[..], "O{opt}: a refused call left the state alone");
        assert_eq!((bits(&a), bits(&b), bits(&wide)), (bits(&sentinel(64)), bits(&sentinel(64)), bits(&sentinel(64))), "O{opt}: a refused call stored nothing");
        assert_eq!(unprepared, vec![0u32; before.len()]);
        assert_eq!(call(state, ins.as_ptr(), touching.as_ptr(), 8), 0, "O{opt}: touching outputs");
        assert_eq!(bits(&joined[..8]), bits(&l[..8].iter().zip(&r[..8]).map(|(l, r)| l + r).collect::<Vec<_>>()));
        assert_eq!(bits(&joined[8..]), bits(&l[..8].iter().zip(&r[..8]).map(|(l, r)| l - r).collect::<Vec<_>>()));
        // A released state is refused; so is the one-channel state of a module prepared by the other family.
        assert_eq!(unsafe { (module.exports().release)(state) }, 0);
        assert_eq!(call(state, ins.as_ptr(), outs.as_ptr(), 8), 1, "released state");
    }
    // A module without inputs ignores the input array altogether.
    let (program, _) = lower(THREE);
    let image = build(&program, "three-no-input-array", 3);
    let module = unsafe { Module::load(&image.dll).unwrap() };
    let process = unsafe { module.exports() }.process_channels.unwrap();
    let mut instance = module.instance(48000.0, 16).unwrap();
    let (mut a, mut b, mut c) = (sentinel(4), sentinel(4), sentinel(4));
    let outs = [a.as_mut_ptr(), b.as_mut_ptr(), c.as_mut_ptr()];
    for ignored in [std::ptr::null(), 0x1000usize as *const *const f32, 3usize as *const *const f32] {
        assert_eq!(unsafe { process(instance.raw_state(), ignored, outs.as_ptr(), 4) }, 0);
    }
    assert_eq!(bits(&a), bits(&ramp(4, 1.0, 8.0)));
}

#[test]
fn a_voice_group_with_two_sums_matches_this_compilers_internal_kernel() {
    // The language's own stereo voice example shape: three voices, each panned, summed into left and right. The
    // internal channel kernel of this compiler equals the language's compiler on it (CL10's differential); the
    // public module must equal the internal kernel bit for bit.
    let source = "processor Voice {\n    input freq: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    process {\n        let y = sin2pi(phase);\n        left = y * (1.0 - pan);\n        right = y * pan;\n        let advanced = phase + freq / sample_rate;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n    }\n}\n\nprocessor Spread {\n    param width: f32 = 0.8 from 0.0 to 1.0;\n    param gain: f32 = 0.5 from 0.0 to 1.0;\n    voices v: Voice[3];\n    output left: sample;\n    output right: sample;\n    process {\n        let (l, r) = v(freq: [220.0, 277.18, 329.63], pan: [0.5 - 0.5 * width, 0.5, 0.5 + 0.5 * width]);\n        left = gain * tanh(l);\n        right = gain * tanh(r);\n    }\n}\n";
    let program = musicalqlang::compile(source, Some("Spread")).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let frames = 6000;
    let internal = artifact::build(&plan, Backend::Llvm, &directory("spread-internal"), 3).unwrap();
    let mut reference = unsafe { InternalInstance::load(&internal.dll, &plan, 48000.0).unwrap() };
    let (mut want_left, mut want_right) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    for (left, right) in want_left.chunks_mut(4096).zip(want_right.chunks_mut(4096)) { reference.process_channels(&[], &mut [left, right]).unwrap(); }
    assert!(want_left.iter().any(|sample| *sample != 0.0) && bits(&want_left) != bits(&want_right), "the program makes two different signals");
    for opt in [0u8, 3] {
        let image = match public::build_with_options(&program, Backend::Llvm, &directory(&format!("spread-O{opt}")), opt, false, Storage::Ssa) {
            Ok(image) => image,
            // At O0 the unoptimized body may pass the public one-page stack bound; that is the existing gate's
            // refusal, by name, before anything is linked or loaded.
            Err(error) => { assert!(opt == 0 && error.contains("public module contains a helper call or stack probe"), "O{opt}: {error}"); continue; }
        };
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        let (mut left, mut right) = (sentinel(frames), sentinel(frames));
        for (l, r) in left.chunks_mut(1000).zip(right.chunks_mut(1000)) { assert_eq!(instance.process_channels(&[], &mut [l, r]), 0); }
        assert_eq!((bits(&left), bits(&right)), (bits(&want_left), bits(&want_right)), "O{opt}");
    }
}

#[test]
fn public_multichannel_modules_keep_backend_specific_storage_admission() {
    let (program, plan) = lower(WIDE);
    let refuse = |name: &str, built: Result<public::Artifact, String>, message: &str| {
        let error = built.err().unwrap_or_else(|| panic!("{name} built"));
        assert!(error.contains(message), "{name}: {error}");
    };
    let ssa = "public multichannel modules need SSA storage";
    let llvm_only = "multichannel emission is implemented only by the llvm and llvm-lanes backends";
    let out = |name: &str| directory(&format!("refused-{name}"));
    refuse("legacy", public::build(&program, Backend::Llvm, &out("legacy"), 3), ssa);
    // CL15: the SSA route builds the event pair too (tests/cl15_channel_events.rs).
    public::build_with_options(&program, Backend::Llvm, &out("events"), 3, true, Storage::Ssa).unwrap();
    refuse("legacy-events", public::build_with_events(&program, Backend::Llvm, &out("legacy-events"), 3), ssa);
    let native = public::build(&program, Backend::Native, &directory("native-planar"), 3).unwrap();
    assert_eq!(native.layout.storage, Storage::Legacy);
    assert!(fs::read_to_string(native.dll.with_extension("metadata.json")).unwrap().contains("\"process_export\":\"aud_process_channels\""));
    refuse("native-compact", public::build_with_options(&program, Backend::Native, &out("native-compact"), 3, false, Storage::Compact), llvm_only);
    // CL13: llvm-lanes builds the module too, directly and through its option ladder; with legacy storage it is
    // refused as before.
    public::build_with_options(&program, Backend::LlvmLanes(lanes::Options::ALL), &out("lanes"), 3, false, Storage::Ssa).unwrap();
    musicalqcompiler::llvm_lanes::build_public(&program, lanes::Options::ALL, &out("lanes-ladder"), 3, false, public::LlvmOptions::default()).unwrap();
    refuse("lanes-legacy", public::build(&program, Backend::LlvmLanes(lanes::Options::ALL), &out("lanes-legacy"), 3), "public llvm-lanes requires --public-storage ssa");
    // The emitters themselves, not only the builder.
    let legacy = public::Layout::new(&program, &plan).unwrap();
    let layout = public::Layout::new_ssa(&program, &plan).unwrap();
    assert!(public::emit_llvm(&plan, &legacy).unwrap_err().contains(ssa));
    // CL15: the event emitter adds the multichannel event pair on the SSA layout, and only there.
    assert!(public::emit_llvm_with_events(&plan, &layout).unwrap().contains("define i32 @aud_process_channels_events("));
    assert!(public::emit_llvm_with_events(&plan, &legacy).unwrap_err().contains(ssa));
    public::emit_lanes_with_options(&plan, &layout, lanes::Options::ALL, public::LlvmOptions::default()).unwrap();
    public::emit_llvm(&plan, &layout).unwrap();
    // The declared frame counts the wrapper's own copies of the four channel pointers.
    let mono = lower("processor Mono {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x;\n    }\n}\n");
    assert_eq!(layout.frame_bytes, public::Layout::new_ssa(&mono.0, &mono.1).unwrap().frame_bytes + 32);
    // LLVM SSA and Native Legacy admit planar rings in the module state.
    let fixed = "processor Echo {\n    input l: sample;\n    input r: sample;\n    delay d: sample[4];\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + tap(d, 3);\n        b = r;\n        d <- l;\n    }\n}\n";
    let echo = musicalqlang::compile(fixed, None).unwrap();
    public::build_with_options(&echo, Backend::Llvm, &out("fixed-delay"), 3, false, Storage::Ssa).unwrap();
    refuse("fixed-delay-legacy", public::build(&echo, Backend::Llvm, &out("fixed-delay-legacy"), 3), ssa);
    let ring = fixed.replace("tap(d, 3)", "tap(d, select(l > 0.0, 3, 2))");
    let ring = musicalqlang::compile(&ring, None).unwrap();
    public::build_with_options(&ring, Backend::Llvm, &out("ring-delay"), 3, false, Storage::Ssa).unwrap();
    let ring_native = public::build(&ring, Backend::Native, &directory("ring-delay-native"), 3).unwrap();
    assert_eq!(ring_native.layout.storage, Storage::Legacy);
    let module = unsafe { Module::load(&ring_native.dll).unwrap() };
    assert!(module.event_requirements().is_none());
    let left = [1.0, -2.0, 3.0, 0.0, -4.0, 5.0, 6.0, -7.0, 8.0, -9.0];
    let right = ramp(left.len(), 0.5, -2.0);
    let want_left: Vec<_> = left.iter().enumerate().map(|(frame, &input)| {
        let distance = if input > 0.0 { 3 } else { 2 };
        input + frame.checked_sub(distance).map_or(0.0, |previous| left[previous])
    }).collect();
    for partition in [&[10usize][..], &[3, 7]] {
        let mut instance = module.instance(48000.0, 16).unwrap();
        instance.check_identity(&ring, &ring_native.dll).unwrap();
        assert_eq!(instance.channels(), (2, 2));
        let (mut a, mut b) = (sentinel(left.len()), sentinel(right.len()));
        let mut start = 0;
        for frames in partition {
            let end = start + frames;
            assert_eq!(instance.process_channels(&[&left[start..end], &right[start..end]],
                                                 &mut [&mut a[start..end], &mut b[start..end]]), 0);
            start = end;
        }
        assert_eq!((bits(&a), bits(&b)), (bits(&want_left), bits(&right)), "{partition:?}");
    }
    // A one-channel Program still gets `aud_process`, through the same call.
    let image = public::build_with_options(&mono.0, Backend::Llvm, &directory("mono-O3"), 3, false, Storage::Ssa).unwrap();
    let module = unsafe { Module::load(&image.dll).unwrap() };
    assert!(unsafe { module.exports() }.process_channels.is_none());
    let mut instance = module.instance(48000.0, 16).unwrap();
    let mut y = [0.0f32; 4];
    assert_eq!((instance.process(Some(&[1.0, 2.0, 3.0, 4.0]), &mut y), y), (0, [1.0, 2.0, 3.0, 4.0]));
    let headers = fs::read_to_string(directory("mono-O3").join("public-llvm.headers.txt")).unwrap();
    assert!(headers.contains("Name: aud_process") && !headers.contains("aud_process_channels"), "{headers}");
    // The internal ABI is unchanged by any of this.
    compile(WIDE, None).unwrap();
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_builds_a_stereo_plugin_module() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let source_text = "processor Count {\n    param step: f32 = 1.0;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    process {\n        a = n;\n        b = n + n;\n        n <- n + step;\n    }\n}\n";
    fs::write(root.join("count.aud"), source_text).unwrap();
    let source = root.join("count.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    for (backend, storage, opt, file) in [("llvm", "ssa", "0", "public-llvm.dll"),
        ("llvm", "ssa", "3", "public-llvm.dll"), ("native", "legacy", "3", "public-native.dll")]
    {
        let directory = out(&format!("{backend}-O{opt}"));
        let (ok, text) = audioc(&["build", source, "--abi", "public", "--backend", backend, "--public-storage", storage, "--llvm-opt", opt, "--out", &directory]);
        assert!(ok && text.contains("public aud v1 (six exports; no fallback)"), "{text}");
        let dll = Path::new(&directory).join(file);
        let module = unsafe { Module::load(&dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        assert_eq!(instance.channels(), (0, 2));
        instance.check_identity(&musicalqlang::compile(source_text, None).unwrap(), &dll).unwrap();
        let (mut a, mut b) = (sentinel(480), sentinel(480));
        assert_eq!(instance.process_channels(&[], &mut [a.as_mut_slice(), b.as_mut_slice()]), 0);
        assert_eq!((bits(&a), bits(&b)), (bits(&ramp(480, 1.0, 0.0)), bits(&ramp(480, 2.0, 0.0))), "O{opt}");
    }
    // The two existing SSA options apply to a multichannel module as to a one-channel one, with the same samples.
    for (name, options) in [("interned", ["--llvm-literals", "interned"]), ("recompute", ["--public-llvm-recompute-pointers", "on"])] {
        let directory = out(name);
        let (ok, text) = audioc(&["build", source, "--abi", "public", "--public-storage", "ssa", options[0], options[1], "--out", &directory]);
        assert!(ok, "{name}: {text}");
        let module = unsafe { Module::load(&Path::new(&directory).join("public-llvm.dll")).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        let (mut a, mut b) = (sentinel(480), sentinel(480));
        assert_eq!(instance.process_channels_events_by_splitting(&[], &mut [a.as_mut_slice(), b.as_mut_slice()], &[Event { offset: 100, index: 0, value: 0.0 }]), 0);
        // step is 1.0 until frame 100 and 0.0 from it: n counts to 100 and stays.
        let n: Vec<f32> = (0..480).map(|frame| if frame < 100 { frame as f32 } else { 100.0 }).collect();
        assert_eq!((bits(&a), bits(&b)), (bits(&n), bits(&n.iter().map(|n| n + n).collect::<Vec<_>>())), "{name}");
        assert_eq!(&instance.state_bits()[4..], &[100.0f32.to_bits(), 0.0f32.to_bits()], "{name}: state and parameter words");
    }
    for (arguments, message) in [
        (vec!["build", source, "--abi", "public", "--out"], "public multichannel modules need SSA storage"),
        (vec!["build", source, "--abi", "public", "--backend", "native", "--public-storage", "compact", "--out"], "multichannel emission is implemented only by the llvm and llvm-lanes backends"),
        (vec!["render", source, "--abi", "public", "--public-storage", "ssa", "--out"], "nonlegacy public storage requires build --abi public"),
    ] {
        let refused = out("refused");
        let mut arguments = arguments.clone();
        arguments.push(&refused);
        let (ok, text) = audioc(&arguments);
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
    }
    let (ok, help) = audioc(&["--help"]);
    assert!(ok && help.contains("aud_process_channels in place of aud_process"), "{help}");
}
