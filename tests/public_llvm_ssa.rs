//! C015: LLVM public SSA context contains persistent words plus two FP words.
//! The short witness has an independent frozen oracle; Poly is a differential.
use musicalqcompiler::{artifact::Backend, llvm, module, native_public,
    plan::Plan, public::{self, Storage}, reference::Evaluator};
use musicalqlang::{host::{self, Event, Module}, ir::Program};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01545;
const ORIGINAL: &str = include_str!("../docs/development/C013/held-out.aud");
const SHORT: &str = include_str!("../docs/development/C014/held-out.aud");
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
const EFFECT: &str = include_str!("../examples/cooperation_effect.aud");
const NO_STATE: &str = "processor SsaNoState { output y:f32; process { y=0.25; } }";

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C015"))
        .join("public-ssa").join(name)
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
impl CallerMode { fn install(value: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(value); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }
fn json_string(value: &str) -> String {
    let mut result = String::from("\"");
    for character in value.chars() { match character {
        '\\' => result.push_str("\\\\"), '"' => result.push_str("\\\""), '\n' => result.push_str("\\n"),
        '\r' => result.push_str("\\r"), '\t' => result.push_str("\\t"), _ => result.push(character),
    }} result.push('"'); result
}
fn lower(source: &str, entry: Option<&str>) -> (Program, Plan) {
    let program = musicalqlang::compile(source, entry).unwrap();
    let plan = Plan::lower(&program).unwrap(); (program, plan)
}
fn reduced_source() -> String {
    let cut = ORIGINAL.find("        let half8 =").unwrap();
    let commits = ORIGINAL.find("        left <- next_left;").unwrap();
    format!("{}{}", &ORIGINAL[..cut], ORIGINAL[commits..].replace("held <- restored299", "held <- restored7"))
}

struct Matrix { program: Program, plan: Plan, artifacts: Vec<(String, bool, public::Artifact)> }
impl Matrix {
    fn build(source: &str, entry: Option<&str>, name: &str) -> Self {
        let (program, plan) = lower(source, entry); let root = directory(name);
        fs::create_dir_all(&root).unwrap(); fs::write(root.join("source.aud"), source).unwrap();
        fs::write(root.join("program.txt"), format!("{program:#?}")).unwrap();
        fs::write(root.join("plan.txt"), plan.dump()).unwrap();
        let mut artifacts = Vec::new(); let mut outcomes = Vec::new();
        for opt in [0, 3] { for events in [false, true] {
            let label = format!("ssa-O{opt}-{}", if events { "events" } else { "ordinary" }); let path = root.join(&label);
            match public::build_with_options(&program, Backend::Llvm, &path, opt, events, Storage::Ssa) {
                Ok(image) => {
                    outcomes.push(format!("{{\"storage\":\"ssa\",\"opt\":{opt},\"events\":{events},\"status\":\"accepted\",\"dll\":{},\"error\":null}}",
                        json_string(&image.dll.display().to_string())));
                    artifacts.push((label, events, image));
                }
                Err(error) => {
                    outcomes.push(format!("{{\"storage\":\"ssa\",\"opt\":{opt},\"events\":{events},\"status\":\"rejected\",\"dll\":null,\"error\":{}}}", json_string(&error)));
                    fs::write(root.join("build-results.json"), format!("[{}]\n", outcomes.join(",\n"))).unwrap();
                    // Only Poly O0 is an admission diagnostic. It may reject
                    // only at the existing actual helper gate, before DLL load.
                    assert!(name == "poly" && opt == 0, "{name}/{label}: {error}");
                    assert!(error.contains("public module contains a helper call or stack probe"), "{name}/{label}: {error}");
                    assert!(!path.join("public-llvm.dll").exists(), "rejected helper must not be linked/loaded");
                }
            }
        }}
        fs::write(root.join("build-results.json"), format!("[{}]\n", outcomes.join(",\n"))).unwrap();
        Self { program, plan, artifacts }
    }
}
fn short() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        assert_eq!(SHORT, reduced_source(), "reuse the exact predeclared C014 reduction");
        // Every nonzero frozen input has exponent 125..127. Halving and
        // doubling only shift that exponent, with no rounding/underflow.
        for word in held::INPUT { let magnitude = word & 0x7fffffff;
            assert!(magnitude == 0 || (125..=127).contains(&(magnitude >> 23))); }
        let matrix = Matrix::build(SHORT, None, "short");
        fs::write(directory("short").join("source-provenance.json"), format!(
            "{{\"source_sha256\":\"ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189\",\"original_source_sha256\":{},\"oracle_manifest_sha256\":{},\"oracle\":\"unchanged independent C013 dyadic table\",\"transform\":\"exact C014 eight half/double-pair reduction\"}}\n",
            json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256))).unwrap(); matrix
    })
}
fn poly() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(POLY, Some("Poly"), "poly"))
}

fn state<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4..4 + matrix.plan.state_initial.len()]
}
fn parameters<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] {
    &instance.state_bits()[4 + matrix.plan.state_initial.len()..]
}
fn header(matrix: &Matrix, image: &public::Artifact, instance: &host::Instance<'_>, rate: u32, capacity: u32) {
    assert_eq!(&instance.state_bits()[..4], &[public::MAGIC, capacity, (rate as f32).to_bits(), image.layout.fingerprint]);
    assert_eq!(image.layout.parameter_offset as usize, (4 + matrix.plan.state_initial.len()) * 4);
    assert_eq!(image.layout.state_bytes as usize, instance.state_bits().len() * 4);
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
fn trace(matrix: &Matrix, image: &public::Artifact, dll: &Path, events_enabled: bool, label: &str,
    rate: u32, input: Option<&[f32]>, expected: &[u32], states: &[Vec<u32>], params: &[Vec<u32>],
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
        let capacity = expected.len() as u32; let mut instance = module.instance(rate as f32, capacity).unwrap();
        instance.check_identity(&matrix.program, dll).unwrap(); header(matrix, image, &instance, rate, capacity);
        assert_eq!(state(matrix, &instance), matrix.plan.state_initial); assert_eq!(parameters(matrix, &instance), matrix.plan.parameter_initial);
        let mut output = if matches!(route, Route::EventsInPlace | Route::SplitInPlace) && input.is_some() {
            input.unwrap().to_vec() } else { vec![f32::from_bits(SENTINEL); expected.len()] };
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
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0, "{context}: frame {end}");
            assert_eq!(restored, mode, "{context}: complete caller word");
            if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: zero callback"); }
            else {
                assert_eq!(state(matrix, &instance), states[end - 1], "{context}: state");
                assert_eq!(parameters(matrix, &instance), params[end - 1], "{context}: parameters");
                assert_eq!(words(&output[start..end]), expected[start..end], "{context}: samples");
            }
            header(matrix, image, &instance, rate, capacity); start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}");
    }}}
}

fn replace_mode_offsets(text: &str, plan: &Plan, layout: &public::Layout) -> String {
    text.replace(&format!("%fpsaved = getelementptr i8, ptr %context, i64 {}\n", plan.saved_mode_offset()),
        &format!("%fpsaved = getelementptr i8, ptr %context, i64 {}\n", layout.saved_mode_offset(plan)))
        .replace(&format!("%fpmode = getelementptr i8, ptr %context, i64 {}\n", plan.mode_offset()),
            &format!("%fpmode = getelementptr i8, ptr %context, i64 {}\n", layout.mode_offset(plan)))
}
fn ir_conservation(program: &Program, plan: &Plan, source: &str, name: &str) {
    let root = directory(name); fs::create_dir_all(&root).unwrap();
    fs::write(root.join("source.aud"), source).unwrap();
    fs::write(root.join("descriptor.bin"), module::descriptor(plan).unwrap()).unwrap();
    let layout = public::Layout::new_ssa(program, plan).unwrap(); layout.verify(plan).unwrap();
    let persistent = plan.state_initial.len(); assert_eq!(layout.context_words(plan), persistent + 2);
    assert_eq!(layout.saved_mode_offset(plan) as usize, persistent * 4);
    assert_eq!(layout.mode_offset(plan) as usize, persistent * 4 + 4);
    assert_eq!(layout.frame_bytes, (((persistent + 2) * 4 + 15) & !15) + 72);
    assert_eq!(public::event_frame_bytes(plan, &layout).unwrap(), layout.frame_bytes + 32);
    assert_eq!(layout.storage, Storage::Ssa); assert!(layout.compact.is_none());
    let compact = public::Layout::new_compact(program, plan).unwrap();
    assert_eq!((layout.state_bytes, layout.fingerprint, layout.parameter_offset),
        (compact.state_bytes, compact.fingerprint, compact.parameter_offset));
    let original = llvm::emit(plan).unwrap();
    fs::write(root.join("internal-legacy.ll"), &original).unwrap();
    let block = original.find("define void @mq_process_v1").unwrap();
    let expected = replace_mode_offsets(&original[block..], plan, &layout)
        .replacen("define void @mq_process_v1", "define internal void @mq_public_body_v1", 1)
        .replacen(" strictfp nounwind uwtable ", " alwaysinline strictfp nounwind uwtable ", 1);
    for events in [false, true] {
        let emitted = if events { public::emit_llvm_with_events(plan, &layout) } else { public::emit_llvm(plan, &layout) }.unwrap();
        fs::write(root.join(if events { "ssa-events.ll" } else { "ssa-ordinary.ll" }), &emitted).unwrap();
        assert!(!emitted.contains("@mq_tick_v1"), "SSA context has no tick scratch");
        let body = emitted.split_once("define internal void @mq_public_body_v1").unwrap().1
            .split_once("\ndefine i32 @aud_query(").unwrap().0;
        assert_eq!(format!("define internal void @mq_public_body_v1{body}"), expected, "only the two physical FP offsets may change");
        assert_eq!(emitted.matches(&format!("%context = alloca [{} x i32], align 16", persistent + 2)).count(), if events { 2 } else { 1 });
        assert_eq!(emitted.matches("\"no-builtin-memset\"").count(), 2);
        for signature in ["aud_prepare(ptr %state, i32 %bytes, float %rate, i32 %capacity)", "aud_reset(ptr %state)"] {
            assert_eq!(emitted.matches(&format!("define i32 @{signature} nounwind uwtable \"no-builtin-memset\" {{\n")).count(), 1);
        }
        for line in body.lines().filter(|line| line.contains("getelementptr i8, ptr %context, i64 ")) {
            let offset: usize = line.split("i64 ").last().unwrap().parse().unwrap();
            assert!(offset < (persistent + 2) * 4, "every physical context access is within persistent/FP words: {line}");
        }
        // When legacy admission is available, require exact whole-wrapper
        // conservation after the declared alloca/FP-offset substitutions and
        // the two named lifecycle attributes from the retained helper repair.
        if let Ok(legacy) = public::Layout::new(program, plan) {
            let old = if events { public::emit_llvm_with_events(plan, &legacy) } else { public::emit_llvm(plan, &legacy) }.unwrap();
            fs::write(root.join(if events { "legacy-events.ll" } else { "legacy-ordinary.ll" }), &old).unwrap();
            let mut normalized = replace_mode_offsets(&old, plan, &layout).replace(
                &format!("%context = alloca [{} x i32], align 16", plan.context_words()),
                &format!("%context = alloca [{} x i32], align 16", persistent + 2));
            for signature in ["aud_prepare(ptr %state, i32 %bytes, float %rate, i32 %capacity)", "aud_reset(ptr %state)"] {
                let before = format!("define i32 @{signature} nounwind uwtable {{\n");
                let after = format!("define i32 @{signature} nounwind uwtable \"no-builtin-memset\" {{\n");
                assert_eq!(normalized.matches(&before).count(), 1);
                assert_eq!(emitted.matches(&after).count(), 1);
                normalized = normalized.replacen(&before, &after, 1);
            }
            assert_eq!(normalized, emitted, "all public guards, query words and lifecycle operations stay identical");
        }
    }
    assert!(native_public::encode(plan, &layout).is_err());
    assert!(native_public::encode_with_events(plan, &layout).is_err());
    for field in 0..5 {
        let mut malformed = layout.clone();
        match field { 0 => malformed.state_bytes += 4, 1 => malformed.parameter_offset += 4,
            2 => malformed.fingerprint ^= 1 << 20, 3 => malformed.frame_bytes += 16,
            4 => malformed.compact = Some(musicalqcompiler::compact::Context::new(plan).unwrap()), _ => unreachable!() }
        assert!(public::emit_llvm(plan, &malformed).is_err());
        assert!(public::emit_llvm_with_events(plan, &malformed).is_err());
    }
    let mut other = plan.clone();
    if let Some(word) = other.parameter_initial.first_mut() { *word ^= 1; }
    else if let Some(value) = other.values.iter_mut().find(|value| matches!(value.instruction, musicalqcompiler::plan::Instruction::Constant(_))) {
        if let musicalqcompiler::plan::Instruction::Constant(word) = &mut value.instruction { *word ^= 1; }
    } else { other.name.push_str("Mismatch"); }
    assert!(public::Layout::new_ssa(program, &other).is_err(), "layout construction must bind the exact Program/Plan pair");
    fs::write(root.join("ir-proof.json"), format!(
        "{{\"proof\":\"exact legacy internal block with only public symbol/alwaysinline/two FP offset substitutions; admitted whole wrappers with only FP offsets/context alloca substitutions and no-builtin-memset on prepare/reset\",\"state_words\":{persistent},\"semantic_context_words\":{},\"physical_context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"declared_frame_bytes\":{},\"public_state_bytes\":{},\"fingerprint\":{},\"parameter_offset\":{},\"legacy_public_admitted\":{}}}\n",
        plan.context_words(), layout.context_words(plan), layout.saved_mode_offset(plan), layout.mode_offset(plan), layout.frame_bytes,
        layout.state_bytes, layout.fingerprint, layout.parameter_offset, public::Layout::new(program, plan).is_ok())).unwrap();
}

#[test]
fn physical_context_and_ir_conservation_are_independent_of_semantic_scratch() {
    for (name, source, entry) in [("short", SHORT, None), ("poly", POLY, Some("Poly")), ("effect", EFFECT, None), ("no-state", NO_STATE, None)] {
        let (program, plan) = lower(source, entry); ir_conservation(&program, &plan, source, name);
        if plan.name == "Poly" {
            assert_eq!((plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len(), plan.context_words()), (2049, 64, 37, 2115));
            assert_eq!(public::Layout::new_ssa(&program, &plan).unwrap().context_words(&plan), 66);
            assert!(public::Layout::new(&program, &plan).unwrap_err().contains("stack"));
        }
        if name == "no-state" {
            let layout = public::Layout::new_ssa(&program, &plan).unwrap();
            assert_eq!((plan.state_initial.len(), plan.parameter_initial.len(), layout.context_words(&plan)), (0, 0, 2));
            assert_eq!((layout.saved_mode_offset(&plan), layout.mode_offset(&plan)), (0, 4));
        }
    }
}

#[test]
fn frozen_short_typed_witness_preserves_all_public_routes_rates_modes_and_partitions() {
    assert_eq!(held::SOURCE_SHA256, "cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1");
    assert_eq!(held::MANIFEST_SHA256, "4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0");
    let matrix = short(); assert_eq!(matrix.artifacts.len(), 4);
    assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE); assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS);
    assert_eq!(held::STATES[5][2], 0x80000000);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let input = floats(&held::INPUT);
    for (label, enabled, image) in &matrix.artifacts {
        assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), module::descriptor(&matrix.plan).unwrap());
        for rate in held::RATES { trace(matrix, image, &image.dll, *enabled, label, rate, Some(&input), &held::OUTPUT,
            &states, &params, &held::EVENTS, &held::PARTITIONS); }
    }
}

fn poly_events() -> Vec<(u32, u32, u32)> {
    let mut events = Vec::new();
    for voice in 0..8 { events.extend([(0, voice * 4, 1.0f32.to_bits()),
        (0, voice * 4 + 2, (110.0f32 + 55.0 * voice as f32).to_bits()), (0, voice * 4 + 3, 0.5f32.to_bits())]); }
    events.extend([(0, 32, 0), (0, 33, 0), (0, 34, 0.5f32.to_bits()), (0, 35, (1.0f32 / 4096.0).to_bits()), (0, 36, 0.25f32.to_bits()),
        (4, 1, 1.0f32.to_bits()), (7, 0, 2.0f32.to_bits()), (7, 3, 0.75f32.to_bits()),
        (9, 1, 2.0f32.to_bits()), (12, 29, 1.0f32.to_bits()), (15, 36, 0.5f32.to_bits())]); events
}
fn reference_trace(plan: &Plan, rate: u32, frames: usize, events: &[(u32, u32, u32)]) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut evaluator = Evaluator::new(plan); let mut output = Vec::new(); let mut states = Vec::new(); let mut params = Vec::new();
    for frame in 0..frames {
        for (offset, index, word) in events { if *offset as usize == frame { evaluator.parameters_mut()[*index as usize] = f32::from_bits(*word); } }
        output.push(evaluator.tick(plan, 0.0, rate as f32).to_bits()); states.push(words(evaluator.state())); params.push(words(evaluator.parameters_mut()));
    } (output, states, params)
}

#[test]
fn poly_o3_admission_and_o0_actual_helper_diagnostics_preserve_plan_differential_timelines() {
    let matrix = poly(); let events = poly_events();
    for enabled in [false, true] { assert!(matrix.artifacts.iter().any(|(label, events, _)| *events == enabled && label.starts_with("ssa-O3-")), "Poly O3 ordinary/event must admit"); }
    let partitions: [&[usize]; 4] = [&[16], &[1; 16], &[0, 4, 0, 5, 0, 7, 0], &[3, 2, 6, 5]];
    let mut retained = String::from("{\n  \"oracle\":\"Plan reference differential, not an independent numerical oracle\",\n  \"rates\":[\n");
    for (position, rate) in held::RATES.iter().enumerate() {
        let (output, states, params) = reference_trace(&matrix.plan, *rate, 16, &events);
        assert!(output.iter().all(|word| f32::from_bits(*word).is_finite())); assert!(output.iter().any(|word| *word & 0x7fffffff != 0));
        for (label, enabled, image) in &matrix.artifacts {
            trace(matrix, image, &image.dll, *enabled, label, *rate, None, &output, &states, &params, &events, &partitions);
            // No-input execution ignores even this misaligned pointer into
            // allocated instance state; event/output rules remain enforced.
            let module = unsafe { Module::load(&image.dll).unwrap() }; let mut instance = module.instance(*rate as f32, 16).unwrap();
            let pointer = instance.raw_state(); let mut sample = [f32::from_bits(SENTINEL)]; let first_events = local_events(&events, 0, 1);
            let guard = CallerMode::install(0x9fe5);
            let status = unsafe { if let Some(process) = module.exports().process_events {
                process(pointer, pointer.cast::<u8>().add(1).cast(), sample.as_mut_ptr(), 1, first_events.as_ptr(), first_events.len() as u32)
            } else {
                for event in &first_events { assert_eq!(instance.set_param(event.index, event.value), 0); }
                (module.exports().process)(pointer, pointer.cast::<u8>().add(1).cast(), sample.as_mut_ptr(), 1)
            }};
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0); assert_eq!(restored, 0x9fe5);
            assert_eq!(sample[0].to_bits(), output[0]); assert_eq!(state(matrix, &instance), states[0]); assert_eq!(parameters(matrix, &instance), params[0]);
        }
        retained.push_str(&format!("    {{\"sample_rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{params:?}}}{}\n", if position == held::RATES.len() - 1 { "" } else { "," }));
    }
    retained.push_str("  ]\n}\n"); fs::write(directory("poly").join("reference.json"), retained).unwrap();
}

#[test]
fn ssa_public_guard_event_precedence_and_lifecycle_are_atomic() {
    let matrix = short();
    for (label, enabled, image) in &matrix.artifacts {
        let module = unsafe { Module::load(&image.dll).unwrap() }; let exports = unsafe { module.exports() };
        for mode in MODES {
            let mut instance = module.instance(48000.0, 8).unwrap(); let initial = instance.state_bits().to_vec(); let pointer = instance.raw_state();
            let mut query = [0xa5a5a5a5u32; 14]; let input = floats(&held::INPUT); let mut output = [f32::from_bits(SENTINEL); 9];
            let guard = CallerMode::install(mode);
            unsafe {
                assert_eq!((exports.query)(query.as_mut_ptr().cast(), 47), 1); assert_eq!(query, [0xa5a5a5a5; 14]);
                assert_eq!((exports.query)(query.as_mut_ptr().cast(), 48), 0);
                assert_eq!(&query[..12], &[1, 48, image.layout.state_bytes, 4, 2, 1, 1, 4096, 0, 0, 8000, 192000]);
                assert_eq!(&query[12..], &[0xa5a5a5a5; 2]);
                assert_eq!((exports.process)(pointer, std::ptr::null(), std::ptr::null_mut(), 0), 0);
                assert_eq!((exports.process)(pointer, input.as_ptr(), output.as_mut_ptr(), 9), 2);
                assert_eq!((exports.process)(pointer, pointer.cast(), output.as_mut_ptr(), 1), 3);
                assert_eq!((exports.process)(pointer, output.as_ptr(), output.as_mut_ptr().add(1), 3), 3);
                assert_eq!((exports.set_param)(pointer, 2, 2.0), 2);
                if *enabled {
                    let process = exports.process_events.unwrap();
                    let late_invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 3, index: 2, value: -1.0 }];
                    let unordered = [Event { offset: 1, index: 0, value: 2.0 }, Event { offset: 0, index: 0, value: -1.0 }];
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 8, late_invalid.as_ptr(), 2), 4);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 8, late_invalid.as_ptr(), 2), 4);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 9, late_invalid.as_ptr(), 2), 2);
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 8, unordered.as_ptr(), 2), 4);
                    assert_eq!(process(pointer, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0), 0);
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 0, late_invalid.as_ptr(), 1), 4);
                    assert_eq!(process(pointer, input.as_ptr(), output.as_mut_ptr(), 1, pointer.cast(), 1), 4);
                }
            }
            assert_eq!(instance.state_bits(), initial, "{label}: rejection must be atomic"); assert_eq!(words(&output), [SENTINEL; 9]);
            assert_eq!(instance.set_param(0, -0.0), 0); assert_eq!(instance.reset(), 0);
            assert_eq!(state(matrix, &instance), matrix.plan.state_initial); let mut reset_params = matrix.plan.parameter_initial.clone(); reset_params[0] = 0x80000000;
            assert_eq!(parameters(matrix, &instance), reset_params);
            let before_release = instance.state_bits().to_vec(); assert_eq!(unsafe { (exports.release)(pointer) }, 0);
            let mut released = before_release; released[0] = 0; assert_eq!(instance.state_bits(), released); assert_eq!(instance.reset(), 1);
            unsafe {
                assert_eq!((exports.process)(pointer, std::ptr::null(), std::ptr::null_mut(), 0), 1);
                assert_eq!((exports.prepare)(pointer, image.layout.state_bytes, 48000.0, 8), 0);
            }
            assert_eq!(instance.state_bits(), initial); let restored = mxcsr(); drop(guard);
            assert_eq!(restored, mode, "{label}: query/lifecycle/rejection full caller word");
        }
    }
}

fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap(); fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.log")), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"),
        result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(root.join(format!("{name}.json")), format!("{{\"command\":[{command}],\"exit_code\":{}}}\n", result.status.code().unwrap_or(-1))).unwrap(); result
}

#[test]
fn ssa_cli_equals_api_and_unsupported_or_overbound_requests_create_no_outputs() {
    let matrix = short();
    for backend in [Backend::Native, Backend::NativeAllocated] { for events in [false, true] {
        let path = directory(&format!("rejected-{}-{events}", backend.name())); assert!(!path.exists());
        let error = public::build_with_options(&matrix.program, backend, &path, 3, events, Storage::Ssa).err().unwrap();
        assert!(error.to_ascii_lowercase().contains("ssa") || error.contains("native-allocated"), "{error}"); assert!(!path.exists());
    }}
    // LLVM's reduced physical context cannot remove persistent state. This
    // valid Program must reject under the unchanged exclusive page bound.
    let mut overbound = matrix.program.clone(); let mut slot = overbound.states[0].clone();
    while overbound.states.len() < 1024 { slot.name = format!("{}.padding{}", slot.owner, overbound.states.len()); overbound.states.push(slot.clone()); }
    overbound.verify().unwrap();
    for events in [false, true] {
        let path = directory(&format!("rejected-state-overbound-{events}")); assert!(!path.exists());
        let error = public::build_with_options(&overbound, Backend::Llvm, &path, 3, events, Storage::Ssa).err().unwrap();
        assert!(error.contains("stack"), "{error}"); assert!(!path.exists());
    }
    let cli = directory("cli-short"); assert!(!cli.exists());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C014/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(), "--public-events".into(), "on".into(),
        "--public-storage".into(), "ssa".into(), "--backend".into(), "llvm".into(), "--llvm-opt".into(), "3".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args);
    assert!(result.status.success(), "SSA CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.artifacts.iter().find(|(label, events, _)| *events && label.starts_with("ssa-O3-")).unwrap().2;
    let dll = cli.join("public-llvm.dll");
    for extension in ["dll", "ll", "descriptor.bin", "metadata.json"] {
        assert_eq!(fs::read(dll.with_extension(extension)).unwrap(), fs::read(api.dll.with_extension(extension)).unwrap(), "CLI/API exact {extension}");
    }
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for rate in held::RATES { trace(matrix, api, &dll, true, "CLI", rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS); }
    for (name, command, abi, backend, storage, extra) in [
        ("internal", "build", "internal", "llvm", "ssa", None), ("check", "check", "public", "llvm", "ssa", None),
        ("inspect", "inspect", "public", "llvm", "ssa", None), ("render", "render", "public", "llvm", "ssa", None),
        ("native", "build", "public", "native", "ssa", None), ("allocated", "build", "public", "native-allocated", "ssa", None),
        ("invalid-storage", "build", "public", "llvm", "unknown", None), ("invalid-opt", "build", "public", "llvm", "ssa", Some(("--llvm-opt", "2"))),
        ("interned", "build", "public", "llvm", "legacy", Some(("--llvm-literals", "interned"))),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let mut args = vec![command.to_owned(), source.display().to_string(), "--abi".into(), abi.into(), "--public-storage".into(), storage.into(),
            "--backend".into(), backend.into(), "--out".into(), rejected.display().to_string()];
        if let Some((flag, value)) = extra { args.extend([flag.into(), value.into()]); }
        let result = retained_cli(&cli, &format!("cli-rejected-{name}"), &args);
        assert!(!result.status.success(), "{name} must reject"); assert!(!rejected.exists(), "{name} must not emit files");
    }
    let rejected = directory("cli-rejected-missing-storage"); assert!(!rejected.exists());
    let args = ["build".to_owned(), source.display().to_string(), "--out".into(), rejected.display().to_string(), "--public-storage".into()];
    let result = retained_cli(&cli, "cli-rejected-missing-storage", &args); assert!(!result.status.success()); assert!(!rejected.exists());
}
