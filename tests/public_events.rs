//! C012: compiler-generated event exports execute through the pinned real host.
//! Expectations are frozen source-independent words or integer dyadic arithmetic.
use musicalqcompiler::{artifact::Backend, native_public, plan::Plan, public};
use musicalqlang::{host::{self, Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/cooperation_held_out_data.rs"]
mod held_out;
#[path = "fixtures/public_held_out_data.rs"]
mod no_input_words;
#[path = "fixtures/public_events_held_out_data.rs"]
mod event_words;

const EFFECT: &str = include_str!("../examples/cooperation_effect.aud");
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01234;
const MAGIC: u32 = 1096107009;
const EFFECT_INPUT: [i32; 16] = [-8, 4, 16, -16, 2, 0, -4, 8, 20, -12, 1, -1, 0, 2, 4, -8];
const EFFECT_EVENTS: [(u32, u32, u32); 5] = [
    (4, 0, 0x3e800000), (4, 0, 0x3f800000), (9, 0, 0x3f000000),
    (15, 0, 0x3e800000), (15, 0, 0xbe800000),
];
const EFFECT_PARTITIONS: [&[usize]; 4] = [&[16], &[1; 16], &[0, 3, 0, 5, 0, 8, 0], &[2, 3, 1, 4, 6]];

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C012"))
        .join("public-events").join(name)
}
fn words(samples: &[f32]) -> Vec<u32> { samples.iter().map(|value| value.to_bits()).collect() }
fn floats(bits: &[u32]) -> Vec<f32> { bits.iter().copied().map(f32::from_bits).collect() }
fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode {
    fn install(value: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(value); } Self(old) }
}
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

struct Matrix { program: Program, plan: Plan, artifacts: Vec<(String, public::Artifact)> }
impl Matrix {
    fn build(source: &str, entry: Option<&str>, name: &str) -> Result<Self, String> {
        let program = musicalqlang::compile(source, entry).map_err(|error| error.to_string())?;
        let plan = Plan::lower(&program)?;
        let root = directory(name);
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        fs::write(root.join("source.aud"), source).map_err(|error| error.to_string())?;
        fs::write(root.join("program.txt"), format!("{program:#?}")).map_err(|error| error.to_string())?;
        fs::write(root.join("plan.txt"), plan.dump()).map_err(|error| error.to_string())?;
        let mut artifacts = Vec::new();
        for (backend, opt) in [(Backend::Native, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)] {
            let label = format!("{}-O{opt}", backend.name());
            artifacts.push((label.clone(), public::build_with_events(&program, backend, &root.join(label), opt)?));
        }
        Ok(Self { program, plan, artifacts })
    }
}
fn effect() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(EFFECT, None, "effect")).as_ref().unwrap()
}
fn held() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(include_str!("../docs/development/C010/held-out.aud"), Some("PublicHeldOutEffect"), "held-out")).as_ref().unwrap()
}
fn no_input() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(include_str!("../docs/development/C011/held-out-v2.aud"), None, "no-input")).as_ref().unwrap()
}
fn fresh() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(include_str!("../docs/development/C012/held-out.aud"), None, "fresh")).as_ref().unwrap()
}
fn state<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4..4 + matrix.plan.state_initial.len()]
}
fn parameters<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4 + matrix.plan.state_initial.len()..]
}
fn check_header(matrix: &Matrix, artifact: &public::Artifact, instance: &host::Instance<'_>, rate: u32, capacity: u32) {
    assert_eq!(instance.state_bits().len(), 4 + matrix.plan.state_initial.len() + matrix.plan.parameter_initial.len());
    assert_eq!(&instance.state_bits()[..4], &[MAGIC, capacity, (rate as f32).to_bits(), artifact.layout.fingerprint]);
    assert_eq!(artifact.layout.parameter_offset as usize, (4 + matrix.plan.state_initial.len()) * 4);
    assert_eq!(artifact.layout.state_bytes as usize, instance.state_bits().len() * 4);
}
fn check_event_requirements(module: &Module) {
    let requirements = module.event_requirements().expect("paired event exports must be loaded by the real host");
    assert_eq!([requirements.version, requirements.struct_size, requirements.event_size, requirements.event_align, requirements.capacity], [1, 20, 12, 4, 4096]);
    let exports = unsafe { module.exports() };
    assert!(exports.query_events.is_some()); assert!(exports.process_events.is_some());
}
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, index, value)| Event { offset: *offset - start as u32, index: *index, value: f32::from_bits(*value) }).collect()
}
fn parameter_rows(initial: &[u32], events: &[(u32, u32, u32)], frames: usize) -> Vec<Vec<u32>> {
    let mut result = Vec::new(); let mut current = initial.to_vec();
    for frame in 0..frames {
        for (offset, index, value) in events {
            if *offset as usize == frame { current[*index as usize] = *value; }
        }
        result.push(current.clone());
    }
    result
}

#[derive(Clone, Copy, Debug)]
enum Route { Native, InPlace, Split }
fn trace_module(matrix: &Matrix, artifact: &public::Artifact, dll: &Path, label: &str, rate: u32,
    input: Option<&[f32]>, expected: &[u32], states: &[Vec<u32>], parameter_words: &[Vec<u32>],
    events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    let module = unsafe { Module::load(dll).unwrap() }; check_event_requirements(&module);
    assert_eq!(states.len(), expected.len()); assert_eq!(parameter_words.len(), expected.len());
    assert_eq!(matrix.program.has_input(), input.is_some());
    for mode in MODES { for partition in partitions { for route in [Route::Native, Route::InPlace, Route::Split] {
        let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{route:?}");
        let capacity = expected.len() as u32;
        let mut instance = module.instance(rate as f32, capacity).unwrap();
        instance.check_identity(&matrix.program, dll).unwrap();
        check_header(matrix, artifact, &instance, rate, capacity);
        assert_eq!(state(matrix, &instance), matrix.plan.state_initial);
        assert_eq!(parameters(matrix, &instance), matrix.plan.parameter_initial);
        let mut output = match (route, input) { (Route::InPlace, Some(samples)) => samples.to_vec(),
            _ => vec![f32::from_bits(SENTINEL); expected.len()] };
        let mut start = 0;
        for frames in *partition {
            let end = start + frames; let before = instance.state_bits().to_vec();
            let local = local_events(events, start, end);
            let guard = CallerMode::install(mode);
            let status = match route {
                Route::Native => instance.process_events(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::InPlace => instance.process_events_in_place(&mut output[start..end], &local),
                Route::Split => instance.process_events_by_splitting(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
            };
            let restored = mxcsr(); drop(guard);
            assert_eq!(status, 0, "{context}: frame {end}"); assert_eq!(restored, mode, "{context}: full caller word");
            if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: empty callback"); }
            else {
                assert_eq!(state(matrix, &instance), states[end - 1], "{context}: state at {end}");
                assert_eq!(parameters(matrix, &instance), parameter_words[end - 1], "{context}: parameter at {end}");
                assert_eq!(words(&output[start..end]), expected[start..end], "{context}: samples through {end}");
            }
            check_header(matrix, artifact, &instance, rate, capacity); start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}: complete samples");
    }}}
}
fn trace(matrix: &Matrix, rate: u32, input: Option<&[f32]>, expected: &[u32], states: &[Vec<u32>],
    parameter_words: &[Vec<u32>], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    for (label, artifact) in &matrix.artifacts {
        trace_module(matrix, artifact, &artifact.dll, label, rate, input, expected, states, parameter_words, events, partitions);
    }
}

// Exact integer-to-binary32 encoding. No float arithmetic, Plan walk or backend
// execution is used to derive the dyadic effect oracle.
fn dyadic_word(value: i64, exponent: i32) -> u32 {
    if value == 0 { return 0; }
    let sign = if value < 0 { 0x80000000 } else { 0 };
    let magnitude = value.unsigned_abs(); let highest = 63 - magnitude.leading_zeros() as i32;
    let encoded_exponent = highest + exponent + 127; assert!((1..255).contains(&encoded_exponent));
    let significand = if highest <= 23 { magnitude << (23 - highest) }
        else { let shift = highest - 23; assert_eq!(magnitude & ((1 << shift) - 1), 0); magnitude >> shift };
    sign | (encoded_exponent as u32) << 23 | (significand as u32 & 0x7fffff)
}
fn effect_trace() -> (Vec<f32>, Vec<u32>, Vec<Vec<u32>>) {
    let mut memory = 0i64; let mut gain_quarters = 2i64;
    let mut input = Vec::new(); let mut output = Vec::new(); let mut states = Vec::new();
    for (frame, sixteenths) in EFFECT_INPUT.iter().enumerate() {
        for (offset, _, value) in EFFECT_EVENTS {
            if offset as usize == frame {
                gain_quarters = match value { 0x3e800000 => 1, 0x3f800000 => 4, 0x3f000000 => 2, 0xbe800000 => -1, _ => unreachable!() };
            }
        }
        let driven = *sixteenths as i64 * gain_quarters * (1 << 18);
        input.push(f32::from_bits(dyadic_word(*sixteenths as i64, -4)));
        output.push(dyadic_word(driven + memory, -24));
        assert_eq!(memory % 2, 0); memory = memory / 2 + driven;
        states.push(vec![dyadic_word(memory, -24)]);
    }
    (input, output, states)
}

#[test]
fn generated_native_events_match_dyadic_effect_splitter_and_real_host_in_place() {
    let matrix = effect(); let (input, output, states) = effect_trace();
    assert_eq!(matrix.plan.state_initial, [0x80000000]); assert_eq!(matrix.plan.parameter_initial, [0x3f000000]);
    trace(matrix, 48000, Some(&input), &output, &states,
        &parameter_rows(&[0x3f000000], &EFFECT_EVENTS, 16), &EFFECT_EVENTS, &EFFECT_PARTITIONS);
}

#[test]
fn generated_native_events_match_frozen_typed_voices_and_no_input_rate_oracles() {
    assert_eq!(held_out::SOURCE_SHA256, "517b84777dad922f83f085a0c6218153a48d3dc64a390ccdf14d4d6a6216a8c3");
    assert_eq!(held_out::MANIFEST_SHA256, "9089d5d3e97833f39f49673fc1ca3db78be7c95a9a064fe1f183189aad349867");
    let matrix = held(); assert_eq!(matrix.plan.state_initial, held_out::INITIAL_STATE);
    assert_eq!(matrix.plan.parameter_initial, held_out::INITIAL_PARAMETERS);
    assert_eq!(held_out::PARAMETERS[15], held_out::FINAL_PARAMETERS);
    let states = held_out::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = held_out::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    assert_eq!(params, parameter_rows(&held_out::INITIAL_PARAMETERS, &held_out::EVENTS, 16));
    trace(matrix, 48000, Some(&floats(&held_out::INPUT)), &held_out::OUTPUT, &states, &params, &held_out::EVENTS, &held_out::PARTITIONS);
    assert_eq!(no_input_words::SOURCE_SHA256, "5f3974bafca2e5748828cc604ce531fc9fec617fe591bbd6971d9b5d1d0f291d");
    assert_eq!(no_input_words::MANIFEST_SHA256, "b2097e6cf1cfe43c2613f42e994fcb210b7a5ad2c7cb8550538f0fbc89462f18");
    let matrix = no_input(); assert!(!matrix.program.has_input());
    assert_eq!(matrix.plan.state_initial, no_input_words::INITIAL_STATE);
    assert_eq!(matrix.plan.parameter_initial, no_input_words::INITIAL_PARAMETERS);
    let states = no_input_words::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = no_input_words::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for (rate, output) in no_input_words::RATES {
        trace(matrix, rate, None, &output, &states, &params, &no_input_words::EVENTS, &no_input_words::PARTITIONS);
    }
}

#[test]
fn fresh_frozen_oracle_and_capacity_endpoints_match_native_events_and_host_splitter() {
    assert_eq!(event_words::SOURCE_SHA256, "506448006cc145e6fcfc88295f21e5243dc419e7833a5727456de677d3ecdea5");
    assert_eq!(event_words::MANIFEST_SHA256, "57bab054a0594891d4709261a7177e19be11e0ac5d4137d67418660166d9fe17");
    let matrix = fresh(); assert_eq!(matrix.plan.state_initial, event_words::INITIAL_STATE);
    assert_eq!(matrix.plan.parameter_initial, event_words::INITIAL_PARAMETERS);
    let states = event_words::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = event_words::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    assert_eq!(params, parameter_rows(&event_words::INITIAL_PARAMETERS, &event_words::EVENTS, 8));
    for (rate, output) in event_words::RATES {
        trace(matrix, rate, Some(&floats(&event_words::INPUT)), &output, &states, &params, &event_words::EVENTS, &event_words::PARTITIONS);
    }
    // The last admitted sample has 4096 same-offset events. Prefix input is +0,
    // the final input is 0.5, and the final event selects gain 0.25: every earlier
    // sample/state is +0 and the final sample/state is exactly 0.125.
    let matrix = effect();
    let mut input = vec![0.0; 4096]; input[4095] = 0.5;
    let mut events = vec![Event { offset: 4095, index: 0, value: 2.0 }; 4096];
    events[4095].value = 0.25;
    let mut expected = vec![0; 4096]; expected[4095] = 0x3e000000;
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; check_event_requirements(&module);
        for mode in MODES { for route in [Route::Native, Route::InPlace, Route::Split] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            let mut output = match route { Route::InPlace => input.clone(), _ => vec![f32::from_bits(SENTINEL); 4096] };
            let guard = CallerMode::install(mode);
            let status = match route {
                Route::Native => instance.process_events(Some(&input), &mut output, &events),
                Route::InPlace => instance.process_events_in_place(&mut output, &events),
                Route::Split => instance.process_events_by_splitting(Some(&input), &mut output, &events),
            };
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}/{route:?}: capacity caller word");
            assert_eq!(status, 0); assert_eq!(words(&output), expected); assert_eq!(state(matrix, &instance), [0x3e000000]);
            assert_eq!(parameters(matrix, &instance), [0x3e800000]); check_header(matrix, artifact, &instance, 48000, 4096);
            let before = instance.state_bits().to_vec();
            let mut too_many_samples = vec![f32::from_bits(SENTINEL); 4097];
            let too_many_events = vec![Event { offset: 0, index: 0, value: 2.0 }; 4097];
            let guard = CallerMode::install(mode);
            assert_eq!(instance.process_events(None, &mut too_many_samples, &too_many_events), 2);
            assert_eq!(instance.process_events_in_place(&mut too_many_samples, &too_many_events), 2);
            assert_eq!(instance.process_events_by_splitting(None, &mut too_many_samples, &too_many_events), 2);
            let mut one = [f32::from_bits(SENTINEL)];
            assert_eq!(instance.process_events(Some(&input[..1]), &mut one, &too_many_events), 4);
            assert_eq!(instance.process_events_in_place(&mut one, &too_many_events), 4);
            assert_eq!(instance.process_events_by_splitting(Some(&input[..1]), &mut one, &too_many_events), 4);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}/{route:?}: over-capacity caller word");
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&one), [SENTINEL]);
            assert_eq!(words(&too_many_samples), vec![SENTINEL; 4097]);
        }}
    }
}

#[test]
fn event_query_lifecycle_and_raw_status_precedence_are_atomic() {
    assert_eq!(std::mem::size_of::<host::EventRequirements>(), 20);
    assert_eq!(std::mem::align_of::<host::EventRequirements>(), 4);
    assert_eq!(std::mem::size_of::<Event>(), 12); assert_eq!(std::mem::align_of::<Event>(), 4);
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; check_event_requirements(&module);
        let exports = unsafe { module.exports() }; let query = exports.query_events.unwrap(); let process = exports.process_events.unwrap();
        for mode in MODES {
            let mut query_words = [0xa5a5a5a5u32; 18]; let mut memory = [0xa5a5a5a5u32; 8];
            let input = [0.5; 17]; let mut output = [f32::from_bits(SENTINEL); 17];
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!(query(std::ptr::null_mut(), 20), 1);
                assert_eq!(query(query_words.as_mut_ptr().cast(), 19), 1);
                assert_eq!(query(query_words.as_mut_ptr().cast::<u8>().add(1).cast(), 20), 1);
            }
            assert_eq!(query_words, [0xa5a5a5a5; 18]);
            unsafe { assert_eq!(query(query_words.as_mut_ptr().cast(), 20), 0); }
            assert_eq!(&query_words[..5], &[1, 20, 12, 4, 4096]); assert_eq!(&query_words[5..], &[0xa5a5a5a5; 13]);
            query_words = [0xa5a5a5a5; 18];
            // The size argument is capacity, not an instruction to write extra
            // words: the query always writes its five-word structure only.
            unsafe { assert_eq!(query(query_words.as_mut_ptr().cast(), 64), 0); }
            assert_eq!(&query_words[..5], &[1, 20, 12, 4, 4096]); assert_eq!(&query_words[5..], &[0xa5a5a5a5; 13]);
            unsafe {
                assert_eq!(process(std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(), 17, std::ptr::null(), 4097), 1);
                assert_eq!(process(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1, std::ptr::null(), 0), 1);
            }
            assert_eq!(memory, [0xa5a5a5a5; 8]); assert_eq!(words(&output), [SENTINEL; 17]);
            unsafe { assert_eq!((exports.prepare)(memory.as_mut_ptr(), artifact.layout.state_bytes, 48000.0, 16), 0); }
            let prepared = memory;
            unsafe {
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 17, std::ptr::null(), 4097), 2);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 1, std::ptr::null(), 4097), 4);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 1, std::ptr::null(), 1), 4);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 1, std::ptr::null(), 0), 3);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0), 0);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 1), 4);
            }
            let invalid = [
                vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 2, index: 0, value: -1.0 }],
                vec![Event { offset: 1, index: 0, value: 2.0 }, Event { offset: 0, index: 0, value: -1.0 }],
                vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 1, index: 1, value: -1.0 }],
            ];
            for events in &invalid {
                unsafe {
                    assert_eq!(process(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 2, events.as_ptr(), events.len() as u32), 4);
                    assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 2, events.as_ptr(), events.len() as u32), 4);
                }
                assert_eq!(memory, prepared, "{label}: late invalid event must not apply earlier events");
                assert_eq!(words(&output), [SENTINEL; 17]);
            }
            for (index, bad) in [(0, 0), (1, 0), (1, 4097), (2, 7999.0f32.to_bits()), (2, f32::NAN.to_bits()), (3, artifact.layout.fingerprint ^ 1)] {
                memory = prepared; memory[index] = bad; let invalid_header = memory;
                unsafe { assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 17, std::ptr::null(), 4097), 1); }
                assert_eq!(memory, invalid_header); assert_eq!(words(&output), [SENTINEL; 17]);
            }
            memory = prepared;
            let event = [Event { offset: 0, index: 0, value: 0.25 }];
            unsafe { assert_eq!(process(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1, event.as_ptr(), 1), 0); }
            assert_eq!(output[0].to_bits(), 0x3e000000); assert_eq!(memory[4], 0x3e000000); assert_eq!(memory[5], 0x3e800000);
            unsafe { assert_eq!((exports.reset)(memory.as_mut_ptr()), 0); }
            assert_eq!(memory[4], 0x80000000); assert_eq!(memory[5], 0x3e800000);
            let before_release = memory;
            unsafe { assert_eq!((exports.release)(memory.as_mut_ptr()), 0); }
            let mut released = before_release; released[0] = 0; assert_eq!(memory, released);
            unsafe {
                assert_eq!(process(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1, event.as_ptr(), 1), 1);
                assert_eq!(process(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), artifact.layout.state_bytes, 48000.0, 16), 0);
            }
            assert_eq!(memory, prepared); assert_eq!(&memory[6..], &[0xa5a5a5a5; 2]);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: query/lifecycle/rejection full word");
        }
    }
}

#[test]
fn event_placement_alias_rules_and_exceptional_value_transport_preserve_full_caller_word() {
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let exports = unsafe { module.exports() };
        let process = exports.process_events.unwrap();
        let event = [Event { offset: 0, index: 0, value: 0.25 }];
        let input = [0.5f32; 4];
        for mode in MODES {
            let mut instance = module.instance(48000.0, 16).unwrap(); let before = instance.state_bits().to_vec();
            let pointer = instance.raw_state(); let mut buffer = [0.5f32; 8]; let original = words(&buffer);
            let mut output_event_words = [0u32, 0, 0x3e800000, 0xa5a5a5a5]; let original_events = output_event_words;
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, event.as_ptr().cast::<u8>().add(1).cast(), 1), 4);
                // Unmapped integer addresses are guard witnesses only. Both
                // must be rejected on range/extent before any record access.
                let below_user_range = std::ptr::without_provenance::<Event>(0x1000);
                let crossing_user_end = std::ptr::without_provenance::<Event>(0x800000000000usize - 8);
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, below_user_range, 1), 4);
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, crossing_user_end, 1), 4);
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, below_user_range, u32::MAX), 4);
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, pointer.cast(), 1), 4);
                assert_eq!(process(pointer, input.as_ptr(), output_event_words.as_mut_ptr().cast(), 1, output_event_words.as_ptr().cast(), 1), 4);
                assert_eq!(process(pointer, input.as_ptr(), output_event_words.as_mut_ptr().add(2).cast(), 1, output_event_words.as_ptr().cast(), 1), 4);
                assert_eq!(process(pointer, buffer.as_ptr(), buffer.as_mut_ptr().add(1), 3, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer, buffer.as_ptr().add(1), buffer.as_mut_ptr(), 3, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer, pointer.cast(), buffer.as_mut_ptr(), 1, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer, input.as_ptr(), pointer.cast(), 1, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr().cast::<u8>().add(1).cast(), 1, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer, input.as_ptr().cast::<u8>().add(1).cast(), buffer.as_mut_ptr(), 1, event.as_ptr(), 1), 3);
                assert_eq!(process(pointer.cast::<u8>().add(1).cast(), input.as_ptr(), buffer.as_mut_ptr(), 1, event.as_ptr(), 1), 1);
            }
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&buffer), original); assert_eq!(output_event_words, original_events);
            // Zero count ignores even a pointer that is misaligned and aliases state.
            unsafe { assert_eq!(process(pointer, input.as_ptr(), buffer.as_mut_ptr(), 1, pointer.cast::<u8>().add(1).cast(), 0), 0); }
            assert_eq!(buffer[0].to_bits(), 0x3e800000); assert_eq!(state(matrix, &instance), [0x3e800000]);
            assert_eq!(instance.reset(), 0);
            // Event records may overlap readonly input. This allocated four-word
            // backing is interpreted as both samples and one valid event: the
            // first two +0 inputs yield +0, then input 0.25 yields 0.0625.
            let shared_words = [0u32, 0, 0x3e800000, 0]; let shared_before = shared_words;
            let mut output = [f32::from_bits(SENTINEL); 3];
            unsafe { assert_eq!(process(pointer, shared_words.as_ptr().cast(), output.as_mut_ptr(), 3, shared_words.as_ptr().cast(), 1), 0); }
            assert_eq!(shared_words, shared_before); assert_eq!(words(&output), [0, 0, 0x3d800000]);
            assert_eq!(state(matrix, &instance), [0x3d800000]); assert_eq!(parameters(matrix, &instance), [0x3e800000]);
            // Values are transported bit-for-bit. Exceptional arithmetic output
            // is intentionally not assigned a portable payload expectation.
            for payload in [0, 0x80000000, 0x7fc12345, 0x7f812345, 1, 0x80000001] {
                assert_eq!(instance.reset(), 0);
                let events = [Event { offset: 0, index: 0, value: f32::from_bits(payload) }];
                assert_eq!(instance.process_events(Some(&input[..1]), &mut output[..1], &events), 0);
                assert_eq!(parameters(matrix, &instance), [payload], "{label}: exceptional event value word");
            }
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: placement/value full word");
        }
    }
    // A no-input module ignores the input pointer completely, including a
    // misaligned pointer into its own state. Its event/output rules still apply.
    let matrix = no_input();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let process = unsafe { module.exports() }.process_events.unwrap();
        for mode in MODES {
            let mut instance = module.instance(48000.0, 8).unwrap(); let pointer = instance.raw_state();
            let event = [Event { offset: 0, index: 0, value: f32::from_bits(0x80000000) }];
            let mut output = [f32::from_bits(SENTINEL)]; let guard = CallerMode::install(mode);
            unsafe { assert_eq!(process(pointer, pointer.cast::<u8>().add(1).cast(), output.as_mut_ptr(), 1, event.as_ptr(), 1), 0); }
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: ignored input full word");
            assert_eq!(words(&output), [0x80000000]); assert_eq!(state(matrix, &instance), no_input_words::STATES[0]);
        }
    }
}

fn json_string(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch { '\\' => output.push_str("\\\\"), '"' => output.push_str("\\\""), '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"), '\t' => output.push_str("\\t"), _ => output.push(ch) }
    }
    output.push('"'); output
}
fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap();
    fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.txt")), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"),
        result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    result
}

#[test]
fn opt_in_event_cli_matches_api_and_unsupported_or_overbound_requests_emit_nothing() {
    let matrix = fresh(); let layout = public::Layout::new(&matrix.program, &matrix.plan).unwrap();
    assert_eq!(public::event_frame_bytes(&matrix.plan, &layout).unwrap(), layout.frame_bytes + 32);
    for field in 0..4 {
        let mut malformed = layout.clone();
        match field { 0 => malformed.state_bytes += 4, 1 => malformed.parameter_offset += 4,
            2 => malformed.fingerprint ^= 1 << 20, 3 => malformed.frame_bytes += 16, _ => unreachable!() }
        assert!(public::emit_llvm_with_events(&matrix.plan, &malformed).is_err());
        assert!(native_public::encode_with_events(&matrix.plan, &malformed).is_err());
    }
    let unsupported = directory("rejected-native-allocated"); assert!(!unsupported.exists());
    let error = public::build_with_events(&matrix.program, Backend::NativeAllocated, &unsupported, 3).err().unwrap();
    assert!(error.contains("native-allocated"), "{error}"); assert!(!unsupported.exists());
    // Add inert constants to a valid Program until the ordinary frame reaches
    // 4072 bytes. The ordinary public layout remains admitted; +32 for the event
    // path is 4104 and must reject before any directory, assembler or linker.
    let mut near_program = matrix.program.clone();
    let constant = near_program.nodes.iter().find(|node| matches!(node.op, musicalqlang::ir::Op::Constant(_))).unwrap().clone();
    while near_program.states.len() + near_program.nodes.len() + 2 < 1000 { near_program.nodes.push(constant.clone()); }
    let near_plan = Plan::lower(&near_program).unwrap();
    let near_layout = public::Layout::new(&near_program, &near_plan).unwrap();
    assert_eq!(near_layout.frame_bytes, 4072); assert!(near_layout.frame_bytes < 4096);
    assert!(public::event_frame_bytes(&near_plan, &near_layout).unwrap_err().contains("stack"));
    assert!(public::emit_llvm_with_events(&near_plan, &near_layout).unwrap_err().contains("stack"));
    assert!(native_public::encode_with_events(&near_plan, &near_layout).err().unwrap().contains("stack"));
    for backend in [Backend::Native, Backend::Llvm] {
        let path = directory(&format!("rejected-event-stack-{}", backend.name())); assert!(!path.exists());
        let error = public::build_with_events(&near_program, backend, &path, 3).err().unwrap();
        assert!(error.contains("stack"), "{error}"); assert!(!path.exists());
    }
    let cli = directory("cli-fresh"); assert!(!cli.exists());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C012/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(),
        "--public-events".into(), "on".into(), "--backend".into(), "native".into(), "--llvm-opt".into(), "3".into(),
        "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args);
    fs::write(cli.join("cli.log"), format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned())
        .map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    let dll = cli.join("public-native.dll");
    fs::write(cli.join("cli.json"), format!("{{\n  \"command\":[{command}],\n  \"exit_code\":{},\n  \"source\":{},\n  \"dll\":{},\n  \"oracle_source_sha256\":{},\n  \"oracle_manifest_sha256\":{}\n}}\n",
        result.status.code().unwrap_or(-1), json_string(&source.display().to_string()), json_string(&dll.display().to_string()),
        json_string(event_words::SOURCE_SHA256), json_string(event_words::MANIFEST_SHA256))).unwrap();
    assert!(result.status.success(), "event CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api_native = matrix.artifacts.iter().find(|(_, artifact)| artifact.backend == Backend::Native).unwrap();
    assert_eq!(fs::read(&dll).unwrap(), fs::read(&api_native.1.dll).unwrap(), "actual opt-in CLI and API emit identical event module bytes");
    let states = event_words::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = event_words::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for (rate, output) in event_words::RATES {
        trace_module(matrix, &api_native.1, &dll, "CLI-native-O3", rate, Some(&floats(&event_words::INPUT)),
            &output, &states, &params, &event_words::EVENTS, &event_words::PARTITIONS);
    }
    for (name, command_name, abi, backend, event_flag) in [
        ("internal", "build", "internal", "native", "on"),
        ("check", "check", "public", "native", "on"),
        ("inspect", "inspect", "public", "native", "on"),
        ("render", "render", "public", "native", "on"),
        ("allocated", "build", "public", "native-allocated", "on"),
        ("invalid-flag", "build", "public", "native", "unknown"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command_name.to_owned(), source.display().to_string(), "--abi".into(), abi.into(),
            "--public-events".into(), event_flag.into(), "--backend".into(), backend.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("cli-rejected-{name}"), &args);
        assert!(!result.status.success(), "{name} must reject"); assert!(!rejected.exists(), "{name} must not emit files");
    }
    let mut large_source = String::from("processor EventTooLarge { input x:f32; output y:f32; process { let v0 = x + 0.25; ");
    for value in 1..1100 { large_source.push_str(&format!("let v{value} = v{} + 0.25; ", value - 1)); }
    large_source.push_str("y = v1099; } }");
    let large = cli.join("overbound.aud"); fs::write(&large, large_source).unwrap();
    let rejected = directory("cli-rejected-overbound"); assert!(!rejected.exists());
    let args = ["build".to_owned(), large.display().to_string(), "--abi".into(), "public".into(),
        "--public-events".into(), "on".into(), "--backend".into(), "native".into(), "--out".into(), rejected.display().to_string()];
    let result = retained_cli(&cli, "cli-rejected-overbound", &args);
    assert!(!result.status.success()); assert!(!rejected.exists());
    assert!(String::from_utf8_lossy(&result.stderr).contains("stack"));
}
