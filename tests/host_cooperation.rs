use musicalqcompiler::{host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module};
use musicalqlang::host::{self as public_host, Event, Module};
use std::{path::{Path, PathBuf}, sync::OnceLock};

#[path = "support/cooperation.rs"]
mod support;
#[path = "fixtures/cooperation_held_out_data.rs"]
mod held_out;

const EFFECT_SOURCE: &str = include_str!("../examples/cooperation_effect.aud");
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const EFFECT_INPUT: [i32; 16] = [-8, 4, 16, -16, 2, 0, -4, 8, 20, -12, 1, -1, 0, 2, 4, -8];
const EFFECT_EVENTS: [(u32, u32, u32); 5] = [
    (4, 0, 0x3e800000), (4, 0, 0x3f800000),
    (9, 0, 0x3f000000), (15, 0, 0x3e800000), (15, 0, 0xbe800000),
];
const PARTITIONS: [&[usize]; 4] = [&[16], &[1; 16], &[3, 0, 5, 0, 8], &[2, 3, 1, 4, 6]];

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C010"))
        .join("host-cooperation").join(name)
}
fn words(samples: &[f32]) -> Vec<u32> { samples.iter().map(|v| v.to_bits()).collect() }
fn floats(bits: &[u32]) -> Vec<f32> { bits.iter().map(|v| f32::from_bits(*v)).collect() }
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, index, value)| Event { offset: *offset - start as u32, index: *index, value: f32::from_bits(*value) }).collect()
}
fn internal_events(events: &[Event]) -> Vec<ParameterEvent> {
    events.iter().map(|e| ParameterEvent { offset: e.offset, parameter: e.index, value: e.value }).collect()
}
fn parameter_at(initial: &[u32], events: &[(u32, u32, u32)], frames: usize) -> Vec<u32> {
    let mut result = initial.to_vec();
    for (offset, index, value) in events {
        if (*offset as usize) < frames { result[*index as usize] = *value; }
    }
    result
}
fn mxcsr() -> u32 {
    let mut result = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut result, options(nostack, preserves_flags)); }
    result
}
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode {
    fn install(value: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(value); } Self(old) }
}
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

// For this bounded fixture all values are exact multiples of 2^-24, every
// halving is integral, and every result has at most 24 significant bits. The
// oracle therefore uses integers and encodes the exact dyadic word directly.
// It neither executes floating arithmetic nor interprets frontend/Plan nodes.
fn dyadic_word(value: i64, exponent: i32) -> u32 {
    if value == 0 { return 0; }
    let sign = if value < 0 { 0x80000000 } else { 0 };
    let magnitude = value.unsigned_abs();
    let highest = 63 - magnitude.leading_zeros() as i32;
    let encoded_exponent = highest + exponent + 127;
    assert!((1..255).contains(&encoded_exponent));
    let significand = if highest <= 23 { magnitude << (23 - highest) }
        else { let shift = highest - 23; assert_eq!(magnitude & ((1 << shift) - 1), 0); magnitude >> shift };
    sign | (encoded_exponent as u32) << 23 | (significand as u32 & 0x7fffff)
}
fn effect_trace() -> (Vec<f32>, Vec<u32>, Vec<Vec<u32>>) {
    let mut memory = 0i64;
    let mut gain_quarters = 2i64;
    let mut input = Vec::new(); let mut output = Vec::new(); let mut state = Vec::new();
    for (frame, sixteenths) in EFFECT_INPUT.iter().enumerate() {
        for (offset, _, value) in EFFECT_EVENTS {
            if offset as usize == frame {
                gain_quarters = match value { 0x3e800000 => 1, 0x3f800000 => 4, 0x3f000000 => 2, 0xbe800000 => -1, _ => unreachable!() };
            }
        }
        let driven = *sixteenths as i64 * gain_quarters * (1 << 18);
        input.push(f32::from_bits(dyadic_word(*sixteenths as i64, -4)));
        output.push(dyadic_word(driven + memory, -24));
        assert_eq!(memory % 2, 0);
        memory = memory / 2 + driven;
        state.push(vec![dyadic_word(memory, -24)]);
    }
    (input, output, state)
}

fn effect() -> &'static support::Matrix {
    static MATRIX: OnceLock<Result<support::Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| support::Matrix::build(EFFECT_SOURCE, None, &directory("effect"))).as_ref().unwrap()
}
fn held() -> &'static support::Matrix {
    static MATRIX: OnceLock<Result<support::Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| support::Matrix::build(include_str!("../docs/development/C010/held-out.aud"), Some("PublicHeldOutEffect"), &directory("held-out"))).as_ref().unwrap()
}
fn rate_fixture() -> &'static support::Matrix {
    static MATRIX: OnceLock<Result<support::Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| support::Matrix::build("processor Rate { input x: f32; output y: f32; process { y = (x * 0.5) + (sample_rate / 8000.0); } }", None, &directory("rate"))).as_ref().unwrap()
}
fn check_mode(mode: u32, public: bool, processed: bool, context: &str) {
    let actual = mxcsr();
    if public && processed && mode & !0x3f == 0x9fc0 {
        assert_eq!(actual & !0x3f, mode & !0x3f, "{context}: public controls");
        assert_eq!(actual & mode & 0x3f, mode & 0x3f, "{context}: preexisting sticky flags");
    } else { assert_eq!(actual, mode, "{context}: complete caller mode"); }
}
fn public_state(matrix: &support::Matrix, instance: &public_host::Instance<'_>) -> Vec<u32> {
    instance.state_bits()[matrix.layout.state_range.clone()].to_vec()
}
fn public_parameters(matrix: &support::Matrix, instance: &public_host::Instance<'_>) -> Vec<u32> {
    instance.state_bits()[matrix.layout.parameter_range.clone()].to_vec()
}
fn trace(matrix: &support::Matrix, input: &[f32], expected_output: &[u32], initial_state: &[u32],
    states: &[Vec<u32>], initial_parameters: &[u32], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    assert_eq!(matrix.plan.state_initial, initial_state);
    assert_eq!(matrix.plan.parameter_initial, initial_parameters);
    for (label, artifact) in &matrix.internal {
        for execution in [ExecutionMode::Tick, ExecutionMode::Block] { for mode in MODES { for partition in partitions { for in_place in [false, true] {
            let context = format!("{label}/{execution:?}/{mode:x}/{partition:?}/in-place={in_place}");
            let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &matrix.plan, 48000.0, 16).unwrap() };
            instance.set_execution_mode(execution);
            let mut output = if in_place { input.to_vec() } else { vec![f32::from_bits(0x7fc01234); input.len()] };
            let mut start = 0;
            for frames in *partition {
                let end = start + frames;
                let before_state = instance.state().to_vec(); let before_parameters = words(instance.parameters());
                let local = internal_events(&local_events(events, start, end));
                let guard = CallerMode::install(mode);
                if in_place { instance.process_in_place(&mut output[start..end], &local).unwrap(); }
                else { instance.process_events(&input[start..end], &mut output[start..end], &local).unwrap(); }
                check_mode(mode, false, *frames != 0, &context); drop(guard);
                if *frames == 0 {
                    assert_eq!(instance.state(), before_state); assert_eq!(words(instance.parameters()), before_parameters);
                } else {
                    assert_eq!(instance.state(), states[end - 1], "{context}: state at {end}");
                    assert_eq!(words(instance.parameters()), parameter_at(initial_parameters, events, end), "{context}: params at {end}");
                }
                start = end;
            }
            assert_eq!(start, input.len()); assert_eq!(words(&output), expected_output, "{context}: output");
        }}}}
    }
    for (label, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() };
        for route in [0, 1, 2] { for mode in MODES { for partition in partitions {
            let context = format!("{label}/public-route={route}/{mode:x}/{partition:?}");
            let mut instance = module.instance(48000.0, 16).unwrap();
            instance.check_identity(&matrix.program, path).unwrap();
            matrix.layout.verify_header(&instance, 48000.0, 16).unwrap();
            assert_eq!(public_state(matrix, &instance), initial_state); assert_eq!(public_parameters(matrix, &instance), initial_parameters);
            let mut output = if route == 2 { input.to_vec() } else { vec![f32::from_bits(0x7fc01234); input.len()] };
            let mut start = 0;
            for frames in *partition {
                let end = start + frames; let before = instance.state_bits().to_vec();
                let local = local_events(events, start, end);
                let guard = CallerMode::install(mode);
                let status = match route {
                    0 => instance.process_events(Some(&input[start..end]), &mut output[start..end], &local),
                    1 => instance.process_events_by_splitting(Some(&input[start..end]), &mut output[start..end], &local),
                    2 => instance.process_events_in_place(&mut output[start..end], &local),
                    _ => unreachable!(),
                };
                assert_eq!(status, 0, "{context}: status"); check_mode(mode, true, *frames != 0, &context); drop(guard);
                if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: zero call"); }
                else {
                    assert_eq!(public_state(matrix, &instance), states[end - 1], "{context}: state at {end}");
                    assert_eq!(public_parameters(matrix, &instance), parameter_at(initial_parameters, events, end), "{context}: params at {end}");
                }
                matrix.layout.verify_header(&instance, 48000.0, 16).unwrap(); start = end;
            }
            assert_eq!(start, input.len()); assert_eq!(words(&output), expected_output, "{context}: output");
        }}}
    }
}

#[test]
fn f32_effect_matches_an_independent_integer_dyadic_event_timeline() {
    let (input, output, state) = effect_trace();
    trace(effect(), &input, &output, &[0x80000000], &state, &[0x3f000000], &EFFECT_EVENTS, &PARTITIONS);
}

#[test]
fn frozen_root_effect_and_typed_rest_voices_match_every_event_and_partition() {
    let states = held_out::STATES.iter().map(|v| v.to_vec()).collect::<Vec<_>>();
    trace(held(), &floats(&held_out::INPUT), &held_out::OUTPUT, &held_out::INITIAL_STATE,
        &states, &held_out::INITIAL_PARAMETERS, &held_out::EVENTS, &held_out::PARTITIONS);
    for frame in 0..held_out::INPUT.len() {
        assert_eq!(parameter_at(&held_out::INITIAL_PARAMETERS, &held_out::EVENTS, frame + 1), held_out::PARAMETERS[frame]);
    }
    assert_eq!(held_out::PARAMETERS.last().unwrap(), &held_out::FINAL_PARAMETERS);
}

#[test]
fn reset_retains_parameters_and_reprepare_restores_defaults_atomically() {
    let matrix = effect();
    for (label, artifact) in &matrix.internal { for execution in [ExecutionMode::Tick, ExecutionMode::Block] {
        let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &matrix.plan, 48000.0, 16).unwrap() };
        instance.set_execution_mode(execution); instance.parameters_mut()[0] = 0.25;
        let mut output = [0.0; 1]; instance.process(&[0.5], &mut output).unwrap();
        assert_eq!(words(&output), [0x3e000000], "{label}"); assert_eq!(instance.state(), [0x3e000000]);
        instance.reset(); assert_eq!(instance.state(), [0x80000000]); assert_eq!(words(instance.parameters()), [0x3e800000]);
        instance.process(&[0.5], &mut output).unwrap();
        let state = instance.state().to_vec(); let parameters = words(instance.parameters());
        for (rate, frames) in [(7999.0, 16), (192001.0, 16), (f32::NAN, 16), (f32::INFINITY, 16), (48000.0, 0), (48000.0, module::MAX_FRAMES + 1)] {
            assert!(instance.reprepare(rate, frames).is_err());
            assert_eq!(instance.state(), state); assert_eq!(words(instance.parameters()), parameters);
            assert_eq!(instance.sample_rate(), 48000.0); assert_eq!(instance.max_frames(), 16);
        }
        instance.reprepare(8000.0, 1).unwrap();
        assert_eq!(instance.state(), [0x80000000]); assert_eq!(words(instance.parameters()), [0x3f000000]);
        assert_eq!(instance.sample_rate(), 8000.0); assert_eq!(instance.max_frames(), 1);
        instance.process(&[0.5], &mut output).unwrap(); assert_eq!(words(&output), [0x3e800000]);
    }}
    for (label, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let mut instance = module.instance(48000.0, 16).unwrap();
        assert_eq!(instance.set_param(0, 0.25), 0); let mut output = [0.0; 1]; assert_eq!(instance.process(Some(&[0.5]), &mut output), 0);
        assert_eq!(words(&output), [0x3e000000], "{label}"); assert_eq!(public_state(matrix, &instance), [0x3e000000]);
        assert_eq!(instance.reset(), 0); assert_eq!(public_state(matrix, &instance), [0x80000000]); assert_eq!(public_parameters(matrix, &instance), [0x3e800000]);
        assert_eq!(instance.process(Some(&[0.5]), &mut output), 0); let before = instance.state_bits().to_vec();
        for (rate, frames) in [(7999.0, 16), (192001.0, 16), (f32::NAN, 16), (f32::INFINITY, 16), (48000.0, 0), (48000.0, 4097)] {
            assert_eq!(instance.prepare(rate, frames), 1); assert_eq!(instance.state_bits(), before);
        }
        assert_eq!(instance.prepare(8000.0, 1), 0); matrix.layout.verify_header(&instance, 8000.0, 1).unwrap();
        assert_eq!(public_state(matrix, &instance), [0x80000000]); assert_eq!(public_parameters(matrix, &instance), [0x3f000000]);
        assert_eq!(instance.process(Some(&[0.5]), &mut output), 0); assert_eq!(words(&output), [0x3e800000]);
    }
}

#[test]
fn checked_hosts_preflight_late_events_and_buffers_without_partial_writes() {
    let matrix = effect(); let input = [0.5; 17]; let sentinel = f32::from_bits(0x7fc01234);
    let invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 2, index: 0, value: -1.0 }];
    for (_, artifact) in &matrix.internal {
        let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &matrix.plan, 48000.0, 16).unwrap() };
        let state = instance.state().to_vec(); let params = words(instance.parameters()); let mut output = [sentinel; 17];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            assert_eq!(instance.process(&input, &mut output), Err(ProcessError::InvalidBuffers));
            assert_eq!(instance.process_events(&input[..2], &mut output[..2], &internal_events(&invalid)), Err(ProcessError::InvalidEvents));
            assert_eq!(instance.process(&[], &mut output[..2]), Err(ProcessError::InvalidBuffers));
            let too_many = vec![ParameterEvent { offset: 0, parameter: 0, value: 2.0 }; module::MAX_EVENTS + 1];
            assert_eq!(instance.process_events(&input[..2], &mut output[..2], &too_many), Err(ProcessError::InvalidEvents));
            assert_eq!(instance.process_events(&[], &mut [], &internal_events(&invalid[..1])), Err(ProcessError::InvalidEvents));
            check_mode(mode, false, false, "mq rejection"); drop(guard);
            assert_eq!(instance.state(), state); assert_eq!(words(instance.parameters()), params); assert_eq!(words(&output), [0x7fc01234; 17]);
        }
        let mut at_capacity = vec![ParameterEvent { offset: 0, parameter: 0, value: 2.0 }; module::MAX_EVENTS];
        at_capacity.last_mut().unwrap().value = 0.25;
        instance.process_events(&input[..1], &mut output[..1], &at_capacity).unwrap();
        assert_eq!(words(&output[..1]), [0x3e000000]); assert_eq!(instance.state(), [0x3e000000]);
        assert_eq!(words(instance.parameters()), [0x3e800000]);
    }
    for (_, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let mut instance = module.instance(48000.0, 16).unwrap();
        let before = instance.state_bits().to_vec(); let mut output = [sentinel; 17];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            assert_eq!(instance.process(Some(&input), &mut output), 2);
            assert_eq!(instance.process(None, &mut output[..2]), 3);
            assert_eq!(instance.process_events(Some(&input[..2]), &mut output[..2], &invalid), 4);
            assert_eq!(instance.process_events_by_splitting(Some(&input[..2]), &mut output[..2], &invalid), 4);
            let too_many = vec![Event { offset: 0, index: 0, value: 2.0 }; 4097];
            assert_eq!(instance.process_events(Some(&input[..2]), &mut output[..2], &too_many), 4);
            assert_eq!(instance.process_events(None, &mut [], &invalid[..1]), 4);
            check_mode(mode, true, false, "public rejection"); drop(guard);
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&output), [0x7fc01234; 17]);
        }
        let mut at_capacity = vec![Event { offset: 0, index: 0, value: 2.0 }; 4096];
        at_capacity.last_mut().unwrap().value = 0.25;
        assert_eq!(instance.process_events(Some(&input[..1]), &mut output[..1], &at_capacity), 0);
        assert_eq!(words(&output[..1]), [0x3e000000]); assert_eq!(public_state(matrix, &instance), [0x3e000000]);
        assert_eq!(public_parameters(matrix, &instance), [0x3e800000]);
    }
}

#[test]
fn raw_public_statuses_query_prepare_release_and_reactivation_are_explicit() {
    let matrix = effect();
    for (_, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let exports = unsafe { module.exports() };
        let mut query_words = [0xa5a5a5a5u32; 12];
        unsafe {
            assert_eq!((exports.query)(std::ptr::null_mut(), 48), 1);
            assert_eq!((exports.query)(query_words.as_mut_ptr().cast(), 47), 1); assert_eq!(query_words, [0xa5a5a5a5; 12]);
            assert_eq!((exports.query)(query_words.as_mut_ptr().cast(), 48), 0);
        }
        assert_eq!(query_words, [1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000]);
        let mut memory = [0xa5a5a5a5u32; 8]; let size = matrix.layout.state_bytes; let input = [0.5f32; 17]; let mut output = [f32::from_bits(0x7fc01234); 17];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            let before = memory;
            unsafe {
                assert_eq!((exports.prepare)(std::ptr::null_mut(), size, 48000.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size - 1, 48000.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 7999.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 0), 1);
                assert_eq!((exports.process)(std::ptr::null_mut(), input.as_ptr(), output.as_mut_ptr(), 1), 1);
                let misaligned_state = memory.as_mut_ptr().cast::<u8>().add(1).cast::<u32>();
                assert_eq!((exports.process)(misaligned_state, input.as_ptr(), output.as_mut_ptr(), 1), 1);
                assert_eq!((exports.process)(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1), 1);
            }
            assert_eq!(memory, before); assert_eq!(words(&output), [0x7fc01234; 17]);
            unsafe { assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 16), 0); }
            let prepared = memory;
            unsafe {
                assert_eq!((exports.set_param)(memory.as_mut_ptr(), 1, 2.0), 2);
                assert_eq!((exports.process)(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 17), 2);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), output.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0), 0);
            }
            assert_eq!(memory, prepared); assert_eq!(words(&output), [0x7fc01234; 17]);
            unsafe { assert_eq!((exports.release)(memory.as_mut_ptr()), 0); }
            let mut released = prepared; released[0] = 0; assert_eq!(memory, released);
            unsafe {
                assert_eq!((exports.reset)(memory.as_mut_ptr()), 1);
                assert_eq!((exports.set_param)(memory.as_mut_ptr(), 0, 2.0), 1);
                assert_eq!((exports.process)(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1), 1);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0), 1);
                assert_eq!((exports.release)(memory.as_mut_ptr()), 1);
            }
            assert_eq!(memory, released); assert_eq!(words(&output), [0x7fc01234; 17]);
            unsafe { assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 16), 0); }
            assert_eq!(memory, prepared); assert_eq!(memory[6..], [0xa5a5a5a5; 2]);
            check_mode(mode, true, false, "raw lifecycle"); drop(guard);
            // Leave the next iteration unprepared to test status 1 independently.
            memory = [0xa5a5a5a5; 8];
        }
    }
}

#[test]
fn raw_public_overlap_alignment_and_late_event_rejections_preserve_canaries() {
    let matrix = effect();
    for (_, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let exports = unsafe { module.exports() };
        let process_events = exports.process_events.unwrap(); let mut instance = module.instance(48000.0, 16).unwrap();
        let before = instance.state_bits().to_vec(); let state = instance.raw_state(); let mut buffer = [0.5f32; 8]; let original = words(&buffer);
        let input = [0.5f32; 4]; let invalid_lists = [
            vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 4, index: 0, value: -1.0 }],
            vec![Event { offset: 2, index: 0, value: 2.0 }, Event { offset: 1, index: 0, value: -1.0 }],
            vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 1, index: 1, value: -1.0 }],
            vec![Event { offset: 0, index: 0, value: 2.0 }; 4097],
        ];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!((exports.process)(state, buffer.as_ptr(), buffer.as_mut_ptr().add(1), 3), 3);
                assert_eq!((exports.process)(state, state.cast(), buffer.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(state, input.as_ptr(), state.cast(), 1), 3);
                let misaligned = buffer.as_mut_ptr().cast::<u8>().add(1).cast::<f32>();
                assert_eq!((exports.process)(state, input.as_ptr(), misaligned, 1), 3);
                assert_eq!((exports.process)(state, misaligned.cast_const(), buffer.as_mut_ptr(), 1), 3);
                assert_eq!(process_events(state, input.as_ptr(), buffer.as_mut_ptr(), 4, std::ptr::null(), 1), 4);
                let misaligned_event = invalid_lists[0].as_ptr().cast::<u8>().add(1).cast::<Event>();
                assert_eq!(process_events(state, input.as_ptr(), buffer.as_mut_ptr(), 4, misaligned_event, 1), 4);
                assert_eq!(process_events(state, input.as_ptr(), buffer.as_mut_ptr(), 4, state.cast(), 1), 4);
                assert_eq!(process_events(state, input.as_ptr(), buffer.as_mut_ptr(), 4, buffer.as_ptr().cast(), 1), 4);
                for events in &invalid_lists { assert_eq!(process_events(state, input.as_ptr(), buffer.as_mut_ptr(), 4, events.as_ptr(), events.len() as u32), 4); }
                assert_eq!(process_events(state, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0), 0);
            }
            check_mode(mode, true, false, "raw alias/event rejection"); drop(guard);
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&buffer), original);
        }
    }
}

#[test]
fn genuine_eventless_export_fixture_splits_and_half_extension_is_rejected() {
    let matrix = effect(); let module = unsafe { matrix.load_public(&matrix.eventless).unwrap() };
    assert!(module.event_requirements().is_none()); let exports = unsafe { module.exports() };
    assert!(exports.query_events.is_none()); assert!(exports.process_events.is_none());
    assert!(unsafe { Module::load(&matrix.half_events) }.is_err());
    let (input, expected, states) = effect_trace();
    for mode in MODES { for partition in PARTITIONS {
        let mut instance = module.instance(48000.0, 16).unwrap(); let initial = instance.state_bits().to_vec();
        let mut untouched = [f32::from_bits(0x7fc01234); 1]; let guard = CallerMode::install(mode);
        assert_eq!(instance.process_events(Some(&input[..1]), &mut untouched, &[]), 1);
        assert_eq!(instance.process_events_in_place(&mut untouched, &[]), 1);
        check_mode(mode, true, false, "missing extension"); drop(guard);
        assert_eq!(instance.state_bits(), initial); assert_eq!(words(&untouched), [0x7fc01234]);
        let mut output = vec![f32::from_bits(0x7fc01234); 16]; let mut start = 0;
        for frames in partition {
            let end = start + frames; let before = instance.state_bits().to_vec(); let events = local_events(&EFFECT_EVENTS, start, end);
            let guard = CallerMode::install(mode);
            assert_eq!(instance.process_events_by_splitting(Some(&input[start..end]), &mut output[start..end], &events), 0);
            check_mode(mode, true, *frames != 0, "eventless splitter"); drop(guard);
            if *frames == 0 { assert_eq!(instance.state_bits(), before); }
            else { assert_eq!(public_state(matrix, &instance), states[end - 1]); }
            start = end;
        }
        assert_eq!(start, 16); assert_eq!(words(&output), expected);
        assert_eq!(public_parameters(matrix, &instance), parameter_at(&[0x3f000000], &EFFECT_EVENTS, 16));
        let before = instance.state_bits().to_vec(); let invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 16, index: 0, value: 1.0 }];
        let output_before = words(&output);
        assert_eq!(instance.process_events_by_splitting(Some(&input), &mut output, &invalid), 4);
        assert_eq!(instance.state_bits(), before); assert_eq!(words(&output), output_before);
    }}
}

#[test]
fn rate_endpoints_layout_and_exact_mq_admission_remain_distinct_contracts() {
    assert_eq!(std::mem::size_of::<public_host::Requirements>(), 48); assert_eq!(std::mem::align_of::<public_host::Requirements>(), 4);
    assert_eq!(std::mem::size_of::<public_host::EventRequirements>(), 20); assert_eq!(std::mem::size_of::<Event>(), 12);
    assert_eq!(std::mem::align_of::<Event>(), 4);
    assert_eq!(std::mem::offset_of!(Event, offset), 0); assert_eq!(std::mem::offset_of!(Event, index), 4); assert_eq!(std::mem::offset_of!(Event, value), 8);
    let matrix = effect(); assert_eq!(matrix.layout.state_range, 4..5); assert_eq!(matrix.layout.parameter_range, 5..6); assert_eq!(matrix.layout.state_bytes, 24);
    let mut wrong = matrix.plan.clone(); wrong.parameter_initial[0] = 0x3e800000; wrong.verify().unwrap();
    for (_, artifact) in &matrix.internal { assert!(unsafe { Instance::load(&artifact.dll, &wrong, 48000.0) }.is_err()); }
    // The public fingerprint deliberately excludes defaults and executable
    // operations. This accepted layout tag must never be promoted to the full
    // exact semantic admission guarantee supplied by the mq descriptor.
    let mut same_layout = matrix.program.clone(); same_layout.params[0].initial = musicalqlang::ir::Value::F32(0.25);
    for (_, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let instance = module.instance(48000.0, 16).unwrap();
        instance.check_identity(&same_layout, path).unwrap(); assert_eq!(instance.state_bits()[3], matrix.layout.fingerprint);
        let events = module.event_requirements().unwrap(); assert_eq!((events.version, events.struct_size, events.event_size, events.event_align, events.capacity), (1, 20, 12, 4, 4096));
    }
    let matrix = rate_fixture();
    for (rate, expected) in [(8000.0, 0x3fa00000), (48000.0, 0x40c80000), (192000.0, 0x41c20000)] {
        for (_, artifact) in &matrix.internal { for execution in [ExecutionMode::Tick, ExecutionMode::Block] {
            let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &matrix.plan, rate, 1).unwrap() }; instance.set_execution_mode(execution);
            let mut output = [0.0]; instance.process(&[0.5], &mut output).unwrap(); assert_eq!(words(&output), [expected]);
        }}
        for (_, path) in &matrix.public {
            let module = unsafe { matrix.load_public(path).unwrap() }; let mut instance = module.instance(rate, 1).unwrap();
            matrix.layout.verify_header(&instance, rate, 1).unwrap(); let mut output = [0.0]; assert_eq!(instance.process(Some(&[0.5]), &mut output), 0); assert_eq!(words(&output), [expected]);
        }
    }
    let matrix = effect(); let input = vec![0.0; 4096];
    for (_, artifact) in &matrix.internal {
        let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &matrix.plan, 48000.0, 4096).unwrap() };
        let mut output = vec![1.0; 4096]; instance.process(&input, &mut output).unwrap();
        assert_eq!(words(&output), vec![0; 4096]); assert_eq!(instance.state(), [0]);
    }
    for (_, path) in &matrix.public {
        let module = unsafe { matrix.load_public(path).unwrap() }; let mut instance = module.instance(48000.0, 4096).unwrap();
        matrix.layout.verify_header(&instance, 48000.0, 4096).unwrap();
        let mut output = vec![1.0; 4096]; assert_eq!(instance.process(Some(&input), &mut output), 0);
        assert_eq!(words(&output), vec![0; 4096]); assert_eq!(public_state(matrix, &instance), [0]);
    }
}
