//! C013: opt-in Native scratch compaction preserves the pinned public contract.
//! The fresh witness is independent; Poly is explicitly a Plan differential test.
use musicalqcompiler::{artifact::Backend, compact::Context, module, native_public,
    plan::{Instruction, Plan}, public::{self, Storage}, reference::Evaluator};
use musicalqlang::{host::{self, Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01345;
const EFFECT: &str = include_str!("../examples/cooperation_effect.aud");
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
const FRESH: &str = include_str!("../docs/development/C013/held-out.aud");
fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C013"))
        .join("public-compact").join(name)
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
impl CallerMode { fn install(value: u32) -> Self { let previous = mxcsr(); unsafe { set_mxcsr(value); } Self(previous) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }
fn lower(source: &str, entry: Option<&str>) -> (Program, Plan) {
    let program = musicalqlang::compile(source, entry).unwrap();
    let plan = Plan::lower(&program).unwrap(); (program, plan)
}

struct Matrix { program: Program, plan: Plan, artifacts: Vec<(bool, public::Artifact)> }
impl Matrix {
    fn build(source: &str, entry: Option<&str>, name: &str) -> Result<Self, String> {
        let program = musicalqlang::compile(source, entry).map_err(|error| error.to_string())?;
        let plan = Plan::lower(&program)?; let root = directory(name);
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        fs::write(root.join("source.aud"), source).map_err(|error| error.to_string())?;
        fs::write(root.join("program.txt"), format!("{program:#?}")).map_err(|error| error.to_string())?;
        fs::write(root.join("plan.txt"), plan.dump()).map_err(|error| error.to_string())?;
        let mut artifacts = Vec::new();
        for events in [false, true] {
            let label = if events { "native-events-O3" } else { "native-O3" };
            artifacts.push((events, public::build_with_options(&program, Backend::Native,
                &root.join(label), 3, events, Storage::Compact)?));
        }
        Ok(Self { program, plan, artifacts })
    }
}
fn fresh() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(FRESH, None, "fresh")).as_ref().unwrap()
}
fn poly() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(POLY, Some("Poly"), "poly")).as_ref().unwrap()
}
fn effect() -> &'static Matrix {
    static MATRIX: OnceLock<Result<Matrix, String>> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(EFFECT, None, "effect")).as_ref().unwrap()
}
fn state<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4..4 + matrix.plan.state_initial.len()]
}
fn parameters<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4 + matrix.plan.state_initial.len()..]
}
fn header(matrix: &Matrix, artifact: &public::Artifact, instance: &host::Instance<'_>, rate: u32, capacity: u32) {
    assert_eq!(&instance.state_bits()[..4], &[public::MAGIC, capacity, (rate as f32).to_bits(), artifact.layout.fingerprint]);
    assert_eq!(artifact.layout.parameter_offset as usize, (4 + matrix.plan.state_initial.len()) * 4);
    assert_eq!(artifact.layout.state_bytes as usize, instance.state_bits().len() * 4);
}

// This reconstruction is independent of the allocator's free-list/slot choice.
fn operands(instruction: &Instruction) -> Vec<usize> {
    match *instruction {
        Instruction::Neg(a) | Instruction::Not(a) | Instruction::IntNeg(a) | Instruction::ToF32(a) => vec![a],
        Instruction::Binary(_, a, b) | Instruction::Compare(_, a, b) | Instruction::Boolean(_, a, b)
            | Instruction::IntBinary(_, a, b) | Instruction::IntCompare(_, a, b) => vec![a, b],
        Instruction::Select(c, a, b) => vec![c, a, b],
        _ => Vec::new(),
    }
}
fn lifetime_certificate(plan: &Plan, context: &Context) {
    let end = plan.values.len(); let persistent = plan.state_initial.len() * 4;
    let mut last: Vec<usize> = (0..end).collect();
    for (position, value) in plan.values.iter().enumerate() {
        for operand in operands(&value.instruction) { last[operand] = last[operand].max(position); }
    }
    last[plan.output] = end;
    for (_, value) in &plan.writes { last[*value] = end; }
    assert_eq!(context.last_uses, last); assert_eq!(context.offsets.len(), end);
    assert_eq!(context.descriptor, module::descriptor(plan).unwrap());
    for (value, offset) in context.offsets.iter().enumerate() {
        assert_eq!(offset % 4, 0); assert!(*offset as usize >= persistent);
        assert!((*offset as usize) < persistent + context.scratch_words * 4);
        for previous in 0..value {
            if context.offsets[previous] == *offset {
                assert!(last[previous] < value, "closed intervals collide: v{previous} through {} with v{value}", last[previous]);
            }
        }
    }
    assert_eq!(context.saved_mode_offset(plan) as usize, persistent + context.scratch_words * 4);
    assert_eq!(context.mode_offset(plan), context.saved_mode_offset(plan) + 4);
    assert_eq!(context.context_words(plan), plan.state_initial.len() + context.scratch_words + 2);
}

#[test]
fn independent_closed_interval_certificate_admits_poly_and_rejects_malformed_or_stale_maps() {
    for (name, source, entry) in [("fresh", FRESH, None), ("poly", POLY, Some("Poly")), ("effect", EFFECT, None)] {
        let (program, plan) = lower(source, entry); let context = Context::new(&plan).unwrap();
        lifetime_certificate(&plan, &context); context.verify(&plan).unwrap();
        let layout = public::Layout::new_compact(&program, &plan).unwrap(); layout.verify(&plan).unwrap();
        assert_eq!(layout.frame_bytes, ((context.context_words(&plan) * 4 + 15) & !15) + 72);
        if name == "poly" {
            assert_eq!((plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len(), plan.context_words()), (2049, 64, 37, 2115));
            assert_eq!(((plan.context_words() * 4 + 15) & !15) + 72, 8536);
            assert!(layout.frame_bytes <= 680, "useful Poly admission: {}", layout.frame_bytes);
        }
        if name != "effect" { assert!(public::Layout::new(&program, &plan).unwrap_err().contains("stack")); }
        else {
            let ordinary = public::Layout::new(&program, &plan).unwrap();
            assert_eq!((layout.state_bytes, layout.fingerprint, layout.parameter_offset),
                (ordinary.state_bytes, ordinary.fingerprint, ordinary.parameter_offset));
        }
        let mut bad = context.clone(); bad.offsets.pop(); assert!(bad.verify(&plan).is_err());
        let mut bad = context.clone(); bad.scratch_words += 1; assert!(bad.verify(&plan).is_err());
        let mut bad = context.clone(); bad.offsets[plan.output] = 0; assert!(bad.verify(&plan).is_err());
        let mut bad = context.clone(); bad.offsets[plan.output] = context.saved_mode_offset(&plan); assert!(bad.verify(&plan).is_err());
        let mut bad = context.clone(); bad.last_uses[plan.output] = plan.output; assert!(bad.verify(&plan).is_err());
        if let Some((_, commit)) = plan.writes.iter().find(|(_, value)| *value != plan.output) {
            let mut bad = context.clone(); bad.offsets[*commit] = context.offsets[plan.output]; assert!(bad.verify(&plan).is_err());
        }
        let mut bad = context.clone(); bad.descriptor[0] ^= 1; assert!(bad.verify(&plan).is_err());
        let collision = plan.values.iter().enumerate().find_map(|(i, value)| operands(&value.instruction).first().map(|a| (i, *a))).unwrap();
        let mut bad = context.clone(); bad.offsets[collision.0] = context.offsets[collision.1]; assert!(bad.verify(&plan).is_err());
        let mut stale_plan = plan.clone(); stale_plan.parameter_initial[0] ^= 1; stale_plan.verify().unwrap();
        assert!(context.verify(&stale_plan).is_err());
        let mut bad_layout = layout.clone(); bad_layout.frame_bytes += 16;
        assert!(native_public::encode(&plan, &bad_layout).is_err());
        assert!(native_public::encode_with_events(&plan, &bad_layout).is_err());
        let mut bad_layout = layout.clone(); bad_layout.compact.as_mut().unwrap().offsets[plan.output] = 0;
        assert!(native_public::encode(&plan, &bad_layout).is_err());
        let mut bad_layout = layout.clone(); bad_layout.compact = None; assert!(bad_layout.verify(&plan).is_err());
        assert!(public::emit_llvm(&plan, &layout).is_err());
        assert!(public::emit_llvm_with_events(&plan, &layout).is_err());
    }
    // Structural-only coverage of the operand forms absent from the large
    // fixtures. It adds no generated images or numerical parity claims.
    let (_, plan) = lower("processor CompactOperandForms { input x:f32; state n:i32=1; state b:bool=true; output y:f32; process {
        let inverted = -n; let multiplied = inverted * 3; let stepped = multiplied - 2;
        let unequal = stepped != n; let bounded = stepped <= n; let broad = unequal || bounded;
        let same = b == false; let different = b != true; let all = broad && !same;
        let chosen = select(different, stepped, inverted); let selected_bool = select(all, b, false);
        n <- chosen; b <- selected_bool; y = -x + to_f32(chosen) / 2.0;
    } }", None);
    let context = Context::new(&plan).unwrap(); lifetime_certificate(&plan, &context); context.verify(&plan).unwrap();
}

fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, index, value)| Event { offset: *offset - start as u32, index: *index, value: f32::from_bits(*value) }).collect()
}
fn split_in_place(module: &Module, instance: &mut host::Instance<'_>, buffer: &mut [f32], events: &[Event]) -> i32 {
    let exports = unsafe { module.exports() }; let mut start = 0usize;
    for event in events {
        let end = event.offset as usize;
        if end > start {
            let pointer = unsafe { buffer.as_mut_ptr().add(start) };
            let status = unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (end - start) as u32) };
            if status != 0 { return status; }
        }
        let status = instance.set_param(event.index, event.value); if status != 0 { return status; }
        start = end;
    }
    let pointer = unsafe { buffer.as_mut_ptr().add(start) };
    unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (buffer.len() - start) as u32) }
}
#[derive(Clone, Copy, Debug)]
enum Route { Events, EventsInPlace, Split, SplitInPlace }
fn trace_module(matrix: &Matrix, artifact: &public::Artifact, dll: &Path, events_enabled: bool, label: &str,
    rate: u32, input: Option<&[f32]>, output_words: &[u32], states: &[Vec<u32>], params: &[Vec<u32>],
    events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    let module = unsafe { Module::load(dll).unwrap() };
    assert_eq!(module.event_requirements().is_some(), events_enabled);
    if let Some(requirements) = module.event_requirements() {
        assert_eq!([requirements.version, requirements.struct_size, requirements.event_size, requirements.event_align, requirements.capacity], [1, 20, 12, 4, 4096]);
    }
    let routes: &[Route] = if events_enabled { &[Route::Events, Route::EventsInPlace, Route::Split, Route::SplitInPlace] }
        else { &[Route::Split, Route::SplitInPlace] };
    for mode in MODES { for partition in partitions { for route in routes {
        let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{route:?}");
        let capacity = output_words.len() as u32; let mut instance = module.instance(rate as f32, capacity).unwrap();
        instance.check_identity(&matrix.program, dll).unwrap(); header(matrix, artifact, &instance, rate, capacity);
        assert_eq!(state(matrix, &instance), matrix.plan.state_initial); assert_eq!(parameters(matrix, &instance), matrix.plan.parameter_initial);
        let mut output = if matches!(route, Route::EventsInPlace | Route::SplitInPlace) && input.is_some() {
            input.unwrap().to_vec() } else { vec![f32::from_bits(SENTINEL); output_words.len()] };
        let mut start = 0;
        for frames in *partition {
            let end = start + frames; let before = instance.state_bits().to_vec(); let local = local_events(events, start, end);
            let guard = CallerMode::install(mode);
            let status = match route {
                Route::Events => instance.process_events(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::EventsInPlace => instance.process_events_in_place(&mut output[start..end], &local),
                Route::Split => instance.process_events_by_splitting(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::SplitInPlace => split_in_place(&module, &mut instance, &mut output[start..end], &local),
            };
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0, "{context}: {end}");
            assert_eq!(restored, mode, "{context}: complete caller word");
            if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: zero callback"); }
            else {
                assert_eq!(state(matrix, &instance), states[end - 1], "{context}: state");
                assert_eq!(parameters(matrix, &instance), params[end - 1], "{context}: parameters");
                assert_eq!(words(&output[start..end]), output_words[start..end], "{context}: samples");
            }
            header(matrix, artifact, &instance, rate, capacity); start = end;
        }
        assert_eq!(start, output_words.len()); assert_eq!(words(&output), output_words, "{context}");
    }}}
}

#[test]
fn frozen_typed_cascade_survives_compaction_deferred_commits_events_and_all_partitions() {
    assert_eq!(held::SOURCE_SHA256, "cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1");
    assert_eq!(held::MANIFEST_SHA256, "4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0");
    let matrix = fresh(); assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE);
    assert!(matrix.plan.values.len() >= 1010, "fresh fixture must exceed legacy scratch admission");
    assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS); assert_eq!(held::STATES[5][2], 0x80000000);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let input = floats(&held::INPUT);
    for (events, artifact) in &matrix.artifacts { for rate in held::RATES {
        trace_module(matrix, artifact, &artifact.dll, *events, "fresh", rate, Some(&input), &held::OUTPUT,
            &states, &params, &held::EVENTS, &held::PARTITIONS);
    }}
}

fn poly_events() -> Vec<(u32, u32, u32)> {
    let mut events = Vec::new();
    for voice in 0..8 {
        events.extend([(0, voice * 4, 1.0f32.to_bits()), (0, voice * 4 + 2, (110.0f32 + 55.0 * voice as f32).to_bits()),
            (0, voice * 4 + 3, 0.5f32.to_bits())]);
    }
    events.extend([(0, 32, 0), (0, 33, 0), (0, 34, 0.5f32.to_bits()), (0, 35, (1.0f32 / 4096.0).to_bits()), (0, 36, 0.25f32.to_bits()),
        (4, 1, 1.0f32.to_bits()), (7, 0, 2.0f32.to_bits()), (7, 3, 0.75f32.to_bits()),
        (9, 1, 2.0f32.to_bits()), (12, 29, 1.0f32.to_bits()), (15, 36, 0.5f32.to_bits())]);
    events
}
fn reference_trace(plan: &Plan, input: &[f32], rate: u32, events: &[(u32, u32, u32)]) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut evaluator = Evaluator::new(plan); let mut output = Vec::new(); let mut states = Vec::new(); let mut params = Vec::new();
    for (frame, sample) in input.iter().enumerate() {
        for (offset, index, value) in events {
            if *offset as usize == frame { evaluator.parameters_mut()[*index as usize] = f32::from_bits(*value); }
        }
        output.push(evaluator.tick(plan, *sample, rate as f32).to_bits());
        states.push(words(evaluator.state())); params.push(words(evaluator.parameters_mut()));
    }
    (output, states, params)
}

#[test]
fn eight_voice_poly_is_admitted_and_matches_selected_plan_differential_timelines() {
    let matrix = poly(); let events = poly_events(); let frames = 16;
    let partitions: [&[usize]; 4] = [&[16], &[1; 16], &[0, 4, 0, 5, 0, 7, 0], &[3, 2, 6, 5]];
    let mut retained = String::from("{\n  \"oracle\":\"Plan reference differential, not an independent numerical oracle\",\n  \"rates\":[\n");
    for (position, rate) in held::RATES.iter().enumerate() {
        let (output, states, params) = reference_trace(&matrix.plan, &vec![0.0; frames], *rate, &events);
        assert!(output.iter().all(|word| f32::from_bits(*word).is_finite())); assert!(output.iter().any(|word| *word & 0x7fffffff != 0));
        for (enabled, artifact) in &matrix.artifacts {
            trace_module(matrix, artifact, &artifact.dll, *enabled, "poly-reference", *rate, None, &output, &states, &params, &events, &partitions);
            // The no-input compact module must not inspect this deliberately
            // misaligned input pointer into allocated state storage.
            let module = unsafe { Module::load(&artifact.dll).unwrap() }; let mut instance = module.instance(*rate as f32, 16).unwrap();
            let pointer = instance.raw_state(); let mut sample = [f32::from_bits(SENTINEL)];
            let event_list = local_events(&events, 0, 1); let guard = CallerMode::install(0x9fe5);
            let status = unsafe { if let Some(process) = module.exports().process_events {
                process(pointer, pointer.cast::<u8>().add(1).cast(), sample.as_mut_ptr(), 1, event_list.as_ptr(), event_list.len() as u32)
            } else {
                for event in &event_list { assert_eq!(instance.set_param(event.index, event.value), 0); }
                (module.exports().process)(pointer, pointer.cast::<u8>().add(1).cast(), sample.as_mut_ptr(), 1)
            }};
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0); assert_eq!(restored, 0x9fe5);
            assert_eq!(sample[0].to_bits(), output[0]); assert_eq!(state(matrix, &instance), states[0]);
        }
        retained.push_str(&format!("    {{\"sample_rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{params:?}}}{}\n", if position == 2 { "" } else { "," }));
    }
    retained.push_str("  ]\n}\n"); fs::write(directory("poly").join("reference.json"), retained).unwrap();
}

#[test]
fn compact_public_lifecycle_and_late_invalid_event_preflight_are_atomic() {
    let matrix = effect();
    // Source-derived exact dyadics: gain 1/4 for frames0/1, then1/2. memory
    // receives driven+memory/2 after each output reads driven+old memory.
    let effect_input = [0.5f32; 4]; let effect_output = [0x3e000000, 0x3e800000, 0x3ee00000, 0x3f180000];
    let effect_states = vec![vec![0x3e000000], vec![0x3e400000], vec![0x3eb00000], vec![0x3ed80000]];
    let effect_params = vec![vec![0x3e800000], vec![0x3e800000], vec![0x3f000000], vec![0x3f000000]];
    let effect_events = [(0, 0, 0x3e800000), (2, 0, 0x3f000000)];
    let effect_partitions: [&[usize]; 3] = [&[4], &[1; 4], &[0, 2, 0, 2, 0]];
    for (enabled, artifact) in &matrix.artifacts {
        trace_module(matrix, artifact, &artifact.dll, *enabled, "effect-dyadic", 48000, Some(&effect_input),
            &effect_output, &effect_states, &effect_params, &effect_events, &effect_partitions);
        let module = unsafe { Module::load(&artifact.dll).unwrap() }; let exports = unsafe { module.exports() };
        for mode in MODES {
            let mut instance = module.instance(48000.0, 4).unwrap(); let initial = instance.state_bits().to_vec(); let pointer = instance.raw_state();
            let mut query = [0xa5a5a5a5u32; 14]; let input = [0.5f32; 5]; let mut output = [f32::from_bits(SENTINEL); 5];
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!((exports.query)(query.as_mut_ptr().cast(), 48), 0);
                assert_eq!(&query[..12], &[1, 48, artifact.layout.state_bytes, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000]);
                assert_eq!(&query[12..], &[0xa5a5a5a5; 2]);
                assert_eq!((exports.process)(pointer, std::ptr::null(), std::ptr::null_mut(), 0), 0);
                assert_eq!((exports.process)(pointer, input.as_ptr(), output.as_mut_ptr(), 5), 2);
                assert_eq!((exports.process)(pointer, pointer.cast(), output.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(pointer, output.as_ptr(), output.as_mut_ptr().add(1), 3), 3);
                assert_eq!((exports.set_param)(pointer, 1, 2.0), 2);
                if *enabled {
                    let process = exports.process_events.unwrap();
                    let late_invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 3, index: 1, value: -1.0 }];
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 4, late_invalid.as_ptr(), 2), 4);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 4, late_invalid.as_ptr(), 2), 4);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 5, late_invalid.as_ptr(), 2), 2);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0), 0);
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 0, late_invalid.as_ptr(), 1), 4);
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 1, pointer.cast(), 1), 4);
                }
            }
            assert_eq!(instance.state_bits(), initial); assert_eq!(words(&output), [SENTINEL; 5]);
            assert_eq!(instance.set_param(0, -0.0), 0); assert_eq!(instance.reset(), 0);
            assert_eq!(state(matrix, &instance), matrix.plan.state_initial); assert_eq!(parameters(matrix, &instance), [0x80000000]);
            assert_eq!(unsafe { (exports.release)(pointer) }, 0); let mut released = initial.clone(); released[0] = 0; released[5] = 0x80000000;
            assert_eq!(instance.state_bits(), released); assert_eq!(instance.reset(), 1);
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "compact preflight/lifecycle full caller word");
        }
    }
}

fn json_string(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() { match character {
        '\\' => output.push_str("\\\\"), '"' => output.push_str("\\\""), '\n' => output.push_str("\\n"),
        '\r' => output.push_str("\\r"), '\t' => output.push_str("\\t"), _ => output.push(character),
    }} output.push('"'); output
}
fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap();
    fs::create_dir_all(root).unwrap(); fs::write(root.join(format!("{name}.txt")), format!("{} {args:?}\nstatus={}\n{}{}",
        env!("CARGO_BIN_EXE_audioc"), result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap(); result
}

#[test]
fn compact_cli_equals_api_and_unsupported_or_overbound_requests_emit_no_files() {
    let matrix = fresh();
    for backend in [Backend::Llvm, Backend::NativeAllocated] { for events in [false, true] {
        let rejected = directory(&format!("rejected-{}-{events}", backend.name())); assert!(!rejected.exists());
        let error = public::build_with_options(&matrix.program, backend, &rejected, 3, events, Storage::Compact).err().unwrap();
        assert!(error.contains("compact") || error.contains("native-allocated"), "{error}"); assert!(!rejected.exists());
    }}
    // Scratch compaction cannot make 1,024 persistent state words fit below a
    // page. This valid hand-built Program must still reject before any files.
    let mut overbound = matrix.program.clone(); let mut slot = overbound.states[0].clone();
    while overbound.states.len() < 1024 { slot.name = format!("{}.padding{}", slot.owner, overbound.states.len()); overbound.states.push(slot.clone()); }
    overbound.verify().unwrap();
    let rejected = directory("rejected-compact-overbound"); assert!(!rejected.exists());
    let error = public::build_with_options(&overbound, Backend::Native, &rejected, 3, true, Storage::Compact).err().unwrap();
    assert!(error.contains("stack"), "{error}"); assert!(!rejected.exists());
    let cli = directory("cli-fresh"); assert!(!cli.exists()); let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C013/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(), "--public-events".into(), "on".into(),
        "--public-storage".into(), "compact".into(), "--backend".into(), "native".into(), "--llvm-opt".into(), "3".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args);
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    let dll = cli.join("public-native.dll"); fs::write(cli.join("cli.log"), format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    fs::write(cli.join("cli.json"), format!("{{\n  \"command\":[{command}],\n  \"exit_code\":{},\n  \"source\":{},\n  \"dll\":{},\n  \"oracle_source_sha256\":{},\n  \"oracle_manifest_sha256\":{}\n}}\n",
        result.status.code().unwrap_or(-1), json_string(&source.display().to_string()), json_string(&dll.display().to_string()), json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256))).unwrap();
    assert!(result.status.success(), "compact CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.artifacts.iter().find(|(events, _)| *events).unwrap().1;
    assert_eq!(fs::read(&dll).unwrap(), fs::read(&api.dll).unwrap());
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for rate in held::RATES { trace_module(matrix, api, &dll, true, "CLI", rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS); }
    for (name, command_name, abi, backend, storage) in [
        ("internal", "build", "internal", "native", "compact"), ("check", "check", "public", "native", "compact"),
        ("inspect", "inspect", "public", "native", "compact"), ("render", "render", "public", "native", "compact"),
        ("llvm", "build", "public", "llvm", "compact"), ("allocated", "build", "public", "native-allocated", "compact"),
        ("invalid-flag", "build", "public", "native", "unknown"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command_name.to_owned(), source.display().to_string(), "--abi".into(), abi.into(), "--public-storage".into(), storage.into(),
            "--backend".into(), backend.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("cli-rejected-{name}"), &args); assert!(!result.status.success(), "{name}"); assert!(!rejected.exists(), "{name}");
    }
}
