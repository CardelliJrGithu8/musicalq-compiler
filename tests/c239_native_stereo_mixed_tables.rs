//! Bounded host and raw planar validation for the two admitted C238 images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Module}, ir::Program, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf}, ptr};

const SOURCE: &str = include_str!("../docs/development/C238/mixed.aud");
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const FRAMES: usize = 4096;
const RAW: usize = 24;
const RATE: f32 = 48_000.0;
const GUARD: u32 = 0x7fc0_2390;
const PARTITIONS: [&[usize]; 2] = [&[FRAMES], &[0, 1, 4, 8, 18, 33, 4032]];
const SEEDS: [i32; 3] = [-3, i32::MIN, i32::MAX - 2];
const AUDIO_CLASSES: [u32; 22] = [
    0, 0x8000_0000, 0x007f_ffff, 0x8000_0001, 0x0080_0000, 0x8080_0000,
    0x3eff_ffff, 0xbf40_0000, 0x3f7f_ffff, 0x3f80_0000, 0x3f80_0001,
    0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc2_3456, 0x7f81_3579,
    0xff80_2468, 0x4aff_ffff, 0x4b00_0000, 0xcb00_0000, 0x4b00_0001, 0x7f7f_ffff,
];

fn schedule() -> [Event; 9] {
    [(0, -0.75), (0, 0.25), (1, -0.0), (4, 0.75), (13, 0.5), (31, -0.25),
        (31, 1.0), (64, -0.5), (4095, 0.125)].map(|(offset, value)| Event { offset, index: 0, value })
}

fn audio(i: usize) -> [f32; 2] {
    [((i * 11 + 5) as i32 % 37 - 8) as f32 / 16.0, ((i * 13 + 3) as i32 % 133 - 66) as f32 / 32.0]
}

fn mode() -> u32 {
    let mut result = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut result, options(nostack, preserves_flags)); }
    result
}

fn set_mode(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags, readonly)); }
}

fn observe(caller: u32, process: impl FnOnce() -> i32) -> (i32, u32) {
    let previous = mode();
    set_mode(caller);
    let status = process();
    let actual = mode();
    set_mode(previous);
    assert_eq!(actual, caller);
    (status, actual)
}

fn words(out: &mut impl Write, data: impl IntoIterator<Item = u32>) {
    for word in data { out.write_all(&word.to_le_bytes()).unwrap(); }
}

fn record(out: &mut impl Write, case: [u32; 6], result: (i32, u32), before: &[u32], after: &[u32], left: &[f32], right: &[f32]) {
    assert_eq!((before.len(), after.len(), left.len(), right.len()), (7, 7, case[5] as usize, case[5] as usize));
    words(out, case.into_iter().chain([result.0 as u32, result.1]));
    words(out, before.iter().copied().chain(after.iter().copied()));
    words(out, left.iter().chain(right).map(|sample| sample.to_bits()));
}

fn held(prefix: &str, exact_bytes: u64) -> (PathBuf, String, fs::File) {
    let path = PathBuf::from(env::var_os(prefix).unwrap());
    let receipt = PathBuf::from(env::var_os(format!("{prefix}_ADMISSION")).unwrap());
    let expected = env::var(format!("{prefix}_SHA")).unwrap();
    assert!(path.is_absolute() && receipt.is_absolute());
    let receipt = fs::read_to_string(receipt).unwrap();
    assert_eq!(receipt.lines().next().unwrap().strip_prefix("sha256="), Some(expected.as_str()),
        "image digest mismatch before module load");
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    assert_eq!(file.metadata().unwrap().len(), exact_bytes);
    let mut data = Vec::new();
    file.read_to_end(&mut data).unwrap();
    assert_eq!(sha256(&data), expected, "image digest mismatch before module load");
    (path, expected, file)
}

fn layout(out: &mut impl Write, module: &Module, direct: bool) {
    let q = module.requirements();
    let shape = [q.abi_version, q.struct_size, q.state_bytes, q.state_align, q.parameter_count, q.input_count,
        q.output_count, q.max_frames, q.latency_frames, q.scratch_bytes, q.minimum_sample_rate, q.maximum_sample_rate];
    assert_eq!(shape, [1, 48, 28, 4, 1, 2, 2, 4096, 0, 0, 8000, 192000]);
    words(out, shape);
    assert_eq!(module.event_requirements().is_some(), direct);
    let query = module.event_requirements().map_or([0; 5], |e| [e.version, e.struct_size, e.event_size, e.event_align, e.capacity]);
    assert_eq!(query, if direct { [1, 20, 12, 4, 4096] } else { [0; 5] });
    words(out, query);
}

fn host_streams(out: &mut impl Write, module: &Module, program: &Program, path: &Path, route: u32, caller: u32) {
    for (variant, partition) in PARTITIONS.iter().enumerate() {
        let mut state = module.instance(RATE, FRAMES as u32).unwrap();
        state.check_identity(program, path).unwrap();
        let mut start = 0;
        for &count in *partition {
            let end = start + count;
            let (in_left, in_right): (Vec<_>, Vec<_>) = (start..end).map(|i| {
                let [left, right] = audio(i);
                (left, right)
            }).unzip();
            let events: Vec<_> = schedule().into_iter().filter_map(|mut event| {
                let offset = event.offset as usize;
                if !(start..end).contains(&offset) { return None; }
                event.offset = (offset - start) as u32;
                Some(event)
            }).collect();
            let mut left = vec![f32::from_bits(GUARD); count + 2];
            let mut right = left.clone();
            let before = state.state_bits().to_vec();
            let result = observe(caller, || {
                let inputs = [&in_left[..], &in_right[..]];
                let output = &mut [&mut left[1..1 + count], &mut right[1..1 + count]];
                if route == 0 { state.process_channels_events_by_splitting(&inputs, output, &events) }
                else { state.process_channels_events(&inputs, output, &events) }
            });
            assert_eq!(result.0, 0);
            for plane in [&left, &right] { assert_eq!([plane[0].to_bits(), plane[count + 1].to_bits()], [GUARD; 2]); }
            record(out, [route, 0, variant as u32, caller, start as u32, count as u32], result, &before, state.state_bits(),
                &left[1..1 + count], &right[1..1 + count]);
            start = end;
        }
        assert_eq!(start, FRAMES);
    }
}

fn in_place(out: &mut impl Write, module: &Module, route: u32, caller: u32) {
    let exports = unsafe { module.exports() };
    let events: Vec<_> = schedule().into_iter().filter(|event| event.offset < RAW as u32).collect();
    for (variant, seed) in SEEDS.into_iter().enumerate() {
        let mut state = module.instance(RATE, FRAMES as u32).unwrap();
        // The fixture sets only the declared i32 state slot after normal preparation.
        unsafe { state.raw_state().add(4).write(seed as u32); }
        let before = state.state_bits().to_vec();
        let mut left = [f32::from_bits(GUARD); RAW + 2];
        let mut right = left;
        for i in 0..RAW {
            let [x, y] = audio(i);
            left[i + 1] = x;
            right[i + 1] = y;
        }
        let l = left[1..].as_mut_ptr();
        let r = right[1..].as_mut_ptr();
        let inputs = [l.cast_const(), r.cast_const()];
        let outputs = [r, l];
        let result = observe(caller, || unsafe {
            if route == 0 { exports.process_channels.unwrap()(state.raw_state(), inputs.as_ptr(), outputs.as_ptr(), RAW as u32) }
            else { exports.process_channels_events.unwrap()(state.raw_state(), inputs.as_ptr(), outputs.as_ptr(), RAW as u32,
                events.as_ptr(), events.len() as u32) }
        });
        assert_eq!(result.0, 0);
        for plane in [&left, &right] { assert_eq!([plane[0].to_bits(), plane[RAW + 1].to_bits()], [GUARD; 2]); }
        record(out, [route, 1, variant as u32, caller, 0, RAW as u32], result, &before, state.state_bits(), &right[1..=RAW], &left[1..=RAW]);
    }
}

fn audio_classes(out: &mut impl Write, module: &Module, route: u32, caller: u32) {
    for (index, word) in AUDIO_CLASSES.into_iter().enumerate() {
        for (operand, input) in [[word, 0x3f20_0000], [0x3ec0_0000, word]].into_iter().enumerate() {
            let mut state = module.instance(RATE, FRAMES as u32).unwrap();
            let before = state.state_bits().to_vec();
            let input = input.map(|bits| [f32::from_bits(bits)]);
            let mut left = [f32::from_bits(GUARD)];
            let mut right = left;
            let result = observe(caller, || {
                let inputs = [&input[0][..], &input[1][..]];
                let outputs = &mut [&mut left[..], &mut right[..]];
                if route == 0 { state.process_channels(&inputs, outputs) }
                else { state.process_channels_events(&inputs, outputs, &[]) }
            });
            assert_eq!(result.0, 0);
            record(out, [route, 2, (index * 2 + operand) as u32, caller, 0, 1], result, &before, state.state_bits(), &left, &right);
        }
    }
}

fn refusals(out: &mut impl Write, module: &Module, caller: u32) {
    let raw = unsafe { module.exports() }.process_channels_events.unwrap();
    for (variant, (offset, index)) in [(RAW as u32, 0), (RAW as u32 - 1, 1), (2, 0)].into_iter().enumerate() {
        let events = [Event { offset: 0, index: 0, value: -0.75 }, Event { offset: 6, index: 0, value: 0.25 },
            Event { offset, index, value: 1.0 }];
        let mut state = module.instance(RATE, FRAMES as u32).unwrap();
        let before = state.state_bits().to_vec();
        let input = [0.125f32; RAW];
        let mut left = [f32::from_bits(GUARD); RAW];
        let mut right = left;
        let inputs = [input.as_ptr(), input.as_ptr()];
        let outputs = [left.as_mut_ptr(), right.as_mut_ptr()];
        let result = observe(caller, || unsafe { raw(state.raw_state(), inputs.as_ptr(), outputs.as_ptr(), RAW as u32,
            events.as_ptr(), events.len() as u32) });
        assert_eq!(result.0, 4);
        assert_eq!(state.state_bits(), &before);
        assert!(left.iter().chain(&right).all(|sample| sample.to_bits() == GUARD));
        record(out, [1, 3, variant as u32, caller, 0, RAW as u32], result, &before, state.state_bits(), &left, &right);
    }
}

#[test]
fn mixed_fixture_matches_the_pinned_layout() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    assert_eq!((program.state_bytes(), program.inputs.len(), program.outputs.len(), program.params.len()), (28, 2, 2, 1));
    assert_eq!(program.tables.iter().map(|table| table.elements.len()).collect::<Vec<_>>(), [3, 5]);
    assert_eq!(PARTITIONS[1].iter().sum::<usize>(), FRAMES);
    assert_eq!(schedule().last().unwrap().offset, FRAMES as u32 - 1);
    assert_eq!(musicalqlang::backend::module_identity(&program).unwrap(), 7348963);
}

fn replay_held_mixed_stereo_pair(prefix: &str, ordinary_bytes: u64, event_bytes: u64) {
    let (ordinary_path, ordinary_sha, _ordinary_lease) = held(&format!("{prefix}_ORDINARY"), ordinary_bytes);
    let (event_path, event_sha, _event_lease) = held(&format!("{prefix}_EVENTS"), event_bytes);
    let output = PathBuf::from(env::var_os(format!("{prefix}_CAPTURE")).unwrap());
    assert!(output.is_absolute());
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let events = unsafe { Module::load(&event_path) }.unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(output).unwrap());
    trace.write_all(b"MQC239\0\x01").unwrap();
    trace.write_all(ordinary_sha.as_bytes()).unwrap();
    trace.write_all(event_sha.as_bytes()).unwrap();
    layout(&mut trace, &ordinary, false);
    layout(&mut trace, &events, true);
    for caller in MODES {
        for (route, module, path) in [(0, &ordinary, &ordinary_path), (1, &events, &event_path)] {
            host_streams(&mut trace, module, &program, path, route, caller);
            in_place(&mut trace, module, route, caller);
            audio_classes(&mut trace, module, route, caller);
        }
        refusals(&mut trace, &events, caller);
    }
    trace.flush().unwrap();
}

#[test]
#[ignore = "Requires both held C238 images and a fresh bounded C239 launch plan"]
fn replay_held_mixed_stereo_table_images() {
    replay_held_mixed_stereo_pair("C239", 5632, 8704);
}

#[test]
#[ignore = "Requires both held C241 images and a fresh bounded C242 launch plan"]
fn replay_held_llvm_mixed_stereo_table_images() {
    replay_held_mixed_stereo_pair("C242", 4608, 7168);
}

#[test]
#[ignore = "Requires C251 admission and a fresh bounded replay plan"]
fn replay_held_llvm_o0_mixed_stereo_images() {
    replay_held_mixed_stereo_pair("C251_MIXED", 6144, 10240);
}

fn callback_fp_refusals(module: &Module, caller: u32) {
    let raw = unsafe { module.exports() }.process_channels_events.unwrap();
    let mut state = module.instance(RATE, FRAMES as u32).unwrap();
    let before = state.state_bits().to_vec();
    let cases = [
        (false, 0, 0, 0),
        (false, 0, 1, 4),
        (true, FRAMES as u32 + 1, 4097, 1),
        (false, FRAMES as u32 + 1, 4097, 2),
        (false, 1, 0, 3),
    ];
    for (invalid_state, frames, count, status) in cases {
        let state_pointer = if invalid_state { ptr::null_mut() } else { state.raw_state() };
        let actual = observe(caller, || unsafe {
            raw(state_pointer, ptr::null(), ptr::null(), frames, ptr::null(), count)
        });
        assert_eq!(actual, (status, caller));
        assert_eq!(state.state_bits(), &before);
    }
    let mut event = Event { offset: 0, index: 0, value: 0.25 };
    let mut right = [f32::from_bits(GUARD)];
    let input = [0.125f32];
    let pointers = [input.as_ptr(), input.as_ptr()];
    // The event and first writable sample deliberately share their allocation.
    let event_ptr = ptr::addr_of_mut!(event);
    let outputs = [event_ptr.cast::<f32>(), right.as_mut_ptr()];
    let result = observe(caller, || unsafe {
        raw(state.raw_state(), pointers.as_ptr(), outputs.as_ptr(), 1, event_ptr.cast_const(), 1)
    });
    assert_eq!(result, (4, caller));
    assert_eq!((event.offset, event.index, event.value.to_bits()), (0, 0, 0.25f32.to_bits()));
    assert_eq!(right[0].to_bits(), GUARD);
    assert_eq!(state.state_bits(), &before);
}

fn callback_fp_pointer_array(module: &Module, caller: u32, embed_inputs: bool) -> ([u32; 16], Vec<u32>) {
    let raw = unsafe { module.exports() }.process_channels_events.unwrap();
    let mut state = module.instance(RATE, FRAMES as u32).unwrap();
    let mut outputs = [[0u64; 4]; 2];
    let [left, right] = outputs.each_mut().map(|lane| lane.as_mut_ptr().cast::<f32>());
    let inputs = [std::array::from_fn::<_, 8, _>(|i| audio(i)[0]),
        std::array::from_fn::<_, 8, _>(|i| audio(i)[1])];
    let input_pointers = inputs.each_ref().map(|lane| lane.as_ptr());
    let output_pointers = [left, right];
    let (ins, outs) = if embed_inputs {
        unsafe { ptr::copy_nonoverlapping(input_pointers.as_ptr(), left.cast::<*const f32>(), 2); }
        (left.cast::<*const f32>().cast_const(), output_pointers.as_ptr())
    } else {
        unsafe { ptr::copy_nonoverlapping(output_pointers.as_ptr(), right.cast::<*mut f32>(), 2); }
        (input_pointers.as_ptr(), right.cast::<*mut f32>().cast_const())
    };
    let events = [Event { offset: 0, index: 0, value: 0.25 }, Event { offset: 3, index: 0, value: -0.75 }];
    let result = observe(caller, || unsafe { raw(state.raw_state(), ins, outs, 8, events.as_ptr(), 2) });
    assert_eq!(result, (0, caller));
    let words = std::array::from_fn(|i| unsafe { [left, right][i / 8].add(i % 8).read().to_bits() });
    (words, state.state_bits().to_vec())
}

#[test]
#[ignore = "Requires admitted C245 image and exact C241 baseline leases"]
fn replay_held_callback_fp_stereo_table_images() {
    // All three image identities are verified before any loader call below.
    let (baseline, _, _baseline_lease) = held("C245_BASELINE", 7168);
    replay_held_mixed_stereo_pair("C245", 4608, 7168);
    let (candidate, _, _candidate_lease) = held("C245_EVENTS", 7168);
    let baseline = unsafe { Module::load(&baseline) }.unwrap();
    let candidate = unsafe { Module::load(&candidate) }.unwrap();
    for caller in MODES {
        callback_fp_refusals(&candidate, caller);
        for embed_inputs in [false, true] {
            assert_eq!(callback_fp_pointer_array(&candidate, caller, embed_inputs),
                callback_fp_pointer_array(&baseline, caller, embed_inputs));
        }
    }
    println!("C245: 24 raw controls passed across three caller modes");
}
