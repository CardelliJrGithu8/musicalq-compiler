//! C014: block-only opaque literal interning. The typed and edge oracles are
//! independent; the larger Poly timeline is explicitly a Plan differential.
use musicalqcompiler::{artifact::{self, Backend}, compile,
    host::{ExecutionMode, Instance, ParameterEvent}, llvm::{self, Literals}, module,
    plan::{Arithmetic, Instruction, Located, Plan}, reference::Evaluator};
use musicalqlang::Span;
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock};

#[path = "fixtures/public_compact_held_out_data.rs"]
mod held;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc01445;
const ORIGINAL: &str = include_str!("../docs/development/C013/held-out.aud");
const FRESH: &str = include_str!("../docs/development/C014/held-out.aud");
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
const EDGE_WORDS: [u32; 15] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff,
    0x00800000, 0x80800000, 0x3f800000, 0x33800000, 0x3f000000,
    0x7fc01234, 0x7fc05678, 0x7f801234, 0xffc01234];
const RENDER: &str = "processor LiteralQuarterRender { state memory:f32=0.25; output y:f32; process {
    let first=0.5; let repeated=0.5; y=memory + first - repeated; memory <- memory;
} }";

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C014"))
        .join("llvm-literals").join(name)
}
fn words(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn floats(values: &[u32]) -> Vec<f32> { values.iter().copied().map(f32::from_bits).collect() }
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
    let mut output = String::from("\"");
    for character in value.chars() { match character {
        '\\' => output.push_str("\\\\"), '"' => output.push_str("\\\""), '\n' => output.push_str("\\n"),
        '\r' => output.push_str("\\r"), '\t' => output.push_str("\\t"), _ => output.push(character),
    }} output.push('"'); output
}
fn reduced_source() -> String {
    let cut = ORIGINAL.find("        let half8 =").unwrap();
    let commits = ORIGINAL.find("        left <- next_left;").unwrap();
    format!("{}{}", &ORIGINAL[..cut], ORIGINAL[commits..].replace("held <- restored299", "held <- restored7"))
}
fn policy_name(policy: Literals) -> &'static str {
    match policy { Literals::Legacy => "legacy", Literals::Interned => "interned" }
}
struct Matrix { plan: Plan, images: Vec<(String, artifact::Artifact)> }
impl Matrix {
    fn build(plan: Plan, source: Option<&str>, name: &str) -> Self {
        let root = directory(name); fs::create_dir_all(&root).unwrap();
        if let Some(source) = source { fs::write(root.join("source.aud"), source).unwrap(); }
        fs::write(root.join("plan.txt"), plan.dump()).unwrap();
        let mut images = Vec::new(); let mut results = Vec::new();
        for opt in [0, 3] { for policy in [Literals::Legacy, Literals::Interned] {
            let label = format!("{}-O{opt}", policy_name(policy)); let path = root.join(&label);
            match artifact::build_with_literals(&plan, Backend::Llvm, &path, opt, policy) {
                Ok(image) => {
                    results.push(format!("{{\"literal_policy\":{},\"opt\":{opt},\"status\":\"accepted\",\"dll\":{},\"error\":null}}",
                        json_string(policy_name(policy)), json_string(&image.dll.display().to_string())));
                    images.push((label, image));
                }
                Err(error) => {
                    // O0 and legacy Poly are predeclared mechanism diagnostics,
                    // not required admission. No other build may reject.
                    results.push(format!("{{\"literal_policy\":{},\"opt\":{opt},\"status\":\"rejected\",\"dll\":null,\"error\":{}}}",
                        json_string(policy_name(policy)), json_string(&error)));
                    fs::write(root.join("build-results.json"), format!("[{}]\n", results.join(",\n"))).unwrap();
                    assert_eq!(name, "poly", "{name}/{label}: {error}");
                    assert!(policy != Literals::Interned || opt != 3, "interned O3 must admit Poly: {error}");
                    assert!(error.contains("generated kernel contains an unsupported call"), "{name}/{label}: {error}");
                    assert!(!path.join("llvm.dll").exists(), "rejected image must not be loaded");
                }
            }
        }}
        fs::write(root.join("build-results.json"), format!("[{}]\n", results.join(",\n"))).unwrap();
        Self { plan, images }
    }
}
fn fresh() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| {
        assert_eq!(FRESH, reduced_source(), "frozen shortened source must match the declared exact transformation");
        let matrix = Matrix::build(compile(FRESH, None).unwrap(), Some(FRESH), "fresh");
        fs::write(directory("fresh").join("source-provenance.json"), format!(
            "{{\"actual_source_sha256\":\"ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189\",\"original_source\":\"docs/development/C013/held-out.aud\",\"original_source_sha256\":{},\"original_oracle_sha256\":{},\"transform\":\"remove half8 through restored299; replace held <- restored299 with held <- restored7\",\"oracle\":\"unchanged C013 independently frozen finite dyadic table\"}}\n",
            json_string(held::SOURCE_SHA256), json_string(held::MANIFEST_SHA256))).unwrap(); matrix
    })
}
fn poly() -> &'static Matrix {
    static MATRIX: OnceLock<Matrix> = OnceLock::new();
    MATRIX.get_or_init(|| Matrix::build(compile(POLY, Some("Poly")).unwrap(), Some(POLY), "poly"))
}

fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<ParameterEvent> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, parameter, value)| ParameterEvent { offset: *offset - start as u32, parameter: *parameter,
            value: f32::from_bits(*value) }).collect()
}
#[derive(Clone, Copy, Debug)]
enum Route { Separate, InPlace }
fn trace(plan: &Plan, dll: &Path, label: &str, rate: u32, input: &[f32], expected: &[u32],
    states: &[Vec<u32>], parameters: &[Vec<u32>], events: &[(u32, u32, u32)], partitions: &[&[usize]]) {
    for mode in MODES { for partition in partitions { for execution in [ExecutionMode::Block, ExecutionMode::Tick] {
        for route in [Route::Separate, Route::InPlace] {
            let context = format!("{label}/{rate}/{mode:x}/{partition:?}/{execution:?}/{route:?}");
            let mut instance = unsafe { Instance::load_prepared(dll, plan, rate as f32, expected.len()).unwrap() };
            instance.set_execution_mode(execution);
            assert_eq!(instance.state(), plan.state_initial); assert_eq!(words(instance.parameters()), plan.parameter_initial);
            let mut output = if matches!(route, Route::InPlace) && plan.has_input { input.to_vec() }
                else { vec![f32::from_bits(SENTINEL); expected.len()] };
            let mut start = 0;
            for frames in *partition {
                let end = start + frames; let before = instance.state().to_vec(); let params_before = words(instance.parameters());
                let local = local_events(events, start, end); let guard = CallerMode::install(mode);
                let result = match route {
                    Route::Separate => instance.process_events(if plan.has_input { &input[start..end] } else { &[] }, &mut output[start..end], &local),
                    Route::InPlace => instance.process_in_place(&mut output[start..end], &local),
                };
                let restored = mxcsr(); drop(guard); result.unwrap(); assert_eq!(restored, mode, "{context}: full caller word");
                if *frames == 0 { assert_eq!(instance.state(), before); assert_eq!(words(instance.parameters()), params_before); }
                else {
                    assert_eq!(instance.state(), states[end - 1], "{context}: state at {end}");
                    assert_eq!(words(instance.parameters()), parameters[end - 1], "{context}: parameters at {end}");
                    assert_eq!(words(&output[start..end]), expected[start..end], "{context}: output at {end}");
                }
                start = end;
            }
            assert_eq!(start, expected.len()); assert_eq!(words(&output), expected, "{context}");
        }
    }}}
}

fn push(values: &mut Vec<Located>, instruction: Instruction) -> usize {
    let position = values.len(); values.push(Located { instruction, span: Span::default() }); position
}
fn edge_plan() -> (Plan, Vec<u32>) {
    let mut values = Vec::new(); let mut writes = Vec::new();
    let first: Vec<_> = EDGE_WORDS.iter().map(|word| push(&mut values, Instruction::Constant(*word))).collect();
    let second: Vec<_> = EDGE_WORDS.iter().rev().map(|word| push(&mut values, Instruction::Constant(*word))).collect();
    for value in first.iter().chain(&second) { writes.push((writes.len(), *value)); }
    let duplicate = |original: usize| second[EDGE_WORDS.len() - original - 1];
    let output = push(&mut values, Instruction::Binary(Arithmetic::Add, duplicate(8), first[9]));
    let pos_ftz = push(&mut values, Instruction::Binary(Arithmetic::Mul, duplicate(6), first[10]));
    let neg_ftz = push(&mut values, Instruction::Binary(Arithmetic::Mul, first[7], duplicate(10)));
    let pos_daz = push(&mut values, Instruction::Binary(Arithmetic::Mul, duplicate(2), first[8]));
    let neg_daz = push(&mut values, Instruction::Binary(Arithmetic::Mul, first[3], duplicate(8)));
    for value in [output, pos_ftz, neg_ftz, pos_daz, neg_daz] { writes.push((writes.len(), value)); }
    let expected = EDGE_WORDS.iter().chain(EDGE_WORDS.iter().rev()).copied()
        .chain([0x3f800000, 0, 0x80000000, 0, 0x80000000]).collect::<Vec<_>>();
    let plan = Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "LiteralBitKeys".into(), has_input: false, values, state_types: Vec::new(),
        state_initial: vec![0; expected.len()], parameter_initial: Vec::new(), writes, output };
    plan.verify().unwrap(); (plan, expected)
}

// Expected representatives are reconstructed from source words, without using
// any intern table or mapping returned by the production emitter.
fn source_literals(plan: &Plan) -> Vec<(usize, u32)> {
    plan.values.iter().enumerate().filter_map(|(index, value)| match value.instruction {
        Instruction::Constant(word) => Some((index, word)), _ => None,
    }).collect()
}
fn first_literals(plan: &Plan) -> Vec<(usize, u32)> {
    let mut result = Vec::new();
    for item in source_literals(plan) { if !result.iter().any(|(_, word)| *word == item.1) { result.push(item); } }
    result
}
fn parsed_setup(block: &str) -> Vec<(usize, u32)> {
    let setup = block.split("  br label %loop\n").next().unwrap();
    let mut result = Vec::new();
    for line in setup.lines() {
        let Some(tail) = line.trim_start().strip_prefix("%literal") else { continue; };
        let (index, word) = tail.split_once(" = bitcast i32 ").unwrap();
        let word = word.strip_suffix(" to float").unwrap().parse::<u32>().unwrap();
        let index = index.parse::<usize>().unwrap();
        assert!(setup.contains(&format!("%v{index} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %literal{index}) strictfp")));
        result.push((index, word));
    }
    assert_eq!(setup.lines().filter(|line| line.contains("call float asm sideeffect \"\", \"=x,0,~{memory}\"")).count(), result.len());
    result
}
fn normalized_loop(plan: &Plan, text: &str) -> String {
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
fn ir_conservation(plan: &Plan) {
    let legacy = llvm::emit(plan).unwrap(); assert_eq!(legacy, llvm::emit_with_literals(plan, Literals::Legacy).unwrap());
    let interned = llvm::emit_with_literals(plan, Literals::Interned).unwrap();
    let marker = "\ndefine void @mq_process_v1";
    let (legacy_tick, legacy_block) = legacy.split_once(marker).unwrap();
    let (intern_tick, intern_block) = interned.split_once(marker).unwrap();
    assert_eq!(legacy_tick, intern_tick, "tick and declarations unchanged");
    assert_eq!(parsed_setup(legacy_block), source_literals(plan));
    assert_eq!(parsed_setup(intern_block), first_literals(plan), "exact bit keys and first-source order");
    let legacy_loop = legacy_block.split_once("\nloop:\n").unwrap().1;
    let intern_loop = intern_block.split_once("\nloop:\n").unwrap().1;
    assert_eq!(normalized_loop(plan, legacy_loop), intern_loop, "only constant operands may change");
    for mode in MODES {
        let guard = CallerMode::install(mode);
        let actual = llvm::emit_with_literals(plan, Literals::Interned).unwrap(); let restored = mxcsr(); drop(guard);
        assert_eq!(actual, interned); assert_eq!(restored, mode, "compile-time word processing is mode independent");
    }
}

#[test]
fn bit_keys_preserve_ordered_ir_and_exact_literal_transport_ftz_and_rounding() {
    let (plan, state) = edge_plan(); ir_conservation(&plan);
    let source_identity = module::descriptor(&plan).unwrap();
    assert_eq!(first_literals(&plan).iter().map(|(_, word)| *word).collect::<Vec<_>>(), EDGE_WORDS);
    let matrix = Matrix::build(plan, None, "edge");
    let partitions: [&[usize]; 3] = [&[7], &[1; 7], &[0, 2, 0, 1, 4, 0]];
    for (label, image) in &matrix.images {
        assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), source_identity);
        trace(&matrix.plan, &image.dll, label, 48000, &[], &[0x3f800000; 7], &vec![state.clone(); 7],
            &vec![Vec::new(); 7], &[], &partitions);
    }
}

#[test]
fn reduced_frozen_typed_witness_matches_all_internal_routes_and_modes() {
    assert_eq!(held::SOURCE_SHA256, "cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1");
    assert_eq!(held::MANIFEST_SHA256, "4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0");
    let matrix = fresh(); assert_eq!(matrix.plan.state_initial, held::INITIAL_STATE);
    assert_eq!(matrix.plan.parameter_initial, held::INITIAL_PARAMETERS); ir_conservation(&matrix.plan);
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let parameters = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for (label, image) in &matrix.images { for rate in held::RATES {
        trace(&matrix.plan, &image.dll, label, rate, &floats(&held::INPUT), &held::OUTPUT,
            &states, &parameters, &held::EVENTS, &held::PARTITIONS);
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
        (9, 1, 2.0f32.to_bits()), (12, 29, 1.0f32.to_bits()), (15, 36, 0.5f32.to_bits())]); events
}
fn reference_trace(plan: &Plan, rate: u32, frames: usize, events: &[(u32, u32, u32)]) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut model = Evaluator::new(plan); let mut output = Vec::new(); let mut states = Vec::new(); let mut parameters = Vec::new();
    for frame in 0..frames {
        for (offset, index, value) in events { if *offset as usize == frame { model.parameters_mut()[*index as usize] = f32::from_bits(*value); } }
        output.push(model.tick(plan, 0.0, rate as f32).to_bits()); states.push(words(model.state())); parameters.push(words(model.parameters_mut()));
    } (output, states, parameters)
}

#[test]
fn poly_literal_admission_and_plan_differential_are_retained_per_optimization() {
    let matrix = poly(); ir_conservation(&matrix.plan);
    assert_eq!((matrix.plan.values.len(), matrix.plan.state_initial.len(), matrix.plan.parameter_initial.len()), (2049, 64, 37));
    assert_eq!((source_literals(&matrix.plan).len(), first_literals(&matrix.plan).len()), (361, 4));
    assert!(matrix.images.iter().any(|(label, _)| label == "interned-O3"));
    let events = poly_events(); let partitions: [&[usize]; 4] = [&[16], &[1; 16], &[0, 4, 0, 5, 0, 7, 0], &[3, 2, 6, 5]];
    let mut retained = String::from("{\n  \"oracle\":\"Plan reference differential, not an independent numerical oracle\",\n  \"rates\":[\n");
    for (position, rate) in held::RATES.iter().enumerate() {
        let (output, states, parameters) = reference_trace(&matrix.plan, *rate, 16, &events);
        assert!(output.iter().all(|word| f32::from_bits(*word).is_finite())); assert!(output.iter().any(|word| *word & 0x7fffffff != 0));
        for (label, image) in &matrix.images {
            trace(&matrix.plan, &image.dll, label, *rate, &[], &output, &states, &parameters, &events, &partitions);
        }
        retained.push_str(&format!("    {{\"sample_rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{parameters:?}}}{}\n",
            if position == held::RATES.len() - 1 { "" } else { "," }));
    }
    retained.push_str("  ]\n}\n"); fs::write(directory("poly").join("reference.json"), retained).unwrap();
}

fn retained_cli(root: &Path, name: &str, args: &[String]) -> std::process::Output {
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).args(args).output().unwrap();
    fs::create_dir_all(root).unwrap();
    fs::write(root.join(format!("{name}.log")), format!("{} {args:?}\nstatus={}\n{}{}",
        env!("CARGO_BIN_EXE_audioc"), result.status, String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr))).unwrap();
    let command = std::iter::once(env!("CARGO_BIN_EXE_audioc").to_owned()).chain(args.iter().cloned()).map(|value| json_string(&value)).collect::<Vec<_>>().join(",");
    fs::write(root.join(format!("{name}.json")), format!("{{\"command\":[{command}],\"exit_code\":{}}}\n", result.status.code().unwrap_or(-1))).unwrap(); result
}

#[test]
fn literal_cli_matches_api_and_unsupported_requests_emit_no_files() {
    let matrix = fresh();
    for backend in [Backend::Native, Backend::NativeAllocated] {
        let rejected = directory(&format!("api-rejected-{}", backend.name())); assert!(!rejected.exists());
        let error = artifact::build_with_literals(&matrix.plan, backend, &rejected, 3, Literals::Interned).err().unwrap();
        assert!(error.contains("intern") || error.contains("LLVM") || error.contains("llvm"), "{error}"); assert!(!rejected.exists());
    }
    for (label, opt, malformed) in [("bad-opt", 2, false), ("bad-plan", 3, true)] {
        let rejected = directory(&format!("api-rejected-{label}")); assert!(!rejected.exists());
        let mut plan = matrix.plan.clone(); if malformed { plan.output = plan.values.len(); }
        assert!(artifact::build_with_literals(&plan, Backend::Llvm, &rejected, opt, Literals::Interned).is_err()); assert!(!rejected.exists());
    }
    let cli = directory("cli-fresh"); assert!(!cli.exists()); let source = directory("fresh").join("source.aud");
    let args = ["build".to_owned(), source.display().to_string(), "--abi".into(), "internal".into(), "--backend".into(), "llvm".into(),
        "--llvm-literals".into(), "interned".into(), "--llvm-opt".into(), "3".into(), "--out".into(), cli.display().to_string()];
    let result = retained_cli(&cli, "cli", &args); assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let api = &matrix.images.iter().find(|(label, _)| label == "interned-O3").unwrap().1;
    for extension in ["dll", "ll", "descriptor.bin"] {
        assert_eq!(fs::read(cli.join("llvm.dll").with_extension(extension)).unwrap(), fs::read(api.dll.with_extension(extension)).unwrap(), "CLI/API {extension}");
    }
    let states = held::STATES.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    let parameters = held::PARAMETERS.iter().map(|row| row.to_vec()).collect::<Vec<_>>();
    for rate in held::RATES { trace(&matrix.plan, &cli.join("llvm.dll"), "CLI", rate, &floats(&held::INPUT), &held::OUTPUT,
        &states, &parameters, &held::EVENTS, &held::PARTITIONS); }
    for (name, command, abi, backend, policy, opt) in [
        ("native", "build", "internal", "native", "interned", "3"),
        ("allocated", "build", "internal", "native-allocated", "interned", "3"),
        ("public", "build", "public", "llvm", "interned", "3"),
        ("check", "check", "internal", "llvm", "interned", "3"),
        ("inspect", "inspect", "internal", "llvm", "interned", "3"),
        ("invalid-policy", "build", "internal", "llvm", "unknown", "3"),
        ("invalid-opt", "build", "internal", "llvm", "interned", "2"),
    ] {
        let rejected = directory(&format!("cli-rejected-{name}")); assert!(!rejected.exists());
        let args = [command.to_owned(), source.display().to_string(), "--abi".into(), abi.into(), "--backend".into(), backend.into(),
            "--llvm-literals".into(), policy.into(), "--llvm-opt".into(), opt.into(), "--out".into(), rejected.display().to_string()];
        let result = retained_cli(&cli, &format!("rejected-{name}"), &args); assert!(!result.status.success(), "{name}"); assert!(!rejected.exists());
    }
    let rejected = directory("cli-rejected-missing-value"); assert!(!rejected.exists());
    let args = ["build".to_owned(), source.display().to_string(), "--out".into(), rejected.display().to_string(), "--llvm-literals".into()];
    assert!(!retained_cli(&cli, "rejected-missing-value", &args).status.success()); assert!(!rejected.exists());
    let render_source = cli.join("render.aud"); fs::write(&render_source, RENDER).unwrap();
    let render_plan = compile(RENDER, None).unwrap();
    for kernel in ["block", "tick"] {
        let render = directory(&format!("cli-render-{kernel}")); assert!(!render.exists());
        let args = ["render".to_owned(), render_source.display().to_string(), "--backend".into(), "llvm".into(), "--llvm-literals".into(), "interned".into(),
            "--llvm-opt".into(), "3".into(), "--seconds".into(), "0.001".into(), "--kernel".into(), kernel.into(), "--out".into(), render.display().to_string()];
        let result = retained_cli(&render, "cli", &args); assert!(result.status.success(), "{kernel}: {}", String::from_utf8_lossy(&result.stderr));
        let wav = fs::read(render.join("llvm.wav")).unwrap(); assert_eq!(wav.len(), 44 + 48 * 4);
        assert_eq!(&wav[..4], b"RIFF"); assert_eq!(&wav[8..12], b"WAVE"); assert_eq!(&wav[40..44], &192u32.to_le_bytes());
        assert!(wav[44..].chunks_exact(4).all(|word| word == 0x3e800000u32.to_le_bytes()), "independent quarter render");
        trace(&render_plan, &render.join("llvm.dll"), kernel, 48000, &[], &[0x3e800000; 48],
            &vec![vec![0x3e800000]; 48], &vec![Vec::new(); 48], &[], &[&[48], &[0, 7, 0, 13, 28, 0]]);
    }
}
