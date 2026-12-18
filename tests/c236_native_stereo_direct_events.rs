//! Bounded correctness fixture for the two exact C235 stereo event images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Exports, Module}, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::{Path, PathBuf}, ptr, slice};

const ALTERNATE: &str = include_str!("../docs/development/C231/alternate.aud");
const ORIGINAL: &str = include_str!("../docs/development/C227/stereo_frame.aud");
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const GUARD: u32 = 0x7fc0_2360;
const RATE: f32 = 48_000.0;
const FRAMES: usize = 4096;
const RAW_FRAMES: usize = 17;
const EVENT_QUERY: [u32; 5] = [1, 20, 12, 4, 4096];

fn mode() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mode(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags)); }
}

fn observe(caller: u32, call: impl FnOnce() -> i32) -> (i32, u32) {
    let original = mode();
    set_mode(caller);
    let status = call();
    let after = mode();
    set_mode(original);
    (status, after)
}

fn audio(frame: usize) -> [f32; 2] {
    [(((7 * frame + 3) % 29) as i32 - 14) as f32 / 16.0, (((11 * frame + 5) % 31) as i32 - 15) as f32 / 16.0]
}

fn words(out: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { out.write_all(&word.to_le_bytes()).unwrap(); }
}

fn event(offset: u32, value: f32) -> Event { Event { offset, index: 0, value } }

fn event_bits(events: &[Event]) -> Vec<[u32; 3]> {
    events.iter().map(|event| [event.offset, event.index, event.value.to_bits()]).collect()
}

fn schedule(capacity: bool) -> Vec<Event> {
    if capacity {
        let values = [-0.75, -0.0, 0.25, 0.5];
        return (0..FRAMES).map(|offset| event(offset as u32, values[offset % values.len()])).collect();
    }
    [(0, -0.75), (0, 0.25), (1, -0.0), (7, 0.75), (7, 0.5), (14, -0.25), (4095, 1.0)]
        .map(|(offset, value)| event(offset, value)).into()
}

fn record(out: &mut impl Write, case: [u32; 6], result: (i32, u32), before: &[u32], after: &[u32],
    left: impl IntoIterator<Item = u32>, right: impl IntoIterator<Item = u32>) {
    assert_eq!(result.1, case[2]);
    words(out, case.into_iter().chain([result.0 as u32, result.1]));
    words(out, before.iter().copied().chain(after.iter().copied()).chain(left).chain(right));
}

fn query(module: &Module) -> [u32; 5] {
    let event = module.event_requirements().unwrap();
    let raw = [event.version, event.struct_size, event.event_size, event.event_align, event.capacity];
    assert_eq!(raw, EVENT_QUERY);
    raw
}

fn host_cases(out: &mut impl Write, module: &Module, path: &Path, caller: u32) {
    let program = musicalqlang::compile(ALTERNATE, None).unwrap();
    let split_only = module.event_requirements().is_none();
    for variant in 0..4 {
        let mut instance = module.instance(RATE, FRAMES as u32).unwrap();
        instance.check_identity(&program, path).unwrap();
        let batch = schedule(variant == 3);
        let partition: &[usize] = if variant == 1 { &[0, 1, 6, 7, 4082] } else { &[FRAMES] };
        let mut start = 0;
        for &count in partition {
            let mut inputs = [Vec::with_capacity(count), Vec::with_capacity(count)];
            for frame in start..start + count {
                let [left, right] = audio(frame);
                inputs[0].push(left);
                inputs[1].push(right);
            }
            let list: Vec<_> = batch.iter().filter_map(|record| {
                let offset = record.offset as usize;
                (start..start + count).contains(&offset).then(|| event((offset - start) as u32, record.value))
            }).collect();
            let records = event_bits(&list);
            let mut left = vec![f32::from_bits(GUARD); count + 2];
            let mut right = left.clone();
            let before = instance.state_bits().to_vec();
            let result = observe(caller, || {
                let input = [&inputs[0][..], &inputs[1][..]];
                let output = &mut [&mut left[1..1 + count], &mut right[1..1 + count]];
                if split_only || variant == 2 { instance.process_channels_events_by_splitting(&input, output, &list) }
                else { instance.process_channels_events(&input, output, &list) }
            });
            assert_eq!(result, (0, caller));
            assert_eq!(event_bits(&list), records);
            for buffer in [&left, &right] { assert_eq!((buffer[0].to_bits(), buffer[count + 1].to_bits()), (GUARD, GUARD)); }
            record(out, [1, variant, caller, start as u32, count as u32, count as u32], result,
                &before, instance.state_bits(), left[1..1 + count].iter().map(|x| x.to_bits()),
                right[1..1 + count].iter().map(|x| x.to_bits()));
            start += count;
        }
        assert_eq!(start, FRAMES);
    }
}

const ALIGNED_GUARD: u64 = (GUARD as u64) << 32 | GUARD as u64;
type Plane = [u64; 11];

fn word_plane(storage: &Plane) -> &[u32] {
    // u64 storage is initialized and has room for both guard regions.
    unsafe { slice::from_raw_parts(storage.as_ptr().cast::<u32>(), storage.len() * 2) }
}

fn start(storage: &mut Plane) -> *mut f32 { storage.as_mut_ptr().wrapping_add(1).cast() }

fn raw_successes(out: &mut impl Write, module: &Module, exports: Exports, caller: u32) {
    let process = exports.process_channels_events.unwrap();
    for variant in 0..5 {
        let mut instance = module.instance(RATE, FRAMES as u32).unwrap();
        let state = instance.state_bits().to_vec();
        let mut planes = [[ALIGNED_GUARD; 11]; 4];
        let [in_left, in_right, out_left, out_right] = planes.each_mut().map(start);
        for frame in 0..RAW_FRAMES {
            let [left, right] = audio(frame);
            unsafe {
                in_left.add(frame).write(if variant == 0 && frame < 3 { 0.0 } else { left });
                in_right.add(frame).write(right);
            }
        }
        let input = [in_left.cast_const(), if variant == 4 { in_left } else { in_right }.cast_const()];
        let output = if variant == 1 { [in_right, in_left] } else { [out_left, out_right] };
        let mut inputs = input.as_ptr();
        let mut outputs = output.as_ptr();
        if variant == 2 {
            let embedded = out_right.cast::<*const f32>();
            unsafe { ptr::copy_nonoverlapping(input.as_ptr(), embedded, 2); }
            inputs = embedded.cast_const();
        }
        if variant == 3 {
            let embedded = out_left.cast::<*mut f32>();
            unsafe { ptr::copy_nonoverlapping(output.as_ptr(), embedded, 2); }
            outputs = embedded.cast_const();
        }
        let events = [event(0, -0.75), event(0, 0.25), event(7, -0.0), event(16, 0.5)];
        let records = event_bits(&events);
        let (list, len) = if variant == 0 { (in_left.cast::<Event>().cast_const(), 1) } else { (events.as_ptr(), 4) };
        let status = observe(caller, || unsafe { process(instance.raw_state(), inputs, outputs, RAW_FRAMES as u32, list, len) });
        assert_eq!(status, (0, caller));
        assert_eq!(event_bits(&events), records);
        let [left, right] = output.map(|p| unsafe { slice::from_raw_parts(p.cast::<u32>(), RAW_FRAMES) });
        record(out, [2, variant, caller, 0, RAW_FRAMES as u32, RAW_FRAMES as u32], status,
            &state, instance.state_bits(), left.iter().copied(), right.iter().copied());
        for plane in &planes {
            let raw = word_plane(plane);
            assert!(raw[..2].iter().chain(&raw[2 + RAW_FRAMES..]).all(|&word| word == GUARD));
        }
        if variant != 1 {
            for frame in 0..RAW_FRAMES {
                let [left, right] = audio(frame);
                let left = if variant == 0 && frame < 3 { 0.0 } else { left };
                assert_eq!((word_plane(&planes[0])[frame + 2], word_plane(&planes[1])[frame + 2]), (left.to_bits(), right.to_bits()));
            }
        }
    }
    let mut instance = module.instance(RATE, FRAMES as u32).unwrap();
    let before = instance.state_bits().to_vec();
    let status = observe(caller, || unsafe { process(instance.raw_state(), ptr::null(), ptr::null(), 0, ptr::null(), 0) });
    assert_eq!(status, (0, caller));
    record(out, [3, 0, caller, 0, 0, 0], status, &before, instance.state_bits(), [], []);
}

fn raw_refusals(out: &mut impl Write, module: &Module, exports: Exports, caller: u32) {
    let process = exports.process_channels_events.unwrap();
    for variant in 0..13 {
        let mut instance = module.instance(RATE, FRAMES as u32).unwrap();
        let mut planes = [[ALIGNED_GUARD; 11]; 4];
        let [in_left, in_right, out_left, out_right] = planes.each_mut().map(start);
        let input = [in_left.cast_const(), in_right.cast_const()];
        let mut output = [out_left, out_right];
        let mut events = [event(0, -0.75), event(1, 0.5)];
        let (mut requested, mut count, mut status) = (RAW_FRAMES as u32, 2, 4);
        match variant {
            0 => { unsafe { *instance.raw_state() ^= 1 }; requested = 4097; count = 4097; status = 1; }
            1 => { requested = 4097; count = 4097; status = 2; }
            2 => { events[1].offset = RAW_FRAMES as u32; output[1] = ptr::null_mut(); }
            3 => events[0].offset = 7,
            4 => events[1].index = 1,
            5 => count = 4097,
            6 => requested = 0,
            7..=9 | 12 => {}
            10 => { output[1] = ptr::null_mut(); status = 3; }
            11 => { output[0] = in_right.wrapping_add(1); status = 3; }
            _ => unreachable!(),
        }
        let before = instance.state_bits().to_vec();
        let state = instance.raw_state();
        let list = match variant {
            0 | 1 | 5 | 12 => ptr::null(),
            7 => { count = 1; state.cast::<Event>().cast_const() }
            8..=10 => {
                let embedded = if variant == 9 { out_right } else { out_left }.cast::<Event>();
                unsafe { embedded.write(event(0, 0.0)); }
                count = 1;
                embedded.cast_const()
            }
            _ => events.as_ptr(),
        };
        let untouched = planes;
        let records = event_bits(&events);
        let result = observe(caller, || unsafe { process(state, input.as_ptr(), output.as_ptr(), requested, list, count) });
        assert_eq!(result, (status, caller), "raw refusal {variant}");
        assert_eq!(instance.state_bits(), &before);
        assert_eq!(planes, untouched);
        assert_eq!(event_bits(&events), records);
        record(out, [4, variant, caller, 0, requested, RAW_FRAMES as u32], result, &before, instance.state_bits(),
            word_plane(&planes[2])[2..2 + RAW_FRAMES].iter().copied(), word_plane(&planes[3])[2..2 + RAW_FRAMES].iter().copied());
    }
}

fn parameterless(out: &mut impl Write, module: &Module, path: &Path, caller: u32) {
    let program = musicalqlang::compile(ORIGINAL, None).unwrap();
    let mut instance = module.instance(RATE, FRAMES as u32).unwrap();
    instance.check_identity(&program, path).unwrap();
    let raw = unsafe { module.exports() }.process_channels_events.unwrap();
    let first = -0.75f32;
    let second = -0.3125f32;
    let inputs = [&first as *const f32, &second as *const f32];
    let (mut left, mut right) = (f32::from_bits(GUARD), f32::from_bits(GUARD));
    let outputs = [&mut left as *mut f32, &mut right as *mut f32];
    let before = instance.state_bits().to_vec();
    let refusal = observe(caller, || unsafe { raw(instance.raw_state(), inputs.as_ptr(), outputs.as_ptr(), 1, &event(0, 1.0), 1) });
    assert_eq!(refusal, (4, caller));
    assert_eq!(instance.state_bits(), &before);
    record(out, [5, 0, caller, 0, 1, 1], refusal, &before, instance.state_bits(), [left.to_bits()], [right.to_bits()]);
    let success = observe(caller, || unsafe { raw(instance.raw_state(), inputs.as_ptr(), outputs.as_ptr(), 1, ptr::null(), 0) });
    assert_eq!(success, (0, caller));
    record(out, [5, 1, caller, 0, 1, 1], success, &before, instance.state_bits(), [left.to_bits()], [right.to_bits()]);
}

fn held(path_env: &str, admission_env: &str, expected_env: &str) -> (PathBuf, String, fs::File) {
    let path = PathBuf::from(env::var_os(path_env).unwrap());
    let admission = PathBuf::from(env::var_os(admission_env).unwrap());
    let want = env::var(expected_env).unwrap();
    assert!(path.is_absolute() && admission.is_absolute());
    let receipt = fs::read_to_string(admission).unwrap();
    let stamped = receipt.lines().next().and_then(|line| line.strip_prefix("sha256=")).unwrap();
    assert_eq!(stamped, want, "image digest mismatch before module load");
    let mut lease = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    assert!(lease.metadata().unwrap().len() <= 65_536);
    let mut image = Vec::new();
    lease.read_to_end(&mut image).unwrap();
    assert_eq!(sha256(&image), stamped, "image digest mismatch before module load");
    (path, want, lease)
}

#[test]
fn stereo_event_fixture_matches_both_pinned_layouts() {
    for (source, state, parameters, fingerprint) in [(ORIGINAL, 24, 0, 6862752), (ALTERNATE, 32, 1, 9027555)] {
        let program = musicalqlang::compile(source, None).unwrap();
        assert_eq!((program.state_bytes(), program.params.len()), (state, parameters));
        assert_eq!(musicalqlang::backend::module_identity(&program).unwrap(), fingerprint);
    }
    assert_eq!(schedule(true).len(), 4096);
    assert_eq!(schedule(false).last().unwrap().offset, 4095);
}

#[test]
#[ignore = "Requires both held C235 findings and a fresh native launch plan"]
fn replay_held_native_stereo_event_images() {
    let (original_path, original_sha, _original_lease) = held("C236_ORIGINAL", "C236_ORIGINAL_ADMISSION", "C236_ORIGINAL_SHA");
    let (path, sha, _lease) = held("C236_ALTERNATE", "C236_ALTERNATE_ADMISSION", "C236_ALTERNATE_SHA");
    let output = PathBuf::from(env::var_os("C236_CAPTURE").unwrap());
    assert!(output.is_absolute());
    let original = unsafe { Module::load(&original_path) }.unwrap();
    let alternate = unsafe { Module::load(&path) }.unwrap();
    let exports = unsafe { alternate.exports() };
    assert_eq!(original.requirements().parameter_count, 0);
    assert_eq!(alternate.requirements().parameter_count, 1);
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(output).unwrap());
    trace.write_all(b"MQC236\0\x01").unwrap();
    trace.write_all(original_sha.as_bytes()).unwrap();
    trace.write_all(sha.as_bytes()).unwrap();
    words(&mut trace, query(&original).into_iter().chain(query(&alternate)));
    for caller in MODES {
        host_cases(&mut trace, &alternate, &path, caller);
        raw_successes(&mut trace, &alternate, exports, caller);
        raw_refusals(&mut trace, &alternate, exports, caller);
        parameterless(&mut trace, &original, &original_path, caller);
    }
    trace.flush().unwrap();
}

#[test]
#[ignore = "Requires both admitted C246 LLVM images and a fresh bounded launch plan"]
fn replay_held_alternate_llvm_event_images() {
    let (baseline_path, baseline_sha, _baseline_lease) = held("C246_BASELINE", "C246_BASELINE_ADMISSION", "C246_BASELINE_SHA");
    let (candidate_path, candidate_sha, _candidate_lease) = held("C246_CANDIDATE", "C246_CANDIDATE_ADMISSION", "C246_CANDIDATE_SHA");
    assert_ne!(baseline_sha, candidate_sha);
    let baseline = unsafe { Module::load(&baseline_path) }.unwrap();
    let candidate = unsafe { Module::load(&candidate_path) }.unwrap();
    let baseline_exports = unsafe { baseline.exports() };
    let candidate_exports = unsafe { candidate.exports() };
    assert_ne!(baseline_exports.process_channels_events.unwrap() as usize,
        candidate_exports.process_channels_events.unwrap() as usize);
    for (module, path, sha, exports, capture_env) in [
        (&baseline, &baseline_path, baseline_sha, baseline_exports, "C246_BASELINE_CAPTURE"),
        (&candidate, &candidate_path, candidate_sha, candidate_exports, "C246_CANDIDATE_CAPTURE"),
    ] {
        assert_eq!(module.requirements().state_bytes, 32);
        assert_eq!(module.requirements().parameter_count, 1);
        let capture = PathBuf::from(env::var_os(capture_env).unwrap());
        assert!(capture.is_absolute());
        let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
        trace.write_all(b"MQC246\0\x01").unwrap();
        trace.write_all(sha.as_bytes()).unwrap();
        words(&mut trace, query(module));
        for caller in MODES {
            host_cases(&mut trace, module, path, caller);
            raw_successes(&mut trace, module, exports, caller);
            raw_refusals(&mut trace, module, exports, caller);
        }
        trace.flush().unwrap();
    }
}

#[test]
#[ignore = "Requires C251 admission and a fresh bounded replay plan"]
fn replay_held_llvm_o0_alternate_stereo_images() {
    let (ordinary_path, ordinary_sha, _ordinary_lease) = held(
        "C251_ALTERNATE_ORDINARY", "C251_ALTERNATE_ORDINARY_ADMISSION", "C251_ALTERNATE_ORDINARY_SHA");
    let (events_path, events_sha, _events_lease) = held(
        "C251_ALTERNATE_EVENTS", "C251_ALTERNATE_EVENTS_ADMISSION", "C251_ALTERNATE_EVENTS_SHA");
    for (direct, path, digest, destination) in [
        (false, ordinary_path, ordinary_sha, "C251_ALTERNATE_ORDINARY_CAPTURE"),
        (true, events_path, events_sha, "C251_ALTERNATE_EVENTS_CAPTURE"),
    ] {
        let module = unsafe { Module::load(&path) }.unwrap();
        let exports = unsafe { module.exports() };
        assert!(exports.process_channels.is_some());
        assert_eq!(module.event_requirements().is_some(), direct);
        let requirements = module.requirements();
        let shape = [requirements.abi_version, requirements.struct_size, requirements.state_bytes,
            requirements.state_align, requirements.parameter_count, requirements.input_count,
            requirements.output_count, requirements.max_frames, requirements.latency_frames,
            requirements.scratch_bytes, requirements.minimum_sample_rate, requirements.maximum_sample_rate];
        assert_eq!(shape, [1, 48, 32, 4, 1, 2, 2, 4096, 0, 0, 8000, 192000]);
        let capture = PathBuf::from(env::var_os(destination).unwrap());
        assert!(capture.is_absolute());
        let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
        trace.write_all(if direct { b"MQC246\0\x01" } else { b"MQC251A\x01" }).unwrap();
        trace.write_all(digest.as_bytes()).unwrap();
        if direct { words(&mut trace, query(&module)); } else { words(&mut trace, shape); }
        for caller in MODES {
            host_cases(&mut trace, &module, &path, caller);
            if direct {
                raw_successes(&mut trace, &module, exports, caller);
                raw_refusals(&mut trace, &module, exports, caller);
            }
        }
        trace.flush().unwrap();
    }
}
