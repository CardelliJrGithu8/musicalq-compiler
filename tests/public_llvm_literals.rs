//! C016: explicit public LLVM SSA block literal interning.
//! Short/payload expectations are independent; Poly is a Plan differential.
use musicalqcompiler::{artifact::Backend, llvm::Literals, module,
    plan::{Instruction, Plan}, public::{self, Storage}, reference::Evaluator};
use musicalqlang::{host::{self, Event, Module}, ir::{Node, Op, Program, Rate, Slot, Type, Value, Write}, Span};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01645;
const ORIGINAL: &str = include_str!("../docs/development/C013/held-out.aud");
const SHORT: &str = include_str!("../docs/development/C014/held-out.aud");
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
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
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C016"))
        .join("public-literals").join(name)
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
fn lower(source: &str, entry: Option<&str>) -> Program { musicalqlang::compile(source, entry).unwrap() }
fn reduced_source() -> String {
    let cut = ORIGINAL.find("        let half8 =").unwrap(); let commits = ORIGINAL.find("        left <- next_left;").unwrap();
    format!("{}{}", &ORIGINAL[..cut], ORIGINAL[commits..].replace("held <- restored299", "held <- restored7"))
}

fn source_literals(plan: &Plan) -> Vec<(usize, u32)> {
    plan.values.iter().enumerate().filter_map(|(index, value)| match value.instruction {
        Instruction::Constant(word) => Some((index, word)), _ => None,
    }).collect()
}
fn first_literals(plan: &Plan) -> Vec<(usize, u32)> {
    let mut first = Vec::new();
    for item in source_literals(plan) { if !first.iter().any(|(_, word)| *word == item.1) { first.push(item); } }
    first
}
fn parsed_setup(block: &str) -> Vec<(usize, u32)> {
    let setup = block.split("  br label %loop\n").next().unwrap(); let mut result = Vec::new();
    for line in setup.lines() {
        let Some(tail) = line.trim_start().strip_prefix("%literal") else { continue; };
        let (index, word) = tail.split_once(" = bitcast i32 ").unwrap(); let index = index.parse::<usize>().unwrap();
        let word = word.strip_suffix(" to float").unwrap().parse::<u32>().unwrap();
        assert!(setup.contains(&format!("%v{index} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %literal{index}) strictfp")));
        result.push((index, word));
    }
    assert_eq!(setup.lines().filter(|line| line.contains("call float asm sideeffect \"\", \"=x,0,~{memory}\"")).count(), result.len()); result
}
fn normalize_values(plan: &Plan, text: &str) -> String {
    let first = first_literals(plan); let source = source_literals(plan); let mut result = String::new(); let mut remaining = text;
    while let Some(position) = remaining.find("%v") {
        result.push_str(&remaining[..position]); let tail = &remaining[position + 2..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 { result.push_str("%v"); remaining = tail; continue; }
        let value = tail[..digits].parse::<usize>().unwrap();
        let representative = if let Some((_, word)) = source.iter().find(|(index, _)| *index == value) {
            first.iter().find(|(_, first_word)| *first_word == *word).unwrap().0
        } else { value };
        result.push_str(&format!("%v{representative}")); remaining = &tail[digits..];
    }
    result.push_str(remaining); result
}
fn normalized_body(plan: &Plan, legacy: &str) -> String {
    let (setup, loop_body) = legacy.split_once("  br label %loop\n").unwrap();
    let first = first_literals(plan);
    let duplicate: Vec<_> = source_literals(plan).iter().filter(|item| !first.contains(item)).map(|(index, _)| *index).collect();
    let mut result = String::new(); let mut removed = 0;
    for line in setup.lines() {
        if duplicate.iter().any(|index| line.starts_with(&format!("  %literal{index} = bitcast i32 ")) ||
            line.starts_with(&format!("  %v{index} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %literal{index}) strictfp"))) { removed += 1; }
        else { result.push_str(line); result.push('\n'); }
    }
    assert_eq!(removed, duplicate.len() * 2, "remove precisely each duplicate's bitcast and opaque load");
    result.push_str("  br label %loop\n"); result.push_str(&normalize_values(plan, loop_body)); result
}
fn ir_conservation(program: &Program, plan: &Plan, root: &Path) {
    let layout = public::Layout::new_ssa(program, plan).unwrap();
    assert_eq!(layout.context_words(plan), plan.state_initial.len() + 2);
    let source = source_literals(plan); let first = first_literals(plan);
    assert!(source.len() > first.len(), "the fixture must actually contain duplicate exact literal words");
    fs::write(root.join("descriptor.bin"), module::descriptor(plan).unwrap()).unwrap();
    for events in [false, true] {
        let legacy = if events { public::emit_llvm_with_events_and_literals(plan, &layout, Literals::Legacy) }
            else { public::emit_llvm_with_literals(plan, &layout, Literals::Legacy) }.unwrap();
        let existing = if events { public::emit_llvm_with_events(plan, &layout) } else { public::emit_llvm(plan, &layout) }.unwrap();
        assert_eq!(legacy, existing, "existing SSA policy retains exact Legacy IR");
        let interned = if events { public::emit_llvm_with_events_and_literals(plan, &layout, Literals::Interned) }
            else { public::emit_llvm_with_literals(plan, &layout, Literals::Interned) }.unwrap();
        let (legacy_declarations, legacy_body) = legacy.split_once("define internal void @mq_public_body_v1").unwrap();
        let (intern_declarations, intern_body) = interned.split_once("define internal void @mq_public_body_v1").unwrap();
        let (legacy_body, legacy_wrappers) = legacy_body.split_once("\ndefine i32 @aud_query(").unwrap();
        let (intern_body, intern_wrappers) = intern_body.split_once("\ndefine i32 @aud_query(").unwrap();
        assert_eq!(legacy_declarations, intern_declarations); assert_eq!(legacy_wrappers, intern_wrappers, "no public wrapper/attribute/context change");
        assert_eq!(parsed_setup(legacy_body), source); assert_eq!(parsed_setup(intern_body), first);
        assert_eq!(normalized_body(plan, legacy_body), intern_body, "only exact duplicate literal setup and operands may change");
        assert!(!interned.contains("@mq_tick_v1")); assert_eq!(interned.matches("\"no-builtin-memset\"").count(), 2);
        let suffix = if events { "events" } else { "ordinary" };
        fs::write(root.join(format!("legacy-{suffix}.ll")), &legacy).unwrap();
        fs::write(root.join(format!("interned-{suffix}.ll")), &interned).unwrap();
        for mode in MODES {
            let guard = CallerMode::install(mode);
            let repeated = if events { public::emit_llvm_with_events_and_literals(plan, &layout, Literals::Interned) }
                else { public::emit_llvm_with_literals(plan, &layout, Literals::Interned) }.unwrap();
            let restored = mxcsr(); drop(guard); assert_eq!(repeated, interned); assert_eq!(restored, mode, "word-based interning is compile-mode independent");
        }
    }
    let source_json = source.iter().map(|(index, word)| format!("[{index},{word}]")).collect::<Vec<_>>().join(",");
    let first_json = first.iter().map(|(index, word)| format!("[{index},{word}]")).collect::<Vec<_>>().join(",");
    fs::write(root.join("ir-proof.json"), format!(
        "{{\"proof\":\"first source occurrence of exact u32 literal words; remove only duplicate setup bitcast/opaque load pairs and remap only Constant value operands; declarations and complete public wrappers identical\",\"literal_occurrences\":[{source_json}],\"literal_representatives\":[{first_json}],\"state_words\":{},\"physical_context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"public_state_bytes\":{},\"fingerprint\":{},\"parameter_offset\":{},\"llvm_literals\":\"interned\"}}\n",
        plan.state_initial.len(), layout.context_words(plan), layout.saved_mode_offset(plan), layout.mode_offset(plan), layout.state_bytes, layout.fingerprint, layout.parameter_offset)).unwrap();
}

struct Matrix { program: Program, plan: Plan, artifacts: Vec<(String, bool, public::Artifact)> }
impl Matrix {
    fn build(program: Program, source: Option<&str>, name: &str) -> Self {
        program.verify().unwrap(); let plan = Plan::lower(&program).unwrap(); let root = directory(name);
        fs::create_dir_all(&root).unwrap(); if let Some(source) = source { fs::write(root.join("source.aud"), source).unwrap(); }
        fs::write(root.join("program.txt"), format!("{program:#?}")).unwrap(); fs::write(root.join("plan.txt"), plan.dump()).unwrap();
        ir_conservation(&program, &plan, &root);
        let mut artifacts = Vec::new(); let mut outcomes = Vec::new();
        for opt in [0, 3] { for events in [false, true] {
            let label = format!("interned-O{opt}-{}", if events { "events" } else { "ordinary" }); let path = root.join(&label);
            match public::build_with_literals(&program, Backend::Llvm, &path, opt, events, Storage::Ssa, Literals::Interned) {
                Ok(image) => {
                    outcomes.push(format!("{{\"storage\":\"ssa\",\"literal_policy\":\"interned\",\"opt\":{opt},\"events\":{events},\"status\":\"accepted\",\"dll\":{},\"error\":null}}", json_string(&image.dll.display().to_string())));
                    artifacts.push((label, events, image));
                }
                Err(error) => {
                    outcomes.push(format!("{{\"storage\":\"ssa\",\"literal_policy\":\"interned\",\"opt\":{opt},\"events\":{events},\"status\":\"rejected\",\"dll\":null,\"error\":{}}}", json_string(&error)));
                    fs::write(root.join("build-results.json"), format!("[{}]\n", outcomes.join(",\n"))).unwrap();
                    assert!(name == "poly" && opt == 0, "{name}/{label}: {error}");
                    assert!(error.contains("public module contains a helper call or stack probe"), "{name}/{label}: {error}");
                    assert!(!path.join("public-llvm.dll").exists(), "actual helper rejects before DLL link/load");
                }
            }
        }}
        fs::write(root.join("build-results.json"), format!("[{}]\n", outcomes.join(",\n"))).unwrap(); Self { program, plan, artifacts }
    }
}
fn short() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        assert_eq!(SHORT, reduced_source());
        for word in held::INPUT { let magnitude = word & 0x7fffffff; assert!(magnitude == 0 || (125..=127).contains(&(magnitude >> 23))); }
        let matrix = Matrix::build(lower(SHORT, None), Some(SHORT), "short");
        fs::write(directory("short").join("source-provenance.json"), format!(
            "{{\"source_sha256\":\"ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189\",\"original_source_sha256\":{},\"oracle_manifest_sha256\":{},\"oracle\":\"unchanged independent C013 dyadic table\",\"transform\":\"exact C014 eight half/double-pair reduction\"}}\n",
            json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256))).unwrap(); matrix
    })
}
fn payload_program() -> Program {
    let owner = "PublicLiteralPayload".to_owned(); let mut nodes = Vec::new(); let mut writes = Vec::new();
    for word in KEYS.iter().chain(KEYS.iter().rev()) { nodes.push(Node { op: Op::Constant(Value::F32(f32::from_bits(*word))),
        ty: Type::F32, rate: Rate::Constant, span: Span::default(), owner: None }); }
    let duplicate = |index: usize| 29 - index;
    for (operation, a, b) in [("+", duplicate(8), 9), ("*", duplicate(6), 10), ("*", 7, duplicate(10)),
        ("*", duplicate(2), 8), ("*", 3, duplicate(8))] {
        nodes.push(Node { op: Op::Binary(operation.into(), a, b), ty: Type::F32, rate: Rate::Constant, span: Span::default(), owner: None });
    }
    nodes.push(Node { op: Op::Parameter(0), ty: Type::F32, rate: Rate::Parameter, span: Span::default(), owner: Some(owner.clone()) });
    let states = (0..36).map(|index| Slot { name: format!("{owner}.word{index}"), owner: owner.clone(), initial: Value::F32(0.0), span: Span::default() }).collect();
    for index in 0..36 { writes.push(Write { slot: index, value: index, span: Span::default(), owner: owner.clone() }); }
    Program { host_time: Default::default(), sample_bank: None, sample_lanes: Vec::new(),
        scratch: Vec::new(), scratch_writes: Vec::new(), param_info: std::collections::BTreeMap::new(), completion: None, tables: vec![], name: owner.clone(), inputs: vec![], nodes, states,
        params: vec![Slot { name: format!("{owner}.incoming"), owner, initial: Value::F32(f32::from_bits(0x80000000)), span: Span::default() }],
        writes, outputs: vec![musicalqlang::ir::Output { name: "y".into(), node: 35 }], delays: Vec::new(), delay_writes: Vec::new(), voices: Vec::new() }
}
fn payload() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        let program = payload_program(); program.verify().unwrap(); let plan = Plan::lower(&program).unwrap();
        assert_eq!((plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len()), (36, 36, 1));
        assert_eq!(source_literals(&plan).iter().map(|(_, word)| *word).collect::<Vec<_>>(), KEYS.iter().chain(KEYS.iter().rev()).copied().collect::<Vec<_>>());
        let root = directory("payload"); fs::create_dir_all(&root).unwrap();
        let literal_words = KEYS.iter().chain(KEYS.iter().rev()).copied().collect::<Vec<_>>();
        let events_json = PAYLOAD_EVENTS.iter().map(|(offset, index, value)| format!("[{offset},{index},{value}]")).collect::<Vec<_>>().join(",");
        fs::write(root.join("payload-spec.json"), format!(
            "{{\"witness\":\"independently specified valid raw-word public Program; no claim of source-syntax support\",\"key_words\":{KEYS:?},\"literal_words\":{literal_words:?},\"arithmetic_words\":{ARITHMETIC:?},\"parameter_output_words\":{PAYLOAD_OUTPUT:?},\"events\":[{events_json}],\"initial_state_words\":{:?},\"initial_parameter_words\":[2147483648],\"nodes\":36,\"state_words\":36,\"parameter_words\":1,\"physical_context_words\":38}}\n", vec![0u32; 36])).unwrap();
        Matrix::build(program, None, "payload")
    })
}
fn poly() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new(); MATRIX.get_or_init(|| Matrix::build(lower(POLY, Some("Poly")), Some(POLY), "poly"))
}
fn state<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] { &instance.state_bits()[4..4 + matrix.plan.state_initial.len()] }
fn parameters<'a>(matrix: &Matrix, instance: &'a host::Instance<'_>) -> &'a [u32] { &instance.state_bits()[4 + matrix.plan.state_initial.len()..] }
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
#[derive(Clone, Copy, Debug)]
enum Route { Events, EventsInPlace, Split, SplitInPlace }
fn trace(matrix: &Matrix, image: &public::Artifact, dll: &Path, enabled: bool, label: &str, rate: u32,
    input: Option<&[f32]>, expected: &[u32], states: &[Vec<u32>], params: &[Vec<u32>], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    let module = unsafe { Module::load(dll).unwrap() }; assert_eq!(module.event_requirements().is_some(), enabled);
    if let Some(requirements) = module.event_requirements() {
        assert_eq!([requirements.version, requirements.struct_size, requirements.event_size, requirements.event_align, requirements.capacity], [1, 20, 12, 4, 4096]); }
    let routes: &[Route] = if enabled { &[Route::Events, Route::EventsInPlace, Route::Split, Route::SplitInPlace] } else { &[Route::Split, Route::SplitInPlace] };
    for mode in MODES { for partition in partitions { for route in routes {
        let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{route:?}"); let capacity = expected.len() as u32;
        let mut instance = module.instance(rate as f32, capacity).unwrap(); instance.check_identity(&matrix.program, dll).unwrap();
        assert_eq!(state(matrix, &instance), matrix.plan.state_initial); assert_eq!(parameters(matrix, &instance), matrix.plan.parameter_initial);
        let mut output = if matches!(route, Route::EventsInPlace | Route::SplitInPlace) && input.is_some() { input.unwrap().to_vec() }
            else { vec![f32::from_bits(SENTINEL); expected.len()] }; let mut start = 0;
        for frames in *partition {
            let end = start + frames; let before = instance.state_bits().to_vec(); let local = local_events(events, start, end); let guard = CallerMode::install(mode);
            let status = match route {
                Route::Events => instance.process_events(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::EventsInPlace => instance.process_events_in_place(&mut output[start..end], &local),
                Route::Split => instance.process_events_by_splitting(input.map(|samples| &samples[start..end]), &mut output[start..end], &local),
                Route::SplitInPlace => split_in_place(&module, &mut instance, &mut output[start..end], &local),
            };
            let restored = mxcsr(); drop(guard); assert_eq!(status, 0, "{context}: frame {end}"); assert_eq!(restored, mode, "{context}: complete caller word");
            if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: zero callback"); }
            else { assert_eq!(state(matrix, &instance), states[end - 1], "{context}: all state words");
                assert_eq!(parameters(matrix, &instance), params[end - 1], "{context}: all parameter words");
                assert_eq!(words(&output[start..end]), expected[start..end], "{context}: exact output words"); }
            assert_eq!(&instance.state_bits()[..4], &[public::MAGIC, capacity, (rate as f32).to_bits(), image.layout.fingerprint]); start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}");
        assert_eq!(instance.reset(), 0); assert_eq!(state(matrix, &instance), matrix.plan.state_initial);
        assert_eq!(parameters(matrix, &instance), params.last().unwrap(), "reset preserves final parameters");
    }}}
}

#[test]
fn independent_typed_short_witness_matches_public_interned_routes_and_frozen_words() {
    let matrix = short(); assert_eq!(matrix.artifacts.len(), 4);
    assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE); assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS);
    assert_eq!(held::STATES[5][2], 0x80000000);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for (label, enabled, image) in &matrix.artifacts { for rate in held::RATES {
        trace(matrix, image, &image.dll, *enabled, label, rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS); }
    }
}

#[test]
fn public_raw_word_payload_keys_transport_and_finite_rounding_are_independent() {
    let matrix = payload(); assert_eq!(matrix.artifacts.len(), 4);
    assert_eq!(first_literals(&matrix.plan).iter().map(|(_, word)| *word).collect::<Vec<_>>(), KEYS);
    assert_eq!(matrix.plan.state_initial, vec![0u32; 36]); assert_eq!(matrix.plan.parameter_initial, [0x80000000]);
    assert!(!directory("payload").join("source.aud").exists(), "raw Program witness is not source-syntax support");
    let prefix = KEYS.iter().chain(KEYS.iter().rev()).copied().chain(ARITHMETIC).collect::<Vec<_>>();
    let states = PAYLOAD_OUTPUT.iter().map(|word| prefix.iter().copied().chain([*word]).collect::<Vec<_>>()).collect::<Vec<_>>();
    let params = PAYLOAD_OUTPUT.iter().map(|word| vec![*word]).collect::<Vec<_>>();
    for (label, enabled, image) in &matrix.artifacts {
        assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), module::descriptor(&matrix.plan).unwrap());
        trace(matrix, image, &image.dll, *enabled, label, 48000, None, &PAYLOAD_OUTPUT, &states, &params, &PAYLOAD_EVENTS, &held::PARTITIONS);
    }
}

fn poly_events() -> Vec<(u32, u32, u32)> {
    let mut events = Vec::new(); for voice in 0..8 { events.extend([(0, voice * 4, 1.0f32.to_bits()),
        (0, voice * 4 + 2, (110.0f32 + 55.0 * voice as f32).to_bits()), (0, voice * 4 + 3, 0.5f32.to_bits())]); }
    events.extend([(0, 32, 0), (0, 33, 0), (0, 34, 0.5f32.to_bits()), (0, 35, (1.0f32 / 4096.0).to_bits()), (0, 36, 0.25f32.to_bits()),
        (4, 1, 1.0f32.to_bits()), (7, 0, 2.0f32.to_bits()), (7, 3, 0.75f32.to_bits()), (9, 1, 2.0f32.to_bits()), (12, 29, 1.0f32.to_bits()), (15, 36, 0.5f32.to_bits())]); events
}
fn reference_trace(plan: &Plan, rate: u32, events: &[(u32, u32, u32)]) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut evaluator = Evaluator::new(plan); let mut output = Vec::new(); let mut states = Vec::new(); let mut params = Vec::new();
    for frame in 0..16 {
        for (offset, index, word) in events { if *offset as usize == frame { evaluator.parameters_mut()[*index as usize] = f32::from_bits(*word); } }
        output.push(evaluator.tick(plan, 0.0, rate as f32).to_bits()); states.push(words(evaluator.state())); params.push(words(evaluator.parameters_mut()));
    } (output, states, params)
}
#[test]
fn poly_public_interning_admission_and_reference_differential_are_retained() {
    let matrix = poly(); assert_eq!((matrix.plan.values.len(), matrix.plan.state_initial.len(), matrix.plan.parameter_initial.len()), (2049, 64, 37));
    assert_eq!((source_literals(&matrix.plan).len(), first_literals(&matrix.plan).len()), (361, 4));
    for enabled in [false, true] { assert!(matrix.artifacts.iter().any(|(label, events, _)| *events == enabled && label.starts_with("interned-O3-")), "both Poly O3 public variants must admit"); }
    let events = poly_events(); let partitions: [&[usize]; 4] = [&[16], &[1; 16], &[0, 4, 0, 5, 0, 7, 0], &[3, 2, 6, 5]];
    let mut retained = String::from("{\n  \"oracle\":\"Plan reference differential, not an independent numerical oracle\",\n  \"rates\":[\n");
    for (position, rate) in held::RATES.iter().enumerate() {
        let (output, states, params) = reference_trace(&matrix.plan, *rate, &events);
        assert!(output.iter().all(|word| f32::from_bits(*word).is_finite())); assert!(output.iter().any(|word| *word & 0x7fffffff != 0));
        for (label, enabled, image) in &matrix.artifacts { trace(matrix, image, &image.dll, *enabled, label, *rate, None, &output, &states, &params, &events, &partitions); }
        retained.push_str(&format!("    {{\"sample_rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{params:?}}}{}\n", if position == held::RATES.len() - 1 { "" } else { "," }));
    }
    retained.push_str("  ]\n}\n"); fs::write(directory("poly").join("reference.json"), retained).unwrap();
}

fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap(); fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.log")), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"), result.status,
        String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(root.join(format!("{name}.json")), format!("{{\"command\":[{command}],\"exit_code\":{}}}\n", result.status.code().unwrap_or(-1))).unwrap(); result
}
#[test]
fn public_literal_cli_equals_api_and_unsupported_combinations_emit_nothing() {
    let matrix = short(); let layout = public::Layout::new(&matrix.program, &matrix.plan).unwrap();
    assert!(public::emit_llvm_with_literals(&matrix.plan, &layout, Literals::Interned).is_err());
    assert!(public::emit_llvm_with_events_and_literals(&matrix.plan, &layout, Literals::Interned).is_err());
    let compact = public::Layout::new_compact(&matrix.program, &matrix.plan).unwrap();
    assert!(public::emit_llvm_with_literals(&matrix.plan, &compact, Literals::Interned).is_err());
    assert!(public::emit_llvm_with_events_and_literals(&matrix.plan, &compact, Literals::Interned).is_err());
    for (backend, storage) in [(Backend::Llvm, Storage::Legacy), (Backend::Llvm, Storage::Compact), (Backend::Native, Storage::Ssa),
        (Backend::Native, Storage::Legacy), (Backend::Native, Storage::Compact), (Backend::NativeAllocated, Storage::Ssa)] { for events in [false, true] {
        let rejected = directory(&format!("api-rejected-{}-{storage:?}-{events}", backend.name())); assert!(!rejected.exists());
        assert!(public::build_with_literals(&matrix.program, backend, &rejected, 3, events, storage, Literals::Interned).is_err()); assert!(!rejected.exists());
    }}
    let cli = directory("cli-short"); assert!(!cli.exists()); let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C014/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "public".into(), "--public-events".into(), "on".into(), "--public-storage".into(), "ssa".into(),
        "--llvm-literals".into(), "interned".into(), "--backend".into(), "llvm".into(), "--llvm-opt".into(), "3".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args); assert!(result.status.success(), "public literal CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.artifacts.iter().find(|(label, events, _)| *events && label.starts_with("interned-O3-")).unwrap().2; let dll = cli.join("public-llvm.dll");
    for extension in ["dll", "ll", "descriptor.bin", "metadata.json"] { assert_eq!(fs::read(dll.with_extension(extension)).unwrap(), fs::read(api.dll.with_extension(extension)).unwrap(), "CLI/API exact {extension}"); }
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let params = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for rate in held::RATES { trace(matrix, api, &dll, true, "CLI", rate, Some(&floats(&held::INPUT)), &held::OUTPUT, &states, &params, &held::EVENTS, &held::PARTITIONS); }
    for (name, command, abi, backend, storage, policy, opt) in [
        ("legacy", "build", "public", "llvm", "legacy", "interned", "3"), ("compact", "build", "public", "native", "compact", "interned", "3"),
        ("native", "build", "public", "native", "ssa", "interned", "3"), ("allocated", "build", "public", "native-allocated", "ssa", "interned", "3"),
        ("internal-ssa", "build", "internal", "llvm", "ssa", "interned", "3"), ("check", "check", "public", "llvm", "ssa", "interned", "3"),
        ("inspect", "inspect", "public", "llvm", "ssa", "interned", "3"), ("render", "render", "public", "llvm", "ssa", "interned", "3"),
        ("invalid-policy", "build", "public", "llvm", "ssa", "unknown", "3"), ("invalid-opt", "build", "public", "llvm", "ssa", "interned", "2"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command.to_owned(), source.display().to_string(), "--abi".into(), abi.into(), "--backend".into(), backend.into(), "--public-storage".into(), storage.into(),
            "--llvm-literals".into(), policy.into(), "--llvm-opt".into(), opt.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("cli-rejected-{name}"), &args); assert!(!result.status.success(), "{name} must reject"); assert!(!rejected.exists(), "{name} must emit no files");
    }
    let rejected = directory("cli-rejected-missing-policy"); assert!(!rejected.exists());
    let args = ["build".to_owned(), source.display().to_string(), "--out".into(), rejected.display().to_string(), "--llvm-literals".into()];
    let result = retained_cli(&cli, "cli-rejected-missing-policy", &args); assert!(!result.status.success()); assert!(!rejected.exists());
}
