use musicalqcompiler::{artifact::{self, Backend}, module, plan::{Instruction, IntegerArithmetic, Plan, ScalarType},
    public::{self, Layout, Storage}, Result, LANGUAGE_REVISION};
use musicalqlang::{ir::{Op, Program, Value}, table_resource::sha256};
use std::{env, fs::{self, OpenOptions}, io::Write, path::{Path, PathBuf}, process::{Command, Stdio}, time::Instant};

const SOURCE: &str = "table steps: f32[3] = [-0.0, 0.5, -2.0];\nprocessor D6Clamp {\n    state n: i32 = -1;\n    output y: sample;\n    process {\n        y = table_read(steps, n);\n        n <- n + 1;\n    }\n}\n";
const FRONTEND: &str = "a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8";
const HELPER_SOURCE: &[u8] = include_bytes!("c154_table_address.rs");
const MANIFEST: &str = "construction-manifest.tsv";
const WORDS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];

fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn path_text(path: &Path) -> Result<&str> {
    let text = path.to_str().ok_or("artifact path must be UTF-8")?;
    if text.contains(['\t', '\r', '\n']) { return Err("unsupported artifact path spelling".into()); }
    Ok(text)
}

fn files(root: &Path, directory: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let info = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() { return Err("artifact indirection refused".into()); }
        #[cfg(windows)]
        { use std::os::windows::fs::MetadataExt; if info.file_attributes() & 0x400 != 0 { return Err("artifact reparse point refused".into()); } }
        if info.is_dir() { files(root, &path, found)?; }
        else if info.is_file() { if path != root.join(MANIFEST) { found.push(path); } }
        else { return Err("unsupported artifact entry".into()); }
    }
    Ok(())
}

fn inventory(root: &Path) -> Result<Vec<u8>> {
    let mut paths = Vec::new();
    files(root, root, &mut paths)?;
    paths.sort();
    let mut text = format!("c154-table-construction-files-v1\nroot\t{}\nfrontend\t{LANGUAGE_REVISION}\n", path_text(root)?);
    for path in paths {
        let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
        let name = path_text(relative)?.replace('\\', "/");
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        text.push_str(&format!("file\t{name}\t{}\t{}\n", bytes.len(), sha256(&bytes)));
    }
    Ok(text.into_bytes())
}

fn tools() -> Result<Vec<u8>> {
    let mut text = String::new();
    for name in ["clang", "lld-link", "llvm-objdump", "llvm-readobj"] {
        let path = fs::canonicalize(artifact::tool(name)).map_err(|e| e.to_string())?;
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        text.push_str(&format!("{name}\t{}\t{}\t{}\n", path_text(&path)?, bytes.len(), sha256(&bytes)));
    }
    Ok(text.into_bytes())
}

fn helper_identity() -> Result<Vec<u8>> {
    let path = fs::canonicalize(env::current_exe().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    Ok(format!("executable\t{}\t{}\t{}\n", path_text(&path)?, bytes.len(), sha256(&bytes)).into_bytes())
}

fn fixture() -> Result<(Program, Plan, Layout, Vec<u8>)> {
    let program = musicalqlang::compile(SOURCE, Some("D6Clamp")).map_err(|e| e.to_string())?;
    program.verify().map_err(|e| e.to_string())?;
    if program.name != "D6Clamp" || !program.mono() || !program.inputs.is_empty() || !program.params.is_empty()
        || program.states.len() != 1 || !matches!(program.states[0].initial, Value::I32(-1))
        || !program.delays.is_empty() || !program.delay_writes.is_empty() || !program.voices.is_empty()
        || program.completion.is_some() || program.tables.len() != 1 || program.tables[0].elements != WORDS
        || program.nodes.iter().filter(|node| matches!(node.op, Op::TableRead { .. })).count() != 1 {
        return Err("source profile differs from the frozen D6 proposal".into());
    }
    let plan = public::lower_with_storage(&program, Storage::Ssa)?;
    plan.verify()?;
    let reads: Vec<_> = plan.values.iter().enumerate().filter_map(|(id, value)| match value.instruction {
        Instruction::TableRead { resource, index } => Some((id, resource, index)),
        _ => None,
    }).collect();
    if plan.has_input || plan.channels.is_some() || plan.completion.is_some() || !plan.delays.is_empty()
        || plan.state_initial != [u32::MAX] || plan.state_types != [ScalarType::I32]
        || !plan.parameter_initial.is_empty() || plan.tables != [WORDS.to_vec()] || reads.len() != 1
        || plan.writes.len() != 1 || plan.writes[0].0 != 0 {
        return Err("lowered profile differs from the frozen D6 proposal".into());
    }
    let (read, resource, index) = reads[0];
    if resource != 0 || plan.output != read
        || !matches!(plan.values.get(index).map(|value| &value.instruction), Some(Instruction::State(0))) {
        return Err("clamped read does not use the declared integer state".into());
    }
    let write = plan.writes[0].1;
    match plan.values.get(write).map(|value| &value.instruction) {
        Some(Instruction::IntBinary(IntegerArithmetic::Add, left, right)) if *left == index
            && matches!(plan.values.get(*right).map(|value| &value.instruction), Some(Instruction::IntConstant(1))) => (),
        _ => return Err("deferred state increment differs".into()),
    }
    let layout = Layout::new_ssa(&program, &plan)?;
    let observations = format!("program_nodes\t{}\nplan_values\t{}\nresource\t{resource}\nresource_elements\t3\nresource_bytes\t12\nread_value\t{read}\nindex_value\t{index}\nwrite_value\t{write}\npublic_storage\tssa\n", program.nodes.len(), plan.values.len()).into_bytes();
    Ok((program, plan, layout, observations))
}

fn capture(root: &Path, label: &str, name: &str, arguments: &[String]) -> Result<()> {
    let base = root.join("captures").join(label);
    let executable = fs::canonicalize(artifact::tool(name)).map_err(|e| e.to_string())?;
    let current = fs::canonicalize(env::current_dir().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let args = arguments.iter().map(|arg| quote(arg)).collect::<Vec<_>>().join(",");
    save(&base.with_extension("invocation.json"), format!("{{\"tool\":{},\"executable\":{},\"sha256\":{},\"current_directory\":{},\"arguments\":[{args}],\"environment_removed\":[\"CCC_OVERRIDE_OPTIONS\",\"LINK\",\"_LINK_\"],\"timeout_owner\":\"outer-reviewed-job\",\"generated_DSP_possible\":false}}\n", quote(name), quote(path_text(&executable)?), quote(&sha256(&fs::read(&executable).map_err(|e| e.to_string())?)), quote(path_text(&current)?)).as_bytes())?;
    let stdout = OpenOptions::new().write(true).create_new(true).open(base.with_extension("stdout")).map_err(|e| e.to_string())?;
    let stderr = OpenOptions::new().write(true).create_new(true).open(base.with_extension("stderr")).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let result = Command::new(&executable).args(arguments)
        .env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_")
        .stdout(Stdio::from(stdout.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(stderr.try_clone().map_err(|e| e.to_string())?)).status();
    let seconds = started.elapsed().as_secs_f64();
    let synced = stdout.sync_all().and_then(|_| stderr.sync_all()).map_err(|e| e.to_string());
    let (success, code, error) = match &result {
        Ok(status) => (status.success(), status.code().map_or_else(|| "null".into(), |code| code.to_string()), "null".into()),
        Err(error) => (false, "null".into(), quote(&error.to_string())),
    };
    save(&base.with_extension("result.json"), format!("{{\"success\":{success},\"exit_code\":{code},\"seconds\":{seconds},\"spawn_error\":{error},\"stream_sync_error\":{}}}\n", synced.as_ref().err().map_or_else(|| "null".into(), |error| quote(error))).as_bytes())?;
    synced?;
    let status = result.map_err(|e| format!("{label}: {e}"))?;
    if !status.success() { return Err(format!("{label} failed with {status}; separate raw streams retained")); }
    Ok(())
}

fn nonempty(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.is_empty() { return Err(format!("required artifact is empty: {}", path.display())); }
    Ok(bytes)
}

fn construct_inner(root: &Path, baseline_path: &Path, expected: &str) -> Result<()> {
    save(&root.join("source.aud"), SOURCE.as_bytes())?;
    save(&root.join("helper-source.rs"), HELPER_SOURCE)?;
    let baseline_path = fs::canonicalize(baseline_path).map_err(|e| e.to_string())?;
    let baseline = fs::read(&baseline_path).map_err(|e| e.to_string())?;
    save(&root.join("source-baseline.json"), &baseline)?;
    let actual = sha256(&baseline);
    save(&root.join("source-bindings.tsv"), format!("source.aud\t{}\nhelper-source.rs\t{}\nsource-baseline.json\t{actual}\nbaseline_input_path\t{}\nexternally_expected_baseline_sha256\t{expected}\nfrontend\t{LANGUAGE_REVISION}\n", sha256(SOURCE.as_bytes()), sha256(HELPER_SOURCE), path_text(&baseline_path)?).as_bytes())?;
    if LANGUAGE_REVISION != FRONTEND || actual != expected { return Err("frontend or externally expected baseline identity differs".into()); }
    let helper = helper_identity()?;
    save(&root.join("helper-identity.tsv"), &helper)?;
    let tool_bytes = tools()?;
    save(&root.join("tools.tsv"), &tool_bytes)?;
    save(&root.join("profile.tsv"), b"backend\tllvm\nllvm_opt\t0\npublic_storage\tssa\nevents\tfalse\nfallback\tfalse\nliterals\tlegacy\nrecompute_copy_pointers\tfalse\nmodules_loaded\tfalse\nhost_queries\t0\ngenerated_DSP_executions\t0\n")?;
    let (program, plan, layout, observations) = fixture()?;
    save(&root.join("program.txt"), program.dump().as_bytes())?;
    save(&root.join("program-debug.txt"), format!("{program:#?}\n").as_bytes())?;
    save(&root.join("plan.txt"), plan.dump().as_bytes())?;
    save(&root.join("plan-debug.txt"), format!("{plan:#?}\n").as_bytes())?;
    let descriptor = module::descriptor(&plan)?;
    save(&root.join("descriptor.bin"), &descriptor)?;
    save(&root.join("layout.txt"), format!("{layout:#?}\n").as_bytes())?;
    save(&root.join("source-observations.tsv"), &observations)?;
    let factory = root.join("factory");
    fs::create_dir(&factory).map_err(|e| e.to_string())?;
    let built = public::build_tables(&program, Backend::Llvm, &factory, 0, false, public::LlvmOptions::default());
    let factory_error = built.as_ref().err().map_or_else(|| "null".into(), |error| quote(error));
    save(&root.join("factory-result.json"), format!("{{\"returned_success\":{},\"error\":{factory_error},\"raw_child_streams_separate\":false,\"factory_log\":\"factory/public-llvm.commands.txt\",\"factory_log_encoding\":\"lossy-UTF8-stdout-then-stderr\"}}\n", built.is_ok()).as_bytes())?;
    let built = built?;
    if built.backend != Backend::Llvm || built.layout.storage != Storage::Ssa
        || built.dll != factory.join("public-llvm.dll") || built.object != factory.join("public-llvm.obj")
        || plan.dump() != built.plan.dump() || descriptor != module::descriptor(&built.plan)?
        || format!("{layout:#?}") != format!("{:#?}", built.layout) {
        return Err("factory route, Plan or layout differs from the retained inputs".into());
    }
    for (name, expected) in [("public-llvm.program.txt", program.dump().into_bytes()),
        ("public-llvm.plan", plan.dump().into_bytes()), ("public-llvm.descriptor.bin", descriptor)] {
        if fs::read(factory.join(name)).map_err(|e| e.to_string())? != expected { return Err(format!("factory input binding differs: {name}")); }
    }
    let frozen = inventory(&factory)?;
    save(&root.join("factory-before-relink.tsv"), &frozen)?;
    let mapped = root.join("map-link");
    fs::create_dir(&mapped).map_err(|e| e.to_string())?;
    fs::create_dir(root.join("captures")).map_err(|e| e.to_string())?;
    let dll = mapped.join("public-llvm.dll");
    let map = mapped.join("public-llvm.map");
    let mut arguments = vec!["/dll".into(), "/noentry".into(), "/nodefaultlib".into(), "/machine:x64".into(),
        "/timestamp:0".into(), "/nxcompat".into(), "/dynamicbase".into(), format!("/out:{}", dll.display()), path_text(&built.object)?.into()];
    arguments.extend(public::EXPORTS.iter().map(|name| format!("/export:{name}")));
    arguments.push(format!("/map:{}", map.display()));
    capture(root, "map-link", "lld-link", &arguments)?;
    nonempty(&map)?;
    let original = nonempty(&built.dll)?;
    let relinked = nonempty(&dll)?;
    let equal = original == relinked;
    let first = original.iter().zip(&relinked).position(|(a, b)| a != b)
        .or_else(|| (original.len() != relinked.len()).then_some(original.len().min(relinked.len())));
    save(&root.join("dll-comparison.json"), format!("{{\"byte_equal\":{equal},\"original_bytes\":{},\"map_link_bytes\":{},\"original_sha256\":{},\"map_link_sha256\":{},\"first_difference\":{},\"normalization\":false,\"inequality_waived\":false}}\n", original.len(), relinked.len(), quote(&sha256(&original)), quote(&sha256(&relinked)), first.map_or_else(|| "null".into(), |offset| offset.to_string())).as_bytes())?;
    capture(root, "object-readobj", "llvm-readobj", &["--file-headers".into(), "--sections".into(), "--symbols".into(), "--relocations".into(), "--unwind".into(), path_text(&built.object)?.into()])?;
    capture(root, "object-objdump", "llvm-objdump", &["-d".into(), "--x86-asm-syntax=intel".into(), path_text(&built.object)?.into()])?;
    capture(root, "image-readobj", "llvm-readobj", &["--file-headers".into(), "--sections".into(), "--coff-exports".into(), "--coff-imports".into(), "--unwind".into(), path_text(&dll)?.into()])?;
    capture(root, "image-objdump", "llvm-objdump", &["-d".into(), "--x86-asm-syntax=intel".into(), path_text(&dll)?.into()])?;
    for name in ["object-readobj", "object-objdump", "image-readobj", "image-objdump"] { nonempty(&root.join("captures").join(format!("{name}.stdout")))?; }
    if inventory(&factory)? != frozen { return Err("original factory tree changed during relink or observation".into()); }
    if tools()? != tool_bytes || helper_identity()? != helper { return Err("tool or helper identity changed during construction".into()); }
    save(&root.join("map-review.txt"), b"PENDING actual independent map/resource/code-anchor and COFF/PE relocation review. No map row, symbol occurrence or byte-window location is self-admitted. Missing or ambiguous anchors block address admission. No DLL was loaded and no host query or DSP was called.\n")?;
    if !equal { return Err("map relink DLL bytes differ; exact comparison retained without waiver".into()); }
    Ok(())
}

fn construct(out: &Path, baseline: &Path, expected: &str) -> Result<()> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) { return Err("C154 construction requires Windows x64".into()); }
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("an externally reviewed full lowercase baseline SHA-256 is required".into());
    }
    fs::create_dir(out).map_err(|e| format!("fresh output directory required: {e}"))?;
    let root = fs::canonicalize(out).map_err(|e| e.to_string())?;
    let result = construct_inner(&root, baseline, expected);
    let error = result.as_ref().err().map_or_else(|| "null".into(), |error| quote(error));
    let status = if result.is_ok() { "constructed-pending-independent-map-address-review" } else { "failed" };
    let recorded = save(&root.join("construction-result.json"), format!("{{\"status\":{},\"error\":{error},\"modules_loaded\":false,\"host_queries\":0,\"generated_DSP_executions\":0,\"independent_address_admission\":false}}\n", quote(status)).as_bytes());
    let sealed = inventory(&root).and_then(|bytes| {
        save(&root.join(MANIFEST), &bytes)?;
        println!("c154 status={status} manifest_sha256={} modules_loaded=false host_queries=0 generated_DSP_executions=0", sha256(&bytes));
        Ok(())
    });
    let errors: Vec<_> = [result.err(), recorded.err(), sealed.err()].into_iter().flatten().collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn run() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.as_slice() {
        [phase, out, baseline, expected] if phase == "construct" => construct(Path::new(out), Path::new(baseline), expected),
        _ => Err("usage: c154_table_address construct FRESH_DIRECTORY BASELINE_JSON EXPECTED_SHA256".into()),
    }
}

fn main() { if let Err(error) = run() { eprintln!("{error}"); std::process::exit(1); } }
