//! CL12 (Claude, 2026-11-11): delay lines in a public multichannel module. A multichannel Program's delays are ring
//! delays inside the instance's own state, in the language's layout: five header words (the fifth holds the exact
//! state size), the state slots, the parameters, one write-index word per delay, then every delay's history.
//!
//! Every module here is loaded and driven by the LANGUAGE's own host (`musicalqlang::host`), whose `check_identity`
//! compares header word 3 and the size word with what the language computes for the Program. Expectations are
//! closed forms written from the programs' own text, including the exact words the state must hold afterwards.
use musicalqcompiler::{artifact::{self, Backend}, host::Instance as InternalInstance, lanes, module,
    plan::{DelayPolicy, Plan}, public::{self, Storage}};
use musicalqlang::{host::{Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command};

const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x9fe5];
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL12"))
        .join("public-rings").join(name)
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
    let plan = public::lower(&program).unwrap();
    (program, plan)
}

fn build(program: &Program, name: &str, opt: u8) -> public::Artifact {
    public::build_with_options(program, Backend::Llvm, &directory(&format!("{name}-O{opt}")), opt, false, Storage::Ssa)
        .unwrap_or_else(|error| panic!("{name} O{opt}: {error}"))
}

/// Two inputs, two outputs, a parameter, a state slot and two delays. Its state is 21 words:
/// 0-4 header, 5 `n`, 6 `mix`, 7 and 8 the write indexes of `dl` and `dr`, 9-13 `dl`'s history, 14-20 `dr`'s.
const ECHO: &str = "processor Echo {\n    input l: sample;\n    input r: sample;\n    param mix: f32 = 0.5;\n    state n: f32 = 0.0;\n    delay dl: sample[5];\n    delay dr: sample[7];\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + mix * tap(dl, 3);\n        b = r + tap(dr, 7) + n;\n        dl <- l;\n        dr <- r;\n        n <- n + 1.0;\n    }\n}\n";

/// ECHO's outputs for inputs `l` and `r` from a fresh or reset state, with `mix` constant.
fn echo(l: &[f32], r: &[f32], mix: f32) -> (Vec<f32>, Vec<f32>) {
    let a = (0..l.len()).map(|t| l[t] + mix * if t >= 3 { l[t - 3] } else { 0.0 }).collect();
    let b = (0..r.len()).map(|t| r[t] + if t >= 7 { r[t - 7] } else { 0.0 } + t as f32).collect();
    (a, b)
}

/// The 21 state words ECHO must hold after `frames` frames of `l` and `r`: tick t stores its input at position
/// t modulo the capacity and leaves the write index one past it.
fn echo_state(image: &public::Artifact, capacity: u32, rate: f32, mix: f32, l: &[f32], r: &[f32], frames: usize) -> Vec<u32> {
    let mut words = vec![public::MAGIC, capacity, rate.to_bits(), image.layout.fingerprint, 84, (frames as f32).to_bits(), mix.to_bits(),
        (frames % 5) as u32, (frames % 7) as u32];
    for (input, size) in [(l, 5usize), (r, 7)] {
        let mut history = vec![0.0f32; size];
        for t in 0..frames { history[t % size] = input[t]; }
        words.extend(bits(&history));
    }
    words
}

#[test]
fn a_stereo_echo_keeps_its_delay_lines_in_the_state_the_language_lays_out() {
    let (program, plan) = lower(ECHO);
    assert!(public::ring_state(&program));
    assert_eq!((plan.delays.len(), plan.state_initial.len(), module::identity_version(&plan)), (2, 1, 7), "both delays are rings, though the fixed lowering admits them");
    assert_eq!(program.state_bytes(), 84);
    let frames = 37;
    let (l, r) = (ramp(frames, 0.25, 1.0), ramp(frames, -0.5, 3.0));
    let (want_a, want_b) = echo(&l, &r, 0.5);
    for opt in [0u8, 3] {
        let image = build(&program, "echo", opt);
        assert_eq!((image.layout.state_bytes, image.layout.fingerprint >> 20, image.layout.header_words(), image.layout.parameter_offset), (84, public::EXACT_SIZE_TAG, 5, 24));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let requirements = module.requirements();
        assert_eq!((requirements.state_bytes, requirements.input_count, requirements.output_count, requirements.parameter_count), (84, 2, 2, 1));
        for mode in MODES { for chunks in [&[4096usize][..], &[1], &[7, 1, 16, 3]] {
            let context = format!("echo O{opt} {mode:#x} {chunks:?}");
            let mut instance = module.instance(48000.0, 4096).unwrap();
            // The language computes this header word 3 and this size word for the Program.
            instance.check_identity(&program, &image.dll).unwrap();
            assert_eq!(instance.state_bits(), &echo_state(&image, 4096, 48000.0, 0.5, &l, &r, 0)[..], "{context}: prepared state");
            let (mut a, mut b) = (sentinel(frames), sentinel(frames));
            let (mut at, mut turn) = (0, 0);
            while at < frames {
                let count = chunks[turn % chunks.len()].min(frames - at);
                let guard = CallerMode::install(mode);
                let status = instance.process_channels(&[&l[at..at + count], &r[at..at + count]], &mut [&mut a[at..at + count], &mut b[at..at + count]]);
                let restored = mxcsr();
                drop(guard);
                assert_eq!((status, restored), (0, mode), "{context}: status and the caller's MXCSR at frame {at}");
                at += count; turn += 1;
                assert_eq!(instance.state_bits(), &echo_state(&image, 4096, 48000.0, 0.5, &l, &r, at)[..], "{context}: every state word after {at} frames");
            }
            assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "{context}");
        }}
    }
    // What the build recorded.
    let root = directory("echo-O3");
    let metadata = fs::read_to_string(root.join("public-llvm.metadata.json")).unwrap();
    assert!(metadata.contains("\"delay_storage\":\"rings-in-state\"") && metadata.contains("\"delay_count\":2") && metadata.contains("\"ring_words\":14")
        && metadata.contains("\"header_words\":5") && metadata.contains("\"public_state_bytes\":84") && metadata.contains("\"abi\":\"aud-v1-six-exports-channels\""), "{metadata}");
    let ir = fs::read_to_string(root.join("public-llvm.ll")).unwrap();
    assert!(ir.contains("sizecheck:") && ir.matches("ringzero:").count() == 2 && ir.contains("getelementptr i8, ptr %parameters, i64 4\n  %tap_head"), "size check, two zeroing loops, rings after the parameters");
    let disassembly = fs::read_to_string(root.join("public-llvm.disassembly.txt")).unwrap();
    assert!(!disassembly.lines().any(|line| line.split_whitespace().any(|word| word == "call")), "the zeroing loops stayed loops");
}

#[test]
fn reset_and_preparation_clear_the_rings_and_parameters_reach_the_right_word() {
    let (program, _) = lower(ECHO);
    let frames = 23;
    let (l, r) = (ramp(frames, 1.0, 1.0), ramp(frames, 2.0, -7.0));
    for opt in [0u8, 3] {
        let image = build(&program, "echo-reset", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 64).unwrap();
        // A parameter event at frame 10, by the host's splitting: mix is 0.5 before it and 2.0 from it.
        let (mut a, mut b) = (sentinel(frames), sentinel(frames));
        assert_eq!(instance.process_channels_events_by_splitting(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()], &[Event { offset: 10, index: 0, value: 2.0 }]), 0);
        let want_a: Vec<f32> = (0..frames).map(|t| l[t] + if t < 10 { 0.5 } else { 2.0 } * if t >= 3 { l[t - 3] } else { 0.0 }).collect();
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&echo(&l, &r, 0.5).1)), "O{opt}");
        assert_eq!(instance.state_bits(), &echo_state(&image, 64, 48000.0, 2.0, &l, &r, frames)[..], "O{opt}: the event's value is in the parameter word");
        assert_eq!((instance.set_param(0, 0.25), instance.set_param(1, 0.25)), (0, 2), "one parameter");
        assert_eq!(instance.state_bits()[6], 0.25f32.to_bits());
        // Reset: state slot, both write indexes and both histories go back to zero; the parameter stays.
        assert_eq!(instance.reset(), 0);
        assert_eq!(instance.state_bits(), &echo_state(&image, 64, 48000.0, 0.25, &l, &r, 0)[..], "O{opt}: reset");
        let (mut a, mut b) = (sentinel(frames), sentinel(frames));
        assert_eq!(instance.process_channels(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()]), 0);
        let (want_a, want_b) = echo(&l, &r, 0.25);
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "O{opt}: after reset the echo starts from silence");
        // Preparing again clears everything, the parameter included, and records the new rate and capacity.
        assert_eq!(instance.prepare(44100.0, 32), 0);
        assert_eq!(instance.state_bits(), &echo_state(&image, 32, 44100.0, 0.5, &l, &r, 0)[..], "O{opt}: prepared again");
    }
}

#[test]
fn computed_and_fractional_tap_distances_follow_the_language() {
    // One input carries the tap distance as a sample. The delay receives the tick number, so a tap of distance d at
    // tick t reads t - d, or 0.0 before the delay has that much history. A second delay receives the negated tick
    // number and is read at its full length.
    let source = "processor Var {\n    input x: sample;\n    state n: f32 = 0.0;\n    state count: i32 = 0;\n    delay d: sample[8];\n    delay e: sample[4];\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    process {\n        a = tap(d, x);\n        b = tap(d, select(count > 5, 3, count));\n        c = tap(e, 4) + n;\n        d <- n;\n        e <- 0.0 - n;\n        n <- n + 1.0;\n        count <- count + 1;\n    }\n}\n";
    let (program, plan) = lower(source);
    assert_eq!(plan.delays.iter().map(|delay| (delay.capacity, delay.write.is_some())).collect::<Vec<_>>(), [(8, true), (4, true)]);
    // Distances: below 1 gives 1; 2.5 rounds to 2 and 3.5 to 4 (ties to even); above the capacity gives 8; a NaN
    // and a negative give 1.
    let distances = [1.0f32, 0.4, 2.5, 3.5, 100.0, f32::NAN, -3.0, 8.0, 7.49, 7.5, 1.5, 6.0, 2.0, 0.0, 5.0, 4.5, 8.4, 3.0, 1.0, 8.0];
    let rounded = [1usize, 1, 2, 4, 8, 1, 1, 8, 7, 8, 2, 6, 2, 1, 5, 4, 8, 3, 1, 8];
    let read = |t: usize, d: usize| if t >= d { (t - d) as f32 } else { 0.0 };
    let want_a: Vec<f32> = (0..distances.len()).map(|t| read(t, rounded[t])).collect();
    // The i32 distance is the tick count until it passes 5, then 3; a count of 0 clamps to 1.
    let want_b: Vec<f32> = (0..distances.len()).map(|t| read(t, if t > 5 { 3 } else { t.max(1) })).collect();
    // c is e's value four ticks back plus the tick number: t before tick 4, then -(t - 4) + t = 4.
    let want_c: Vec<f32> = (0..distances.len()).map(|t| if t < 4 { 0.0 + t as f32 } else { (0.0 - (t - 4) as f32) + t as f32 }).collect();
    for opt in [0u8, 3] {
        let image = build(&program, "var", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        for chunks in [&[4096usize][..], &[1], &[3, 5]] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &image.dll).unwrap();
            let (mut a, mut b, mut c) = (sentinel(20), sentinel(20), sentinel(20));
            let (mut at, mut turn) = (0, 0);
            while at < 20 {
                let count = chunks[turn % chunks.len()].min(20 - at);
                assert_eq!(instance.process_channels(&[&distances[at..at + count]], &mut [&mut a[at..at + count], &mut b[at..at + count], &mut c[at..at + count]]), 0);
                at += count; turn += 1;
            }
            assert_eq!((bits(&a), bits(&b), bits(&c)), (bits(&want_a), bits(&want_b), bits(&want_c)), "O{opt} {chunks:?}");
            // Words 5 n, 6 count, 7 and 8 the write indexes, 9-16 d's history, 17-20 e's: after 20 ticks d holds
            // ticks 16-19 in positions 0-3 and ticks 12-15 in positions 4-7, and e holds minus ticks 16-19.
            assert_eq!((instance.state_bits()[7], instance.state_bits()[8]), (20 % 8, 20 % 4), "O{opt}: write indexes");
            assert_eq!(&instance.state_bits()[9..17], &bits(&[16.0, 17.0, 18.0, 19.0, 12.0, 13.0, 14.0, 15.0])[..], "O{opt}: d's history");
            assert_eq!(&instance.state_bits()[17..21], &bits(&[-16.0, -17.0, -18.0, -19.0])[..], "O{opt}: e's history");
        }
    }
}

#[test]
fn two_second_delay_lines_work_and_reset_silences_them() {
    // The size of the language's stereo example: two delays of 96,000 samples. The state is 768,032 bytes, far
    // above anything a stack copy could hold, and preparation and reset clear all 192,002 ring words.
    let source = "processor Long {\n    state n: f32 = 0.0;\n    delay d1: sample[96000];\n    delay d2: sample[96000];\n    output a: sample;\n    output b: sample;\n    process {\n        a = tap(d1, 96000);\n        b = tap(d2, 50000);\n        d1 <- n;\n        d2 <- 0.0 - n;\n        n <- n + 1.0;\n    }\n}\n";
    let (program, _) = lower(source);
    assert_eq!(program.state_bytes(), 20 + 4 * (1 + 2 + 192_000));
    let frames = 100_000;
    let want_a: Vec<f32> = (0..frames).map(|t| if t >= 96_000 { (t - 96_000) as f32 } else { 0.0 }).collect();
    let want_b: Vec<f32> = (0..frames).map(|t| if t >= 50_000 { 0.0 - (t - 50_000) as f32 } else { 0.0 }).collect();
    for opt in [0u8, 3] {
        let image = build(&program, "long", opt);
        assert_eq!(image.layout.state_bytes, 768_032);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        assert_eq!(instance.state_bits().len(), 192_008);
        assert!(instance.state_bits()[5..].iter().all(|word| *word == 0), "O{opt}: prepared rings");
        let (mut a, mut b) = (sentinel(frames), sentinel(frames));
        for (a, b) in a.chunks_mut(4096).zip(b.chunks_mut(4096)) { assert_eq!(instance.process_channels(&[], &mut [a, b]), 0); }
        assert_eq!(bits(&a), bits(&want_a), "O{opt}: the 96,000-sample tap");
        assert_eq!(bits(&b), bits(&want_b), "O{opt}: the 50,000-sample tap");
        assert!(instance.state_bits()[8..].iter().any(|word| *word != 0));
        assert_eq!(instance.reset(), 0);
        assert!(instance.state_bits()[5..].iter().all(|word| *word == 0), "O{opt}: reset cleared every ring word");
        let (mut a, mut b) = (sentinel(1000), sentinel(1000));
        assert_eq!(instance.process_channels(&[], &mut [a.as_mut_slice(), b.as_mut_slice()]), 0);
        assert_eq!((bits(&a), bits(&b)), (bits(&vec![0.0f32; 1000]), bits(&vec![0.0f32; 1000])), "O{opt}: silence after reset");
    }
}

#[test]
fn the_exact_size_word_and_the_whole_state_extent_are_enforced() {
    let (program, _) = lower(ECHO);
    for opt in [0u8, 3] {
        let image = build(&program, "echo-refusals", opt);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let exports = unsafe { module.exports() };
        let process = exports.process_channels.unwrap();
        let mut instance = module.instance(48000.0, 64).unwrap();
        let state = instance.raw_state();
        let (l, r) = (ramp(8, 1.0, 1.0), ramp(8, 1.0, 9.0));
        let (mut a, mut b) = (sentinel(8), sentinel(8));
        let ins = [l.as_ptr(), r.as_ptr()];
        let outs = [a.as_mut_ptr(), b.as_mut_ptr()];
        let before = instance.state_bits().to_vec();
        // Status 1: a state whose size word is not this module's size, for every export that takes a state.
        for wrong in [0u32, 80, 88, 84 + (1 << 20)] {
            let mut copy = before.clone();
            copy[4] = wrong;
            let frozen = copy.clone();
            assert_eq!(unsafe { process(copy.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), 8) }, 1, "O{opt}: size word {wrong}");
            assert_eq!(unsafe { (exports.reset)(copy.as_mut_ptr()) }, 1, "O{opt}: reset, size word {wrong}");
            assert_eq!(unsafe { (exports.set_param)(copy.as_mut_ptr(), 0, 1.0) }, 1, "O{opt}: set_param, size word {wrong}");
            assert_eq!(unsafe { (exports.release)(copy.as_mut_ptr()) }, 1, "O{opt}: release, size word {wrong}");
            assert_eq!(copy, frozen, "O{opt}: nothing written");
        }
        // Status 3: a channel inside the rings. The state is 21 words; its ring words are 7 to 20.
        for (what, pointer) in [
            ("an output on dl's history", unsafe { state.add(9).cast::<f32>() }),
            ("an output on the last ring word", unsafe { state.add(20).cast::<f32>() }),
            ("an output ending on the first header word", state.cast::<f32>().wrapping_sub(7)),
        ] {
            assert_eq!(unsafe { process(state, ins.as_ptr(), [pointer, b.as_mut_ptr()].as_ptr(), 8) }, 3, "O{opt}: {what}");
            assert_eq!(unsafe { process(state, [pointer.cast_const(), r.as_ptr()].as_ptr(), outs.as_ptr(), 8) }, 3, "O{opt}: the same as an input");
        }
        assert_eq!((instance.state_bits(), bits(&a), bits(&b)), (&before[..], bits(&sentinel(8)), bits(&sentinel(8))), "O{opt}: refused calls changed nothing");
        // Preparation needs the whole 84 bytes.
        let mut small = vec![0x5a5a_5a5au32; 21];
        for bytes in [0u32, 20, 80, 83] {
            assert_eq!(unsafe { (exports.prepare)(small.as_mut_ptr(), bytes, 48000.0, 64) }, 1, "O{opt}: prepare with {bytes} bytes");
        }
        assert_eq!(small, vec![0x5a5a_5a5au32; 21], "O{opt}: a refused preparation wrote nothing");
        assert_eq!(unsafe { (exports.prepare)(small.as_mut_ptr(), 84, 48000.0, 64) }, 0);
        assert_eq!(small, before, "O{opt}: an accepted preparation writes exactly the prepared state");
        // The accepted call, for contrast, runs and changes the rings.
        assert_eq!(unsafe { process(state, ins.as_ptr(), outs.as_ptr(), 8) }, 0);
        assert_eq!(instance.state_bits(), &echo_state(&image, 64, 48000.0, 0.5, &l, &r, 8)[..]);
    }
}

#[test]
fn voices_moving_taps_and_feedback_match_this_compilers_internal_kernel() {
    // Three two-output voices into a feedback pair of delays with moving fractional taps: the shape of the
    // language's stereo example at a size that also builds at -O0. The internal channel kernel, with every delay a
    // ring as here, equals the language's compiler on such programs (CL10); the public module must equal it.
    let source = "processor Voice {\n    input freq: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    process {\n        let y = sin2pi(phase);\n        left = y * (1.0 - pan);\n        right = y * pan;\n        let advanced = phase + freq / sample_rate;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n    }\n}\n\nprocessor Wash {\n    param feedback: f32 = 0.6 from 0.0 to 0.9;\n    param time: f32 = 0.01 from 0.001 to 0.02;\n    state slow: f32 = 0.0;\n    voices v: Voice[3];\n    delay to_left: sample[1200];\n    delay to_right: sample[900];\n    output left: sample;\n    output right: sample;\n    process {\n        let (l, r) = v(freq: [220.0, 277.18, 329.63], pan: [0.1, 0.5, 0.9]);\n        let s = slow + 0.7 / sample_rate;\n        slow <- select(s >= 1.0, s - 1.0, s);\n        let echo_left = tap(to_left, time * sample_rate + slow * 300.0);\n        let echo_right = tap(to_right, time * sample_rate * 1.5);\n        left = 0.3 * l + echo_left;\n        right = 0.3 * r + echo_right;\n        to_left <- 0.3 * l + feedback * echo_right;\n        to_right <- echo_left * feedback;\n    }\n}\n";
    let program = musicalqlang::compile(source, Some("Wash")).unwrap();
    let plan = public::lower(&program).unwrap();
    assert_eq!(plan.dump(), Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap().dump());
    let frames = 30_000;
    let internal = artifact::build(&plan, Backend::Llvm, &directory("wash-internal"), 3).unwrap();
    let mut reference = unsafe { InternalInstance::load(&internal.dll, &plan, 48000.0).unwrap() };
    let (mut want_left, mut want_right) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    for (left, right) in want_left.chunks_mut(4096).zip(want_right.chunks_mut(4096)) { reference.process_channels(&[], &mut [left, right]).unwrap(); }
    assert!(want_left[20_000..].iter().any(|sample| *sample != 0.0) && bits(&want_left) != bits(&want_right));
    for opt in [0u8, 3] {
        let image = match public::build_with_options(&program, Backend::Llvm, &directory(&format!("wash-O{opt}")), opt, false, Storage::Ssa) {
            Ok(image) => image,
            Err(error) => { assert!(opt == 0 && error.contains("public module contains a helper call or stack probe"), "O{opt}: {error}"); continue; }
        };
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        let (mut left, mut right) = (sentinel(frames), sentinel(frames));
        for (l, r) in left.chunks_mut(777).zip(right.chunks_mut(777)) { assert_eq!(instance.process_channels(&[], &mut [l, r]), 0); }
        assert_eq!((bits(&left), bits(&right)), (bits(&want_left), bits(&want_right)), "O{opt}");
    }
}

#[test]
fn multichannel_and_explicit_mono_ssa_use_rings_while_legacy_mono_stays_fixed() {
    let (program, plan) = lower(ECHO);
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
    let native = public::build(&program, Backend::Native, &directory("native-rings"), 3).unwrap();
    assert_eq!(native.plan.dump(), plan.dump());
    refuse("native-compact", public::build_with_options(&program, Backend::Native, &out("native-compact"), 3, false, Storage::Compact), llvm_only);
    // CL13: llvm-lanes builds the module, rings included.
    public::build_with_options(&program, Backend::LlvmLanes(lanes::Options::ALL), &out("lanes"), 3, false, Storage::Ssa).unwrap();
    // The general LLVM layout constructor still requires SSA for rings.
    assert!(public::Layout::new(&program, &plan).unwrap_err().contains(ssa));
    let layout = public::Layout::new_ssa(&program, &plan).unwrap();
    layout.verify(&plan).unwrap();
    assert!(layout.exact_size());
    let fixed = Plan::lower(&program).unwrap();
    assert!(fixed.delays.is_empty() && fixed.state_initial.len() == 13, "the fixed lowering keeps both delays as shifting state words");
    assert!(public::Layout::new_ssa(&program, &fixed).unwrap_err().contains("differ in exact executable meaning"));
    assert!(layout.verify(&fixed).is_err());
    // The emitters under the wrapper take this channel Plan with its rings; CL15: the event emitter too.
    public::emit_lanes_with_options(&plan, &layout, lanes::Options::ALL, public::LlvmOptions::default()).unwrap();
    assert!(public::emit_llvm_with_events(&plan, &layout).unwrap().contains("define i32 @aud_process_channels_events("));
    let mono_source = "processor MonoEcho {\n    input x: sample;\n    delay d: sample[4];\n    output y: sample;\n    process {\n        y = x + tap(d, 3);\n        d <- x;\n    }\n}\n";
    let mono = musicalqlang::compile(mono_source, None).unwrap();
    assert!(!public::ring_state(&mono));
    let mono_plan = public::lower(&mono).unwrap();
    assert_eq!(mono_plan.dump(), Plan::lower(&mono).unwrap().dump());
    assert!(public::Layout::new_ssa(&mono, &mono_plan).unwrap_err().contains("public delay storage layout is unsupported"));
    let ssa_image = public::build_with_options(&mono, Backend::Llvm, &out("mono-ssa"), 3, false, Storage::Ssa).unwrap();
    assert_eq!(ssa_image.plan.dump(), public::lower_with_storage(&mono, Storage::Ssa).unwrap().dump());
    assert_eq!((ssa_image.layout.exact_size(), ssa_image.layout.header_words(), ssa_image.layout.state_bytes), (true, 5, mono.state_bytes() as u32));
    ssa_image.layout.verify_program(&mono, &ssa_image.plan).unwrap();
    let ssa_module = unsafe { Module::load(&ssa_image.dll).unwrap() };
    let mut ssa_instance = ssa_module.instance(48000.0, 16).unwrap();
    ssa_instance.check_identity(&mono, &ssa_image.dll).unwrap();
    let mut ssa_y = [0.0f32; 6];
    assert_eq!(ssa_instance.process(Some(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), &mut ssa_y), 0);
    assert_eq!(ssa_y, [1.0, 2.0, 3.0, 5.0, 7.0, 9.0]);
    let image = public::build(&mono, Backend::Llvm, &directory("mono-legacy-O3"), 3).unwrap();
    assert_eq!((image.layout.exact_size(), image.layout.header_words(), image.layout.fingerprint >> 20, image.layout.state_bytes), (false, 4, 8, 32));
    let module = unsafe { Module::load(&image.dll).unwrap() };
    let mut instance = module.instance(48000.0, 16).unwrap();
    let mut y = [0.0f32; 6];
    assert_eq!(instance.process(Some(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), &mut y), 0);
    assert_eq!(y, [1.0, 2.0, 3.0, 5.0, 7.0, 9.0]);
    // A multichannel Program without a delay keeps CL11's four-word header.
    let (plain, plain_plan) = lower("processor Wide {\n    input l: sample;\n    input r: sample;\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + r;\n        b = l - r;\n    }\n}\n");
    let plain_layout = public::Layout::new_ssa(&plain, &plain_plan).unwrap();
    assert_eq!((public::ring_state(&plain), plain_layout.exact_size(), plain_layout.header_words(), plain_layout.state_bytes), (false, false, 4, 16));
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_builds_a_stereo_echo_plugin_module() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("echo.aud"), ECHO).unwrap();
    let source = root.join("echo.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let (l, r) = (ramp(40, 0.5, 1.0), ramp(40, -1.0, 2.0));
    let (want_a, want_b) = echo(&l, &r, 0.5);
    // --delays does not apply to a public multichannel module: either spelling builds the same rings.
    for (name, extra) in [("default", vec![]), ("O0", vec!["--llvm-opt", "0"]), ("fixed-flag", vec!["--delays", "fixed"]), ("interned", vec!["--llvm-literals", "interned"]),
        ("recompute", vec!["--public-llvm-recompute-pointers", "on"])] {
        let directory = out(name);
        let mut arguments = vec!["build", source, "--abi", "public", "--public-storage", "ssa", "--out", &directory];
        arguments.extend(extra);
        let (ok, text) = audioc(&arguments);
        assert!(ok && text.contains("public aud v1 (six exports; no fallback)"), "{name}: {text}");
        let dll = Path::new(&directory).join("public-llvm.dll");
        let module = unsafe { Module::load(&dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&musicalqlang::compile(ECHO, None).unwrap(), &dll).unwrap();
        let (mut a, mut b) = (sentinel(40), sentinel(40));
        assert_eq!(instance.process_channels(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()]), 0);
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "{name}");
        assert_eq!(instance.state_bits()[4], 84, "{name}");
    }
    for (arguments, message) in [
        (vec!["build", source, "--abi", "public", "--out"], "public multichannel modules need SSA storage"),
        (vec!["build", source, "--abi", "public", "--backend", "native", "--public-storage", "compact", "--out"], "multichannel emission is implemented only by the llvm and llvm-lanes backends"),
    ] {
        let refused = out("refused");
        let mut arguments = arguments.clone();
        arguments.push(&refused);
        let (ok, text) = audioc(&arguments);
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
    }
    let (ok, help) = audioc(&["--help"]);
    assert!(ok && help.contains("rings inside the module's own state"), "{help}");
}
