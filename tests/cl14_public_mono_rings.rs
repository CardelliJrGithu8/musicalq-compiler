//! CL14 (Claude, 2026-11-12): delay lines in a public ONE-CHANNEL module. A one-channel Program whose delays the
//! fixed lowering refuses (a delay longer than the state bound, a computed or f32 tap distance) keeps them as ring
//! delays inside the instance's own state, in the language's layout, exactly as CL12 does for a multichannel
//! Program: five header words (the fifth holds the exact state size), the state slots, the parameters, one
//! write-index word per delay, then every delay's history. It has `aud_process` and, when asked, the event pair.
//! A one-channel Program the fixed lowering admits is what it was.
//!
//! Every module here is loaded and driven by the LANGUAGE's own host (`musicalqlang::host`), whose `check_identity`
//! compares header word 3 and the size word with what the language computes for the Program. Expectations are
//! tick-by-tick models written from the programs' own text, including the exact words the state must hold.
use musicalqcompiler::{artifact::{self, Backend}, host::Instance as InternalInstance, lanes, llvm_lanes,
    plan::{DelayPolicy, Plan}, public::{self, Storage}};
use musicalqlang::{host::{Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command};

const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x9fe5];
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL14"))
        .join("public-mono-rings").join(name)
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

/// The body of a public module: the `llvm` block or the `llvm-lanes` kernel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body { Llvm, Lanes }
const BODIES: [Body; 2] = [Body::Llvm, Body::Lanes];

fn try_build(program: &Program, name: &str, body: Body, opt: u8, events: bool) -> Result<public::Artifact, String> {
    let root = directory(&format!("{name}-{body:?}-O{opt}{}", if events { "-events" } else { "" }));
    match body {
        Body::Llvm => public::build_with_options(program, Backend::Llvm, &root, opt, events, Storage::Ssa),
        Body::Lanes => llvm_lanes::build_public(program, lanes::Options::ALL, &root, opt, events, public::LlvmOptions::default()),
    }
}

fn build(program: &Program, name: &str, body: Body, opt: u8, events: bool) -> public::Artifact {
    try_build(program, name, body, opt, events).unwrap_or_else(|error| panic!("{name} {body:?} O{opt} events={events}: {error}"))
}

/// One input, one output, a parameter, a state slot and a delay of 1500 samples, read 1200 ticks back. The fixed
/// lowering refuses it: 1500 shifting state words pass its 1024-word state bound. Its state is 1508 words:
/// 0-4 header, 5 `n`, 6 `mix`, 7 the write index, 8-1507 the history.
const SLAP: &str = "processor Slap {\n    input x: sample;\n    param mix: f32 = 0.5;\n    state n: f32 = 0.0;\n    delay d: sample[1500];\n    output y: sample;\n    process {\n        y = x + mix * tap(d, 1200) + n;\n        d <- x;\n        n <- n + 1.0;\n    }\n}\n";
const SLAP_BYTES: u32 = 20 + 4 * (1 + 1 + 1 + 1500);

/// SLAP tick by tick: a tick reads what the delay received 1200 ticks earlier, then stores its input at the write
/// index and moves the index on, wrapping at 1500.
struct Slap { n: f32, head: usize, history: Vec<f32> }
impl Slap {
    fn new() -> Self { Self { n: 0.0, head: 0, history: vec![0.0; 1500] } }
    fn tick(&mut self, x: f32, mix: f32) -> f32 {
        let y = x + mix * self.history[(self.head + 1500 - 1200) % 1500] + self.n;
        self.history[self.head] = x;
        self.head = (self.head + 1) % 1500;
        self.n += 1.0;
        y
    }
    /// The 1508 words the instance must hold.
    fn words(&self, image: &public::Artifact, capacity: u32, rate: f32, mix: f32) -> Vec<u32> {
        let mut words = vec![public::MAGIC, capacity, rate.to_bits(), image.layout.fingerprint, SLAP_BYTES, self.n.to_bits(), mix.to_bits(), self.head as u32];
        words.extend(bits(&self.history));
        words
    }
}

#[test]
fn a_long_delay_line_lives_in_the_state_the_language_lays_out() {
    let program = musicalqlang::compile(SLAP, None).unwrap();
    assert!(program.mono() && Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"), "the fixed lowering refuses it");
    assert!(public::ring_state(&program));
    let plan = public::lower(&program).unwrap();
    assert_eq!((plan.delays.len(), plan.state_initial.len(), plan.channels.is_none()), (1, 1, true));
    // The Plan is the one the internal ABI builds for this Program by default.
    assert_eq!(plan.dump(), Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap().dump());
    assert_eq!(program.state_bytes(), SLAP_BYTES as usize);
    let frames = 3100;
    let x = ramp(frames, 0.25, 1.0);
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "slap", body, opt, false);
        assert_eq!((image.layout.state_bytes, image.layout.fingerprint >> 20, image.layout.header_words(), image.layout.parameter_offset), (SLAP_BYTES, public::EXACT_SIZE_TAG, 5, 24));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let requirements = module.requirements();
        assert_eq!((requirements.state_bytes, requirements.input_count, requirements.output_count, requirements.parameter_count), (SLAP_BYTES, 1, 1, 1));
        assert!(module.event_requirements().is_none(), "six exports");
        for mode in MODES { for chunks in [&[4096usize][..], &[1], &[7, 1, 16, 3, 500]] {
            let context = format!("slap {body:?} O{opt} {mode:#x} {chunks:?}");
            let mut instance = module.instance(48000.0, 4096).unwrap();
            // The language computes this header word 3 and this size word for the Program.
            instance.check_identity(&program, &image.dll).unwrap();
            let mut model = Slap::new();
            assert_eq!(instance.state_bits(), &model.words(&image, 4096, 48000.0, 0.5)[..], "{context}: prepared state");
            let (mut y, mut want) = (sentinel(frames), Vec::with_capacity(frames));
            let (mut at, mut turn) = (0, 0);
            while at < frames {
                let count = chunks[turn % chunks.len()].min(frames - at);
                let guard = CallerMode::install(mode);
                let status = instance.process(Some(&x[at..at + count]), &mut y[at..at + count]);
                let restored = mxcsr();
                drop(guard);
                assert_eq!((status, restored), (0, mode), "{context}: status and the caller's MXCSR at frame {at}");
                for sample in &x[at..at + count] { want.push(model.tick(*sample, 0.5)); }
                at += count; turn += 1;
                assert_eq!(instance.state_bits(), &model.words(&image, 4096, 48000.0, 0.5)[..], "{context}: every state word after {at} frames");
            }
            assert_eq!(bits(&y), bits(&want), "{context}");
            assert!(want[1200..].iter().zip(&x[1200..]).any(|(y, x)| y != x), "the echo is heard");
        }}
    }}
    // What the build recorded.
    let root = directory("slap-Llvm-O3");
    let metadata = fs::read_to_string(root.join("public-llvm.metadata.json")).unwrap();
    assert!(metadata.contains("\"delay_storage\":\"rings-in-state\"") && metadata.contains("\"delay_count\":1") && metadata.contains("\"ring_words\":1501")
        && metadata.contains("\"header_words\":5") && metadata.contains(&format!("\"public_state_bytes\":{SLAP_BYTES}")) && metadata.contains("\"abi\":\"aud-v1-six-exports\"")
        && !metadata.contains("process_export"), "{metadata}");
    let ir = fs::read_to_string(root.join("public-llvm.ll")).unwrap();
    assert!(ir.contains("sizecheck:") && ir.matches("ringzero:").count() == 2 && ir.contains("define i32 @aud_process(") && !ir.contains("aud_process_channels")
        && ir.contains("getelementptr i8, ptr %parameters, i64 4\n  %tap_head"), "size check, two zeroing loops, the ring after the one parameter");
    let disassembly = fs::read_to_string(root.join("public-llvm.disassembly.txt")).unwrap();
    assert!(!disassembly.lines().any(|line| line.split_whitespace().any(|word| word == "call")), "the zeroing loops stayed loops");
    let lanes_metadata = fs::read_to_string(directory("slap-Lanes-O3").join("public-llvm-lanes.metadata.json")).unwrap();
    assert!(lanes_metadata.contains("\"backend\":\"llvm-lanes\"") && lanes_metadata.contains("\"delay_storage\":\"rings-in-state\""), "{lanes_metadata}");
}

#[test]
fn reset_preparation_parameters_and_in_place_processing() {
    let program = musicalqlang::compile(SLAP, None).unwrap();
    let frames = 1700;
    let x = ramp(frames, 0.5, -3.0);
    for body in BODIES { for opt in [0u8, 3] {
        let context = format!("{body:?} O{opt}");
        let image = build(&program, "slap-reset", body, opt, false);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 64).unwrap();
        // In place: the one buffer is the input and the output.
        let mut model = Slap::new();
        let mut buffer = x.clone();
        for block in buffer.chunks_mut(64) { assert_eq!(instance.process_in_place(block), 0); }
        let want: Vec<f32> = x.iter().map(|sample| model.tick(*sample, 0.5)).collect();
        assert_eq!(bits(&buffer), bits(&want), "{context}: in place");
        assert_eq!(instance.state_bits(), &model.words(&image, 64, 48000.0, 0.5)[..], "{context}: after the in-place run");
        // The one parameter is word 6, between the state slot and the write index.
        assert_eq!((instance.set_param(0, 2.0), instance.set_param(1, 2.0)), (0, 2), "{context}: one parameter");
        assert_eq!(instance.state_bits(), &model.words(&image, 64, 48000.0, 2.0)[..], "{context}: the parameter's word and nothing else");
        // Reset: the state slot, the write index and the whole history go back to zero; the parameter stays.
        assert_eq!(instance.reset(), 0);
        let mut model = Slap::new();
        assert_eq!(instance.state_bits(), &model.words(&image, 64, 48000.0, 2.0)[..], "{context}: reset");
        let mut y = sentinel(frames);
        for (input, output) in x.chunks(64).zip(y.chunks_mut(64)) { assert_eq!(instance.process(Some(input), output), 0); }
        let want: Vec<f32> = x.iter().map(|sample| model.tick(*sample, 2.0)).collect();
        assert_eq!(bits(&y), bits(&want), "{context}: after reset the echo starts from silence, with the parameter kept");
        // Preparing again clears everything, the parameter included, and records the new rate and capacity.
        assert_eq!(instance.prepare(44100.0, 32), 0);
        assert_eq!(instance.state_bits(), &Slap::new().words(&image, 32, 44100.0, 0.5)[..], "{context}: prepared again");
    }}
    // The wrapper option that recomputes the copy-out pointers addresses the same words, with and without events.
    for events in [false, true] {
        let options = public::LlvmOptions { recompute_copy_pointers: true, ..public::LlvmOptions::default() };
        let image = public::build_with_llvm_options(&program, Backend::Llvm, &directory(&format!("slap-recompute-{events}")), 3, events, Storage::Ssa, options).unwrap();
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        let mut model = Slap::new();
        let mut y = sentinel(frames);
        let status = if events { instance.process_events(Some(&x), &mut y, &[]) } else { instance.process(Some(&x), &mut y) };
        let want: Vec<f32> = x.iter().map(|sample| model.tick(*sample, 0.5)).collect();
        assert_eq!((status, bits(&y)), (0, bits(&want)), "recomputed pointers, events={events}");
        assert_eq!(instance.state_bits(), &model.words(&image, 4096, 48000.0, 0.5)[..], "recomputed pointers, events={events}");
    }
}

#[test]
fn computed_and_fractional_tap_distances_follow_the_language() {
    // The input carries the first tap's distance as a sample. Delay `d` receives the tick number, so a tap of
    // distance k at tick t reads t - k, or 0.0 before the delay has that much history. Delay `e` receives the
    // negated tick number and is read at its full length. The three reads are small whole numbers, packed into the
    // one output by exact scalings. The fixed lowering refuses the f32 distance and the computed i32 one.
    let source = "processor Var {\n    input x: sample;\n    state n: f32 = 0.0;\n    state count: i32 = 0;\n    delay d: sample[8];\n    delay e: sample[4];\n    output y: sample;\n    process {\n        y = tap(d, x) + 32.0 * tap(d, select(count > 5, 3, count)) + 1024.0 * (tap(e, 4) + n);\n        d <- n;\n        e <- 0.0 - n;\n        n <- n + 1.0;\n        count <- count + 1;\n    }\n}\n";
    let program = musicalqlang::compile(source, None).unwrap();
    assert!(Plan::lower(&program).is_err() && public::ring_state(&program));
    let plan = public::lower(&program).unwrap();
    assert_eq!(plan.delays.iter().map(|delay| (delay.capacity, delay.write.is_some())).collect::<Vec<_>>(), [(8, true), (4, true)]);
    // Distances: below 1 gives 1; 2.5 rounds to 2 and 3.5 to 4 (ties to even); above the capacity gives 8; a NaN
    // and a negative give 1.
    let distances = [1.0f32, 0.4, 2.5, 3.5, 100.0, f32::NAN, -3.0, 8.0, 7.49, 7.5, 1.5, 6.0, 2.0, 0.0, 5.0, 4.5, 8.4, 3.0, 1.0, 8.0];
    let rounded = [1usize, 1, 2, 4, 8, 1, 1, 8, 7, 8, 2, 6, 2, 1, 5, 4, 8, 3, 1, 8];
    let read = |t: usize, k: usize| if t >= k { (t - k) as f32 } else { 0.0 };
    let want: Vec<f32> = (0..distances.len()).map(|t| {
        let first = read(t, rounded[t]);
        // The i32 distance is the tick count until it passes 5, then 3; a count of 0 clamps to 1.
        let second = read(t, if t > 5 { 3 } else { t.max(1) });
        // e's value four ticks back plus the tick number: t before tick 4, then -(t - 4) + t = 4.
        let third = if t < 4 { 0.0 + t as f32 } else { (0.0 - (t - 4) as f32) + t as f32 };
        first + 32.0 * second + 1024.0 * third
    }).collect();
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "var", body, opt, false);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        for chunks in [&[4096usize][..], &[1], &[3, 5]] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &image.dll).unwrap();
            let mut y = sentinel(20);
            let (mut at, mut turn) = (0, 0);
            while at < 20 {
                let count = chunks[turn % chunks.len()].min(20 - at);
                assert_eq!(instance.process(Some(&distances[at..at + count]), &mut y[at..at + count]), 0);
                at += count; turn += 1;
            }
            assert_eq!(bits(&y), bits(&want), "{body:?} O{opt} {chunks:?}");
            // Words 5 n, 6 count, 7 and 8 the write indexes, 9-16 d's history, 17-20 e's: after 20 ticks d holds
            // ticks 16-19 in positions 0-3 and ticks 12-15 in positions 4-7, and e holds minus ticks 16-19.
            let state = instance.state_bits();
            assert_eq!((state.len(), state[4], state[5], state[6], state[7], state[8]), (21, 84, 20.0f32.to_bits(), 20, 20 % 8, 20 % 4), "{body:?} O{opt}: size, slots, write indexes");
            assert_eq!(&state[9..17], &bits(&[16.0, 17.0, 18.0, 19.0, 12.0, 13.0, 14.0, 15.0])[..], "{body:?} O{opt}: d's history");
            assert_eq!(&state[17..21], &bits(&[-16.0, -17.0, -18.0, -19.0])[..], "{body:?} O{opt}: e's history");
        }
    }}
}

/// No input, two parameters, a state slot and a delay of 2048 samples read at its full length, fed back. Its state
/// is 2057 words: 0-4 header, 5 `n`, 6 `fb`, 7 `gain`, 8 the write index, 9-2056 the history.
const GEN: &str = "processor Gen {\n    param fb: f32 = 0.5;\n    param gain: f32 = 1.0;\n    state n: f32 = 0.0;\n    delay d: sample[2048];\n    output y: sample;\n    process {\n        let wet = tap(d, 2048);\n        let v = n + fb * wet;\n        y = gain * v;\n        d <- v;\n        n <- n + 1.0;\n    }\n}\n";
const GEN_BYTES: u32 = 20 + 4 * (1 + 2 + 1 + 2048);

/// GEN tick by tick. A tap at the full length reads the word the write index is about to replace.
struct Gen { n: f32, fb: f32, gain: f32, head: usize, history: Vec<f32> }
impl Gen {
    fn new() -> Self { Self { n: 0.0, fb: 0.5, gain: 1.0, head: 0, history: vec![0.0; 2048] } }
    fn set(&mut self, index: u32, value: f32) { if index == 0 { self.fb = value } else { self.gain = value } }
    fn tick(&mut self) -> f32 {
        let v = self.n + self.fb * self.history[self.head];
        self.history[self.head] = v;
        self.head = (self.head + 1) % 2048;
        self.n += 1.0;
        self.gain * v
    }
    fn words(&self, image: &public::Artifact, capacity: u32) -> Vec<u32> {
        let mut words = vec![public::MAGIC, capacity, 48000.0f32.to_bits(), image.layout.fingerprint, GEN_BYTES, self.n.to_bits(), self.fb.to_bits(), self.gain.to_bits(), self.head as u32];
        words.extend(bits(&self.history));
        words
    }
}

#[test]
fn the_event_pair_changes_parameters_at_their_frames_with_the_rings_in_the_state() {
    let program = musicalqlang::compile(GEN, None).unwrap();
    assert!(Plan::lower(&program).is_err() && public::ring_state(&program) && program.state_bytes() == GEN_BYTES as usize);
    let event = |offset: u32, index: u32, value: f32| Event { offset, index, value };
    // Three blocks, 6000 frames. Events at a block's first frame and its last, two parameters on one frame, one
    // parameter twice on one frame (the later value holds), a block with no event.
    let blocks: [(usize, Vec<Event>); 3] = [
        (1000, vec![event(0, 0, 0.25), event(10, 1, 2.0), event(10, 0, 0.75), event(999, 1, 0.5)]),
        (4096, vec![event(2000, 0, 0.5), event(2000, 1, -1.0), event(3500, 1, 3.0), event(3500, 1, 1.0), event(4095, 0, 0.25)]),
        (904, vec![]),
    ];
    for body in BODIES { for opt in [0u8, 3] {
        let context = format!("gen {body:?} O{opt}");
        let image = build(&program, "gen", body, opt, true);
        assert_eq!((image.layout.state_bytes, image.layout.header_words(), image.layout.parameter_offset), (GEN_BYTES, 5, 24));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        assert_eq!(module.event_requirements().map(|events| (events.event_size, events.capacity)), Some((12, 4096)), "{context}: eight exports");
        let mut direct = module.instance(48000.0, 4096).unwrap();
        let mut split = module.instance(48000.0, 4096).unwrap();
        direct.check_identity(&program, &image.dll).unwrap();
        let mut model = Gen::new();
        for (frames, events) in &blocks {
            let (mut y, mut z) = (sentinel(*frames), sentinel(*frames));
            assert_eq!(direct.process_events(None, &mut y, events), 0, "{context}");
            // The same block by the host's splitting: set_param and aud_process between the events.
            assert_eq!(split.process_events_by_splitting(None, &mut z, events), 0, "{context}");
            let want: Vec<f32> = (0..*frames).map(|frame| {
                for event in events.iter().filter(|event| event.offset as usize == frame) { model.set(event.index, event.value); }
                model.tick()
            }).collect();
            assert_eq!(bits(&y), bits(&want), "{context}: aud_process_events, a block of {frames}");
            assert_eq!(bits(&z), bits(&want), "{context}: split by the host, a block of {frames}");
            assert_eq!(direct.state_bits(), &model.words(&image, 4096)[..], "{context}: every state word after the block of {frames}");
            assert_eq!(split.state_bits(), direct.state_bits(), "{context}: both ways leave one state");
        }
        assert!(model.history.iter().any(|value| *value != 0.0) && model.n == 6000.0);
        // A refused event list changes nothing: an offset at the block's length, a parameter that does not exist,
        // offsets out of order, and events with no frames.
        let before = direct.state_bits().to_vec();
        for (frames, events) in [(64usize, vec![event(64, 0, 9.0)]), (64, vec![event(3, 2, 9.0)]), (64, vec![event(5, 0, 9.0), event(3, 1, 9.0)]), (0, vec![event(0, 0, 9.0)])] {
            let mut y = sentinel(frames);
            assert_eq!(direct.process_events(None, &mut y, &events), 4, "{context}: {events:?}");
            assert_eq!((bits(&y), direct.state_bits()), (bits(&sentinel(frames)), &before[..]), "{context}: {events:?} wrote nothing");
        }
    }}
    // With an input, in place: one buffer, and the parameter changes at frame 1300 of 1700.
    let program = musicalqlang::compile(SLAP, None).unwrap();
    let x = ramp(1700, 0.5, -3.0);
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "slap", body, opt, true);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        let mut buffer = x.clone();
        assert_eq!(instance.process_events_in_place(&mut buffer, &[event(1300, 0, 2.0)]), 0);
        let mut model = Slap::new();
        let want: Vec<f32> = x.iter().enumerate().map(|(frame, sample)| model.tick(*sample, if frame < 1300 { 0.5 } else { 2.0 })).collect();
        assert_eq!(bits(&buffer), bits(&want), "slap {body:?} O{opt}: events in place");
        assert_eq!(instance.state_bits(), &model.words(&image, 4096, 48000.0, 2.0)[..], "slap {body:?} O{opt}: the event's value is in the parameter word");
    }}
}

#[test]
fn the_size_word_the_state_extent_and_the_buffers_are_enforced() {
    let program = musicalqlang::compile(SLAP, None).unwrap();
    for opt in [0u8, 3] {
        let image = build(&program, "slap-refusals", Body::Llvm, opt, true);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let exports = unsafe { module.exports() };
        let (process, process_events) = (exports.process, exports.process_events.unwrap());
        let mut instance = module.instance(48000.0, 64).unwrap();
        let state = instance.raw_state();
        let x = ramp(8, 1.0, 1.0);
        let mut y = sentinel(8);
        let before = instance.state_bits().to_vec();
        // Status 1: a state whose size word is not this module's size, for every export that takes a state.
        for wrong in [0u32, SLAP_BYTES - 4, SLAP_BYTES + 4, SLAP_BYTES + (1 << 20)] {
            let mut copy = before.clone();
            copy[4] = wrong;
            let frozen = copy.clone();
            assert_eq!(unsafe { process(copy.as_mut_ptr(), x.as_ptr(), y.as_mut_ptr(), 8) }, 1, "O{opt}: size word {wrong}");
            assert_eq!(unsafe { process_events(copy.as_mut_ptr(), x.as_ptr(), y.as_mut_ptr(), 8, std::ptr::null(), 0) }, 1, "O{opt}: events, size word {wrong}");
            assert_eq!(unsafe { (exports.reset)(copy.as_mut_ptr()) }, 1, "O{opt}: reset, size word {wrong}");
            assert_eq!(unsafe { (exports.set_param)(copy.as_mut_ptr(), 0, 1.0) }, 1, "O{opt}: set_param, size word {wrong}");
            assert_eq!(unsafe { (exports.release)(copy.as_mut_ptr()) }, 1, "O{opt}: release, size word {wrong}");
            assert_eq!(copy, frozen, "O{opt}: nothing written");
        }
        // Status 3: a buffer inside the ring. The state is 1508 words; its ring words are 7 to 1507.
        for (what, pointer) in [
            ("on the first history word", unsafe { state.add(8).cast::<f32>() }),
            ("on the last ring word", unsafe { state.add(1507).cast::<f32>() }),
            ("ending on the first header word", state.cast::<f32>().wrapping_sub(7)),
        ] {
            assert_eq!(unsafe { process(state, x.as_ptr(), pointer, 8) }, 3, "O{opt}: an output {what}");
            assert_eq!(unsafe { process(state, pointer.cast_const(), y.as_mut_ptr(), 8) }, 3, "O{opt}: an input {what}");
            assert_eq!(unsafe { process_events(state, x.as_ptr(), pointer, 8, std::ptr::null(), 0) }, 3, "O{opt}: events, an output {what}");
        }
        // Status 3: an input and an output that overlap without being one buffer. Status 2: more frames than
        // prepared. Status 1: no state. Status 0: no frames, whatever the buffers.
        let mut both = ramp(9, 1.0, 1.0);
        assert_eq!(unsafe { process(state, both.as_ptr(), both.as_mut_ptr().add(1), 8) }, 3, "O{opt}: overlapping buffers");
        assert_eq!(unsafe { process(state, x.as_ptr(), y.as_mut_ptr(), 65) }, 2, "O{opt}: 65 frames of 64");
        assert_eq!(unsafe { process(std::ptr::null_mut(), x.as_ptr(), y.as_mut_ptr(), 8) }, 1, "O{opt}: no state");
        assert_eq!(unsafe { process(state, std::ptr::null(), std::ptr::null_mut(), 0) }, 0, "O{opt}: no frames");
        assert_eq!((instance.state_bits(), bits(&y), bits(&both)), (&before[..], bits(&sentinel(8)), bits(&ramp(9, 1.0, 1.0))), "O{opt}: refused calls changed nothing");
        // Preparation needs the whole state.
        let mut small = vec![0x5a5a_5a5au32; 1508];
        for bytes in [0u32, 20, SLAP_BYTES - 4, SLAP_BYTES - 1] {
            assert_eq!(unsafe { (exports.prepare)(small.as_mut_ptr(), bytes, 48000.0, 64) }, 1, "O{opt}: prepare with {bytes} bytes");
        }
        assert_eq!(small, vec![0x5a5a_5a5au32; 1508], "O{opt}: a refused preparation wrote nothing");
        assert_eq!(unsafe { (exports.prepare)(small.as_mut_ptr(), SLAP_BYTES, 48000.0, 64) }, 0);
        assert_eq!(small, before, "O{opt}: an accepted preparation writes exactly the prepared state");
        // The accepted calls, for contrast: separate buffers, then one buffer for both.
        let mut model = Slap::new();
        assert_eq!(unsafe { process(state, x.as_ptr(), y.as_mut_ptr(), 8) }, 0);
        let want: Vec<f32> = x.iter().map(|sample| model.tick(*sample, 0.5)).collect();
        assert_eq!(bits(&y), bits(&want), "O{opt}");
        assert_eq!(unsafe { process(state, both.as_ptr(), both.as_mut_ptr(), 9) }, 0);
        for sample in ramp(9, 1.0, 1.0) { model.tick(sample, 0.5); }
        assert_eq!(instance.state_bits(), &model.words(&image, 64, 48000.0, 0.5)[..], "O{opt}");
    }
}

#[test]
fn one_route_builds_it_and_a_program_the_fixed_lowering_admits_is_what_it_was() {
    let program = musicalqlang::compile(SLAP, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let refuse = |name: &str, built: Result<public::Artifact, String>, message: &str| {
        let error = built.err().unwrap_or_else(|| panic!("{name} built"));
        assert!(error.contains(message), "{name}: {error}");
    };
    let ssa = "needs SSA storage (--backend llvm or llvm-lanes with --public-storage ssa)";
    let llvm_only = "ring delay emission is implemented only by the llvm and llvm-lanes backends (--abi internal, or --abi public with --public-storage ssa)";
    let out = |name: &str| directory(&format!("refused-{name}"));
    refuse("legacy", public::build(&program, Backend::Llvm, &out("legacy"), 3), ssa);
    refuse("legacy-events", public::build_with_events(&program, Backend::Llvm, &out("legacy-events"), 3), ssa);
    refuse("native", public::build(&program, Backend::Native, &out("native"), 3), llvm_only);
    refuse("native-events", public::build_with_events(&program, Backend::Native, &out("native-events"), 3), llvm_only);
    refuse("compact", public::build_with_options(&program, Backend::Native, &out("compact"), 3, false, Storage::Compact), llvm_only);
    refuse("lanes-legacy", public::build(&program, Backend::LlvmLanes(lanes::Options::ALL), &out("lanes-legacy"), 3), "public llvm-lanes requires --public-storage ssa");
    // The layout itself: only SSA storage, and only for the Plan with the delay a ring.
    assert!(public::Layout::new(&program, &plan).unwrap_err().contains(ssa));
    assert!(public::Layout::new_compact(&program, &plan).unwrap_err().contains(ssa));
    let layout = public::Layout::new_ssa(&program, &plan).unwrap();
    layout.verify(&plan).unwrap();
    layout.verify_program(&program, &plan).unwrap();
    assert!(layout.exact_size() && layout.header_words() == 5);
    // The emitters: the SSA layout's bodies and wrappers build; the six-export wrapper has aud_process only.
    let six = public::emit_llvm_with_options(&plan, &layout, public::LlvmOptions::default()).unwrap();
    assert!(six.contains("define i32 @aud_process(") && !six.contains("aud_process_events"));
    let eight = public::emit_llvm_with_events(&plan, &layout).unwrap();
    assert!(eight.contains("define i32 @aud_process_events(") && eight.starts_with(&six), "the event pair is added after the six exports");
    public::emit_lanes_with_options(&plan, &layout, lanes::Options::ALL, public::LlvmOptions::default()).unwrap();

    let short_source = "processor MonoEcho {\n    input x: sample;\n    param mix: f32 = 1.0;\n    delay d: sample[4];\n    output y: sample;\n    process {\n        y = x + mix * tap(d, 3);\n        d <- x;\n    }\n}\n";
    let short = musicalqlang::compile(short_source, None).unwrap();
    assert!(!public::ring_state(&short));
    let short_plan = public::lower(&short).unwrap();
    assert_eq!(short_plan.dump(), Plan::lower(&short).unwrap().dump());
    assert!(short_plan.delays.is_empty() && short_plan.state_initial.len() == 4, "the delay is four shifting state words");
    let short_rings = Plan::lower_with_delays(&short, DelayPolicy::RingAlways).unwrap();
    assert_eq!(public::lower_with_storage(&short, Storage::Ssa).unwrap().dump(), short_rings.dump());
    assert!(public::Layout::new_ssa(&short, &short_plan).unwrap_err().contains("public delay storage layout is unsupported"));
    assert!(public::Layout::new(&short, &short_rings).unwrap_err().contains("differ in exact executable meaning"));
    let short_layout = public::Layout::new_ssa(&short, &short_rings).unwrap();
    assert_eq!((short_layout.header_words(), short_layout.state_bytes), (5, short.state_bytes() as u32));
    short_layout.verify_program(&short, &short_rings).unwrap();
    let x = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    for (events, backend) in [(false, Backend::Llvm), (true, Backend::Llvm), (false, Backend::Native), (true, Backend::Native)] {
        let root = directory(&format!("short-{}-{events}", backend.name()));
        let image = if events { public::build_with_events(&short, backend, &root, 3) } else { public::build(&short, backend, &root, 3) }.unwrap();
        // 4 header words, 4 delay words and the parameter: 9 words, with the count in the size field.
        assert_eq!((image.layout.exact_size(), image.layout.header_words(), image.layout.fingerprint >> 20, image.layout.state_bytes, image.layout.parameter_offset), (false, 4, 9, 36, 32));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 16).unwrap();
        let mut y = [0.0f32; 8];
        if events {
            // mix becomes 10 at frame 5: the event pair's copies still address the state after four header words.
            assert_eq!(instance.process_events(Some(&x), &mut y, &[Event { offset: 5, index: 0, value: 10.0 }]), 0);
            assert_eq!(y, [1.0, 2.0, 3.0, 5.0, 7.0, 36.0, 47.0, 58.0], "{} events", backend.name());
        } else {
            assert_eq!(instance.process(Some(&x), &mut y), 0);
            assert_eq!(y, [1.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0, 13.0], "{}", backend.name());
        }
        // Words 4-7 are the delay as shifting state, newest first; word 8 is the parameter.
        assert_eq!(&instance.state_bits()[4..8], &bits(&[8.0, 7.0, 6.0, 5.0])[..], "{} events={events}", backend.name());
    }
}

/// Four voices into one delay line with a moving fractional tap, fed back: a one-channel synth with an echo.
const WASH: &str = "processor Voice {\n    input freq: f32;\n    state phase: f32 = 0.0;\n    output y: sample;\n    process {\n        y = sin2pi(phase);\n        let advanced = phase + freq / sample_rate;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n    }\n}\n\nprocessor Wash {\n    param feedback: f32 = 0.6 from 0.0 to 0.9;\n    param time: f32 = 0.01 from 0.001 to 0.02;\n    state slow: f32 = 0.0;\n    voices v: Voice[4];\n    delay line: sample[1200];\n    output y: sample;\n    process {\n        let dry = v(freq: [220.0, 277.18, 329.63, 440.0]);\n        let s = slow + 0.7 / sample_rate;\n        slow <- select(s >= 1.0, s - 1.0, s);\n        let wet = tap(line, time * sample_rate + slow * 300.0);\n        y = 0.3 * dry + wet;\n        line <- 0.3 * dry + feedback * wet;\n    }\n}\n";

#[test]
fn voices_with_a_moving_echo_pack_and_both_bodies_equal_the_internal_kernel() {
    let program = musicalqlang::compile(WASH, Some("Wash")).unwrap();
    assert!(program.mono() && Plan::lower(&program).is_err() && public::ring_state(&program));
    let plan = public::lower(&program).unwrap();
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.dump().contains("4 voices in 1 vector(s) of 4"), "{}", lane.dump());
    // The reference: this compiler's internal llvm kernel of the same Plan, which equals the language's own
    // compiler on such programs (CL07).
    let frames = 30_000;
    let internal = artifact::build(&plan, Backend::Llvm, &directory("wash-internal"), 3).unwrap();
    let mut reference = unsafe { InternalInstance::load(&internal.dll, &plan, 48000.0).unwrap() };
    let mut want = vec![0.0f32; frames];
    for block in want.chunks_mut(4096) { reference.process(&[], block).unwrap(); }
    assert!(want[20_000..].iter().any(|sample| *sample != 0.0));
    let mut states: Vec<(String, Vec<u32>)> = Vec::new();
    for body in BODIES { for opt in [0u8, 3] {
        let image = match try_build(&program, "wash", body, opt, false) {
            Ok(image) => image,
            // The llvm body at -O0 keeps every value on the stack and may pass one page; lanes has its ladder.
            Err(error) => { assert!(body == Body::Llvm && opt == 0 && error.contains("public module contains a helper call or stack probe"), "{body:?} O{opt}: {error}"); continue; }
        };
        if body == Body::Lanes && opt == 3 { assert!(fs::read_to_string(image.dll.with_extension("ll")).unwrap().contains("<4 x float>"), "a packed body"); }
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &image.dll).unwrap();
        let mut y = sentinel(frames);
        for block in y.chunks_mut(777) { assert_eq!(instance.process(None, block), 0); }
        assert_eq!(bits(&y), bits(&want), "{body:?} O{opt}");
        states.push((format!("{body:?} O{opt}"), instance.state_bits().to_vec()));
    }}
    assert!(states.len() >= 3);
    // Header, voice phases, parameters, write index and the whole history: one state, whatever the body.
    for (name, state) in &states[1..] { assert_eq!(state, &states[0].1, "{name} and {}", states[0].0); }
    assert_eq!((states[0].1.len(), states[0].1[4]), (program.state_bytes() / 4, program.state_bytes() as u32));

    // The event pair around both bodies: the echo time moves at frame 1000 and the feedback at frame 2500 of a
    // 4096-frame block; the lanes module, the llvm module and the host's splitting give one result and one state.
    let events = [Event { offset: 1000, index: 1, value: 0.004 }, Event { offset: 2500, index: 0, value: 0.2 }];
    let mut results: Vec<(String, Vec<u32>, Vec<u32>)> = Vec::new();
    for body in BODIES {
        let image = build(&program, "wash", body, 3, true);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        for split in [false, true] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            let mut y = sentinel(3 * 4096);
            for (number, block) in y.chunks_mut(4096).enumerate() {
                let list: &[Event] = if number == 1 { &events } else { &[] };
                let status = if split { instance.process_events_by_splitting(None, block, list) } else { instance.process_events(None, block, list) };
                assert_eq!(status, 0, "{body:?} split={split}");
            }
            results.push((format!("{body:?} split={split}"), bits(&y), instance.state_bits().to_vec()));
        }
    }
    for (name, samples, state) in &results[1..] {
        assert_eq!(samples, &results[0].1, "{name} and {}: samples", results[0].0);
        assert_eq!(state, &results[0].2, "{name} and {}: state", results[0].0);
    }
    // The events are heard: the first block equals the run without events, the last does not.
    assert_eq!(&results[0].1[..4096], &bits(&want[..4096])[..]);
    assert_ne!(&results[0].1[8192..], &bits(&want[8192..3 * 4096])[..]);
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_builds_a_one_channel_plugin_module_with_a_long_delay() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("slap.aud"), SLAP).unwrap();
    let source = root.join("slap.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let program = musicalqlang::compile(SLAP, None).unwrap();
    let x = ramp(1700, 0.25, 1.0);
    let mut model = Slap::new();
    let want: Vec<f32> = x.iter().map(|sample| model.tick(*sample, 0.5)).collect();
    for (name, arguments, file, says, events) in [
        ("llvm", &["--backend", "llvm"][..], "public-llvm.dll", "via llvm public aud v1 (six exports; no fallback)", false),
        ("llvm-events", &["--backend", "llvm", "--public-events", "on"], "public-llvm.dll", "via llvm public aud v1 (eight exports; no fallback)", true),
        ("lanes", &["--backend", "llvm-lanes"], "public-llvm-lanes.dll", "via llvm-lanes public aud v1 (six exports;", false),
        ("lanes-events", &["--backend", "llvm-lanes", "--public-events", "on"], "public-llvm-lanes.dll", "via llvm-lanes public aud v1 (eight exports;", true),
    ] {
        let directory = out(name);
        let mut all = vec!["build", source, "--abi", "public", "--public-storage", "ssa", "--out", &directory];
        all.extend(arguments);
        let (ok, text) = audioc(&all);
        assert!(ok && text.contains(says), "{name}: {text}");
        let dll = Path::new(&directory).join(file);
        let module = unsafe { Module::load(&dll).unwrap() };
        assert_eq!(module.event_requirements().is_some(), events, "{name}");
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &dll).unwrap();
        let mut y = sentinel(1700);
        assert_eq!(instance.process(Some(&x), &mut y), 0);
        assert_eq!(bits(&y), bits(&want), "{name}");
        let metadata = fs::read_to_string(dll.with_extension("metadata.json")).unwrap();
        assert!(metadata.contains("\"delay_storage\":\"rings-in-state\"") && metadata.contains(&format!("\"event_extension\":{events}")), "{name}: {metadata}");
    }
    // Without SSA storage the refusal names the route.
    let (ok, text) = audioc(&["build", source, "--abi", "public", "--out", &out("default")]);
    assert!(!ok && text.contains("needs SSA storage (--backend llvm or llvm-lanes with --public-storage ssa)"), "{text}");
    let (ok, text) = audioc(&["build", source, "--abi", "public", "--backend", "native", "--out", &out("native")]);
    assert!(!ok && text.contains("ring delay emission is implemented only by the llvm and llvm-lanes backends"), "{text}");
    let (ok, text) = audioc(&["--help"]);
    assert!(ok && text.contains("(CL14)"), "{text}");
}
