//! C017: noimplicitfloat is an explicit tick-only LLVM build experiment.
//! Expected numerical words are independent; no evaluator supplies this oracle.
use musicalqcompiler::{artifact::{self, Backend}, compile,
    host::{ExecutionMode, Instance, ParameterEvent}, llvm::{self, Literals, Options}, module,
    plan::{Instruction, Located, Plan, ScalarType}, public::{self, Storage}};
use musicalqlang::Span;
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01745;
const ORIGINAL: &str = include_str!("../docs/development/C013/held-out.aud");
const SHORT: &str = include_str!("../docs/development/C014/held-out.aud");
const KEYS: [u32; 15] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff,
    0x00800000, 0x80800000, 0x3f800000, 0x33800000, 0x3f000000,
    0x7fc01234, 0x7fc05678, 0x7f801234, 0xffc01234];
const QUARTER: &str = "processor TickPolicyQuarter { state memory:f32=0.25; output y:f32; process {
    let first=0.5; let repeated=0.5; y=memory + first - repeated; memory <- memory;
} }";
const TICK_HEADER: &str = "define float @mq_tick_v1(ptr %context, ptr %parameters, float %input, float %sample_rate)";

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C017"))
        .join("llvm-tick-policy").join(name)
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
fn policy_name(policy: Literals) -> &'static str { match policy { Literals::Legacy => "legacy", Literals::Interned => "interned" } }
fn reduced_source() -> String {
    let cut = ORIGINAL.find("        let half8 =").unwrap(); let commits = ORIGINAL.find("        left <- next_left;").unwrap();
    format!("{}{}", &ORIGINAL[..cut], ORIGINAL[commits..].replace("held <- restored299", "held <- restored7"))
}
fn select_plan() -> Plan {
    let values = [Instruction::State(1), Instruction::Input, Instruction::Parameter(0),
        Instruction::Select(0, 1, 2), Instruction::Not(0), Instruction::Constant(0x3f000000), Instruction::Constant(0x3f000000)]
        .into_iter().map(|instruction| Located { instruction, span: Span::default() }).collect();
    let plan = Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TickPolicyRawSelect".into(), has_input: true, values,
        state_types: vec![ScalarType::F32, ScalarType::Bool, ScalarType::F32, ScalarType::F32],
        state_initial: vec![0x80000000, 1, 0, 0], parameter_initial: vec![0],
        writes: vec![(0, 3), (1, 4), (2, 5), (3, 6)], output: 3 };
    plan.verify().unwrap(); plan
}
fn ir_scope(plan: &Plan, literals: Literals, root: &Path) {
    fs::create_dir_all(root).unwrap();
    let off = llvm::emit_with_options(plan, Options { literals, tick_noimplicitfloat: false }).unwrap();
    assert_eq!(off, llvm::emit_with_literals(plan, literals).unwrap());
    assert_eq!(llvm::emit(plan).unwrap(), llvm::emit_with_options(plan, Options::default()).unwrap());
    let on = llvm::emit_with_options(plan, Options { literals, tick_noimplicitfloat: true }).unwrap();
    assert_eq!(off.matches(TICK_HEADER).count(), 1); assert!(!off.contains("noimplicitfloat"));
    let expected = off.replacen(TICK_HEADER, &format!("{TICK_HEADER} noimplicitfloat"), 1);
    assert_eq!(on, expected, "only one tick definition attribute changes");
    assert_eq!(on.matches("noimplicitfloat").count(), 1);
    assert!(on.contains(&format!("{TICK_HEADER} noimplicitfloat strictfp nounwind uwtable")));
    assert!(!on.split_once("\ndefine void @mq_process_v1").unwrap().1.contains("noimplicitfloat"));
    let descriptor = module::descriptor(plan).unwrap(); let query = module::llvm_query(&descriptor).unwrap();
    assert!(!query.contains("noimplicitfloat"));
    fs::write(root.join("off.ll"), off + &query).unwrap(); fs::write(root.join("on.ll"), format!("{on}{query}")).unwrap();
    fs::write(root.join("descriptor.bin"), descriptor).unwrap();
    fs::write(root.join("ir-proof.json"), format!(
        "{{\"proof\":\"exact single noimplicitfloat addition to mq_tick_v1 definition; declarations, all instructions, block and query unchanged\",\"literal_policy\":{},\"attribute_occurrences\":1,\"context_words\":{},\"state_words\":{},\"parameter_words\":{},\"plan_values\":{}}}\n",
        json_string(policy_name(literals)), plan.context_words(), plan.state_initial.len(), plan.parameter_initial.len(), plan.values.len())).unwrap();
    for mode in MODES {
        let guard = CallerMode::install(mode);
        let repeated = llvm::emit_with_options(plan, Options { literals, tick_noimplicitfloat: true }).unwrap(); let restored = mxcsr(); drop(guard);
        assert_eq!(repeated, on); assert_eq!(restored, mode, "IR emission preserves caller mode and exact text");
    }
}
fn object_without_timestamp(path: &Path) -> (Vec<u8>, u32) {
    let mut bytes = fs::read(path).unwrap(); assert!(bytes.len() >= 20);
    assert_eq!(&bytes[..2], &0x8664u16.to_le_bytes(), "standard AMD64 COFF");
    let sections = u16::from_le_bytes(bytes[2..4].try_into().unwrap()) as usize;
    assert!(sections > 0 && 20 + sections * 40 <= bytes.len());
    assert_eq!(u16::from_le_bytes(bytes[16..18].try_into().unwrap()), 0, "no optional header/bigobj");
    let symbols = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let count = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert!(symbols >= 20 + sections * 40 && symbols + count * 18 + 4 <= bytes.len());
    let timestamp = u32::from_le_bytes(bytes[4..8].try_into().unwrap()); bytes[4..8].fill(0); (bytes, timestamp)
}
struct Matrix { plan: Plan, literals: Literals, images: Vec<(String, u8, bool, artifact::Artifact)> }
impl Matrix {
    fn build(plan: Plan, source: Option<&str>, name: &str, literals: Literals) -> Self {
        let root = directory(name); fs::create_dir_all(&root).unwrap();
        if let Some(source) = source { fs::write(root.join("source.aud"), source).unwrap(); }
        fs::write(root.join("plan.txt"), plan.dump()).unwrap(); ir_scope(&plan, literals, &root);
        let mut images = Vec::new(); let mut outcomes = Vec::new(); let mut equivalence = Vec::new();
        for opt in [0, 3] { for enabled in [false, true] {
            let label = format!("{}-O{opt}", if enabled { "on" } else { "off" });
            let image = artifact::build_with_llvm_options(&plan, Backend::Llvm, &root.join(&label), opt,
                Options { literals, tick_noimplicitfloat: enabled }).unwrap();
            assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), module::descriptor(&plan).unwrap());
            assert_eq!(fs::read(image.dll.with_extension("ll")).unwrap(), fs::read(root.join(if enabled { "on.ll" } else { "off.ll" })).unwrap());
            let metadata = fs::read_to_string(image.dll.with_extension("metadata.json")).unwrap();
            assert_eq!(metadata.contains("\"llvm_tick_noimplicitfloat\": true"), enabled);
            assert_eq!(metadata.contains("\"tick_attribute_scope\": \"mq_tick_v1-only\""), enabled);
            assert_eq!(metadata.contains("\"llvm_literals\": \"interned\""), literals == Literals::Interned);
            outcomes.push(format!("{{\"literal_policy\":{},\"opt\":{opt},\"tick_noimplicitfloat\":{enabled},\"status\":\"accepted\",\"dll\":{}}}",
                json_string(policy_name(literals)), json_string(&image.dll.display().to_string())));
            images.push((label, opt, enabled, image));
        }}
        for opt in [0, 3] {
            let off = &images.iter().find(|(_, level, enabled, _)| *level == opt && !*enabled).unwrap().3;
            let on = &images.iter().find(|(_, level, enabled, _)| *level == opt && *enabled).unwrap().3;
            assert_eq!(fs::read(&off.dll).unwrap(), fs::read(&on.dll).unwrap(), "{name}/O{opt}: full linked image remains exact");
            let (old_object, old_stamp) = object_without_timestamp(&off.object); let (new_object, new_stamp) = object_without_timestamp(&on.object);
            assert_eq!(old_object, new_object, "{name}/O{opt}: full object differs only in allowed timestamp field");
            let before = fs::read_to_string(off.dll.with_extension("metadata.json")).unwrap();
            let after = fs::read_to_string(on.dll.with_extension("metadata.json")).unwrap();
            let suffix = ",\n  \"llvm_tick_noimplicitfloat\": true,\n  \"tick_attribute_scope\": \"mq_tick_v1-only\"\n}\n";
            assert_eq!(format!("{}\n}}\n", after.strip_suffix(suffix).unwrap()), before, "only selected metadata fields change");
            equivalence.push(format!("{{\"opt\":{opt},\"control_object_timestamp\":{old_stamp},\"candidate_object_timestamp\":{new_stamp},\"normalized_timestamp_bytes\":[4,8],\"full_object_equal_after_timestamp_only\":true,\"full_dll_equal\":true}}"));
        }
        fs::write(root.join("build-results.json"), format!("[{}]\n", outcomes.join(",\n"))).unwrap();
        fs::write(root.join("equivalence.json"), format!("[{}]\n", equivalence.join(",\n"))).unwrap(); Self { plan, literals, images }
    }
}
fn short() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        assert_eq!(SHORT, reduced_source());
        for word in held::INPUT { let magnitude = word & 0x7fffffff; assert!(magnitude == 0 || (125..=127).contains(&(magnitude >> 23))); }
        let matrix = Matrix::build(compile(SHORT, None).unwrap(), Some(SHORT), "short", Literals::Legacy);
        fs::write(directory("short").join("source-provenance.json"), format!(
            "{{\"source_sha256\":\"ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189\",\"original_source_sha256\":{},\"oracle_manifest_sha256\":{},\"oracle\":\"unchanged independent C013 dyadic table\",\"transform\":\"exact C014 eight half/double-pair reduction\"}}\n",
            json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256))).unwrap(); matrix
    })
}
fn selection() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new(); MATRIX.get_or_init(|| Matrix::build(select_plan(), None, "select", Literals::Interned))
}
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<ParameterEvent> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, parameter, value)| ParameterEvent { offset: *offset - start as u32, parameter: *parameter, value: f32::from_bits(*value) }).collect()
}
#[derive(Clone, Copy, Debug)]
enum Route { Separate, InPlace }
fn trace(plan: &Plan, dll: &Path, label: &str, rate: u32, input: &[f32], expected: &[u32],
    states: &[Vec<u32>], parameters: &[Vec<u32>], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    for mode in MODES { for partition in partitions { for execution in [ExecutionMode::Tick, ExecutionMode::Block] { for route in [Route::Separate, Route::InPlace] {
        let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{execution:?}/{route:?}");
        let mut instance = unsafe { Instance::load_prepared(dll, plan, rate as f32, expected.len()).unwrap() }; instance.set_execution_mode(execution);
        assert_eq!(instance.state(), plan.state_initial); assert_eq!(words(instance.parameters()), plan.parameter_initial);
        let mut output = if matches!(route, Route::InPlace) && plan.has_input { input.to_vec() } else { vec![f32::from_bits(SENTINEL); expected.len()] }; let mut start = 0;
        for frames in *partition {
            let end = start + frames; let before = instance.state().to_vec(); let params_before = words(instance.parameters()); let local = local_events(events, start, end);
            let guard = CallerMode::install(mode);
            let result = match route { Route::Separate => instance.process_events(if plan.has_input { &input[start..end] } else { &[] }, &mut output[start..end], &local),
                Route::InPlace => instance.process_in_place(&mut output[start..end], &local) };
            let restored = mxcsr(); drop(guard); result.unwrap(); assert_eq!(restored, mode, "{context}: complete caller word");
            if *frames == 0 { assert_eq!(instance.state(), before); assert_eq!(words(instance.parameters()), params_before); }
            else { assert_eq!(instance.state(), states[end - 1], "{context}: all state words at {end}");
                assert_eq!(words(instance.parameters()), parameters[end - 1], "{context}: all parameter words at {end}");
                assert_eq!(words(&output[start..end]), expected[start..end], "{context}: exact output at {end}"); } start = end;
        }
        assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}");
    }}}}
}

#[test]
fn llvm_tick_attribute_scope_defaults_and_backend_preflight_are_exact() {
    assert_eq!(Options::default(), Options { literals: Literals::Legacy, tick_noimplicitfloat: false });
    let plan = compile(SHORT, None).unwrap();
    for literals in [Literals::Legacy, Literals::Interned] { ir_scope(&plan, literals, &directory(&format!("scope-{}", policy_name(literals)))); }
    let program = musicalqlang::compile(SHORT, None).unwrap();
    for storage in [Storage::Legacy, Storage::Ssa] {
        let layout = if storage == Storage::Legacy { public::Layout::new(&program, &plan) } else { public::Layout::new_ssa(&program, &plan) }.unwrap();
        for events in [false, true] { for literals in [Literals::Legacy, Literals::Interned] {
            if storage == Storage::Legacy && literals == Literals::Interned { continue; }
            let public_ir = if events { public::emit_llvm_with_events_and_literals(&plan, &layout, literals) } else { public::emit_llvm_with_literals(&plan, &layout, literals) }.unwrap();
            assert!(!public_ir.contains("noimplicitfloat"), "tick-only policy must not enter any public wrapper/body");
        }}
    }
    for backend in [Backend::Native, Backend::NativeAllocated] { for literals in [Literals::Legacy, Literals::Interned] {
        let rejected = directory(&format!("api-rejected-{}-{}", backend.name(), policy_name(literals))); assert!(!rejected.exists());
        let error = artifact::build_with_llvm_options(&plan, backend, &rejected, 3, Options { literals, tick_noimplicitfloat: true }).err().unwrap();
        assert!(error.contains("noimplicitfloat"), "{error}"); assert!(!rejected.exists());
    }}
}

#[test]
fn finite_typed_and_raw_select_words_execute_exact_tick_block_routes_with_identical_images() {
    let matrix = short(); assert_eq!(matrix.literals, Literals::Legacy); assert_eq!(matrix.images.len(), 4);
    assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE); assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let parameters = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for (label, _, _, image) in &matrix.images { for rate in held::RATES { trace(&matrix.plan, &image.dll, label, rate, &floats(&held::INPUT),
        &held::OUTPUT, &states, &parameters, &held::EVENTS, &held::PARTITIONS); }}
    let matrix = selection(); assert_eq!(matrix.literals, Literals::Interned); assert_eq!(matrix.images.len(), 4);
    let mut input = Vec::new(); let mut output = Vec::new(); let mut states = Vec::new(); let mut parameters = Vec::new(); let mut events = Vec::new();
    for (index, word) in KEYS.iter().enumerate() {
        let other = *word ^ 0x80000000; input.extend([*word, other]); output.extend([*word, *word]);
        states.extend([vec![*word, 0, 0x3f000000, 0x3f000000], vec![*word, 1, 0x3f000000, 0x3f000000]]);
        parameters.extend([vec![other], vec![*word]]); events.extend([(index as u32 * 2, 0, other), (index as u32 * 2 + 1, 0, *word)]);
    }
    let partitions: [&[usize]; 4] = [&[30], &[1; 30], &[0, 2, 0, 7, 0, 3, 18, 0], &[5, 0, 4, 0, 11, 10]];
    for (label, _, _, image) in &matrix.images { trace(&matrix.plan, &image.dll, label, 48000, &floats(&input), &output, &states, &parameters, &events, &partitions); }
    let events_json = events.iter().map(|(offset, index, value)| format!("[{offset},{index},{value}]")).collect::<Vec<_>>().join(",");
    fs::write(directory("select").join("oracle.json"), format!(
        "{{\"oracle\":\"independent raw Select transport; each exact key once per distinguishable arm, no arithmetic/comparison of payload\",\"key_words\":{KEYS:?},\"input_words\":{input:?},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{parameters:?},\"events\":[{events_json}],\"sample_rate\":48000,\"frames\":30}}\n")).unwrap();
}

fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap(); fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.log")), format!("{} {args:?}\nstatus={}\n{}{}", env!("CARGO_BIN_EXE_audioc"), result.status,
        String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(root.join(format!("{name}.json")), format!("{{\"command\":[{command}],\"exit_code\":{}}}\n", result.status.code().unwrap_or(-1))).unwrap(); result
}
#[test]
fn tick_policy_cli_build_render_and_unsupported_requests_follow_explicit_scope() {
    let matrix = short(); let cli = directory("cli-short"); assert!(!cli.exists());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C014/held-out.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--backend".into(), "llvm".into(), "--llvm-opt".into(), "3".into(),
        "--llvm-tick-noimplicitfloat".into(), "on".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli-command", &args); assert!(result.status.success(), "tick policy CLI: {}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.images.iter().find(|(_, opt, enabled, _)| *opt == 3 && *enabled).unwrap().3;
    for extension in ["dll", "ll", "descriptor.bin", "metadata.json"] { assert_eq!(fs::read(cli.join("llvm.dll").with_extension(extension)).unwrap(), fs::read(api.dll.with_extension(extension)).unwrap(), "CLI/API exact {extension}"); }
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>(); let parameters = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for rate in held::RATES { trace(&matrix.plan, &cli.join("llvm.dll"), "CLI", rate, &floats(&held::INPUT), &held::OUTPUT, &states, &parameters, &held::EVENTS, &held::PARTITIONS); }
    let render_source = cli.join("render.aud"); fs::write(&render_source, QUARTER).unwrap(); let render = directory("cli-render"); assert!(!render.exists());
    let args = ["render".to_owned(), render_source.display().to_string(), "--backend".into(), "llvm".into(), "--llvm-opt".into(), "3".into(), "--llvm-literals".into(), "interned".into(),
        "--llvm-tick-noimplicitfloat".into(), "on".into(), "--seconds".into(), "0.001".into(), "--kernel".into(), "tick".into(), "--out".into(), render.display().to_string()];
    let result = retained_cli(&render, "cli-command", &args); assert!(result.status.success(), "tick render: {}", String::from_utf8_lossy(&result.stderr));
    let wav = fs::read(render.join("llvm.wav")).unwrap(); assert_eq!(wav.len(), 44 + 48 * 4); assert_eq!(&wav[..4], b"RIFF"); assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[40..44], &192u32.to_le_bytes()); assert!(wav[44..].chunks_exact(4).all(|word| word == 0x3e800000u32.to_le_bytes()));
    let render_plan = compile(QUARTER, None).unwrap(); ir_scope(&render_plan, Literals::Interned, &directory("render-scope"));
    assert_eq!(fs::read(render.join("llvm.ll")).unwrap(), fs::read(directory("render-scope").join("on.ll")).unwrap());
    let metadata = fs::read_to_string(render.join("llvm.metadata.json")).unwrap(); assert!(metadata.contains("\"llvm_tick_noimplicitfloat\": true")); assert!(metadata.contains("\"llvm_literals\": \"interned\""));
    trace(&render_plan, &render.join("llvm.dll"), "CLI-render", 48000, &[], &[0x3e800000; 48], &vec![vec![0x3e800000]; 48], &vec![Vec::new(); 48], &[], &[&[48], &[0, 7, 0, 13, 28, 0]]);
    let missing_source = cli.join("does-not-exist.aud"); assert!(!missing_source.exists());
    for (name, command, abi, backend, flag) in [
        ("native", "build", "internal", "native", "on"), ("allocated", "build", "internal", "native-allocated", "on"),
        ("public", "build", "public", "llvm", "on"), ("check", "check", "internal", "llvm", "on"), ("inspect", "inspect", "internal", "llvm", "on"),
        ("invalid-value", "build", "internal", "llvm", "unknown"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command.to_owned(), missing_source.display().to_string(), "--abi".into(), abi.into(), "--backend".into(), backend.into(), "--llvm-tick-noimplicitfloat".into(), flag.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("rejected-{name}"), &args); assert!(!result.status.success()); assert!(!rejected.exists());
        let error = String::from_utf8_lossy(&result.stderr); assert!(error.contains("noimplicitfloat")); assert!(!error.contains("does-not-exist.aud"), "reject policy before reading source");
    }
    let rejected = directory("cli-rejected-missing-value"); assert!(!rejected.exists());
    let args = ["build".to_owned(), missing_source.display().to_string(), "--out".into(), rejected.display().to_string(), "--llvm-tick-noimplicitfloat".into()];
    let result = retained_cli(&cli, "rejected-missing-value", &args); assert!(!result.status.success()); assert!(!rejected.exists());
}
