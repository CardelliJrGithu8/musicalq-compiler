//! CL15 (Claude, 2026-11-12): the event pair of a public MULTICHANNEL module, `aud_query_events` and
//! `aud_process_channels_events` (the language's ABI, `docs/abi.md` CH001), around the `llvm` channel block or the
//! `llvm-lanes` kernel.
//!
//! Every module here is loaded and driven by the LANGUAGE's own host (`musicalqlang::host`). Expectations are
//! tick-by-tick models written from the programs' own text, including every word the state must hold, and the
//! host's own splitting of a block at its events (`aud_set_param` and `aud_process_channels` between them), which
//! the ABI defines an event list to equal.
use musicalqcompiler::{artifact::Backend, lanes, llvm_lanes, public::{self, Storage}};
use musicalqlang::{host::{Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command};

const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x9fe5];
const SENTINEL: u32 = 0x7fc0_1545;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL15"))
        .join("channel-events").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn ramp(frames: usize, scale: f32, offset: f32) -> Vec<f32> { (0..frames).map(|frame| frame as f32 * scale + offset).collect() }
fn sentinel(frames: usize) -> Vec<f32> { vec![f32::from_bits(SENTINEL); frames] }
fn event(offset: u32, index: u32, value: f32) -> Event { Event { offset, index, value } }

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

/// Two inputs, two outputs, two parameters, a state slot and two delays. Its state is 22 words:
/// 0-4 header, 5 `n`, 6 `mix`, 7 `lift`, 8 and 9 the write indexes of `dl` and `dr`, 10-14 `dl`'s history, 15-21 `dr`'s.
const ECHO: &str = "processor Echo {\n    input l: sample;\n    input r: sample;\n    param mix: f32 = 0.5;\n    param lift: f32 = 0.0;\n    state n: f32 = 0.0;\n    delay dl: sample[5];\n    delay dr: sample[7];\n    output a: sample;\n    output b: sample;\n    process {\n        a = l + mix * tap(dl, 3);\n        b = r + tap(dr, 7) + n + lift;\n        dl <- l;\n        dr <- r;\n        n <- n + 1.0;\n    }\n}\n";
const ECHO_BYTES: u32 = 20 + 4 * (1 + 2 + 2 + 5 + 7);

/// ECHO tick by tick. A tap reads what its delay received that many ticks earlier; a tap at the full length reads the
/// word the write index is about to replace.
struct Echo { n: f32, mix: f32, lift: f32, ticks: usize, left: [f32; 5], right: [f32; 7] }
impl Echo {
    fn new() -> Self { Self { n: 0.0, mix: 0.5, lift: 0.0, ticks: 0, left: [0.0; 5], right: [0.0; 7] } }
    fn set(&mut self, index: u32, value: f32) { if index == 0 { self.mix = value } else { self.lift = value } }
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (head_left, head_right) = (self.ticks % 5, self.ticks % 7);
        let a = l + self.mix * self.left[(head_left + 5 - 3) % 5];
        let b = r + self.right[head_right] + self.n + self.lift;
        self.left[head_left] = l;
        self.right[head_right] = r;
        self.n += 1.0;
        self.ticks += 1;
        (a, b)
    }
    /// A block with its events: each event is applied before its frame is computed, in list order.
    fn block(&mut self, l: &[f32], r: &[f32], events: &[Event]) -> (Vec<f32>, Vec<f32>) {
        (0..l.len()).map(|frame| {
            for event in events.iter().filter(|event| event.offset as usize == frame) { self.set(event.index, event.value); }
            self.tick(l[frame], r[frame])
        }).unzip()
    }
    /// The 22 words the instance must hold.
    fn words(&self, image: &public::Artifact, capacity: u32) -> Vec<u32> {
        let mut words = vec![public::MAGIC, capacity, 48000.0f32.to_bits(), image.layout.fingerprint, ECHO_BYTES, self.n.to_bits(), self.mix.to_bits(), self.lift.to_bits(),
            (self.ticks % 5) as u32, (self.ticks % 7) as u32];
        words.extend(bits(&self.left));
        words.extend(bits(&self.right));
        words
    }
}

#[test]
fn the_event_pair_of_a_stereo_echo_applies_events_at_their_frames() {
    let program = musicalqlang::compile(ECHO, None).unwrap();
    assert!(!program.mono() && program.state_bytes() == ECHO_BYTES as usize);
    // Three blocks, 4233 frames. Events at a block's first frame and its last, two parameters on one frame, one
    // parameter twice on one frame (the later value holds), a block with no event.
    let blocks: [(usize, Vec<Event>); 3] = [
        (100, vec![event(0, 0, 0.25), event(10, 1, 2.0), event(10, 0, 0.75), event(99, 1, 0.5)]),
        (4096, vec![event(2000, 0, 2.0), event(2000, 1, -1.0), event(3500, 1, 3.0), event(3500, 1, 1.0), event(4095, 0, 0.25)]),
        (37, vec![]),
    ];
    let frames: usize = blocks.iter().map(|(frames, _)| frames).sum();
    let (l, r) = (ramp(frames, 0.25, 1.0), ramp(frames, -0.5, 3.0));
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "echo", body, opt, true);
        assert_eq!((image.layout.state_bytes, image.layout.header_words(), image.layout.parameter_offset), (ECHO_BYTES, 5, 24));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let requirements = module.requirements();
        assert_eq!((requirements.state_bytes, requirements.input_count, requirements.output_count, requirements.parameter_count), (ECHO_BYTES, 2, 2, 2));
        assert_eq!(module.event_requirements().map(|events| (events.version, events.struct_size, events.event_size, events.event_align, events.capacity)), Some((1, 20, 12, 4, 4096)), "eight exports");
        let exports = unsafe { module.exports() };
        assert!(exports.process_channels.is_some() && exports.process_channels_events.is_some() && exports.process_events.is_none());
        for mode in MODES {
            let context = format!("echo {body:?} O{opt} {mode:#x}");
            let mut direct = module.instance(48000.0, 4096).unwrap();
            let mut split = module.instance(48000.0, 4096).unwrap();
            direct.check_identity(&program, &image.dll).unwrap();
            let mut model = Echo::new();
            assert_eq!(direct.state_bits(), &model.words(&image, 4096)[..], "{context}: prepared state");
            let mut at = 0;
            for (count, events) in &blocks {
                let (l, r) = (&l[at..at + count], &r[at..at + count]);
                let (mut a, mut b, mut c, mut d) = (sentinel(*count), sentinel(*count), sentinel(*count), sentinel(*count));
                let guard = CallerMode::install(mode);
                let status = direct.process_channels_events(&[l, r], &mut [a.as_mut_slice(), b.as_mut_slice()], events);
                let restored = mxcsr();
                drop(guard);
                assert_eq!((status, restored), (0, mode), "{context}: status and the caller's MXCSR, block at {at}");
                // The same block by the host's splitting: aud_set_param and aud_process_channels between the events.
                assert_eq!(split.process_channels_events_by_splitting(&[l, r], &mut [c.as_mut_slice(), d.as_mut_slice()], events), 0, "{context}");
                let (want_a, want_b) = model.block(l, r, events);
                assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "{context}: aud_process_channels_events, block at {at}");
                assert_eq!((bits(&c), bits(&d)), (bits(&want_a), bits(&want_b)), "{context}: split by the host, block at {at}");
                assert_eq!(direct.state_bits(), &model.words(&image, 4096)[..], "{context}: every state word after the block at {at}");
                assert_eq!(split.state_bits(), direct.state_bits(), "{context}: both ways leave one state");
                at += count;
            }
            assert!((model.mix, model.lift, model.ticks) == (0.25, 1.0, frames));
        }
    }}
    // What the build recorded.
    let root = directory("echo-Llvm-O3-events");
    let metadata = fs::read_to_string(root.join("public-llvm.metadata.json")).unwrap();
    assert!(metadata.contains("\"abi\":\"aud-v1-eight-exports-channels\"") && metadata.contains("\"event_extension\":true") && metadata.contains("\"process_export\":\"aud_process_channels\"")
        && metadata.contains("\"process_events_export\":\"aud_process_channels_events\"") && metadata.contains("\"delay_storage\":\"rings-in-state\""), "{metadata}");
    let headers = fs::read_to_string(root.join("public-llvm.headers.txt")).unwrap();
    for name in public::CHANNEL_EVENT_EXPORTS { assert!(headers.contains(&format!("Name: {name}\n")), "{name}: {headers}"); }
    assert!(!headers.contains("Name: aud_process\n") && !headers.contains("Name: aud_process_events\n"), "{headers}");
    let disassembly = fs::read_to_string(root.join("public-llvm.disassembly.txt")).unwrap();
    assert!(!disassembly.lines().any(|line| line.split_whitespace().any(|word| word == "call")), "no call anywhere in the module");
}

/// One valid record in raw words, for a list that has to live inside an audio buffer.
fn record(offset: u32, index: u32, value: f32) -> [f32; 3] { [f32::from_bits(offset), f32::from_bits(index), value] }

#[test]
fn the_checks_run_in_the_languages_order_and_a_refused_call_writes_nothing() {
    let program = musicalqlang::compile(ECHO, None).unwrap();
    for opt in [0u8, 3] {
        let image = build(&program, "echo-checks", Body::Llvm, opt, true);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels_events.unwrap();
        let mut instance = module.instance(48000.0, 64).unwrap();
        let state = instance.raw_state();
        let before = instance.state_bits().to_vec();
        let (l, r) = (ramp(8, 1.0, 1.0), ramp(8, 1.0, 9.0));
        let (mut a, mut b) = (sentinel(8), sentinel(8));
        let ins = [l.as_ptr(), r.as_ptr()];
        let outs = [a.as_mut_ptr(), b.as_mut_ptr()];
        let good = [event(2, 0, 2.0)];
        let (no_ins, no_outs) = (std::ptr::null::<*const f32>(), std::ptr::null::<*mut f32>());
        let call = |state: *mut u32, ins: *const *const f32, outs: *const *mut f32, frames: u32, events: *const Event, count: u32| unsafe { process(state, ins, outs, frames, events, count) };
        // Step 1, status 1: the state, whatever else is wrong.
        assert_eq!(call(std::ptr::null_mut(), no_ins, no_outs, 65, std::ptr::null(), 5000), 1, "O{opt}: no state");
        let mut wrong = before.clone();
        wrong[4] = ECHO_BYTES + 4;
        assert_eq!(call(wrong.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), 8, good.as_ptr(), 1), 1, "O{opt}: a wrong size word");
        // Step 2, status 2: more frames than prepared, before the event list or the arrays are looked at.
        assert_eq!(call(state, no_ins, no_outs, 65, std::ptr::null(), 5000), 2, "O{opt}: 65 frames of 64");
        // Step 3, status 4: the event list, before the arrays are looked at (both are null here).
        let misplaced = good.as_ptr().cast::<u8>().wrapping_add(1).cast::<Event>();
        // Words 8 to 10 of a prepared state are zero: read as a record, offset 0, parameter 0, value 0.0, a valid one.
        let on_state = unsafe { state.add(8) }.cast::<Event>().cast_const();
        // 4097 valid records: one more than the capacity.
        let many = vec![event(0, 0, 1.0); 4097];
        let onto_state = state.cast::<u8>().wrapping_sub(8).cast::<Event>().cast_const();
        let late = [event(8, 0, 1.0)];
        let unknown = [event(3, 2, 1.0)];
        let unordered = [event(5, 0, 1.0), event(3, 1, 1.0)];
        for (what, events, count) in [
            ("4097 events", many.as_ptr(), 4097u32), ("a null list", std::ptr::null(), 1), ("a misaligned list", misplaced, 1),
            ("a valid list inside the state", on_state, 1), ("a list ending on the state's first word", onto_state, 1),
            ("an offset at the block's length", late.as_ptr(), 1), ("a parameter that does not exist", unknown.as_ptr(), 1),
            ("offsets out of order", unordered.as_ptr(), 2),
        ] {
            assert_eq!(call(state, no_ins, no_outs, 8, events, count), 4, "O{opt}: {what}, null arrays");
            assert_eq!(call(state, ins.as_ptr(), outs.as_ptr(), 8, events, count), 4, "O{opt}: {what}, good arrays");
        }
        // Step 4: zero frames return 0 without reading either array; with an event the list is refused, since no
        // record's offset is below zero frames.
        assert_eq!(call(state, no_ins, no_outs, 0, std::ptr::null(), 0), 0, "O{opt}: no frames, no events");
        assert_eq!(call(state, no_ins, no_outs, 0, good.as_ptr(), 1), 4, "O{opt}: no frames, one event");
        // Steps 5 to 8, status 3: the arrays, the channels and the aliasing rules, with a good list and with none.
        let misaligned_array = ins.as_ptr().cast::<u8>().wrapping_add(4).cast::<*const f32>();
        let on_ring = unsafe { state.add(12) }.cast::<f32>();
        let mut both = ramp(9, 1.0, 1.0);
        let overlapping = [both.as_ptr(), r.as_ptr()];
        let overlapped = [unsafe { both.as_mut_ptr().add(1) }, b.as_mut_ptr()];
        for (events, count) in [(good.as_ptr(), 1u32), (std::ptr::null(), 0)] {
            for (what, ins, outs) in [
                ("no output array", ins.as_ptr(), no_outs), ("no input array", no_ins, outs.as_ptr()), ("a misaligned input array", misaligned_array, outs.as_ptr()),
                ("a null output channel", ins.as_ptr(), [std::ptr::null_mut(), b.as_mut_ptr()].as_ptr()),
                ("an output inside a ring", ins.as_ptr(), [on_ring, b.as_mut_ptr()].as_ptr()),
                ("an input inside a ring", [on_ring.cast_const(), r.as_ptr()].as_ptr(), outs.as_ptr()),
                ("two outputs on one buffer", ins.as_ptr(), [a.as_mut_ptr(), a.as_mut_ptr()].as_ptr()),
                ("an input and an output that overlap", overlapping.as_ptr(), overlapped.as_ptr()),
            ] {
                assert_eq!(call(state, ins, outs, 8, events, count), 3, "O{opt}: {what}, {count} events");
            }
        }
        // Step 9, status 4, last: a valid list that lies inside an output channel. The same list with a bad channel
        // beside it is status 3, because the channels are checked first.
        let mut carrier = sentinel(8);
        carrier[..3].copy_from_slice(&record(2, 0, 2.0));
        let frozen = bits(&carrier);
        let inside = carrier.as_ptr().cast::<Event>();
        assert_eq!(call(state, ins.as_ptr(), [carrier.as_mut_ptr(), b.as_mut_ptr()].as_ptr(), 8, inside, 1), 4, "O{opt}: the list inside output 0");
        assert_eq!(call(state, ins.as_ptr(), [a.as_mut_ptr(), carrier.as_mut_ptr()].as_ptr(), 8, inside, 1), 4, "O{opt}: the list inside output 1");
        assert_eq!(call(state, ins.as_ptr(), [carrier.as_mut_ptr(), std::ptr::null_mut()].as_ptr(), 8, inside, 1), 3, "O{opt}: the list inside output 0, and no output 1");
        // The list one record past the end of output 0 is apart from it.
        let mut wide = sentinel(11);
        wide[8..].copy_from_slice(&record(2, 0, 2.0));
        let after = unsafe { wide.as_ptr().add(8) }.cast::<Event>();
        // Nothing so far wrote anything.
        assert_eq!((instance.state_bits(), bits(&a), bits(&b), bits(&carrier), bits(&both)), (&before[..], bits(&sentinel(8)), bits(&sentinel(8)), frozen, bits(&ramp(9, 1.0, 1.0))), "O{opt}: refused calls changed nothing");
        let mut model = Echo::new();
        assert_eq!(call(state, ins.as_ptr(), [wide.as_mut_ptr(), b.as_mut_ptr()].as_ptr(), 8, after, 1), 0, "O{opt}: the list just after output 0");
        let (want_a, want_b) = model.block(&l, &r, &good);
        assert_eq!((bits(&wide[..8]), bits(&b)), (bits(&want_a), bits(&want_b)), "O{opt}");
        // The list may overlap an input: here it IS input 0's first three samples, read as samples and as a record
        // (offset 0 and parameter 0 are the sample 0.0, so no subnormal sample enters the comparison).
        let mut carried = ramp(8, 1.0, 1.0);
        carried[..3].copy_from_slice(&record(0, 0, 4.0));
        assert_eq!(call(state, [carried.as_ptr(), r.as_ptr()].as_ptr(), outs.as_ptr(), 8, carried.as_ptr().cast::<Event>(), 1), 0, "O{opt}: the list inside input 0");
        let (want_a, want_b) = model.block(&carried, &r, &[event(0, 0, 4.0)]);
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "O{opt}: the list inside input 0");
        assert_eq!(instance.state_bits(), &model.words(&image, 64)[..], "O{opt}: after the two accepted calls");
    }
}

#[test]
fn in_place_and_crossed_buffers_take_events_too() {
    // Within a frame every input is loaded before any output is stored, so an input may be the very buffer of an
    // output, its own or the other one. The event at frame 5 changes `mix`, the one at frame 9 `lift`.
    let program = musicalqlang::compile(ECHO, None).unwrap();
    let frames = 16;
    let (l, r) = (ramp(frames, 0.25, 1.0), ramp(frames, -0.5, 3.0));
    let events = [event(5, 0, 2.0), event(9, 1, 100.0)];
    let (want_a, want_b) = Echo::new().block(&l, &r, &events);
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "echo-in-place", body, opt, true);
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let process = unsafe { module.exports() }.process_channels_events.unwrap();
        // crossed = false: output a over input l, output b over input r. crossed = true: a over r, b over l.
        for crossed in [false, true] {
            let mut instance = module.instance(48000.0, 64).unwrap();
            let (mut x, mut y) = (l.clone(), r.clone());
            let ins = [x.as_ptr(), y.as_ptr()];
            let outs = if crossed { [y.as_mut_ptr(), x.as_mut_ptr()] } else { [x.as_mut_ptr(), y.as_mut_ptr()] };
            assert_eq!(unsafe { process(instance.raw_state(), ins.as_ptr(), outs.as_ptr(), frames as u32, events.as_ptr(), 2) }, 0, "{body:?} O{opt} crossed={crossed}");
            let (a, b) = if crossed { (&y, &x) } else { (&x, &y) };
            assert_eq!((bits(a), bits(b)), (bits(&want_a), bits(&want_b)), "{body:?} O{opt} crossed={crossed}");
        }
    }}
}

#[test]
fn a_module_without_parameters_accepts_only_an_empty_list_and_then_equals_the_plain_export() {
    let source = "processor Wide {\n    input l: sample;\n    input r: sample;\n    state n: f32 = 0.0;\n    output a: sample;\n    output b: sample;\n    output c: sample;\n    process {\n        a = l + r;\n        b = l - r;\n        c = n;\n        n <- n + 0.5;\n    }\n}\n";
    let program = musicalqlang::compile(source, None).unwrap();
    let frames = 50;
    let (l, r) = (ramp(frames, 0.25, 1.0), ramp(frames, -0.5, 3.0));
    for body in BODIES { for opt in [0u8, 3] {
        let image = build(&program, "wide", body, opt, true);
        // No delay: the four-word header and the word count in the size field, as before CL12.
        assert_eq!((image.layout.header_words(), image.layout.exact_size(), image.layout.state_bytes), (4, false, 20));
        let module = unsafe { Module::load(&image.dll).unwrap() };
        let mut with_list = module.instance(48000.0, 64).unwrap();
        let mut plain = module.instance(48000.0, 64).unwrap();
        with_list.check_identity(&program, &image.dll).unwrap();
        let (mut a, mut b, mut c) = (sentinel(frames), sentinel(frames), sentinel(frames));
        let before = with_list.state_bits().to_vec();
        assert_eq!(with_list.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()], &[event(0, 0, 1.0)]), 4, "{body:?} O{opt}: no parameter 0");
        assert_eq!((with_list.state_bits(), bits(&a)), (&before[..], bits(&sentinel(frames))), "{body:?} O{opt}: refused, nothing written");
        assert_eq!(with_list.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice(), c.as_mut_slice()], &[]), 0);
        let (mut d, mut e, mut f) = (sentinel(frames), sentinel(frames), sentinel(frames));
        assert_eq!(plain.process_channels(&[&l, &r], &mut [d.as_mut_slice(), e.as_mut_slice(), f.as_mut_slice()]), 0);
        let want: (Vec<f32>, Vec<f32>, Vec<f32>) = ((0..frames).map(|t| l[t] + r[t]).collect(), (0..frames).map(|t| l[t] - r[t]).collect(), (0..frames).map(|t| t as f32 * 0.5).collect());
        assert_eq!((bits(&a), bits(&b), bits(&c)), (bits(&want.0), bits(&want.1), bits(&want.2)), "{body:?} O{opt}: the event export with an empty list");
        assert_eq!((bits(&d), bits(&e), bits(&f)), (bits(&want.0), bits(&want.1), bits(&want.2)), "{body:?} O{opt}: the plain export of the same module");
        assert_eq!(with_list.state_bits(), plain.state_bits(), "{body:?} O{opt}");
    }}
}

/// Three two-output voices into a feedback pair of delays with moving fractional taps: the shape of the language's
/// stereo example at a size that also builds at -O0 on lanes.
const WASH: &str = "processor Voice {\n    input freq: f32;\n    input pan: f32;\n    state phase: f32 = 0.0;\n    output left: sample;\n    output right: sample;\n    process {\n        let y = sin2pi(phase);\n        left = y * (1.0 - pan);\n        right = y * pan;\n        let advanced = phase + freq / sample_rate;\n        phase <- select(advanced >= 1.0, advanced - 1.0, advanced);\n    }\n}\n\nprocessor Wash {\n    param feedback: f32 = 0.6 from 0.0 to 0.9;\n    param time: f32 = 0.01 from 0.001 to 0.02;\n    state slow: f32 = 0.0;\n    voices v: Voice[3];\n    delay to_left: sample[1200];\n    delay to_right: sample[900];\n    output left: sample;\n    output right: sample;\n    process {\n        let (l, r) = v(freq: [220.0, 277.18, 329.63], pan: [0.1, 0.5, 0.9]);\n        let s = slow + 0.7 / sample_rate;\n        slow <- select(s >= 1.0, s - 1.0, s);\n        let echo_left = tap(to_left, time * sample_rate + slow * 300.0);\n        let echo_right = tap(to_right, time * sample_rate * 1.5);\n        left = 0.3 * l + echo_left;\n        right = 0.3 * r + echo_right;\n        to_left <- 0.3 * l + feedback * echo_right;\n        to_right <- echo_left * feedback;\n    }\n}\n";

#[test]
fn voices_with_echoes_take_events_alike_on_both_bodies_and_by_splitting() {
    let program = musicalqlang::compile(WASH, Some("Wash")).unwrap();
    let plan = public::lower(&program).unwrap();
    assert!(lanes::plan(&plan, lanes::Options::ALL).unwrap().dump().contains("3 voices in 1 vector(s) of 4"));
    // Five blocks of 4096; events in the second and the fourth. The echo time moves, then the feedback.
    let lists: [Vec<Event>; 5] = [vec![], vec![event(1000, 1, 0.004), event(2500, 0, 0.2)], vec![], vec![event(0, 1, 0.015), event(4095, 0, 0.85)], vec![]];
    // The reference without events: the six-export module's plain export, which CL12 and CL13 compared with the
    // language's own module.
    let six = build(&program, "wash", Body::Llvm, 3, false);
    let six_module = unsafe { Module::load(&six.dll).unwrap() };
    assert!(six_module.event_requirements().is_none());
    let mut plain = six_module.instance(48000.0, 4096).unwrap();
    let (mut plain_left, mut plain_right) = (sentinel(4096), sentinel(4096));
    assert_eq!(plain.process_channels(&[], &mut [plain_left.as_mut_slice(), plain_right.as_mut_slice()]), 0);
    let mut results: Vec<(String, Vec<u32>, Vec<u32>, Vec<u32>)> = Vec::new();
    for body in BODIES { for opt in [0u8, 3] {
        let image = match try_build(&program, "wash", body, opt, true) {
            Ok(image) => image,
            // The llvm body at -O0 keeps every value on the stack and passes one page, with or without events.
            Err(error) => { assert!(body == Body::Llvm && opt == 0 && error.contains("public module contains a helper call or stack probe"), "{body:?} O{opt}: {error}"); continue; }
        };
        if body == Body::Lanes && opt == 3 { assert!(fs::read_to_string(image.dll.with_extension("ll")).unwrap().contains("<4 x float>"), "a packed body"); }
        let module = unsafe { Module::load(&image.dll).unwrap() };
        for split in [false, true] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &image.dll).unwrap();
            let (mut left, mut right) = (sentinel(5 * 4096), sentinel(5 * 4096));
            for (number, (l, r)) in left.chunks_mut(4096).zip(right.chunks_mut(4096)).enumerate() {
                let status = if split { instance.process_channels_events_by_splitting(&[], &mut [l, r], &lists[number]) } else { instance.process_channels_events(&[], &mut [l, r], &lists[number]) };
                assert_eq!(status, 0, "{body:?} O{opt} split={split}");
            }
            results.push((format!("{body:?} O{opt} split={split}"), bits(&left), bits(&right), instance.state_bits().to_vec()));
        }
    }}
    assert!(results.len() >= 6);
    for (name, left, right, state) in &results[1..] {
        assert_eq!((left, right), (&results[0].1, &results[0].2), "{name} and {}: samples", results[0].0);
        assert_eq!(state, &results[0].3, "{name} and {}: state", results[0].0);
    }
    // The first block has no event and equals the plain export; the events are heard afterwards.
    assert_eq!((&results[0].1[..4096], &results[0].2[..4096]), (&bits(&plain_left)[..], &bits(&plain_right)[..]));
    let (mut next_left, mut next_right) = (sentinel(4096), sentinel(4096));
    assert_eq!(plain.process_channels(&[], &mut [next_left.as_mut_slice(), next_right.as_mut_slice()]), 0);
    assert_eq!(&results[0].1[4096..5096], &bits(&next_left)[..1000], "the second block equals the plain run up to its first event");
    assert_ne!(&results[0].1[4096..8192], &bits(&next_left)[..], "and differs after it");
}

#[test]
fn the_six_export_form_is_what_it_was_and_event_storage_is_explicit() {
    let program = musicalqlang::compile(ECHO, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let refuse = |name: &str, built: Result<public::Artifact, String>, message: &str| {
        let error = built.err().unwrap_or_else(|| panic!("{name} built"));
        assert!(error.contains(message), "{name}: {error}");
    };
    let ssa = "public multichannel modules need SSA storage (--backend llvm or llvm-lanes with --public-storage ssa); no fallback";
    let llvm_only = "multichannel emission is implemented only by the llvm and llvm-lanes backends (--abi internal, or --abi public with --public-storage ssa); no fallback";
    let out = |name: &str| directory(&format!("refused-{name}"));
    refuse("legacy-events", public::build_with_events(&program, Backend::Llvm, &out("legacy-events"), 3), ssa);
    let native = public::build_with_events(&program, Backend::Native, &directory("native-ring-events"), 3).unwrap();
    assert_eq!(native.plan.dump(), plan.dump());
    refuse("native-compact-events", public::build_with_options(&program, Backend::Native, &out("native-compact-events"), 3, true, Storage::Compact), llvm_only);
    refuse("lanes-legacy-events", public::build_with_events(&program, Backend::LlvmLanes(lanes::Options::ALL), &out("lanes-legacy-events"), 3), "public llvm-lanes requires --public-storage ssa");
    // The emitters: the event text is the six-export text and then the pair; no one-channel export appears.
    let layout = public::Layout::new_ssa(&program, &plan).unwrap();
    let six = public::emit_llvm_with_options(&plan, &layout, public::LlvmOptions::default()).unwrap();
    let eight = public::emit_llvm_with_events(&plan, &layout).unwrap();
    assert!(eight.starts_with(&six) && eight[six.len()..].starts_with("\ndefine i32 @aud_query_events("), "the pair is added after the six exports");
    assert!(eight.contains("define i32 @aud_process_channels_events(ptr %state, ptr %inputs, ptr %outputs, i32 %frames, ptr %events, i32 %count)")
        && !eight.contains("@aud_process_events(") && !eight.contains("define i32 @aud_process("));
    // The buffer checks of the event export are the plain export's own text.
    let checks = &six[six.find("arrays:\n").unwrap()..six.find("label %execute, label %badbuffers\n").unwrap()];
    assert!(checks.len() > 2000 && eight[six.len()..].contains(checks));
    let lanes_six = public::emit_lanes_with_options(&plan, &layout, lanes::Options::ALL, public::LlvmOptions::default()).unwrap();
    let lanes_eight = public::emit_lanes_with_events_and_options(&plan, &layout, lanes::Options::ALL, public::LlvmOptions::default()).unwrap();
    assert!(lanes_eight.starts_with(&lanes_six) && lanes_eight.contains("define i32 @aud_process_channels_events("));
    // The declared frame of the event pair is the six-export frame and Codex's 32 bytes.
    assert_eq!(public::event_frame_bytes(&plan, &layout).unwrap(), layout.frame_bytes + 32);
    // A six-export module is what it was: no event pair, and the host says so.
    let image = build(&program, "echo", Body::Llvm, 3, false);
    let module = unsafe { Module::load(&image.dll).unwrap() };
    assert!(module.event_requirements().is_none() && unsafe { module.exports() }.process_channels_events.is_none());
    let mut instance = module.instance(48000.0, 64).unwrap();
    let (l, r) = (ramp(8, 1.0, 1.0), ramp(8, 1.0, 9.0));
    let (mut a, mut b) = (sentinel(8), sentinel(8));
    assert_eq!(instance.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()], &[]), 1, "the host has no export to call");
    let metadata = fs::read_to_string(image.dll.with_extension("metadata.json")).unwrap();
    assert!(metadata.contains("\"abi\":\"aud-v1-six-exports-channels\"") && metadata.contains("\"event_extension\":false") && !metadata.contains("process_events_export"), "{metadata}");
    // The wrapper option that recomputes the copy-out pointers, with events and rings.
    let options = public::LlvmOptions { recompute_copy_pointers: true, ..public::LlvmOptions::default() };
    let image = public::build_with_llvm_options(&program, Backend::Llvm, &directory("echo-recompute"), 3, true, Storage::Ssa, options).unwrap();
    let module = unsafe { Module::load(&image.dll).unwrap() };
    let mut instance = module.instance(48000.0, 64).unwrap();
    let mut model = Echo::new();
    let events = [event(3, 0, 2.0)];
    assert_eq!(instance.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()], &events), 0);
    let (want_a, want_b) = model.block(&l, &r, &events);
    assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "recomputed pointers");
    assert_eq!(instance.state_bits(), &model.words(&image, 64)[..], "recomputed pointers");
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_builds_a_stereo_plugin_module_with_the_event_pair() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("echo.aud"), ECHO).unwrap();
    let source = root.join("echo.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let program = musicalqlang::compile(ECHO, None).unwrap();
    let (l, r) = (ramp(64, 0.25, 1.0), ramp(64, -0.5, 3.0));
    let events = [event(20, 0, 2.0), event(40, 1, 8.0)];
    let (want_a, want_b) = Echo::new().block(&l, &r, &events);
    for (name, backend, file, says) in [
        ("llvm", "llvm", "public-llvm.dll", "via llvm public aud v1 (eight exports; no fallback)"),
        ("lanes", "llvm-lanes", "public-llvm-lanes.dll", "via llvm-lanes public aud v1 (eight exports;"),
    ] {
        let directory = out(name);
        let (ok, text) = audioc(&["build", source, "--backend", backend, "--abi", "public", "--public-storage", "ssa", "--public-events", "on", "--out", &directory]);
        assert!(ok && text.contains(says), "{name}: {text}");
        let dll = Path::new(&directory).join(file);
        let module = unsafe { Module::load(&dll).unwrap() };
        let mut instance = module.instance(48000.0, 64).unwrap();
        instance.check_identity(&program, &dll).unwrap();
        let (mut a, mut b) = (sentinel(64), sentinel(64));
        assert_eq!(instance.process_channels_events(&[&l, &r], &mut [a.as_mut_slice(), b.as_mut_slice()], &events), 0);
        assert_eq!((bits(&a), bits(&b)), (bits(&want_a), bits(&want_b)), "{name}");
        let metadata = fs::read_to_string(dll.with_extension("metadata.json")).unwrap();
        assert!(metadata.contains("\"abi\":\"aud-v1-eight-exports-channels\"") && metadata.contains("\"process_events_export\":\"aud_process_channels_events\""), "{name}: {metadata}");
    }
    // Each backend keeps its explicit supported storage choice.
    let (ok, text) = audioc(&["build", source, "--abi", "public", "--public-events", "on", "--out", &out("legacy")]);
    assert!(!ok && text.contains("public multichannel modules need SSA storage"), "{text}");
    let (ok, text) = audioc(&["build", source, "--abi", "public", "--backend", "native", "--public-storage", "compact", "--public-events", "on", "--out", &out("native-compact")]);
    assert!(!ok && text.contains("multichannel emission is implemented only by the llvm and llvm-lanes backends"), "{text}");
    let (ok, text) = audioc(&["--help"]);
    assert!(ok && text.contains("(CL15)") && text.contains("aud_process_channels_events"), "{text}");
}
