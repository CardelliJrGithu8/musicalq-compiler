// C010 comparison-only infrastructure. Neither compiler production code nor
// the checked mq loader routes compilation through the external aud backend.
use musicalqcompiler::{artifact::{self, Artifact, Backend}, module, plan::{Plan, ScalarType}};
use musicalqlang::{backend, host, ir::{Program, Type}};
use std::{fs, ops::Range, path::{Path, PathBuf}, process::Command};

pub struct Matrix {
    pub program: Program,
    pub plan: Plan,
    pub layout: PublicLayout,
    pub internal: Vec<(String, Artifact)>,
    pub public: Vec<(String, PathBuf)>,
    pub eventless: PathBuf,
    pub half_events: PathBuf,
}

pub struct PublicLayout {
    pub state_range: Range<usize>,
    pub parameter_range: Range<usize>,
    pub fingerprint: u32,
    pub state_bytes: u32,
    has_input: bool,
}

impl PublicLayout {
    fn new(program: &Program, plan: &Plan) -> Result<Self, String> {
        program.verify().map_err(|e| e.to_string())?;
        plan.verify()?;
        if !program.delays.is_empty() || !program.delay_writes.is_empty() {
            return Err("C010 public mapping accepts no delays".into());
        }
        if program.name != plan.name || program.has_input() != plan.has_input
            || program.states.len() != plan.state_initial.len()
            || program.params.len() != plan.parameter_initial.len() {
            return Err("Program/Plan layout mismatch".into());
        }
        let kinds = plan.persistent_types()?;
        for (i, slot) in program.states.iter().enumerate() {
            let kind = match slot.initial.ty() { Type::F32 => ScalarType::F32, Type::I32 => ScalarType::I32, Type::Bool => ScalarType::Bool };
            if slot.initial.bits() != plan.state_initial[i] || kind != kinds[i] {
                return Err(format!("Program/Plan state {i} kind/default mismatch"));
            }
        }
        for (i, slot) in program.params.iter().enumerate() {
            if slot.initial.ty() != Type::F32 || slot.initial.bits() != plan.parameter_initial[i] {
                return Err(format!("Program/Plan parameter {i} kind/default mismatch"));
            }
        }
        let state_range = 4..4 + program.states.len();
        let parameter_range = state_range.end..state_range.end + program.params.len();
        let state_bytes = u32::try_from(program.state_bytes()).map_err(|_| "public layout size overflow")?;
        if state_bytes as usize != parameter_range.end * 4 { return Err("public layout byte mismatch".into()); }
        Ok(Self { state_range, parameter_range, fingerprint: backend::module_identity(program)?, state_bytes, has_input: program.has_input() })
    }

    fn verify_requirements(&self, r: &host::Requirements) -> Result<(), String> {
        let actual = [r.abi_version, r.struct_size, r.state_bytes, r.state_align,
            r.parameter_count, r.input_count, r.output_count, r.max_frames,
            r.latency_frames, r.scratch_bytes, r.minimum_sample_rate, r.maximum_sample_rate];
        let expected = [1, 48, self.state_bytes, 4, self.parameter_range.len() as u32,
            u32::from(self.has_input), 1, 4096, 0, 0, 8000, 192000];
        if actual != expected { return Err(format!("public query mismatch: {actual:?} != {expected:?}")); }
        Ok(())
    }

    pub fn verify_header(&self, instance: &host::Instance<'_>, rate: f32, capacity: u32) -> Result<(), String> {
        let memory = instance.state_bits();
        if memory.len() != self.parameter_range.end || memory[..4] != [backend::MAGIC, capacity, rate.to_bits(), self.fingerprint] {
            return Err("public instance size/header mismatch".into());
        }
        Ok(())
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            ch if ch < ' ' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            _ => out.push(ch),
        }
    }
    out.push('"'); out
}

fn run(executable: &Path, args: &[String], log: &mut String) -> Result<(), String> {
    let mut command = Command::new(executable);
    command.args(args);
    for key in backend::CLEARED_ENVIRONMENT { command.env_remove(key); }
    let output = command.output().map_err(|e| format!("{}: {e}", executable.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    log.push_str(&format!("{} {args:?}\nstatus={}\n{stdout}{stderr}\n", executable.display(), output.status));
    if !output.status.success() { return Err(format!("{} failed: {stdout}{stderr}", executable.display())); }
    Ok(())
}

fn inspect_pe(dll: &Path, exports: usize, log: &mut String) -> Result<(), String> {
    let report = dll.with_extension("pe.json");
    run(Path::new("python"), &[Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/cooperation_artifacts.py").display().to_string(),
        "pe".into(), dll.display().to_string(), exports.to_string(), report.display().to_string()], log)?;
    run(&artifact::tool("llvm-readobj"), &["--file-headers".into(), "--coff-exports".into(), "--coff-imports".into(),
        "--unwind".into(), dll.display().to_string()], log)?;
    // The logs retain independently parsed PE records and LLVM's full unwind
    // rendering. The derived subset intentionally has hidden event functions.
    Ok(())
}

fn derived_fixtures(original: &Path, directory: &Path) -> Result<(PathBuf, PathBuf), String> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let object = directory.join("without-directives.obj");
    let eventless = directory.join("eventless.dll");
    let half = directory.join("half-events.dll");
    let mut log = String::new();
    let result = (|| {
        run(&artifact::tool("llvm-objcopy"), &["--remove-section=.drectve".into(), original.display().to_string(), object.display().to_string()], &mut log)?;
        run(Path::new("python"), &[Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/cooperation_artifacts.py").display().to_string(),
            "coff".into(), original.display().to_string(), object.display().to_string(), directory.join("derivation.json").display().to_string()], &mut log)?;
        for (dll, extra) in [(&eventless, None), (&half, Some("aud_query_events"))] {
            let mut args = vec!["/dll".into(), "/noentry".into(), "/nodefaultlib".into(), "/machine:x64".into(),
                "/timestamp:0".into(), "/nxcompat".into(), "/dynamicbase".into(), format!("/out:{}", dll.display()), object.display().to_string()];
            args.extend(backend::V1_EXPORTS.iter().map(|name| format!("/export:{name}")));
            if let Some(name) = extra { args.push(format!("/export:{name}")); }
            run(&artifact::tool("lld-link"), &args, &mut log)?;
            inspect_pe(dll, if extra.is_some() { 7 } else { 6 }, &mut log)?;
        }
        Ok((eventless, half))
    })();
    fs::write(directory.join("commands.txt"), log).map_err(|e| e.to_string())?;
    result
}

impl Matrix {
    pub fn build(source: &str, entry: Option<&str>, directory: &Path) -> Result<Self, String> {
        fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        let directory = fs::canonicalize(directory).map_err(|e| e.to_string())?;
        fs::write(directory.join("source.aud"), source).map_err(|e| e.to_string())?;
        let program = musicalqlang::compile(source, entry).map_err(|e| e.to_string())?;
        let plan = Plan::lower(&program)?;
        let layout = PublicLayout::new(&program, &plan)?;
        fs::write(directory.join("program.txt"), program.dump()).map_err(|e| e.to_string())?;
        fs::write(directory.join("plan.txt"), plan.dump()).map_err(|e| e.to_string())?;
        fs::write(directory.join("descriptor.bin"), module::descriptor(&plan)?).map_err(|e| e.to_string())?;
        let mut internal = Vec::new();
        for (backend, opt) in [(Backend::Native, 3), (Backend::NativeAllocated, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)] {
            let label = format!("{}-O{opt}", backend.name());
            let built = artifact::build(&plan, backend, &directory.join("mq").join(&label), opt)?;
            internal.push((label, built));
        }
        let mut public = Vec::new();
        let mut original = None;
        for per_frame in [true, false] {
            for opt in [0, 3] {
                let label = format!("{}-O{opt}", if per_frame { "per-frame" } else { "hoisted" });
                let dir = directory.join("aud").join(&label);
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let built = if per_frame { backend::LlvmPerFrame.build_requiring(&program, &dir, "public", opt, true, true)? }
                    else { backend::Llvm.build_requiring(&program, &dir, "public", opt, true, true)? };
                let library = built.library.as_ref().ok_or("public comparison did not link")?;
                fs::write(dir.join("comparison.json"), format!("{{\n  \"schema\": 1,\n  \"role\": \"external-comparator-only\",\n  \"language_revision\": {},\n  \"requested\": {},\n  \"actual_lowering\": {},\n  \"llvm_opt\": {opt},\n  \"event_extension\": {},\n  \"fallback\": {},\n  \"maximum_stack_bytes\": {},\n  \"public_state_bytes\": {},\n  \"public_layout_fingerprint\": {}\n}}\n",
                    json_string(musicalqcompiler::LANGUAGE_REVISION), json_string(&label), json_string(built.lowering),
                    built.event_extension, if built.fallback.is_empty() { "[]".into() } else { format!("[{}]", built.fallback.iter().map(|x| json_string(x)).collect::<Vec<_>>().join(",")) },
                    built.maximum_stack_bytes, layout.state_bytes, layout.fingerprint)).map_err(|e| e.to_string())?;
                let expected_lowering = if per_frame { "per-frame" } else { "hoisted" };
                if built.lowering != expected_lowering || !built.event_extension || !built.fallback.is_empty() {
                    return Err("unexpected external comparator lowering/fallback/event loss".into());
                }
                let mut log = String::new();
                let inspected = inspect_pe(library, 8, &mut log);
                fs::write(dir.join("independent-pe-commands.txt"), log).map_err(|e| e.to_string())?;
                inspected?;
                if original.is_none() { original = Some(built.object.clone()); }
                public.push((label, library.clone()));
            }
        }
        let (eventless, half_events) = derived_fixtures(original.as_ref().ok_or("missing original public object")?, &directory.join("derived"))?;
        Ok(Self { program, plan, layout, internal, public, eventless, half_events })
    }

    // Module owns the library. Instances borrow it at each call site, keeping
    // that lifetime expressed by the pinned host rather than erased in a wrapper.
    pub unsafe fn load_public(&self, path: &Path) -> Result<host::Module, String> {
        let module = host::Module::load(path)?;
        self.layout.verify_requirements(&module.requirements())?;
        Ok(module)
    }
}
