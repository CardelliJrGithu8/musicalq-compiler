//! C011 tests execute our own public modules through the pinned language host.
//! Expected samples are integer dyadics or an independently frozen C010 table.
use musicalqcompiler::{artifact::Backend, module, native_public, plan::Plan, public};
use musicalqlang::{host::{self, Event, Module}, ir::{Program, Type, Value}};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/cooperation_held_out_data.rs"]
mod held_out;
#[path = "fixtures/public_held_out_data.rs"]
mod public_held_out;
#[path = "support/c452_public_float.rs"]
mod public_float_controls;
#[path = "support/c455_public_integer.rs"]
mod public_integer_controls;

const EFFECT_SOURCE: &str = include_str!("../examples/cooperation_effect.aud");
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const MAGIC: u32 = 1096107009;
const SENTINEL: u32 = 0x7fc01234;
const EFFECT_INPUT: [i32; 16] = [-8, 4, 16, -16, 2, 0, -4, 8, 20, -12, 1, -1, 0, 2, 4, -8];
const EFFECT_EVENTS: [(u32, u32, u32); 5] = [
    (4, 0, 0x3e800000), (4, 0, 0x3f800000), (9, 0, 0x3f000000),
    (15, 0, 0x3e800000), (15, 0, 0xbe800000),
];
const PARTITIONS: [&[usize]; 4] = [&[16], &[1; 16], &[0, 3, 0, 5, 0, 8, 0], &[2, 3, 1, 4, 6]];

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C011"))
        .join("public-modules").join(name)
}
fn words(samples: &[f32]) -> Vec<u32> { samples.iter().map(|value| value.to_bits()).collect() }
fn floats(bits: &[u32]) -> Vec<f32> { bits.iter().copied().map(f32::from_bits).collect() }
fn json_string(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch { '\\' => output.push_str("\\\\"), '"' => output.push_str("\\\""), '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"), '\t' => output.push_str("\\t"), _ => output.push(ch) }
    }
    output.push('"'); output
}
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
            artifacts.push((label.clone(), public::build(&program, backend, &root.join(label), opt)?));
        }
        Ok(Self { program, plan, artifacts })
    }
}
fn effect() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(EFFECT_SOURCE, None, "effect")).as_ref().unwrap()
}
fn held() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(include_str!("../docs/development/C010/held-out.aud"), Some("PublicHeldOutEffect"), "held-out")).as_ref().unwrap()
}
fn no_input() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(include_str!("../docs/development/C011/held-out-v2.aud"), None, "no-input")).as_ref().unwrap()
}
fn check_header(matrix: &Matrix, artifact: &public::Artifact, instance: &host::Instance<'_>, rate: f32, capacity: u32) {
    assert_eq!(instance.state_bits().len(), 4 + matrix.plan.state_initial.len() + matrix.plan.parameter_initial.len());
    assert_eq!(&instance.state_bits()[..4], &[MAGIC, capacity, rate.to_bits(), artifact.layout.fingerprint]);
    assert_eq!(artifact.layout.parameter_offset as usize, (4 + matrix.plan.state_initial.len()) * 4);
    assert_eq!(artifact.layout.state_bytes as usize, instance.state_bits().len() * 4);
}
fn state<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4..4 + matrix.plan.state_initial.len()]
}
fn parameters<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4 + matrix.plan.state_initial.len()..]
}
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, index, value)| Event { offset: *offset - start as u32, index: *index, value: f32::from_bits(*value) }).collect()
}
fn parameter_at(initial: &[u32], events: &[(u32, u32, u32)], frames: usize) -> Vec<u32> {
    let mut result = initial.to_vec();
    for (offset, index, value) in events {
        if (*offset as usize) < frames { result[*index as usize] = *value; }
    }
    result
}

// Exact integer-to-binary32 encoding, with no floating operations or Plan walk.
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

// The public safe host offers splitting with disjoint slices. For exact alias
// testing, use the same six raw exports without manufacturing aliased references.
// Only predeclared valid event lists enter this helper; invalid lists use the
// actual safe host splitter in a separate atomicity test.
fn split_in_place(module: &Module, instance: &mut host::Instance<'_>, buffer: &mut [f32], events: &[Event]) -> i32 {
    let exports = unsafe { module.exports() };
    let mut start = 0usize;
    for event in events {
        let end = event.offset as usize;
        if end > start {
            let pointer = unsafe { buffer.as_mut_ptr().add(start) };
            let status = unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (end - start) as u32) };
            if status != 0 { return status; }
        }
        let status = instance.set_param(event.index, event.value);
        if status != 0 { return status; }
        start = end;
    }
    let pointer = unsafe { buffer.as_mut_ptr().add(start) };
    unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (buffer.len() - start) as u32) }
}
fn trace(matrix: &Matrix, input: &[f32], output_expected: &[u32], initial_state: &[u32],
    states: &[Vec<u32>], initial_parameters: &[u32], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    assert_eq!(matrix.plan.state_initial, initial_state); assert_eq!(matrix.plan.parameter_initial, initial_parameters);
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() };
        assert!(module.event_requirements().is_none());
        for mode in MODES { for partition in partitions { for in_place in [false, true] {
            let context = format!("{label}/{mode:x}/{partition:?}/in-place={in_place}");
            let mut instance = module.instance(48000.0, 16).unwrap();
            instance.check_identity(&matrix.program, &artifact.dll).unwrap();
            check_header(matrix, artifact, &instance, 48000.0, 16);
            assert_eq!(state(matrix, &instance), initial_state); assert_eq!(parameters(matrix, &instance), initial_parameters);
            let mut output = if in_place { input.to_vec() } else { vec![f32::from_bits(SENTINEL); input.len()] };
            let mut start = 0;
            for frames in *partition {
                let end = start + frames; let before = instance.state_bits().to_vec();
                let local = local_events(events, start, end);
                let guard = CallerMode::install(mode);
                let status = if in_place { split_in_place(&module, &mut instance, &mut output[start..end], &local) }
                    else { instance.process_events_by_splitting(Some(&input[start..end]), &mut output[start..end], &local) };
                let restored = mxcsr(); drop(guard);
                assert_eq!(status, 0, "{context}"); assert_eq!(restored, mode, "{context}: full caller word");
                if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: empty callback"); }
                else {
                    assert_eq!(state(matrix, &instance), states[end - 1], "{context}: state at {end}");
                    assert_eq!(parameters(matrix, &instance), parameter_at(initial_parameters, events, end), "{context}: parameters at {end}");
                }
                check_header(matrix, artifact, &instance, 48000.0, 16); start = end;
            }
            assert_eq!(start, input.len()); assert_eq!(words(&output), output_expected, "{context}: samples");
        }}}
    }
}

#[test]
fn generated_public_effect_matches_independent_dyadic_events_in_place_and_disjoint() {
    let (input, output, states) = effect_trace();
    trace(effect(), &input, &output, &[0x80000000], &states, &[0x3f000000], &EFFECT_EVENTS, &PARTITIONS);
}

#[test]
fn generated_public_typed_rest_voices_match_frozen_outputs_states_and_parameters() {
    assert_eq!(held_out::SOURCE_SHA256, "517b84777dad922f83f085a0c6218153a48d3dc64a390ccdf14d4d6a6216a8c3");
    assert_eq!(held_out::MANIFEST_SHA256, "9089d5d3e97833f39f49673fc1ca3db78be7c95a9a064fe1f183189aad349867");
    for frame in 0..16 {
        assert_eq!(parameter_at(&held_out::INITIAL_PARAMETERS, &held_out::EVENTS, frame + 1), held_out::PARAMETERS[frame]);
    }
    assert_eq!(held_out::PARAMETERS[15], held_out::FINAL_PARAMETERS);
    let states = held_out::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    trace(held(), &floats(&held_out::INPUT), &held_out::OUTPUT, &held_out::INITIAL_STATE,
        &states, &held_out::INITIAL_PARAMETERS, &held_out::EVENTS, &held_out::PARTITIONS);
}

#[test]
fn reset_preserves_parameters_and_reprepare_restores_defaults_without_failed_writes() {
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() };
        for mode in MODES {
            let mut instance = module.instance(48000.0, 16).unwrap(); let mut output = [0.0];
            let guard = CallerMode::install(mode);
            for payload in [0, 0x80000000, 0x7fc12345, 0x7f812345, 1, 0x80000001] {
                assert_eq!(instance.set_param(0, f32::from_bits(payload)), 0);
                assert_eq!(parameters(matrix, &instance), [payload]);
                assert_eq!(instance.reset(), 0); assert_eq!(parameters(matrix, &instance), [payload]);
            }
            assert_eq!(instance.set_param(0, 0.25), 0);
            assert_eq!(instance.process(Some(&[0.5]), &mut output), 0);
            assert_eq!(words(&output), [0x3e000000], "{label}"); assert_eq!(state(matrix, &instance), [0x3e000000]);
            assert_eq!(instance.reset(), 0); assert_eq!(state(matrix, &instance), [0x80000000]);
            assert_eq!(parameters(matrix, &instance), [0x3e800000]);
            assert_eq!(instance.process(Some(&[0.5]), &mut output), 0);
            let before = instance.state_bits().to_vec();
            for (rate, capacity) in [(7999.0, 16), (192001.0, 16), (f32::NAN, 16), (f32::INFINITY, 16), (48000.0, 0), (48000.0, 4097)] {
                assert_eq!(instance.prepare(rate, capacity), 1); assert_eq!(instance.state_bits(), before);
            }
            assert_eq!(instance.prepare(8000.0, 1), 0); check_header(matrix, artifact, &instance, 8000.0, 1);
            assert_eq!(state(matrix, &instance), [0x80000000]); assert_eq!(parameters(matrix, &instance), [0x3f000000]);
            assert_eq!(instance.process(Some(&[0.5]), &mut output), 0); assert_eq!(words(&output), [0x3e800000]);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: full lifecycle caller word");
        }
    }
}

#[test]
fn raw_query_prepare_release_and_status_precedence_preserve_canaries() {
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let exports = unsafe { module.exports() };
        assert!(exports.query_events.is_none()); assert!(exports.process_events.is_none());
        let mut query = [0xa5a5a5a5u32; 14];
        unsafe {
            assert_eq!((exports.query)(std::ptr::null_mut(), 48), 1);
            assert_eq!((exports.query)(query.as_mut_ptr().cast(), 47), 1); assert_eq!(query, [0xa5a5a5a5; 14]);
            let misaligned = query.as_mut_ptr().cast::<u8>().add(1).cast();
            assert_eq!((exports.query)(misaligned, 48), 1); assert_eq!(query, [0xa5a5a5a5; 14]);
            assert_eq!((exports.query)(query.as_mut_ptr().cast(), 48), 0);
        }
        assert_eq!(&query[..12], &[1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000]);
        assert_eq!(&query[12..], &[0xa5a5a5a5; 2]);
        for mode in MODES {
            let mut memory = [0xa5a5a5a5u32; 8]; let size = artifact.layout.state_bytes;
            let input = [0.5f32; 17]; let mut output = [f32::from_bits(SENTINEL); 17];
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!((exports.prepare)(std::ptr::null_mut(), size, 48000.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size - 1, 48000.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr().cast::<u8>().add(1).cast(), size, 48000.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 7999.0, 16), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 0), 1);
                assert_eq!((exports.process)(std::ptr::null_mut(), input.as_ptr(), output.as_mut_ptr(), 17), 1);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), output.as_mut_ptr(), 17), 1);
            }
            assert_eq!(memory, [0xa5a5a5a5; 8]); assert_eq!(words(&output), [SENTINEL; 17]);
            unsafe { assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 16), 0); }
            let prepared = memory;
            unsafe {
                assert_eq!((exports.set_param)(memory.as_mut_ptr(), 1, 2.0), 2);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 17), 2);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), output.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(memory.as_mut_ptr(), input.as_ptr(), std::ptr::null_mut(), 1), 3);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0), 0);
            }
            assert_eq!(memory, prepared); assert_eq!(words(&output), [SENTINEL; 17]);
            for (index, bad) in [(0, 0), (1, 0), (1, 4097), (2, 7999.0f32.to_bits()), (2, f32::NAN.to_bits()), (3, artifact.layout.fingerprint ^ 1)] {
                memory = prepared; memory[index] = bad; let invalid = memory;
                unsafe {
                    assert_eq!((exports.reset)(memory.as_mut_ptr()), 1);
                    assert_eq!((exports.set_param)(memory.as_mut_ptr(), 0, 2.0), 1);
                    assert_eq!((exports.process)(memory.as_mut_ptr(), input.as_ptr(), output.as_mut_ptr(), 1), 1);
                    assert_eq!((exports.release)(memory.as_mut_ptr()), 1);
                }
                assert_eq!(memory, invalid); assert_eq!(words(&output), [SENTINEL; 17]);
            }
            memory = prepared;
            unsafe { assert_eq!((exports.release)(memory.as_mut_ptr()), 0); }
            let mut released = prepared; released[0] = 0; assert_eq!(memory, released);
            unsafe {
                assert_eq!((exports.reset)(memory.as_mut_ptr()), 1);
                assert_eq!((exports.set_param)(memory.as_mut_ptr(), 0, 2.0), 1);
                assert_eq!((exports.process)(memory.as_mut_ptr(), std::ptr::null(), std::ptr::null_mut(), 0), 1);
                assert_eq!((exports.release)(memory.as_mut_ptr()), 1);
                assert_eq!((exports.prepare)(memory.as_mut_ptr(), size, 48000.0, 16), 0);
            }
            assert_eq!(memory, prepared); assert_eq!(&memory[6..], &[0xa5a5a5a5; 2]);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: raw lifecycle word");
        }
    }
}

#[test]
fn raw_partial_overlap_and_alignment_are_rejected_before_writing_or_changing_mxcsr() {
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let exports = unsafe { module.exports() };
        let mut instance = module.instance(48000.0, 16).unwrap(); let before = instance.state_bits().to_vec();
        let pointer = instance.raw_state(); let mut buffer = [0.5f32; 8]; let original = words(&buffer); let input = [0.5f32; 4];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!((exports.process)(pointer, buffer.as_ptr(), buffer.as_mut_ptr().add(1), 3), 3);
                assert_eq!((exports.process)(pointer, buffer.as_ptr().add(1), buffer.as_mut_ptr(), 3), 3);
                assert_eq!((exports.process)(pointer, pointer.cast(), buffer.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(pointer, input.as_ptr(), pointer.cast(), 1), 3);
                let misaligned = buffer.as_mut_ptr().cast::<u8>().add(1).cast::<f32>();
                assert_eq!((exports.process)(pointer, input.as_ptr(), misaligned, 1), 3);
                assert_eq!((exports.process)(pointer, misaligned.cast_const(), buffer.as_mut_ptr(), 1), 3);
                let misaligned_state = pointer.cast::<u8>().add(1).cast::<u32>();
                assert_eq!((exports.process)(misaligned_state, input.as_ptr(), buffer.as_mut_ptr(), 1), 1);
            }
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: rejection word");
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&buffer), original);
        }
        // Adjacent disjoint ranges and exact alias are both admitted.
        unsafe { assert_eq!((exports.process)(pointer, buffer.as_ptr(), buffer.as_mut_ptr().add(4), 4), 0); }
        assert_eq!(words(&buffer[4..]), [0x3e800000, 0x3f000000, 0x3f200000, 0x3f300000]);
        assert_eq!(instance.reset(), 0); let mut alias = [0.5f32; 4];
        assert_eq!(instance.process_in_place(&mut alias), 0);
        assert_eq!(words(&alias), [0x3e800000, 0x3f000000, 0x3f200000, 0x3f300000]);
    }
}

#[test]
fn absent_event_extension_and_explicit_splitter_have_atomic_preflight() {
    let matrix = effect();
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() };
        assert!(module.event_requirements().is_none());
        let mut instance = module.instance(48000.0, 16).unwrap(); let before = instance.state_bits().to_vec();
        let input = [0.5; 17]; let mut output = [f32::from_bits(SENTINEL); 17];
        let invalid_lists = [
            vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 2, index: 0, value: -1.0 }],
            vec![Event { offset: 1, index: 0, value: 2.0 }, Event { offset: 0, index: 0, value: -1.0 }],
            vec![Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 1, index: 1, value: -1.0 }],
            vec![Event { offset: 0, index: 0, value: 2.0 }; 4097],
        ];
        for mode in MODES {
            let guard = CallerMode::install(mode);
            assert_eq!(instance.process_events(Some(&input[..2]), &mut output[..2], &[]), 1);
            assert_eq!(instance.process_events_in_place(&mut output[..2], &[]), 1);
            for events in &invalid_lists {
                assert_eq!(instance.process_events_by_splitting(Some(&input[..2]), &mut output[..2], events), 4);
            }
            assert_eq!(instance.process_events_by_splitting(Some(&input), &mut output, &[]), 2);
            assert_eq!(instance.process_events_by_splitting(None, &mut output[..2], &[]), 3);
            assert_eq!(instance.process_events_by_splitting(Some(&input[..1]), &mut output[..2], &[]), 3);
            assert_eq!(instance.process_events_by_splitting(None, &mut [], &invalid_lists[0][..1]), 4);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: splitter rejection word");
            assert_eq!(instance.state_bits(), before); assert_eq!(words(&output), [SENTINEL; 17]);
        }
        let mut at_capacity = vec![Event { offset: 0, index: 0, value: 2.0 }; 4096];
        at_capacity.last_mut().unwrap().value = 0.25;
        assert_eq!(instance.process_events_by_splitting(Some(&input[..1]), &mut output[..1], &at_capacity), 0);
        assert_eq!(words(&output[..1]), [0x3e000000]); assert_eq!(state(matrix, &instance), [0x3e000000]);
        assert_eq!(parameters(matrix, &instance), [0x3e800000]);
    }
}

// Independent implementation of the pinned public storage tag algorithm. It
// is deliberately weaker than the compiler's exact semantic descriptor.
fn layout_fingerprint(program: &Program) -> u32 {
    let mut hash = 0x811c9dc5u32;
    let mut feed = |bytes: &[u8]| { for byte in bytes { hash = (hash ^ u32::from(*byte)).wrapping_mul(0x01000193); } };
    feed(program.name.as_bytes()); feed(&[u8::from(program.has_input()), 0]);
    for slot in &program.states {
        feed(slot.name.as_bytes()); feed(&[match slot.initial.ty() { Type::F32 => 1, Type::I32 => 2, Type::Bool => 3 }]);
    }
    feed(&[0xff]);
    for slot in &program.params { feed(slot.name.as_bytes()); feed(&[0]); }
    ((4 + program.states.len() + program.params.len()) as u32) << 20 | ((hash ^ (hash >> 20)) & 0xfffff)
}

#[test]
fn layout_checks_exact_plan_and_rejects_unsupported_strategies_and_stack_before_emission() {
    let matrix = effect(); let layout = public::Layout::new(&matrix.program, &matrix.plan).unwrap();
    assert_eq!(layout.fingerprint, layout_fingerprint(&matrix.program));
    assert_eq!(layout.frame_bytes, ((matrix.plan.context_words() * 4 + 15) & !15) + 72);
    for field in 0..4 {
        let mut malformed = layout.clone();
        match field { 0 => malformed.state_bytes += 4, 1 => malformed.parameter_offset += 4,
            2 => malformed.fingerprint ^= 1 << 20, 3 => malformed.frame_bytes += 16, _ => unreachable!() }
        assert!(public::emit_llvm(&matrix.plan, &malformed).is_err());
        assert!(native_public::encode(&matrix.plan, &malformed).is_err());
    }
    let mut wrong = matrix.plan.clone(); wrong.parameter_initial[0] = 0x3e800000; wrong.verify().unwrap();
    assert!(public::Layout::new(&matrix.program, &wrong).is_err());
    let mut wrong = matrix.plan.clone(); wrong.output = 0; wrong.verify().unwrap();
    assert!(public::Layout::new(&matrix.program, &wrong).is_err());
    let mut same_layout = matrix.program.clone(); same_layout.params[0].initial = Value::F32(0.25);
    let changed_plan = Plan::lower(&same_layout).unwrap(); let changed_layout = public::Layout::new(&same_layout, &changed_plan).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert_ne!(module::descriptor(&changed_plan).unwrap(), module::descriptor(&matrix.plan).unwrap());
    for (_, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let instance = module.instance(48000.0, 16).unwrap();
        instance.check_identity(&same_layout, &artifact.dll).unwrap();
        assert_eq!(parameters(matrix, &instance), [0x3f000000]);
    }
    let unsupported = directory("rejected-native-allocated"); assert!(!unsupported.exists());
    let error = public::build(&matrix.program, Backend::NativeAllocated, &unsupported, 3).err().unwrap();
    assert!(error.contains("native-allocated"), "{error}"); assert!(!unsupported.exists());
    let mut source = String::from("processor PublicLarge { input x:f32; output y:f32; process { let v0 = x + 0.25; ");
    for value in 1..1100 { source.push_str(&format!("let v{value} = v{} + 0.25; ", value - 1)); }
    source.push_str("y = v1099; } }");
    let program = musicalqlang::compile(&source, None).unwrap(); let plan = Plan::lower(&program).unwrap(); plan.verify().unwrap();
    assert!(plan.values.len() < musicalqcompiler::plan::MAX_VALUES);
    assert!(((plan.context_words() * 4 + 15) & !15) + 72 > 4096);
    let error = public::Layout::new(&program, &plan).err().unwrap(); assert!(error.contains("stack"), "{error}");
    for backend in [Backend::Native, Backend::Llvm] {
        let path = directory(&format!("rejected-stack-{}", backend.name())); assert!(!path.exists());
        let error = public::build(&program, backend, &path, 3).err().unwrap();
        assert!(error.contains("stack"), "{error}"); assert!(!path.exists());
    }
}

#[test]
fn frozen_no_input_processor_handles_rate_endpoints_simultaneous_commits_and_full_capacity() {
    assert_eq!(std::mem::size_of::<host::Requirements>(), 48); assert_eq!(std::mem::align_of::<host::Requirements>(), 4);
    assert_eq!(std::mem::size_of::<Event>(), 12); assert_eq!(std::mem::align_of::<Event>(), 4);
    assert_eq!(public_held_out::SOURCE_SHA256, "5f3974bafca2e5748828cc604ce531fc9fec617fe591bbd6971d9b5d1d0f291d");
    assert_eq!(public_held_out::MANIFEST_SHA256, "b2097e6cf1cfe43c2613f42e994fcb210b7a5ad2c7cb8550538f0fbc89462f18");
    let matrix = no_input(); assert!(!matrix.program.has_input());
    assert_eq!(matrix.plan.state_initial, public_held_out::INITIAL_STATE);
    assert_eq!(matrix.plan.parameter_initial, public_held_out::INITIAL_PARAMETERS);
    for (label, artifact) in &matrix.artifacts {
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let requirements = module.requirements();
        assert_eq!((requirements.state_bytes, requirements.parameter_count, requirements.input_count, requirements.output_count), (36, 1, 0, 1));
        assert_eq!((requirements.max_frames, requirements.minimum_sample_rate, requirements.maximum_sample_rate), (4096, 8000, 192000));
        assert_eq!(artifact.layout.fingerprint, layout_fingerprint(&matrix.program));
        for (rate_integer, expected) in public_held_out::RATES { for mode in MODES {
            let rate = rate_integer as f32;
            let mut ignored_input = module.instance(rate, 8).unwrap(); let exports = unsafe { module.exports() };
            let deliberately_unused = unsafe { ignored_input.raw_state().cast::<u8>().add(1).cast::<f32>() };
            let mut sample = [f32::from_bits(SENTINEL)]; let guard = CallerMode::install(mode);
            assert_eq!(unsafe { (exports.process)(ignored_input.raw_state(), deliberately_unused, sample.as_mut_ptr(), 1) }, 0);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode);
            assert_eq!(words(&sample), [0x80000000]); assert_eq!(state(matrix, &ignored_input), public_held_out::STATES[0]);
            for partition in public_held_out::PARTITIONS {
                let mut instance = module.instance(rate, 8).unwrap(); let mut output = [f32::from_bits(SENTINEL); 8]; let mut start = 0;
                for frames in partition {
                    let end = start + frames; let before = instance.state_bits().to_vec();
                    let events = local_events(&public_held_out::EVENTS, start, end);
                    let guard = CallerMode::install(mode);
                    assert_eq!(instance.process_events_by_splitting(None, &mut output[start..end], &events), 0);
                    let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: no-input full word");
                    if *frames == 0 { assert_eq!(instance.state_bits(), before); }
                    else {
                        assert_eq!(state(matrix, &instance), public_held_out::STATES[end - 1]);
                        assert_eq!(parameters(matrix, &instance), public_held_out::PARAMETERS[end - 1]);
                    }
                    check_header(matrix, artifact, &instance, rate, 8); start = end;
                }
                assert_eq!(start, 8); assert_eq!(words(&output), expected, "{label}: no-input rate {rate}");
            }
            // Without events, simultaneous left/right swaps repeat every two
            // frames. Even outputs preserve -0; odd outputs are exact quarters.
            let mut instance = module.instance(rate, 4096).unwrap(); check_header(matrix, artifact, &instance, rate, 4096);
            let initial = instance.state_bits().to_vec(); let guard = CallerMode::install(mode);
            assert_eq!(instance.process(None, &mut []), 0); assert_eq!(instance.state_bits(), initial);
            let mut output = vec![f32::from_bits(SENTINEL); 4096]; assert_eq!(instance.process(None, &mut output), 0);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{label}: rate {rate} full caller word");
            let rate_quarters = i64::from(rate_integer / 2000);
            let expected = (0..4096).map(|frame| if frame % 2 == 0 { 0x80000000 } else { dyadic_word(rate_quarters + frame - 2, -2) }).collect::<Vec<_>>();
            assert_eq!(words(&output), expected, "{label}: rate {rate}");
            assert_eq!(state(matrix, &instance), [0x80000000, 0x3e000000, 4094, 1]); assert_eq!(parameters(matrix, &instance), [0x80000000]);
            check_header(matrix, artifact, &instance, rate, 4096);
            let mut too_long = vec![f32::from_bits(SENTINEL); 4097]; let before = instance.state_bits().to_vec();
            assert_eq!(instance.process(None, &mut too_long), 2); assert_eq!(instance.state_bits(), before); assert_eq!(words(&too_long), vec![SENTINEL; 4097]);
        }}
    }
    // Exercise the user's actual opt-in CLI route using the same frozen source.
    let cli = directory("cli-no-input"); assert!(!cli.exists());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C011/held-out-v2.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(),
        "--backend".into(), "native".into(), "--llvm-opt".into(), "3".into(), "--out".into(), cli.display().to_string()];
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(&args).output().unwrap();
    fs::create_dir_all(&cli).unwrap();
    fs::write(cli.join("cli-command.txt"), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"),
        result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    fs::write(cli.join("cli.log"), format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned())
        .map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(cli.join("cli.json"), format!("{{\n  \"command\":[{command}],\n  \"exit_code\":{},\n  \"source\":{},\n  \"dll\":{},\n  \"oracle_source_sha256\":{},\n  \"oracle_manifest_sha256\":{}\n}}\n",
        result.status.code().unwrap_or(-1), json_string(&source.display().to_string()), json_string(&cli.join("public-native.dll").display().to_string()),
        json_string(public_held_out::SOURCE_SHA256), json_string(public_held_out::MANIFEST_SHA256))).unwrap();
    assert!(result.status.success(), "public CLI: {}", String::from_utf8_lossy(&result.stderr));
    let dll = cli.join("public-native.dll");
    let api_native = matrix.artifacts.iter().find(|(_, artifact)| artifact.backend == Backend::Native).unwrap();
    assert_eq!(fs::read(&dll).unwrap(), fs::read(&api_native.1.dll).unwrap(), "CLI and API source routes emit the same public module");
    let module = unsafe { Module::load(&dll).unwrap() }; assert!(module.event_requirements().is_none());
    for (rate, expected) in public_held_out::RATES {
        let mut instance = module.instance(rate as f32, 8).unwrap(); let mut output = [f32::from_bits(SENTINEL); 8];
        let events = local_events(&public_held_out::EVENTS, 0, 8); let guard = CallerMode::install(0x9fe5);
        assert_eq!(instance.process_events_by_splitting(None, &mut output, &events), 0);
        let restored = mxcsr(); drop(guard); assert_eq!(restored, 0x9fe5);
        assert_eq!(words(&output), expected); assert_eq!(state(matrix, &instance), public_held_out::STATES[7]);
        assert_eq!(parameters(matrix, &instance), public_held_out::PARAMETERS[7]);
    }
    let rejected = directory("cli-rejected-render"); assert!(!rejected.exists());
    let args = ["render".to_owned(), source.display().to_string(), "--abi".into(), "public".into(), "--out".into(), rejected.display().to_string()];
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(&args).output().unwrap();
    fs::write(cli.join("cli-rejected-render.txt"), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"),
        result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    assert!(!result.status.success()); assert!(!rejected.exists());
    assert!(String::from_utf8_lossy(&result.stderr).contains("--abi public currently requires build"));
}
