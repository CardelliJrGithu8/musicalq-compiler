//! C018: explicit public LLVM SSA copy-out pointer lifetime policy.
//! Typed/raw words are independent; Poly consumes a frozen historical differential.
use musicalqcompiler::{artifact::Backend, llvm::Literals, module, plan::Plan,
    public::{self, LlvmOptions, Storage}};
use musicalqlang::{host::{self, Event, Module},
    ir::{Node, Op, Program, Rate, Slot, Type, Value, Write}, Span};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01845;
const ORIGINAL: &str = include_str!("../docs/development/C013/held-out.aud");
const SHORT: &str = include_str!("../docs/development/C014/held-out.aud");
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
// Exact C016 historical differential; original path and hash are retained in fixture provenance.
const POLY_REFERENCE: &str = include_str!("fixtures/c155_legacy_compile_inputs/c016_poly.reference.json");
const REFERENCE_SHA256: &str = "4d2280c87220e7bb9a8cd5ebd8d81bcadde0591a222490d91ac550a22b93fe1c";
const KEYS: [u32; 15] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff,
    0x00800000, 0x80800000, 0x3f800000, 0x33800000, 0x3f000000,
    0x7fc01234, 0x7fc05678, 0x7f801234, 0xffc01234];
const ARITHMETIC: [u32; 5] = [0x3f800000, 0, 0x80000000, 0, 0x80000000];
const PAYLOAD_OUTPUT: [u32; 8] = [0x80000000, 1, 0x80000001, 0x7fc01234, 0x7fc05678, 0x7f801234, 0xffc01234, 0];
const PAYLOAD_EVENTS: [(u32, u32, u32); 10] = [(0, 0, 0), (0, 0, 0x80000000), (1, 0, 1),
    (2, 0, 0x80000001), (3, 0, 0x3f000000), (3, 0, 0x7fc01234), (4, 0, 0x7fc05678),
    (5, 0, 0x7f801234), (6, 0, 0xffc01234), (7, 0, 0)];
fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C018"))
        .join("public-pointer-lifetimes").join(name)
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
    let mut text = String::from("\"");
    for character in value.chars() { match character {
        '\\' => text.push_str("\\\\"), '"' => text.push_str("\\\""), '\n' => text.push_str("\\n"),
        '\r' => text.push_str("\\r"), '\t' => text.push_str("\\t"), _ => text.push(character),
    }} text.push('"'); text
}
fn lower(source: &str, entry: Option<&str>) -> Program { musicalqlang::compile(source, entry).unwrap() }
fn reduced_source() -> String {
    let cut = ORIGINAL.find("        let half8 =").unwrap(); let commits = ORIGINAL.find("        left <- next_left;").unwrap();
    format!("{}{}", &ORIGINAL[..cut], ORIGINAL[commits..].replace("held <- restored299", "held <- restored7"))
}
fn ir_conservation(program: &Program, plan: &Plan, root: &Path, baseline: Option<&str>, literals: Literals) {
    fs::create_dir_all(root).unwrap();
    let layout = public::Layout::new_ssa(program, plan).unwrap(); layout.verify(plan).unwrap();
    assert_eq!(layout.context_words(plan), plan.state_initial.len() + 2);
    assert_eq!(layout.saved_mode_offset(plan) as usize, plan.state_initial.len() * 4);
    assert_eq!(layout.mode_offset(plan), layout.saved_mode_offset(plan) + 4);
    fs::write(root.join("descriptor.bin"), module::descriptor(plan).unwrap()).unwrap();
    for events in [false, true] {
        let off_options = LlvmOptions { literals, recompute_copy_pointers: false };
        let on_options = LlvmOptions { literals, recompute_copy_pointers: true };
        let off = if events { public::emit_llvm_with_events_and_options(plan, &layout, off_options) }
            else { public::emit_llvm_with_options(plan, &layout, off_options) }.unwrap();
        let old_api = if events { public::emit_llvm_with_events_and_literals(plan, &layout, literals) }
            else { public::emit_llvm_with_literals(plan, &layout, literals) }.unwrap();
        assert_eq!(off, old_api, "explicit false preserves the existing entry point");
        let default = if events { public::emit_llvm_with_events_and_options(plan, &layout, LlvmOptions::default()) }
            else { public::emit_llvm_with_options(plan, &layout, LlvmOptions::default()) }.unwrap();
        let old_default = if events { public::emit_llvm_with_events(plan, &layout) } else { public::emit_llvm(plan, &layout) }.unwrap();
        assert_eq!(default, old_default);
        let on = if events { public::emit_llvm_with_events_and_options(plan, &layout, on_options) }
            else { public::emit_llvm_with_options(plan, &layout, on_options) }.unwrap();
        let copies = if events { 2 } else { 1 }; let mut expected = off.clone();
        for slot in 0..plan.state_initial.len() {
            let before = format!("  %next{slot} = load i32, ptr %ctx{slot}, align 4\n  store i32 %next{slot}, ptr %pub{slot}, align 4\n");
            let after = format!("  %copy_ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  %copy_pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %next{slot} = load i32, ptr %copy_ctx{slot}, align 4\n  store i32 %next{slot}, ptr %copy_pub{slot}, align 4\n", 4 + slot);
            assert_eq!(off.matches(&before).count(), copies);
            assert_eq!(on.matches(&after).count(), copies);
            expected = expected.replace(&before, &after);
        }
        assert_eq!(on, expected, "whole module changes only the declared copy-out GEPs and their uses");
        assert_eq!(on.matches(" = getelementptr i32, ptr %context, i64 ").count(),
            off.matches(" = getelementptr i32, ptr %context, i64 ").count() + copies * plan.state_initial.len());
        assert_eq!(on.matches("%copy_pub").count(), copies * plan.state_initial.len() * 2);
        assert!(!on.contains("@mq_tick_v1") && !on.contains("noimplicitfloat"));
        let body = |text: &str| text.split_once("define internal void @mq_public_body_v1").unwrap().1
            .split_once("\ndefine i32 @aud_query(").unwrap().0.to_owned();
        assert_eq!(body(&on), body(&off), "entire SSA setup/body/literal/FP/commit/output text is exact");
        assert_eq!(on.matches("\"no-builtin-memset\"").count(), 2);
        let suffix = if events { "events" } else { "ordinary" };
        if let Some(name) = baseline {
            let archived = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "artifacts/development-C016/attempt-01/regression/public-literals/{name}/interned-O3-{suffix}/public-llvm.ll"));
            assert_eq!(off.as_bytes(), fs::read(archived).unwrap(), "exact frozen C016 SSA+Interned baseline");
        }
        fs::write(root.join(format!("baseline-{suffix}.ll")), off).unwrap();
        fs::write(root.join(format!("recompute-{suffix}.ll")), &on).unwrap();
        for mode in MODES {
            let guard = CallerMode::install(mode);
            let repeated = if events { public::emit_llvm_with_events_and_options(plan, &layout, on_options) }
                else { public::emit_llvm_with_options(plan, &layout, on_options) }.unwrap();
            let restored = mxcsr(); drop(guard); assert_eq!(restored, mode); assert_eq!(repeated, on);
        }
    }
    fs::write(root.join("evidence-ir.json"), format!(
        "{{\"policy\":\"SSA copy-out pointer recomputation only\",\"literal_policy\":{},\"state_words\":{},\"parameter_words\":{},\"plan_values\":{},\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"ordinary_copy_pairs\":{},\"event_module_copy_pairs\":{},\"full_module_declared_substitution_only\":true,\"full_ssa_body_exact\":true}}\n",
        json_string(if literals == Literals::Interned { "interned" } else { "legacy" }), plan.state_initial.len(),
        plan.parameter_initial.len(), plan.values.len(), layout.context_words(plan), layout.saved_mode_offset(plan),
        layout.mode_offset(plan), plan.state_initial.len(), plan.state_initial.len() * 2)).unwrap();
}
struct Matrix { program: Program, plan: Plan, images: Vec<(String, bool, public::Artifact)> }
impl Matrix {
    fn build(program: Program, source: Option<&str>, name: &str) -> Self {
        program.verify().unwrap(); let plan = Plan::lower(&program).unwrap(); let root = directory(name);
        fs::create_dir_all(&root).unwrap(); if let Some(source) = source { fs::write(root.join("source.aud"), source).unwrap(); }
        fs::write(root.join("program.txt"), format!("{program:#?}")).unwrap(); fs::write(root.join("plan.txt"), plan.dump()).unwrap();
        ir_conservation(&program, &plan, &root, Some(name), Literals::Interned);
        let mut images = Vec::new(); let mut results = Vec::new();
        for opt in [0, 3] { for events in [false, true] {
            let label = format!("recompute-O{opt}-{}", if events { "events" } else { "ordinary" }); let path = root.join(&label);
            match public::build_with_llvm_options(&program, Backend::Llvm, &path, opt, events, Storage::Ssa,
                LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: true }) {
                Ok(image) => {
                    assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), module::descriptor(&plan).unwrap());
                    assert_eq!(fs::read(image.dll.with_extension("ll")).unwrap(),
                        fs::read(root.join(if events { "recompute-events.ll" } else { "recompute-ordinary.ll" })).unwrap());
                    let metadata = fs::read_to_string(image.dll.with_extension("metadata.json")).unwrap();
                    assert!(metadata.contains("\"public_llvm_recompute_pointers\":true"));
                    assert!(metadata.contains("\"public_storage\":\"ssa\"") && metadata.contains("\"llvm_literals\":\"interned\""));
                    results.push(format!("{{\"storage\":\"ssa\",\"literal_policy\":\"interned\",\"recompute_copy_pointers\":true,\"opt\":{opt},\"events\":{events},\"status\":\"accepted\",\"dll\":{},\"error\":null}}", json_string(&image.dll.display().to_string())));
                    images.push((label, events, image));
                }
                Err(error) => {
                    results.push(format!("{{\"storage\":\"ssa\",\"literal_policy\":\"interned\",\"recompute_copy_pointers\":true,\"opt\":{opt},\"events\":{events},\"status\":\"rejected\",\"dll\":null,\"error\":{}}}", json_string(&error)));
                    fs::write(root.join("evidence-build-results.json"), format!("[{}]\n", results.join(",\n"))).unwrap();
                    panic!("{name}/{label}: mandatory admission failed: {error}");
                }
            }
            fs::write(root.join("evidence-build-results.json"), format!("[{}]\n", results.join(",\n"))).unwrap();
        }}
        Self { program, plan, images }
    }
}
fn short() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        assert_eq!(SHORT, reduced_source());
        for word in held::INPUT { let magnitude = word & 0x7fffffff; assert!(magnitude == 0 || (125..=127).contains(&(magnitude >> 23))); }
        Matrix::build(lower(SHORT, None), Some(SHORT), "short")
    })
}
fn payload_program() -> Program {
    let owner = "PublicLiteralPayload".to_owned(); let mut nodes = Vec::new();
    for word in KEYS.iter().chain(KEYS.iter().rev()) { nodes.push(Node { op: Op::Constant(Value::F32(f32::from_bits(*word))),
        ty: Type::F32, rate: Rate::Constant, span: Span::default(), owner: None }); }
    let duplicate = |index: usize| 29 - index;
    for (operation, a, b) in [("+", duplicate(8), 9), ("*", duplicate(6), 10), ("*", 7, duplicate(10)),
        ("*", duplicate(2), 8), ("*", 3, duplicate(8))] {
        nodes.push(Node { op: Op::Binary(operation.into(), a, b), ty: Type::F32, rate: Rate::Constant, span: Span::default(), owner: None });
    }
    nodes.push(Node { op: Op::Parameter(0), ty: Type::F32, rate: Rate::Parameter, span: Span::default(), owner: Some(owner.clone()) });
    Program { host_time: Default::default(), sample_bank: None, sample_lanes: Vec::new(),
        scratch: Vec::new(), scratch_writes: Vec::new(), param_info: std::collections::BTreeMap::new(), completion: None, tables: vec![], name: owner.clone(), inputs: vec![], nodes,
        states: (0..36).map(|index| Slot { name: format!("{owner}.word{index}"), owner: owner.clone(), initial: Value::F32(0.0), span: Span::default() }).collect(),
        params: vec![Slot { name: format!("{owner}.incoming"), owner: owner.clone(), initial: Value::F32(f32::from_bits(0x80000000)), span: Span::default() }],
        writes: (0..36).map(|index| Write { slot: index, value: index, span: Span::default(), owner: owner.clone() }).collect(),
        outputs: vec![musicalqlang::ir::Output { name: "y".into(), node: 35 }], delays: Vec::new(), delay_writes: Vec::new(), voices: Vec::new() }
}
fn payload() -> &'static Matrix { static MATRIX: OnceLock<Matrix> = OnceLock::new(); MATRIX.get_or_init(|| Matrix::build(payload_program(), None, "payload")) }
fn poly() -> &'static Matrix { static MATRIX: OnceLock<Matrix> = OnceLock::new(); MATRIX.get_or_init(|| Matrix::build(lower(POLY, Some("Poly")), Some(POLY), "poly")) }
fn events_json(events: &[(u32, u32, u32)]) -> String {
    events.iter().map(|(offset, index, value)| format!("[{offset},{index},{value}]")).collect::<Vec<_>>().join(",")
}
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<Event> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, index, value)| Event { offset: *offset - start as u32, index: *index, value: f32::from_bits(*value) }).collect()
}
fn split_in_place(module: &Module, instance: &mut host::Instance<'_>, buffer: &mut [f32], events: &[Event]) -> i32 {
    let exports = unsafe { module.exports() }; let mut start = 0usize;
    for event in events {
        let end = event.offset as usize;
        if end > start { let pointer = unsafe { buffer.as_mut_ptr().add(start) };
            let status = unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (end - start) as u32) }; if status != 0 { return status; } }
        let status = instance.set_param(event.index, event.value); if status != 0 { return status; } start = end;
    }
    let pointer = unsafe { buffer.as_mut_ptr().add(start) };
    unsafe { (exports.process)(instance.raw_state(), pointer.cast_const(), pointer, (buffer.len() - start) as u32) }
}
#[derive(Clone, Copy, Debug)] enum Route { Events, EventsInPlace, Split, SplitInPlace }
fn trace(matrix: &Matrix, image: &public::Artifact, dll: &Path, enabled: bool, label: &str, rate: u32,
    input: Option<&[f32]>, expected: &[u32], states: &[Vec<u32>], params: &[Vec<u32>],
    events: &[(u32, u32, u32)], partitions: &[&[usize]], retained: &mut Vec<String>) {
    let module = unsafe { Module::load(dll).unwrap() }; assert_eq!(module.event_requirements().is_some(), enabled);
    if let Some(requirements) = module.event_requirements() {
        assert_eq!([requirements.version, requirements.struct_size, requirements.event_size, requirements.event_align, requirements.capacity], [1, 20, 12, 4, 4096]); }
    let routes: &[Route] = if enabled { &[Route::Events, Route::EventsInPlace, Route::Split, Route::SplitInPlace] } else { &[Route::Split, Route::SplitInPlace] };
    for mode in MODES { for partition in partitions { for route in routes {
        let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{route:?}"); let capacity = expected.len() as u32;
        let mut instance = module.instance(rate as f32, capacity).unwrap(); instance.check_identity(&matrix.program, dll).unwrap();
        assert_eq!(&instance.state_bits()[4..4 + matrix.plan.state_initial.len()], matrix.plan.state_initial);
        assert_eq!(&instance.state_bits()[4 + matrix.plan.state_initial.len()..], matrix.plan.parameter_initial);
        let mut output = if matches!(route, Route::EventsInPlace | Route::SplitInPlace) && input.is_some() { input.unwrap().to_vec() }
            else { vec![f32::from_bits(SENTINEL); expected.len()] }; let mut start = 0; let mut callbacks = Vec::new();
        for frames in *partition {
            let end = start + frames; let before = instance.state_bits().to_vec(); let local = local_events(events, start, end);
            let guard = CallerMode::install(mode);
            let status = match route {
                Route::Events => instance.process_events(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::EventsInPlace => instance.process_events_in_place(&mut output[start..end], &local),
                Route::Split => instance.process_events_by_splitting(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::SplitInPlace => split_in_place(&module, &mut instance, &mut output[start..end], &local),
            };
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0, "{context}: frame {end}"); assert_eq!(restored, mode, "{context}: full caller word");
            if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: zero callback"); }
            else {
                assert_eq!(&instance.state_bits()[4..4 + matrix.plan.state_initial.len()], states[end - 1], "{context}: all state words");
                assert_eq!(&instance.state_bits()[4 + matrix.plan.state_initial.len()..], params[end - 1], "{context}: all parameter words");
                assert_eq!(words(&output[start..end]), expected[start..end], "{context}: output words");
            }
            assert_eq!(&instance.state_bits()[..4], &[public::MAGIC, capacity, (rate as f32).to_bits(), image.layout.fingerprint]);
            callbacks.push(format!("{{\"start\":{start},\"end\":{end},\"status\":{status},\"restored_mxcsr\":{restored},\"output_words\":{:?},\"public_words\":{:?}}}",
                words(&output[start..end]), instance.state_bits())); start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}");
        let guard = CallerMode::install(mode); assert_eq!(instance.reset(), 0);
        assert_eq!(&instance.state_bits()[4..4 + matrix.plan.state_initial.len()], matrix.plan.state_initial);
        assert_eq!(&instance.state_bits()[4 + matrix.plan.state_initial.len()..], params.last().unwrap(), "reset preserves parameters");
        let restored = mxcsr(); drop(guard); assert_eq!(restored, mode);
        retained.push(format!("{{\"dll\":{},\"label\":{},\"sample_rate\":{rate},\"caller_mxcsr\":{mode},\"route\":{},\"partition\":{partition:?},\"callbacks\":[{}],\"reset_public_words\":{:?},\"reset_mxcsr\":{restored}}}",
            json_string(&dll.display().to_string()), json_string(label), json_string(&format!("{route:?}")), callbacks.join(","), instance.state_bits()));
    }}}
}
fn retain_execution(name: &str, runs: &[String]) {
    fs::write(directory(name).join("evidence-execution.json"), format!("{{\"actual_callback_runs\":[{}]}}\n", runs.join(",\n"))).unwrap();
}

#[test]
fn independent_typed_and_raw_words_survive_recomputed_public_copyout() {
    let matrix = short(); assert_eq!(matrix.images.len(), 4);
    assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE); assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let mut runs = Vec::new();
    for (label, enabled, image) in &matrix.images { for rate in held::RATES {
        trace(matrix, image, &image.dll, *enabled, label, rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS, &mut runs); }}
    fs::write(directory("short").join("evidence-expected.json"), format!(
        "{{\"oracle\":\"unchanged independent C013 dyadic table on exact C014 source reduction\",\"source_sha256\":\"ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189\",\"original_source_sha256\":{},\"oracle_manifest_sha256\":{},\"input_words\":{:?},\"output_words\":{:?},\"state_words\":{states:?},\"parameter_words\":{params:?},\"events\":[{}]}}\n",
        json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256), held::INPUT, held::OUTPUT, events_json(&held::EVENTS))).unwrap();
    retain_execution("short", &runs);
    let matrix = payload(); assert_eq!((matrix.plan.values.len(), matrix.plan.state_initial.len(), matrix.plan.parameter_initial.len()), (36, 36, 1));
    assert_eq!(matrix.images.len(), 4); assert_eq!(matrix.plan.state_initial, vec![0; 36]); assert_eq!(matrix.plan.parameter_initial, [0x80000000]);
    assert!(!directory("payload").join("source.aud").exists(), "raw Program is not source-syntax support");
    let literals = KEYS.iter().chain(KEYS.iter().rev()).copied().collect::<Vec<_>>();
    let prefix = literals.iter().copied().chain(ARITHMETIC).collect::<Vec<_>>();
    let states = PAYLOAD_OUTPUT.iter().map(|word| prefix.iter().copied().chain([*word]).collect::<Vec<_>>()).collect::<Vec<_>>();
    let params = PAYLOAD_OUTPUT.iter().map(|word| vec![*word]).collect::<Vec<_>>(); let mut runs = Vec::new();
    for (label, enabled, image) in &matrix.images {
        trace(matrix, image, &image.dll, *enabled, label, 48000, None, &PAYLOAD_OUTPUT, &states, &params, &PAYLOAD_EVENTS, &held::PARTITIONS, &mut runs); }
    fs::write(directory("payload").join("evidence-expected.json"), format!(
        "{{\"oracle\":\"unchanged independently specified C016 raw payload and finite tie/FTZ/DAZ controls\",\"key_words\":{KEYS:?},\"literal_words\":{literals:?},\"arithmetic_words\":{ARITHMETIC:?},\"output_words\":{PAYLOAD_OUTPUT:?},\"state_words\":{states:?},\"parameter_words\":{params:?},\"events\":[{}],\"sample_rate\":48000,\"frames\":8}}\n",
        events_json(&PAYLOAD_EVENTS))).unwrap(); retain_execution("payload", &runs);
}

// A bounded decoder for only the frozen nonnegative raw-word array fields.
// No arithmetic, compiler Plan or evaluator participates in expected-word decoding.
fn array_numbers(text: &str, key: &str) -> Vec<u32> {
    let tail = text.split_once(&format!("\"{key}\":")).unwrap().1.trim_start(); assert!(tail.starts_with('['));
    let mut depth = 0; let mut end = None;
    for (position, byte) in tail.bytes().enumerate() { match byte {
        b'[' => depth += 1, b']' => { depth -= 1; if depth == 0 { end = Some(position + 1); break; } }, _ => (),
    }}
    tail[..end.unwrap()].split(|character: char| !character.is_ascii_digit()).filter(|part| !part.is_empty())
        .map(|part| part.parse::<u32>().unwrap()).collect()
}
fn poly_events() -> Vec<(u32, u32, u32)> {
    let mut events = Vec::new(); for voice in 0..8 { events.extend([(0, voice * 4, 1.0f32.to_bits()),
        (0, voice * 4 + 2, (110.0f32 + 55.0 * voice as f32).to_bits()), (0, voice * 4 + 3, 0.5f32.to_bits())]); }
    events.extend([(0, 32, 0), (0, 33, 0), (0, 34, 0.5f32.to_bits()), (0, 35, (1.0f32 / 4096.0).to_bits()), (0, 36, 0.25f32.to_bits()),
        (4, 1, 1.0f32.to_bits()), (7, 0, 2.0f32.to_bits()), (7, 3, 0.75f32.to_bits()), (9, 1, 2.0f32.to_bits()), (12, 29, 1.0f32.to_bits()), (15, 36, 0.5f32.to_bits())]); events
}
#[test]
fn original_poly_o0_o3_admission_matches_frozen_historical_word_timelines() {
    let matrix = poly(); assert_eq!((matrix.plan.values.len(), matrix.plan.state_initial.len(), matrix.plan.parameter_initial.len()), (2049, 64, 37));
    assert_eq!(matrix.images.len(), 4, "both optimizations and event variants are mandatory"); let events = poly_events();
    let sections = POLY_REFERENCE.split("\"sample_rate\":").skip(1).collect::<Vec<_>>(); assert_eq!(sections.len(), 3);
    let partitions: [&[usize]; 4] = [&[16], &[1; 16], &[0, 4, 0, 5, 0, 7, 0], &[3, 2, 6, 5]]; let mut runs = Vec::new();
    for (section, expected_rate) in sections.iter().zip(held::RATES) {
        let rate: u32 = section.split_once(',').unwrap().0.trim().parse().unwrap(); assert_eq!(rate, expected_rate);
        let output = array_numbers(section, "output_words"); let state_flat = array_numbers(section, "state_words"); let param_flat = array_numbers(section, "parameter_words");
        assert_eq!((output.len(), state_flat.len(), param_flat.len()), (16, 16 * 64, 16 * 37));
        let states = state_flat.chunks_exact(64).map(|row| row.to_vec()).collect::<Vec<_>>();
        let params = param_flat.chunks_exact(37).map(|row| row.to_vec()).collect::<Vec<_>>();
        assert!(output.iter().all(|word| f32::from_bits(*word).is_finite())); assert!(output.iter().any(|word| *word & 0x7fffffff != 0));
        for (label, enabled, image) in &matrix.images {
            trace(matrix, image, &image.dll, *enabled, label, rate, None, &output, &states, &params, &events, &partitions, &mut runs); }
    }
    fs::write(directory("poly").join("reference.json"), POLY_REFERENCE).unwrap();
    fs::write(directory("poly").join("evidence-expected.json"), format!(
        "{{\"oracle\":\"preexisting frozen Plan differential; no new evaluator expectation generation\",\"reference_path\":\"artifacts/development-C016/attempt-01/regression/public-literals/poly/reference.json\",\"reference_sha256\":{},\"source_sha256\":\"422726ca09af2640ca4f1cecfb6930ceacf1d75d654ea90ea3708555fc2c6796\",\"events\":[{}],\"rates\":[8000,48000,192000],\"frames\":16}}\n",
        json_string(REFERENCE_SHA256), events_json(&events))).unwrap(); retain_execution("poly", &runs);
}
fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap(); fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.log")), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"), result.status,
        String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(root.join(format!("{name}.json")), format!("{{\"command\":[{command}],\"exit_code\":{}}}\n", result.status.code().unwrap_or(-1))).unwrap(); result
}
fn retained_guard_lifecycle(matrix: &Matrix, image: &public::Artifact, dll: &Path) {
    assert_eq!((matrix.plan.state_initial.len(), matrix.plan.parameter_initial.len()), (5, 2)); assert!(matrix.plan.has_input);
    let module = unsafe { Module::load(dll).unwrap() }; let exports = unsafe { module.exports() };
    let mut rows = Vec::new();
    for mode in MODES {
        let mut instance = module.instance(48000.0, 8).unwrap(); let initial = instance.state_bits().to_vec(); let pointer = instance.raw_state();
        let mut query = [0xa5a5a5a5u32; 14]; let input = [1.0f32; 9]; let mut output = [f32::from_bits(SENTINEL); 9]; let mut statuses = Vec::new();
        let late_invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 7, index: 2, value: -1.0 }];
        let valid = local_events(&held::EVENTS, 0, 1); let guard = CallerMode::install(mode);
        unsafe {
            statuses.push((exports.query)(query.as_mut_ptr().cast(), 48));
            assert_eq!(&query[..12], &[1, 48, image.layout.state_bytes, 4, 2, 1, 1, 4096, 0, 0, 8000, 192000]);
            assert_eq!(&query[12..], &[0xa5a5a5a5; 2]);
            statuses.push((exports.process)(pointer, std::ptr::null(), std::ptr::null_mut(), 0));
            statuses.push((exports.process)(pointer, input.as_ptr(), output.as_mut_ptr(), 9));
            statuses.push((exports.process)(pointer, pointer.cast(), output.as_mut_ptr(), 1));
            let process = exports.process_events.unwrap();
            statuses.push(process(pointer, input.as_ptr(), output.as_mut_ptr(), 8, late_invalid.as_ptr(), 2));
            statuses.push(process(pointer, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), 0));
            assert_eq!(statuses, [0, 0, 2, 3, 4, 0]); assert_eq!(instance.state_bits(), initial);
            assert_eq!(words(&output), [SENTINEL; 9]); assert_eq!(mxcsr(), mode);
            statuses.push(process(pointer, input.as_ptr(), output.as_mut_ptr(), 1, valid.as_ptr(), valid.len() as u32));
        }
        assert_eq!(output[0].to_bits(), held::OUTPUT[0]); assert_eq!(&output[1..].iter().map(|v| v.to_bits()).collect::<Vec<_>>(), &[SENTINEL; 8]);
        assert_eq!(&instance.state_bits()[4..9], held::STATES[0]); assert_eq!(&instance.state_bits()[9..], held::PARAMETERS[0]);
        let processed = instance.state_bits().to_vec();
        statuses.push(instance.set_param(0, -0.0)); statuses.push(instance.reset());
        let mut reset = initial.clone(); reset[9] = 0x80000000; assert_eq!(instance.state_bits(), reset);
        statuses.push(unsafe { (exports.release)(pointer) }); let mut released = reset.clone(); released[0] = 0; assert_eq!(instance.state_bits(), released);
        statuses.push(instance.reset()); assert_eq!(instance.state_bits(), released);
        statuses.push(unsafe { (exports.prepare)(pointer, image.layout.state_bytes, 8000.0, 4) });
        let mut prepared = initial.clone(); prepared[1] = 4; prepared[2] = 8000.0f32.to_bits(); assert_eq!(instance.state_bits(), prepared);
        assert_eq!(statuses, [0, 0, 2, 3, 4, 0, 0, 0, 0, 0, 1, 0]);
        let restored = mxcsr(); drop(guard); assert_eq!(restored, mode);
        rows.push(format!("{{\"caller_mxcsr\":{mode},\"statuses\":{statuses:?},\"query_words\":{query:?},\"initial_public_words\":{initial:?},\"processed_public_words\":{processed:?},\"reset_public_words\":{reset:?},\"released_public_words\":{released:?},\"prepared_public_words\":{prepared:?},\"restored_mxcsr\":{restored}}}"));
    }
    fs::write(directory("cli-short").join("evidence-guards.json"), format!("{{\"actual_guard_lifecycle_runs\":[{}]}}\n", rows.join(",\n"))).unwrap();
}
#[test]
fn full_ir_options_cli_and_unsupported_requests_preserve_public_contract() {
    assert_eq!(LlvmOptions::default(), LlvmOptions { literals: Literals::Legacy, recompute_copy_pointers: false });
    let matrix = short(); ir_conservation(&matrix.program, &matrix.plan, &directory("scope-legacy"), None, Literals::Legacy);
    let zero = lower("processor PointerNoState { output y:f32; process { y=0.25; } }", None); let zero_plan = Plan::lower(&zero).unwrap();
    assert!(zero_plan.state_initial.is_empty() && zero_plan.parameter_initial.is_empty());
    ir_conservation(&zero, &zero_plan, &directory("scope-zero"), None, Literals::Interned);
    for storage in [Storage::Legacy, Storage::Compact] {
        let layout = if storage == Storage::Legacy { public::Layout::new(&matrix.program, &matrix.plan) }
            else { public::Layout::new_compact(&matrix.program, &matrix.plan) }.unwrap();
        for literals in [Literals::Legacy, Literals::Interned] {
            let options = LlvmOptions { literals, recompute_copy_pointers: true };
            assert!(public::emit_llvm_with_options(&matrix.plan, &layout, options).is_err());
            assert!(public::emit_llvm_with_events_and_options(&matrix.plan, &layout, options).is_err());
        }
    }
    for (backend, storage) in [(Backend::Llvm, Storage::Legacy), (Backend::Llvm, Storage::Compact), (Backend::Native, Storage::Legacy),
        (Backend::Native, Storage::Compact), (Backend::Native, Storage::Ssa), (Backend::NativeAllocated, Storage::Ssa)] {
        for literals in [Literals::Legacy, Literals::Interned] { for events in [false, true] {
            let rejected = directory(&format!("api-rejected-{}-{storage:?}-{literals:?}-{events}", backend.name())); assert!(!rejected.exists());
            let error = public::build_with_llvm_options(&matrix.program, backend, &rejected, 3, events, storage,
                LlvmOptions { literals, recompute_copy_pointers: true }).err().unwrap();
            assert!(error.contains("recomputed"), "{error}"); assert!(!rejected.exists());
        }}
    }
    let mut overbound = matrix.program.clone(); let mut slot = overbound.states[0].clone();
    while overbound.states.len() < 1024 { slot.name = format!("{}.padding{}", slot.owner, overbound.states.len()); overbound.states.push(slot.clone()); }
    overbound.verify().unwrap(); let rejected = directory("api-rejected-overbound"); assert!(!rejected.exists());
    let error = public::build_with_llvm_options(&overbound, Backend::Llvm, &rejected, 0, true, Storage::Ssa,
        LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: true }).err().unwrap();
    assert!(error.contains("stack"), "{error}"); assert!(!rejected.exists());
    let cli = directory("cli-short"); assert!(!cli.exists());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C014/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(), "--backend".into(), "llvm".into(),
        "--public-storage".into(), "ssa".into(), "--public-events".into(), "on".into(), "--llvm-literals".into(), "interned".into(), "--llvm-opt".into(), "3".into(),
        "--public-llvm-recompute-pointers".into(), "on".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args); assert!(result.status.success(), "CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.images.iter().find(|(label, enabled, _)| *enabled && label.starts_with("recompute-O3-")).unwrap().2; let dll = cli.join("public-llvm.dll");
    for extension in ["dll", "ll", "descriptor.bin", "metadata.json"] { assert_eq!(fs::read(dll.with_extension(extension)).unwrap(), fs::read(api.dll.with_extension(extension)).unwrap(), "CLI/API exact {extension}"); }
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let mut runs = Vec::new();
    for rate in held::RATES { trace(matrix, api, &dll, true, "CLI", rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS, &mut runs); }
    retain_execution("cli-short", &runs);
    retained_guard_lifecycle(matrix, api, &dll);
    let missing_source = cli.join("does-not-exist.aud"); assert!(!missing_source.exists());
    for (name, command, abi, backend, storage, value) in [
        ("internal", "build", "internal", "llvm", "ssa", "on"), ("legacy", "build", "public", "llvm", "legacy", "on"),
        ("compact", "build", "public", "native", "compact", "on"), ("native", "build", "public", "native", "ssa", "on"),
        ("allocated", "build", "public", "native-allocated", "ssa", "on"), ("check", "check", "public", "llvm", "ssa", "on"),
        ("inspect", "inspect", "public", "llvm", "ssa", "on"), ("render", "render", "public", "llvm", "ssa", "on"),
        ("invalid-value", "build", "public", "llvm", "ssa", "unknown"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command.to_owned(), missing_source.display().to_string(), "--abi".into(), abi.into(), "--backend".into(), backend.into(),
            "--public-storage".into(), storage.into(), "--public-llvm-recompute-pointers".into(), value.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("rejected-{name}"), &args); assert!(!result.status.success()); assert!(!rejected.exists());
        let error = String::from_utf8_lossy(&result.stderr); assert!(error.contains("recompute")); assert!(!error.contains("does-not-exist.aud"), "policy rejection precedes source read");
    }
    let rejected = directory("cli-rejected-missing-value"); assert!(!rejected.exists());
    let args = ["build".to_owned(), missing_source.display().to_string(), "--out".into(), rejected.display().to_string(), "--public-llvm-recompute-pointers".into()];
    let result = retained_cli(&cli, "rejected-missing-value", &args); assert!(!result.status.success()); assert!(!rejected.exists());
}
