use crate::{artifact::{self, Backend}, lanes, llvm, module, plan::{DelayPolicy, Plan}, public::{self, Storage}, Result};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{fs::{self, File, OpenOptions}, io::Read, path::{Path, PathBuf}, process::Command, sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex, OnceLock},
    time::Instant};

#[cfg(all(test, windows))]
mod live_inputs_tests;

pub const SCHEMA: u32 = 1;
pub const TOOLS: [&str; 4] = ["clang", "lld-link", "llvm-objdump", "llvm-readobj"];
pub const TARGET: &str = "x86_64-pc-windows-msvc -march=x86-64";
pub const ENVIRONMENT: [&str; 4] = ["CCC_OVERRIDE_OPTIONS", "CLANG_NO_DEFAULT_CONFIG", "LINK", "_LINK_"];
pub const PAYLOAD: [&str; 22] = ["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt",
    "disassembly.txt", "ll", "optimized.ll", "bin", "s", "allocation.txt", "allocation.json", "program.txt",
    "object-diagnostics.json", "compact.txt", "lib", "exp", "lanes.txt", "map", "table-audit.json"];
pub const NOT_PAYLOAD: [&str; 3] = ["build-state.json", "source.aud", "wav"];
pub const REPORTS: [&str; 5] = ["commands.txt", "disassembly.txt", "headers.txt", "optimized.ll", "lanes.txt"];
pub const MEMO: &str = "tool-identities.txt";
pub const MEMO_SWITCH: &str = "MUSICALQ_CACHE_TOOL_MEMO";
pub const PHASES_SWITCH: &str = "MUSICALQ_CACHE_PHASES";
const MEMO_HEADER: &str = "musicalq-cache-tool-memo 2";
const LEGACY_MEMO_HEADER: &str = "musicalq-cache-tool-memo 1";
const MEMO_RECORDS: usize = 64;
const RAW_TOKEN: &[u8] = b"\0MQCACHE-FOLDER\0";
const ESCAPED_TOKEN: &[u8] = b"\0MQCACHE-FOLDER-ESCAPED\0";

static PHASES: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());

fn phases_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os(PHASES_SWITCH).is_some())
}

pub fn timed<T>(name: &str, work: impl FnOnce() -> T) -> T {
    if !phases_on() { return work(); }
    let started = Instant::now();
    let result = work();
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    if let Ok(mut phases) = PHASES.lock() { phases.push((name.to_string(), elapsed)); }
    result
}

pub fn take_phases() -> Vec<(String, f64)> { PHASES.lock().map(|mut phases| std::mem::take(&mut *phases)).unwrap_or_default() }

fn print_phases() {
    if !phases_on() { return; }
    for (name, milliseconds) in take_phases() { eprintln!("cache phase {milliseconds:.3} ms {name}"); }
}

pub fn expected_payload(request: &Request) -> Vec<&'static str> {
    let mut expected = vec!["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt", "disassembly.txt", "lib"];
    let (backend, public, compact) = match *request {
        Request::Internal { backend, .. } => (backend, false, false),
        Request::Public { backend, storage, .. } => (backend, true, storage == Storage::Compact),
    };
    match backend {
        Backend::Llvm => expected.extend(["ll", "optimized.ll"]),
        Backend::LlvmLanes(_) => expected.extend(["ll", "optimized.ll", "lanes.txt"]),
        Backend::Native => expected.extend(["bin", "s"]),
        Backend::NativeAllocated => expected.extend(["bin", "s", "allocation.txt", "allocation.json"]),
    }
    if public { expected.extend(["program.txt", "object-diagnostics.json"]); }
    if compact { expected.push("compact.txt"); }
    if request.factory() == Factory::NativeTables { expected.push("map"); }
    if request.allocated_tables().is_some() || request.scratch_tables().is_some() {
        expected.extend(["map", "table-audit.json"]);
    }
    expected.sort_unstable();
    expected
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factory { Plain, Tables, NativeTables, NativeRings }

impl Factory {
    pub fn for_plan(plan: &Plan, backend: Backend) -> Self {
        if !plan.delays.is_empty() && plan.channels.is_none() && backend == Backend::Native { Self::NativeRings }
        else if !plan.tables.is_empty() && matches!(backend, Backend::Llvm | Backend::LlvmLanes(_) | Backend::NativeAllocated) {
            Self::Tables
        } else { Self::Plain }
    }
    pub fn for_program(program: &Program) -> Self { if program.tables.is_empty() { Self::Plain } else { Self::Tables } }
}

#[derive(Clone, Copy)]
pub enum Request<'a> {
    Internal { plan: &'a Plan, delays: DelayPolicy, backend: Backend, opt: u8, options: llvm::Options, divisions: llvm::IntervalDivisions, factory: Factory },
    Public { program: &'a Program, backend: Backend, opt: u8, events: bool, storage: Storage, options: public::LlvmOptions, factory: Factory },
}

impl Request<'_> {
    pub fn stem(&self) -> String {
        match self {
            Self::Internal { plan, backend: Backend::Native, factory: Factory::NativeRings, .. } =>
                artifact::native_ring_stem(plan).unwrap_or("native").into(),
            Self::Internal { backend: Backend::NativeAllocated, factory: Factory::Tables, .. } =>
                artifact::NATIVE_ALLOCATED_TABLE_STEM.into(),
            Self::Internal { backend: Backend::Native, factory: Factory::Tables, .. } =>
                artifact::NATIVE_SCRATCH_TABLE_STEM.into(),
            Self::Internal { backend, .. } => backend.name().to_string(),
            Self::Public { program, backend: Backend::Native, factory: Factory::NativeTables, .. } if !program.mono() =>
                public::NATIVE_STEREO_TABLE_STEM.into(),
            Self::Public { backend, .. } => format!("public-{}", backend.name()),
        }
    }

    fn factory(&self) -> Factory {
        match *self { Self::Internal { factory, .. } | Self::Public { factory, .. } => factory }
    }

    fn allocated_tables(&self) -> Option<&Plan> {
        match *self {
            Self::Internal { plan, backend: Backend::NativeAllocated, factory: Factory::Tables, .. } => Some(plan),
            _ => None,
        }
    }

    fn scratch_tables(&self) -> Option<&Plan> {
        match *self {
            Self::Internal { plan, backend: Backend::Native, factory: Factory::Tables, .. } => Some(plan),
            _ => None,
        }
    }

    fn native_ring(&self) -> Option<&Plan> {
        match *self {
            Self::Internal { plan, backend: Backend::Native, factory: Factory::NativeRings, .. } => Some(plan),
            _ => None,
        }
    }

    fn native_exact_scalar(&self) -> Option<(&Plan, Backend, u8)> {
        match *self {
            Self::Internal { plan, backend: backend @ (Backend::Native | Backend::NativeAllocated), factory: Factory::Plain, opt, .. }
                if plan.channels.is_none()
                    && (artifact::uses_scalar_numeric(plan) || (backend == Backend::NativeAllocated && !plan.delays.is_empty())) =>
                Some((plan, backend, opt)),
            _ => None,
        }
    }

    fn native_planar(&self) -> Option<(&Plan, Backend, u8)> {
        match *self {
            Self::Internal { plan, backend: backend @ (Backend::Native | Backend::NativeAllocated), factory: Factory::Plain, opt, .. }
                if plan.channels.is_some() => Some((plan, backend, opt)),
            _ => None,
        }
    }

    fn check_special_route(&self) -> Result<()> {
        if self.factory() == Factory::NativeRings {
            match *self {
                Self::Internal { plan, backend: Backend::Native, opt: 0 | 3, options,
                    divisions: llvm::IntervalDivisions::Legacy, .. } if options == llvm::Options::default() =>
                    return crate::native::require_ring_plan(plan),
                _ => return Err("the Native ring cache factory requires an internal Native build with default LLVM options".into()),
            }
        }
        if let Some((plan, _, _)) = self.native_planar() {
            if !matches!(*self, Self::Internal { opt: 0 | 3, options,
                divisions: llvm::IntervalDivisions::Legacy, .. } if options == llvm::Options::default())
            {
                return Err("the Native planar cache requires default LLVM options and optimization 0 or 3".into());
            }
            return crate::native::require_planar_block(plan);
        }
        if let Some((plan, backend, _)) = self.native_exact_scalar() {
            if !matches!(*self, Self::Internal { opt: 0 | 3, options,
                divisions: llvm::IntervalDivisions::Legacy, .. } if options == llvm::Options::default())
            {
                return Err("the Native scalar numeric cache requires default LLVM options and optimization 0 or 3".into());
            }
            if backend == Backend::NativeAllocated { crate::native::require_allocated_mono_plan(plan)?; }
            else { crate::native::require_table_free(plan)?; }
            return plan.verify();
        }
        if let Some(plan) = self.allocated_tables() {
            if plan.tables.is_empty() { return Err("allocated Native table build requires declared resources".into()); }
            if let Self::Internal { options, divisions, .. } = *self {
                if options != llvm::Options::default() || divisions != llvm::IntervalDivisions::Legacy {
                    return Err("llvm options and interval divisions require the internal llvm backend; no fallback".into());
                }
            }
            return Ok(());
        }
        if let Some(plan) = self.scratch_tables() {
            if !matches!(*self, Self::Internal { opt: 0 | 3, options,
                divisions: llvm::IntervalDivisions::Legacy, .. } if options == llvm::Options::default())
            {
                return Err("the Native scratch table cache requires default LLVM options and optimization 0 or 3".into());
            }
            if plan.tables.is_empty() { return Err("Native scratch table build requires declared resources".into()); }
            if plan.channels.is_some() { return crate::native::require_planar_tables(plan); }
            return crate::native::require_scratch_table_plan(plan);
        }
        if self.factory() != Factory::NativeTables { return Ok(()); }
        match *self {
            Self::Public { backend: Backend::Native, storage: Storage::Legacy, program, options, .. }
                if options == public::LlvmOptions::default() => {
                    if program.tables.is_empty() { return Err("public Native table objects require declared resources".into()); }
                    Ok(())
                }
            _ => Err("the Native table cache factory requires the public Native Legacy route with default LLVM options".into()),
        }
    }
}

struct NativeTablePreparation<'a> {
    program: &'a Program,
    plan: Plan,
    layout: public::Layout,
    events: bool,
    opt: u8,
}

struct PreparedRequest<'a> {
    request: Request<'a>,
    native_tables: Option<NativeTablePreparation<'a>>,
}

impl<'a> PreparedRequest<'a> {
    fn new(request: Request<'a>) -> Result<Self> {
        let native_tables = match request {
            Request::Public { program, events, opt, factory: Factory::NativeTables, .. } => {
                let (plan, layout) = public::prepare_native_table_layout(program)?;
                if plan.channels.is_some() { crate::native::require_stereo_table_plan(&plan)?; }
                Some(NativeTablePreparation { program, plan, layout, events, opt })
            }
            _ => None,
        };
        Ok(Self { request, native_tables })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool { pub path: String, pub sha256: String, pub version: String }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub compiler_sha256: String,
    pub compiler_version: String,
    pub language_revision: String,
    pub tools: [Tool; 4],
    pub tool_configs: String,
    pub environment: String,
    pub numerical_policy: String,
    pub numerical_version: u32,
    pub numerical_schema: u32,
    pub fp_mode: u32,
    pub running_features: Vec<String>,
    pub tool_source: String,
}

fn compiler_sha256(executable: &Path) -> Result<String> {
    timed("compiler hash", || {
        let compiler = fs::read(executable).map_err(|e| format!("cache: cannot read the running compiler {}: {e}", executable.display()))?;
        Ok(sha256(&compiler))
    })
}

fn current_executable() -> Result<PathBuf> { std::env::current_exe().map_err(|e| format!("cache: cannot locate the running compiler: {e}")) }

impl Identity {
    pub fn current() -> Result<Self> { Self::with_compiler(&current_executable()?) }

    pub fn with_compiler(executable: &Path) -> Result<Self> { Self::with_compiler_sha256(&compiler_sha256(executable)?) }

    pub fn with_compiler_sha256(compiler_sha256: &str) -> Result<Self> { Self::assemble(compiler_sha256, None) }

    pub fn current_memoized(root: &Path) -> Result<Self> { Self::assemble(&compiler_sha256(&current_executable()?)?, Some(root)) }

    pub fn with_compiler_sha256_memoized(compiler_sha256: &str, root: &Path) -> Result<Self> { Self::assemble(compiler_sha256, Some(root)) }

    fn assemble(compiler_sha256: &str, memo: Option<&Path>) -> Result<Self> {
        Self::assemble_observed(compiler_sha256, memo, &ToolSources::capture()?, None)
    }

    fn assemble_observed(compiler_sha256: &str, memo: Option<&Path>, sources: &ToolSources,
        observed: Option<&[ToolObservation; 4]>) -> Result<Self>
    {
        let read = |i: usize| tool_identity(TOOLS[i], &sources.paths[i], observed.map(|files| &files[i]));
        let (tools, tool_source) = match memo {
            None => ([read(0)?, read(1)?, read(2)?, read(3)?], "tool identities hashed".to_string()),
            Some(root) => memoized_tools(root, &sources.paths, &sources.memo_conditions(), observed)?,
        };
        let policy = crate::numerics::policy();
        Ok(Self {
            compiler_sha256: compiler_sha256.to_string(),
            compiler_version: format!("musicalqcompiler-{}", env!("CARGO_PKG_VERSION")),
            language_revision: crate::LANGUAGE_REVISION.to_string(),
            tool_configs: sources.configs.clone(),
            tools,
            environment: sources.key_environment.clone(),
            numerical_policy: policy.policy_id().to_string(),
            numerical_version: policy.policy_version(),
            numerical_schema: policy.schema_version(),
            fp_mode: policy.fp_mode(),
            running_features: running_features(),
            tool_source,
        })
    }
}

pub fn memo_environment() -> String {
    let mut found: Vec<String> = std::env::vars_os().filter_map(|(name, value)| {
        let name = name.to_string_lossy().to_string();
        let upper = name.to_ascii_uppercase();
        let relevant = ["CLANG", "LLVM", "LLD", "CCC_"].iter().any(|prefix| upper.starts_with(prefix)) || upper == "LINK" || upper == "_LINK_";
        relevant.then(|| format!("{upper}=[{}]", value.to_string_lossy()))
    }).collect();
    found.sort();
    found.join(" ")
}

#[derive(PartialEq, Eq)]
struct ToolSources {
    paths: [PathBuf; 4],
    configs: String,
    memo_environment: String,
    key_environment: String,
}

impl ToolSources {
    fn capture() -> Result<Self> {
        let paths = TOOLS.map(artifact::tool);
        let configs = timed("tool configs", || tool_configs(&paths))?;
        let memo_environment = memo_environment();
        let key_environment = ENVIRONMENT.iter().map(|name| format!("{name}={}", std::env::var_os(name)
            .map_or_else(|| "<unset>".to_string(), |value| format!("[{}]", value.to_string_lossy())))).collect::<Vec<_>>().join(" ");
        Ok(Self { paths, configs, memo_environment, key_environment })
    }

    fn memo_conditions(&self) -> String {
        format!("configs: {}; environment: {}", self.configs, self.memo_environment)
    }
}

#[cfg(windows)]
pub fn tool_stamp(path: &Path) -> Option<String> {
    use std::{ffi::c_void, mem::size_of, os::windows::io::AsRawHandle};

    const FILE_BASIC_INFO: i32 = 0;
    const FILE_ID_INFO: i32 = 18;

    #[repr(C)]
    #[derive(Default)]
    struct BasicInfo {
        creation: i64,
        access: i64,
        write: i64,
        change: i64,
        attributes: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IdInfo {
        volume: u64,
        id: [u8; 16],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(handle: *mut c_void, class: i32, output: *mut c_void, size: u32) -> i32;
    }

    let canonical = fs::canonicalize(path).ok()?;
    let file = File::open(&canonical).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() { return None; }
    let mut basic = BasicInfo::default();
    let mut identity = IdInfo::default();
    // The live file handle and both output buffers stay valid for the calls.
    // Each information class receives its corresponding SDK structure and extent.
    let supported = unsafe {
        GetFileInformationByHandleEx(file.as_raw_handle(), FILE_BASIC_INFO,
            (&mut basic as *mut BasicInfo).cast(), size_of::<BasicInfo>() as u32) != 0
        && GetFileInformationByHandleEx(file.as_raw_handle(), FILE_ID_INFO,
            (&mut identity as *mut IdInfo).cast(), size_of::<IdInfo>() as u32) != 0
    };
    if !supported || basic.change <= 0 || identity.id == [0; 16] { return None; }
    Some(format!("{} size={} written={} created={} changed={} volume={:016x} file={:032x}",
        canonical.display(), meta.len(), basic.write, basic.creation, basic.change,
        identity.volume, u128::from_le_bytes(identity.id)))
}

#[cfg(not(windows))]
pub fn tool_stamp(_path: &Path) -> Option<String> { None }

type MemoRecord = [String; 5];

pub fn parse_memo(text: &str) -> Option<Vec<MemoRecord>> {
    let (body, check) = text.strip_suffix('\n')?.rsplit_once('\n')?;
    if check != format!("sha256 {}", sha256(format!("{body}\n").as_bytes())) { return None; }
    let mut lines = body.split('\n');
    if lines.next()? != MEMO_HEADER { return None; }
    let mut records = Vec::new();
    for line in lines {
        let mut chars = line.chars().peekable();
        let mut fields = Vec::new();
        for at in 0..5 {
            if at > 0 && chars.next()? != ' ' { return None; }
            fields.push(json_string(&mut chars)?);
        }
        if chars.next().is_some() { return None; }
        records.push(MemoRecord::try_from(fields).ok()?);
    }
    Some(records)
}

fn memo_text(records: &[MemoRecord]) -> String {
    let mut body = format!("{MEMO_HEADER}\n");
    for record in records {
        body.push_str(&record.iter().map(|field| quote(field)).collect::<Vec<_>>().join(" "));
        body.push('\n');
    }
    let check = sha256(body.as_bytes());
    format!("{body}sha256 {check}\n")
}

fn memoized_tools(root: &Path, paths: &[PathBuf; 4], conditions: &str,
    observed: Option<&[ToolObservation; 4]>) -> Result<([Tool; 4], String)>
{
    let (mut records, state) = timed("tool memo read", || match fs::read_to_string(root.join(MEMO)) {
        Ok(text) if text.lines().next() == Some(LEGACY_MEMO_HEADER) => (Vec::new(), "legacy, rebuilt"),
        Ok(text) => parse_memo(&text).map_or((Vec::new(), "corrupt, rebuilt"), |records| (records, "read")),
        Err(_) => (Vec::new(), "absent"),
    });
    let mut tools = Vec::new();
    let mut reused = 0;
    let mut changed = false;
    for (i, (name, path)) in TOOLS.iter().zip(paths).enumerate() {
        let observation = observed.map(|files| &files[i]);
        let fresh_stamp;
        let stamp = match observation {
            Some(ToolObservation::Stamp(stamp)) => Some(stamp.as_str()),
            Some(ToolObservation::Digest(_)) => None,
            None => {
                fresh_stamp = timed("tool stamp", || tool_stamp(path));
                fresh_stamp.as_deref()
            }
        };
        let found = stamp.and_then(|stamp| records.iter().find(|record| record[0] == *name && record[1] == stamp && record[2] == conditions));
        if let Some(record) = found {
            reused += 1;
            tools.push(Tool { path: path.display().to_string(), sha256: record[3].clone(), version: record[4].clone() });
            continue;
        }
        let tool = tool_identity(name, path, observation)?;
        if let Some(stamp) = stamp {
            if tool_stamp(path).as_deref() == Some(stamp) {
                records.retain(|record| !(record[0] == *name && record[1] == stamp && record[2] == conditions));
                records.push([name.to_string(), stamp.to_string(), conditions.to_string(), tool.sha256.clone(), tool.version.clone()]);
                changed = true;
            }
        }
        tools.push(tool);
    }
    if changed {
        let excess = records.len().saturating_sub(MEMO_RECORDS);
        records.drain(..excess);
        timed("tool memo write", || {
            let temporary = root.join(format!(".memo-{}", unique()));
            if fs::write(&temporary, memo_text(&records)).is_err() || fs::rename(&temporary, root.join(MEMO)).is_err() { let _ = fs::remove_file(&temporary); }
        });
    }
    let tools: [Tool; 4] = tools.try_into().map_err(|_| "cache: tool identities incomplete".to_string())?;
    Ok((tools, format!("tool identities: {reused} of 4 from the memo ({state})")))
}

pub fn running_features() -> Vec<String> {
    let mut found = Vec::new();
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("sse2") { found.push("sse2".to_string()); }
        if std::arch::is_x86_feature_detected!("avx2") { found.push("avx2".to_string()); }
    }
    found
}

fn tool_identity(name: &str, path: &Path, observation: Option<&ToolObservation>) -> Result<Tool> {
    let digest = match observation {
        Some(ToolObservation::Digest(digest)) => digest.clone(),
        _ => tool_digest(name, path)?,
    };
    let output = timed(&format!("{name} --version"), || Command::new(path).arg("--version").output())
        .map_err(|e| format!("cache: cannot run {}: {e}", path.display()))?;
    if !output.status.success() { return Err(format!("cache: {} --version failed", path.display())); }
    let version = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    Ok(Tool { path: path.display().to_string(), sha256: digest, version })
}

fn tool_digest(name: &str, path: &Path) -> Result<String> {
    timed(&format!("{name} hash"), || {
        let bytes = fs::read(path).map_err(|e| format!("cache: cannot read {}: {e}", path.display()))?;
        Ok(sha256(&bytes))
    })
}

fn tool_configs(paths: &[PathBuf]) -> Result<String> {
    let mut folders: Vec<PathBuf> = paths.iter().filter_map(|path| path.parent().map(Path::to_path_buf)).collect();
    folders.sort();
    folders.dedup();
    let mut described = Vec::new();
    for folder in folders {
        let mut found = Vec::new();
        for entry in fs::read_dir(&folder).map_err(|e| format!("cache: cannot list {}: {e}", folder.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.to_ascii_lowercase().ends_with(".cfg") {
                let bytes = fs::read(entry.path()).map_err(|e| format!("cache: cannot read {}: {e}", entry.path().display()))?;
                found.push(format!("{name}={}", sha256(&bytes)));
            }
        }
        found.sort();
        described.push(format!("{}: {}", folder.display(), if found.is_empty() { "none".to_string() } else { found.join(" ") }));
    }
    Ok(described.join("; "))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub schema: u32,
    pub abi: String,
    pub factory: String,
    pub backend: String,
    pub lanes: String,
    pub llvm_options: String,
    pub interval_divisions: String,
    pub delays: String,
    pub public_options: String,
    pub llvm_opt: u8,
    pub descriptor: String,
    pub plan: String,
    pub plan_record: String,
    pub program: String,
    pub layout: String,
    pub channels: String,
    pub compiler: String,
    pub compiler_version: String,
    pub language_revision: String,
    pub clang: Tool,
    pub lld_link: Tool,
    pub llvm_objdump: Tool,
    pub llvm_readobj: Tool,
    pub tool_configs: String,
    pub environment: String,
    pub target: String,
    pub features: String,
    pub numerical_policy: String,
    pub numerical_version: u32,
    pub numerical_schema: u32,
    pub fp_mode: u32,
    pub stem: String,
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() }

fn backend_parts(backend: Backend) -> (String, String, String) {
    match backend {
        Backend::Llvm | Backend::Native | Backend::NativeAllocated => (backend.name().to_string(), "none".to_string(), "sse2".to_string()),
        Backend::LlvmLanes(options) => {
            let lanes::Options { lanes, resident, hoist, skip, wide, probe_depth, blocks, selects, guard_min, pack_outputs, guarded_avx2 } = options;
            let outputs = if pack_outputs { " pack_outputs=true" } else { "" };
            let dispatch = if guarded_avx2 { " guarded_avx2=true" } else { "" };
            (backend.name().to_string(),
                format!("lanes={lanes} resident={resident} hoist={hoist} skip={skip} wide={wide} probe_depth={probe_depth} blocks={blocks} selects={selects} guard_min={guard_min}{outputs}{dispatch}"),
                if wide && !guarded_avx2 { "sse2,avx2".to_string() } else { "sse2".to_string() })
        }
    }
}

fn factory_name(factory: Factory) -> String {
    match factory {
        Factory::Plain => "plain", Factory::Tables => "tables", Factory::NativeTables => "native-tables",
        Factory::NativeRings => "native-rings",
    }.to_string()
}

fn literals_name(literals: llvm::Literals) -> &'static str { match literals { llvm::Literals::Legacy => "legacy", llvm::Literals::Interned => "interned" } }

fn channels_name(plan: &Plan) -> String {
    plan.channels.as_ref().map_or_else(|| format!("mono input={}", plan.has_input), |channels| format!("inputs={} outputs={:?}", channels.inputs, channels.outputs))
}

pub fn public_abi(plan: &Plan, events: bool) -> &'static str {
    let channels = plan.channels.is_some();
    if channels && events { "aud-v1-eight-exports-channels" } else if channels { "aud-v1-six-exports-channels" } else if events { "aud-v1-eight-exports" } else { "aud-v1-six-exports" }
}

pub fn internal_abi(plan: &Plan) -> String {
    let exports = if plan.channels.is_some() { "mq_process_channels_v1,mq_query_v1" } else { "mq_tick_v1,mq_process_v1,mq_query_v1" };
    format!("internal mq_query_v1-exact-plan-v1 {}.{} exports={exports}", module::ABI_MAJOR, module::ABI_MINOR)
}

impl Key {
    pub fn new(request: &Request, identity: &Identity) -> Result<Self> {
        Self::with_preparation(request, identity, None)
    }

    fn with_preparation(request: &Request, identity: &Identity, native_tables: Option<&NativeTablePreparation>) -> Result<Self> {
        let Identity { compiler_sha256, compiler_version, language_revision, tools, tool_configs, environment, numerical_policy,
            numerical_version, numerical_schema, fp_mode, running_features: _, tool_source: _ } = identity;
        let [clang, lld_link, llvm_objdump, llvm_readobj] = tools.clone();
        let lowered;
        let derived_layout;
        let (abi, factory, backend, llvm_opt, llvm_options, interval_divisions, delays, public_options, plan, program, layout) = match *request {
            Request::Internal { plan, delays, backend, opt, options, divisions, factory } => {
                let llvm::Options { literals, tick_noimplicitfloat } = options;
                let delays = match delays { DelayPolicy::Fixed => "fixed", DelayPolicy::Ring => "ring", DelayPolicy::RingAlways => "ring-always" };
                let divisions = match divisions { llvm::IntervalDivisions::Legacy => "legacy", llvm::IntervalDivisions::FirstFrame => "first-frame" };
                (internal_abi(plan), factory, backend, opt, format!("literals={} tick_noimplicitfloat={tick_noimplicitfloat}", literals_name(literals)),
                    divisions.to_string(), delays.to_string(), "none".to_string(), plan, "none".to_string(), "none".to_string())
            }
            Request::Public { program, backend, opt, events, storage, options, factory } => {
                let public::LlvmOptions { literals, recompute_copy_pointers } = options;
                let (plan, layout) = match native_tables {
                    Some(native) => (&native.plan, &native.layout),
                    None => {
                        lowered = public::lower_with_storage(program, storage)?;
                        derived_layout = public::Layout::for_build(program, &lowered, storage, backend)?;
                        (&lowered, &derived_layout)
                    }
                };
                let storage = match storage { Storage::Legacy => "legacy", Storage::Compact => "compact", Storage::Ssa => "ssa" };
                (format!("public {}", public_abi(plan, events)), factory, backend, opt, "none".to_string(), "none".to_string(), "public-lowering".to_string(),
                    format!("storage={storage} events={events} literals={} recompute_copy_pointers={recompute_copy_pointers}", literals_name(literals)),
                    plan, format!("dump={} record={}", sha256(program.dump().as_bytes()), sha256(format!("{program:?}").as_bytes())),
                    format!("state_bytes={} fingerprint={} parameter_offset={} frame_bytes={} record={}", layout.state_bytes, layout.fingerprint,
                        layout.parameter_offset, layout.frame_bytes, sha256(format!("{layout:?}").as_bytes())))
            }
        };
        let (backend_name, lanes, features) = backend_parts(backend);
        Ok(Self {
            schema: SCHEMA, abi, factory: factory_name(factory), backend: backend_name, lanes, llvm_options, interval_divisions, delays, public_options, llvm_opt,
            descriptor: hex(&module::descriptor(plan)?), plan: sha256(plan.dump().as_bytes()), plan_record: sha256(format!("{plan:?}").as_bytes()),
            program, layout, channels: channels_name(plan), compiler: compiler_sha256.clone(), compiler_version: compiler_version.clone(),
            language_revision: language_revision.clone(), clang, lld_link, llvm_objdump, llvm_readobj, tool_configs: tool_configs.clone(),
            environment: environment.clone(), target: TARGET.to_string(), features, numerical_policy: numerical_policy.clone(),
            numerical_version: *numerical_version, numerical_schema: *numerical_schema, fp_mode: *fp_mode, stem: request.stem(),
        })
    }

    pub fn fields(&self) -> Vec<(String, String)> {
        let Self { schema, abi, factory, backend, lanes, llvm_options, interval_divisions, delays, public_options, llvm_opt, descriptor, plan,
            plan_record, program, layout, channels, compiler, compiler_version, language_revision, clang, lld_link, llvm_objdump, llvm_readobj,
            tool_configs, environment, target, features, numerical_policy, numerical_version, numerical_schema, fp_mode, stem } = self;
        let mut fields: Vec<(String, String)> = vec![
            ("schema".into(), schema.to_string()), ("abi".into(), abi.clone()), ("factory".into(), factory.clone()), ("backend".into(), backend.clone()),
            ("lanes".into(), lanes.clone()), ("llvm_options".into(), llvm_options.clone()), ("interval_divisions".into(), interval_divisions.clone()),
            ("delays".into(), delays.clone()), ("public_options".into(), public_options.clone()), ("llvm_opt".into(), llvm_opt.to_string()),
            ("descriptor".into(), descriptor.clone()), ("plan".into(), plan.clone()), ("plan_record".into(), plan_record.clone()),
            ("program".into(), program.clone()), ("layout".into(), layout.clone()), ("channels".into(), channels.clone()),
            ("compiler".into(), compiler.clone()), ("compiler_version".into(), compiler_version.clone()), ("language_revision".into(), language_revision.clone()),
        ];
        for (name, tool) in [("clang", clang), ("lld_link", lld_link), ("llvm_objdump", llvm_objdump), ("llvm_readobj", llvm_readobj)] {
            let Tool { path, sha256, version } = tool;
            fields.push((format!("{name}.path"), path.clone()));
            fields.push((format!("{name}.sha256"), sha256.clone()));
            fields.push((format!("{name}.version"), version.clone()));
        }
        fields.extend([
            ("tool_configs".into(), tool_configs.clone()), ("environment".into(), environment.clone()), ("target".into(), target.clone()),
            ("features".into(), features.clone()), ("numerical_policy".into(), numerical_policy.clone()),
            ("numerical_version".into(), numerical_version.to_string()), ("numerical_schema".into(), numerical_schema.to_string()),
            ("fp_mode".into(), fp_mode.to_string()), ("stem".into(), stem.clone()),
        ]);
        fields
    }

    pub fn json(&self) -> String {
        let lines: Vec<String> = self.fields().iter().map(|(name, value)| format!("  {}: {}", quote(name), quote(value))).collect();
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }

    pub fn hash(&self) -> String { sha256(self.json().as_bytes()) }

    pub fn differs(&self, stored: &[(String, String)]) -> Option<String> {
        let fields = self.fields();
        for (at, (name, value)) in fields.iter().enumerate() {
            match stored.get(at) {
                None => return Some(format!("key field {name} is missing from key.json")),
                Some((stored_name, _)) if stored_name != name => return Some(format!("key.json has field {stored_name} where {name} belongs")),
                Some((_, stored_value)) if stored_value != value => return Some(format!("key field {name} differs")),
                Some(_) => {}
            }
        }
        if stored.len() != fields.len() { return Some(format!("key.json has {} fields, the key {}", stored.len(), fields.len())); }
        None
    }
}

pub fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip_space(chars: &mut Chars) { while chars.peek().is_some_and(|c| c.is_whitespace()) { chars.next(); } }

fn json_string(chars: &mut Chars) -> Option<String> {
    if chars.next()? != '"' { return None; }
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'), '\\' => out.push('\\'), 'n' => out.push('\n'), 'r' => out.push('\r'), 't' => out.push('\t'),
                'u' => {
                    let code: String = (0..4).map(|_| chars.next()).collect::<Option<String>>()?;
                    out.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

pub fn parse_fields(text: &str) -> Option<Vec<(String, String)>> {
    let mut chars = text.chars().peekable();
    skip_space(&mut chars);
    if chars.next()? != '{' { return None; }
    let mut fields = Vec::new();
    skip_space(&mut chars);
    if chars.peek() == Some(&'}') { chars.next(); } else {
        loop {
            skip_space(&mut chars);
            let name = json_string(&mut chars)?;
            skip_space(&mut chars);
            if chars.next()? != ':' { return None; }
            skip_space(&mut chars);
            fields.push((name, json_string(&mut chars)?));
            skip_space(&mut chars);
            match chars.next()? { ',' => continue, '}' => break, _ => return None }
        }
    }
    skip_space(&mut chars);
    if chars.next().is_some() { return None; }
    Some(fields)
}

fn validate_key_record(key: &Key, canonical: &str, bytes: &[u8]) -> Result<()> {
    // The request already produced the complete canonical key.
    if bytes == canonical.as_bytes() { return Ok(()); }
    let stored = std::str::from_utf8(bytes).map_err(|_| "key.json is not UTF-8")?;
    let fields = parse_fields(stored).ok_or("key.json cannot be read")?;
    Err(key.differs(&fields).unwrap_or_else(|| "key.json is not in its canonical form".into()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status { Hit, Miss(String), Bypassed(String) }

#[derive(Clone, Debug)]
pub struct Outcome {
    pub status: Status,
    pub stored: String,
    pub key: Option<Key>,
    pub entry: Option<PathBuf>,
    pub quarantined: Option<PathBuf>,
    pub directory: PathBuf,
    pub dll: PathBuf,
    pub object: PathBuf,
    pub reports: String,
    pub tools: String,
}

impl Outcome {
    pub fn summary(&self) -> String {
        let status = match &self.status { Status::Hit => "hit".to_string(), Status::Miss(reason) => format!("miss ({reason})"), Status::Bypassed(reason) => format!("bypassed ({reason})") };
        let entry = self.entry.as_ref().map_or_else(String::new, |entry| format!("; entry {}", entry.display()));
        let quarantined = self.quarantined.as_ref().map_or_else(String::new, |path| format!("; refused entry moved to {}", path.display()));
        format!("cache: {status}; {}{entry}{quarantined}; {}; {}", self.stored, self.reports, self.tools)
    }
}

pub type Hook = Arc<dyn Fn(&Path) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Hooks { pub before_rename: Option<Hook> }

const TOOL_INPUTS_CHANGED: &str = "tool inputs changed after the cache was opened";

#[derive(PartialEq, Eq)]
struct LiveToolInputs {
    sources: ToolSources,
    files: [ToolObservation; 4],
}

#[derive(PartialEq, Eq)]
enum ToolObservation {
    Stamp(String),
    Digest(String),
}

impl LiveToolInputs {
    fn capture() -> Result<Self> {
        let sources = ToolSources::capture()?;
        let observe = |i: usize| -> Result<ToolObservation> {
            let path = &sources.paths[i];
            match timed("tool stamp", || tool_stamp(path)) {
                Some(stamp) => Ok(ToolObservation::Stamp(stamp)),
                None => Ok(ToolObservation::Digest(tool_digest(TOOLS[i], path)?)),
            }
        };
        let files = [observe(0)?, observe(1)?, observe(2)?, observe(3)?];
        Ok(Self { sources, files })
    }
}

pub struct Cache { root: PathBuf, identity: Identity, hooks: Hooks, live: Option<LiveToolInputs> }

struct Stored { name: String, bytes: Vec<u8>, template: bool }

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    format!("{}-{nanos}-{}", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed))
}

fn plain_directory(path: &Path) -> std::result::Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            #[cfg(windows)]
            { use std::os::windows::fs::MetadataExt; if meta.file_attributes() & 0x400 != 0 { return Err(format!("{} is a reparse point", path.display())); } }
            if !meta.is_dir() || meta.file_type().is_symlink() { return Err(format!("{} is not a directory", path.display())); }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn plain_file(path: &Path) -> std::result::Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; if meta.file_attributes() & 0x400 != 0 { return Err(format!("{} is a reparse point", path.display())); } }
    if !meta.is_file() || meta.file_type().is_symlink() { return Err(format!("{} is not a regular file", path.display())); }
    Ok(())
}

fn read_digest_listing(path: &Path, stem: &str) -> Result<String> {
    // Every valid row has a SHA-256, two separator spaces, and at most CRLF.
    const LINE_OVERHEAD: usize = 64 + 2 + 2;
    let limit = LINE_OVERHEAD + "key.json".len() + PAYLOAD.iter().map(|suffix| {
        let folder = if REPORTS.contains(suffix) { "reports/" } else { "files/" };
        LINE_OVERHEAD + folder.len() + stem.len() + 1 + suffix.len()
    }).sum::<usize>();
    let mut listing = String::new();
    File::open(path).and_then(|file| file.take((limit + 1) as u64).read_to_string(&mut listing))
        .map_err(|e| format!("digests.txt: {e}"))?;
    if listing.len() > limit {
        return Err("digests.txt exceeds the schema size bound".into());
    }
    Ok(listing)
}

pub fn representable(folder: &str) -> bool { folder.chars().all(|c| (' '..='~').contains(&c) && c != '"') }

fn find(haystack: &[u8], needle: &[u8]) -> bool { !needle.is_empty() && haystack.windows(needle.len()).any(|window| window == needle) }

fn replace(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if !from.is_empty() && bytes[at..].starts_with(from) { out.extend_from_slice(to); at += from.len(); } else { out.push(bytes[at]); at += 1; }
    }
    out
}

fn escaped(folder: &str) -> String { folder.replace('\\', "\\\\") }

pub fn template(bytes: &[u8], folder: &str) -> Result<Vec<u8>> {
    if bytes.contains(&0) { return Err("a report holds a NUL byte".into()); }
    let template = replace(&replace(bytes, escaped(folder).as_bytes(), ESCAPED_TOKEN), folder.as_bytes(), RAW_TOKEN);
    if render(&template, folder) != bytes { return Err("a report does not round-trip through its folder template".into()); }
    Ok(template)
}

pub fn render(template: &[u8], folder: &str) -> Vec<u8> {
    replace(&replace(template, ESCAPED_TOKEN, escaped(folder).as_bytes()), RAW_TOKEN, folder.as_bytes())
}

fn run_tool(name: &str, args: &[String]) -> std::result::Result<String, String> {
    let tool = artifact::tool(name);
    let mut command = Command::new(&tool);
    command.args(args);
    for key in ["CCC_OVERRIDE_OPTIONS", "LINK", "_LINK_"] { command.env_remove(key); }
    let output = command.output().map_err(|e| format!("{}: {e}", tool.display()))?;
    if !output.status.success() { return Err(format!("{name} failed on the stored entry")); }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn has_call(listing: &str) -> bool { listing.lines().any(|line| line.split_whitespace().any(|part| matches!(part, "call" | "callq"))) }

fn headers(dll: &Path) -> std::result::Result<String, String> {
    timed("readobj re-check", || run_tool("llvm-readobj", &["--file-headers".into(), "--coff-exports".into(), "--coff-imports".into(), "--unwind".into(), dll.display().to_string()]))
}

pub struct Payload<'a> { pub descriptor: &'a [u8], pub image: &'a [u8], pub object: &'a [u8], pub metadata: &'a [u8] }

pub fn bind(request: &Request, stored: &Payload) -> std::result::Result<(), String> {
    match *request {
        Request::Internal { .. } => {
            if !find(stored.image, stored.descriptor) { return Err("the stored DLL does not hold the module descriptor".into()); }
            if !find(stored.object, stored.descriptor) { return Err("the stored object does not hold the module descriptor".into()); }
        }
        Request::Public { program, storage, backend, .. } => {
            let plan = public::lower_with_storage(program, storage)?;
            let layout = public::Layout::for_build(program, &plan, storage, backend)?;
            bind_public(&layout, stored)?;
        }
    }
    Ok(())
}

fn bind_public(layout: &public::Layout, stored: &Payload) -> Result<()> {
    for (what, bytes) in [("DLL", stored.image), ("object", stored.object)] {
        if !find(bytes, &layout.fingerprint.to_le_bytes()) { return Err(format!("the stored public {what} does not carry this module's layout fingerprint")); }
        if !find(bytes, &layout.state_bytes.to_le_bytes()) { return Err(format!("the stored public {what} does not carry this module's state size")); }
    }
    let metadata = String::from_utf8_lossy(stored.metadata);
    if !metadata.contains(&format!("\"public_state_bytes\":{},\n", layout.state_bytes)) || !metadata.contains(&format!("\"layout_fingerprint\":{},\n", layout.fingerprint)) {
        return Err("the stored metadata does not record this module's layout".into());
    }
    Ok(())
}

fn audit(prepared: &PreparedRequest, files: &Path, stem: &str, stored: &Payload, map: Option<&[u8]>) -> std::result::Result<(), String> {
    if let Some(native) = &prepared.native_tables {
        timed("bindings", || bind_public(&native.layout, stored))?;
        return timed("Native tables re-check", || audit_native_tables(native, stored, map.ok_or("missing Native table map")?));
    }
    let object = files.join(format!("{stem}.obj"));
    let dll = files.join(format!("{stem}.dll"));
    let request = &prepared.request;
    if let Request::Public { program, backend: Backend::Native, opt, events, storage, factory: Factory::Plain, .. } = *request {
        timed("Native code binding", || -> Result<()> {
            let plan = public::lower_with_storage(program, storage)?;
            let layout = public::Layout::for_build(program, &plan, storage, Backend::Native)?;
            bind_public(&layout, stored)?;
            let encoded = if events { crate::native_public::encode_with_events(&plan, &layout)? }
                else { crate::native_public::encode(&plan, &layout)? };
            if stored.object != encoded.object {
                return Err("the stored public Native object differs from the requested Program's exact encoding".into());
            }
            let stack = crate::public_image::verify_native_encoding(stored.image, &encoded, events)?;
            if !plan.delays.is_empty() &&
                stored.metadata != public::native_planar_ring_metadata(program, &plan, &layout, opt, events, stack).as_bytes() {
                return Err("the stored public Native planar ring metadata differs from the admitted payload".into());
            }
            Ok(())
        })?;
    } else {
        timed("bindings", || bind(request, stored))?;
    }
    let checked = audit_files(request, &object, &dll, stored.image);
    if fs::read(&dll).map_err(|e| e.to_string())? != stored.image || fs::read(&object).map_err(|e| e.to_string())? != stored.object {
        return Err("the stored files changed while they were checked".into());
    }
    checked
}

fn audit_native_tables(native: &NativeTablePreparation, stored: &Payload, map: &[u8]) -> Result<()> {
    let NativeTablePreparation { program, plan, layout, events, opt } = native;
    let map = std::str::from_utf8(map).map_err(|_| "the stored Native table map is not UTF-8")?;
    let stereo = plan.channels.is_some();
    let (admitted, encoded) = if stereo && *events {
        let admitted = crate::table_audit::audit_prepared_stereo_event_linked(plan, layout, stored.object, stored.image, map)?;
        (admitted, crate::native_public::encode_stereo_tables_with_events(plan, layout)?)
    } else if stereo {
        let admitted = crate::table_audit::audit_prepared_stereo_linked(plan, layout, stored.object, stored.image, map)?;
        (admitted, crate::native_public::encode_stereo_tables(plan, layout)?)
    } else if *events {
        let admitted = crate::table_audit::audit_public_event_linked(plan, layout, stored.object, stored.image, map)?;
        (admitted, crate::native_public::encode_tables_with_events(plan, layout)?)
    } else {
        let admitted = crate::table_audit::audit_public_linked(plan, layout, stored.object, stored.image, map)?;
        (admitted, crate::native_public::encode_tables(plan, layout)?)
    };
    // The linked reader joins every instruction to the object. This also binds
    // the object's lifecycle functions and ordinary preflight to the request.
    if stored.object != encoded.object { return Err("the stored Native table object differs from the requested Program's exact encoding".into()); }
    let metadata = if stereo {
        public::native_stereo_table_metadata(program, plan, layout, *opt, &admitted, stored.object, stored.image)
    } else { public::native_table_metadata(layout, *opt, &admitted, stored.object, stored.image) };
    if stored.metadata != metadata.as_bytes() {
        return Err("the stored Native table metadata differs from the admitted payload".into());
    }
    Ok(())
}

fn audit_files(request: &Request, object: &Path, dll: &Path, image: &[u8]) -> std::result::Result<(), String> {
    let (object, dll) = (object.to_path_buf(), dll.to_path_buf());
    match *request {
        Request::Internal { plan, backend, delays: _, opt: _, options: _, divisions: _, factory } => {
            let multichannel = plan.channels.is_some();
            let listing = timed("objdump re-check", || run_tool("llvm-objdump", &artifact::internal_kernel_listing(plan, backend, &object)))?;
            if multichannel && !listing.contains("<mq_process_channels_v1>:") { return Err("the stored object lacks the multichannel kernel".into()); }
            if has_call(&listing) { return Err("the stored kernel contains an unsupported call".into()); }
            if matches!(backend, Backend::LlvmLanes(options) if options.guarded_avx2) {
                crate::llvm_lanes::verify_internal_dispatch(plan, &listing)?;
                crate::llvm_lanes::verify_guarded_image(plan,
                    &fs::read(&object).map_err(|error| error.to_string())?, image)?;
            }
            if headers(&dll)?.contains("Import {") { return Err("the stored DLL imports runtime functions".into()); }
            if factory == Factory::Tables && !plan.tables.is_empty() { timed("tables re-check", || artifact::audit_llvm_tables(plan, &object, &dll))?; }
        }
        Request::Public { program, backend, events, factory, opt: _, storage, options: _ } => {
            let plan = public::lower_with_storage(program, storage)?;
            let channels = plan.channels.is_some();
            timed("public image check", || -> std::result::Result<(), String> {
                if channels && events { crate::public_image::verify_channels_with_events(image)?; }
                else if channels { crate::public_image::verify_channels(image)?; }
                else if events { crate::public_image::verify_with_events(image)?; }
                else { crate::public_image::verify(image)?; }
                Ok(())
            })?;
            let listing = timed("objdump re-check", || run_tool("llvm-objdump", &["-d".into(), "--x86-asm-syntax=intel".into(), object.display().to_string()]))?;
            if matches!(backend, Backend::LlvmLanes(_)) && listing.lines().any(crate::llvm_lanes::vex) { return Err("the stored public lanes module holds a VEX instruction".into()); }
            if matches!(backend, Backend::LlvmLanes(options) if options.pack_outputs)
                && !listing.lines().any(crate::llvm_lanes::packed_arithmetic)
            {
                return Err("the stored public module lacks packed output arithmetic".into());
            }
            if has_call(&listing) { return Err("the stored public module contains a helper call or stack probe".into()); }
            if headers(&dll)?.contains("Import {") { return Err("the stored public DLL imports a runtime function".into()); }
            if factory == Factory::Tables && !program.tables.is_empty() { timed("tables re-check", || artifact::audit_llvm_tables(&plan, &object, &dll))?; }
        }
    }
    Ok(())
}

pub fn dispatch(request: &Request, directory: &Path) -> Result<(PathBuf, PathBuf)> {
    request.check_special_route()?;
    let lanes_only = |options: llvm::Options, divisions: llvm::IntervalDivisions| -> Result<()> {
        if options != llvm::Options::default() || divisions != llvm::IntervalDivisions::Legacy {
            return Err("llvm options and interval divisions require the internal llvm backend; no fallback".into());
        }
        Ok(())
    };
    match *request {
        Request::Internal { plan, delays: _, backend, opt, options, divisions, factory } => {
            let built = match (factory, backend) {
                (Factory::Plain, Backend::LlvmLanes(_)) => { lanes_only(options, divisions)?; artifact::build(plan, backend, directory, opt)? }
                (Factory::Plain, _) => artifact::build_with_interval_divisions(plan, backend, directory, opt, options, divisions)?,
                (Factory::Tables, Backend::Llvm) => artifact::build_llvm_tables(plan, directory, opt, options, divisions)?,
                (Factory::Tables, Backend::LlvmLanes(lane_options)) => { lanes_only(options, divisions)?; artifact::build_lanes_tables(plan, lane_options, directory, opt)? }
                (Factory::Tables, Backend::NativeAllocated) => artifact::build_allocated_table_cache_output(plan, directory)?,
                (Factory::Tables, Backend::Native) => artifact::build_scratch_table_cache_output(plan, directory)?,
                (Factory::NativeRings, Backend::Native) => artifact::build_native_ring(plan, directory)?,
                (Factory::NativeRings, _) => unreachable!("validated internal Native factory"),
                (Factory::NativeTables, _) => unreachable!("validated public-only factory"),
            };
            Ok((built.dll, built.object))
        }
        Request::Public { program, backend, opt, events, storage, options, factory } => {
            let built = match (factory, backend) {
                (Factory::Plain, Backend::LlvmLanes(lane_options)) => {
                    if storage != Storage::Ssa { return Err("public llvm-lanes requires --public-storage ssa; no backend fallback".into()); }
                    crate::llvm_lanes::build_public(program, lane_options, directory, opt, events, options)?
                }
                (Factory::Plain, _) => public::build_with_llvm_options(program, backend, directory, opt, events, storage, options)?,
                (Factory::Tables, _) if storage != Storage::Ssa => return Err(public::PUBLIC_TABLES_NEED_SSA.into()),
                (Factory::Tables, Backend::LlvmLanes(lane_options)) => crate::llvm_lanes::build_public_tables(program, lane_options, directory, opt, events, options)?,
                (Factory::Tables, _) => public::build_tables(program, backend, directory, opt, events, options)?,
                (Factory::NativeTables, _) if events => public::build_native_tables_with_events(program, directory, opt)?,
                (Factory::NativeTables, _) => public::build_native_tables(program, directory, opt)?,
                (Factory::NativeRings, _) => unreachable!("validated internal-only factory"),
            };
            Ok((built.dll, built.object))
        }
    }
}

struct Temporary { dir: PathBuf, lock_path: PathBuf, lock: Option<File> }

impl Drop for Temporary {
    fn drop(&mut self) {
        if self.dir.exists() { let _ = fs::remove_dir_all(&self.dir); }
        self.lock.take();
        let _ = fs::remove_file(&self.lock_path);
    }
}

impl Cache {
    pub fn open(root: &Path, identity: Identity) -> Result<Self> { Self::with_hooks(root, identity, Hooks::default()) }

    pub fn with_hooks(root: &Path, identity: Identity, hooks: Hooks) -> Result<Self> {
        fs::create_dir_all(root).map_err(|e| format!("cache: cannot create {}: {e}", root.display()))?;
        plain_directory(root)?;
        let root = fs::canonicalize(root).map_err(|e| format!("cache: {}: {e}", root.display()))?;
        Ok(Self { root, identity, hooks, live: None })
    }

    pub fn current(root: &Path) -> Result<Self> {
        fs::create_dir_all(root).map_err(|e| format!("cache: cannot create {}: {e}", root.display()))?;
        plain_directory(root)?;
        let canonical = fs::canonicalize(root).map_err(|e| format!("cache: {}: {e}", root.display()))?;
        let live = LiveToolInputs::capture()?;
        let memo_off = std::env::var_os(MEMO_SWITCH).is_some_and(|value| value.eq_ignore_ascii_case("off"));
        let running_compiler = compiler_sha256(&current_executable()?)?;
        let identity = Identity::assemble_observed(&running_compiler, (!memo_off).then_some(canonical.as_path()),
            &live.sources, Some(&live.files))?;
        if LiveToolInputs::capture()? != live {
            return Err("cache: tool inputs changed during identity capture".into());
        }
        let mut cache = Self::open(&canonical, identity)?;
        cache.live = Some(live);
        Ok(cache)
    }

    pub fn root(&self) -> &Path { &self.root }

    pub fn identity(&self) -> &Identity { &self.identity }

    pub fn key(&self, request: &Request) -> Result<Key> {
        if self.tool_inputs_changed() { return Err(format!("cache: {TOOL_INPUTS_CHANGED}")); }
        Key::new(request, &self.identity)
    }

    pub fn entry(&self, key: &Key) -> PathBuf { self.root.join(key.hash()) }

    pub fn build(&self, request: &Request, out: &Path) -> Result<Outcome> {
        let outcome = self.attempt(request, out);
        print_phases();
        outcome
    }

    fn tool_inputs_changed(&self) -> bool {
        self.live.as_ref().is_some_and(|expected|
            !LiveToolInputs::capture().is_ok_and(|observed| observed == *expected))
    }

    fn attempt(&self, request: &Request, out: &Path) -> Result<Outcome> {
        request.check_special_route()?;
        fs::create_dir_all(out).map_err(|e| e.to_string())?;
        let directory = fs::canonicalize(out).map_err(|e| e.to_string())?;
        if self.tool_inputs_changed() {
            return self.bypass(request, &directory, TOOL_INPUTS_CHANGED.into());
        }
        let folder = directory.display().to_string();
        let (key, prepared) = match timed("key", || {
            let prepared = PreparedRequest::new(*request)?;
            let key = Key::with_preparation(&prepared.request, &self.identity, prepared.native_tables.as_ref())?;
            Ok::<_, String>((key, prepared))
        }) {
            Ok(admission) => admission,
            Err(error) => return self.bypass(request, &directory, format!("the key cannot be computed: {error}")),
        };
        if self.identity.tool_configs.to_ascii_lowercase().contains(".cfg=") {
            return self.bypass(request, &directory, "a clang configuration file is in a tool folder, and what it includes cannot be keyed".into());
        }
        if !representable(&folder) {
            return self.bypass(request, &directory, "the output folder has a character the report rewrite does not cover".into());
        }
        timed("clean abandoned", || self.clean_abandoned());
        let text = key.json();
        let entry = self.root.join(sha256(text.as_bytes()));
        let mut quarantined = None;
        let reason = match plain_directory(&entry) {
            Ok(false) => "no entry".to_string(),
            Ok(true) => {
                let checked = timed("lookup", || self.validate(&entry, &key, &text, &prepared));
                if self.tool_inputs_changed() {
                    return self.bypass(request, &directory, TOOL_INPUTS_CHANGED.into());
                }
                match checked {
                    Ok(files) => return timed("serve", || self.serve(files, key, entry, directory)),
                    Err(reason) => { quarantined = self.quarantine(&entry); reason }
                }
            }
            Err(reason) => { quarantined = self.quarantine(&entry); reason }
        };
        let (dll, object) = timed("build", || dispatch(request, &directory))?;
        let stored = match timed("store", || self.store(&key, &text, &entry, &directory, &prepared)) { Ok(stored) => stored, Err(error) => format!("not stored: {error}") };
        Ok(Outcome { status: Status::Miss(reason), stored, key: Some(key), entry: Some(entry), quarantined, directory, dll, object,
            reports: "reports written by this build".into(), tools: self.identity.tool_source.clone() })
    }

    fn bypass(&self, request: &Request, directory: &Path, reason: String) -> Result<Outcome> {
        let (dll, object) = timed("build", || dispatch(request, directory))?;
        Ok(Outcome { status: Status::Bypassed(reason), stored: "not stored".into(), key: None, entry: None, quarantined: None,
            directory: directory.to_path_buf(), dll, object, reports: "reports written by this build".into(), tools: self.identity.tool_source.clone() })
    }

    fn quarantine(&self, entry: &Path) -> Option<PathBuf> {
        let folder = self.root.join(".quarantine");
        fs::create_dir_all(&folder).ok()?;
        let name = entry.file_name()?.to_string_lossy().to_string();
        let target = folder.join(format!("{name}-{}", unique()));
        fs::rename(entry, &target).ok().map(|_| target)
    }

    pub fn clean_abandoned(&self) -> Vec<PathBuf> {
        let mut removed = Vec::new();
        let Ok(entries) = fs::read_dir(&self.root) else { return removed };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(".tmp-") || name.ends_with(".lock") { continue; }
            let lock = self.root.join(format!("{name}.lock"));
            let dead = match fs::remove_file(&lock) { Ok(()) => true, Err(e) => e.kind() == std::io::ErrorKind::NotFound };
            if dead && fs::remove_dir_all(entry.path()).is_ok() { removed.push(entry.path()); }
        }
        removed
    }

    fn temporary(&self) -> Result<Temporary> {
        let id = unique();
        let lock_path = self.root.join(format!(".tmp-{id}.lock"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(windows)]
        { use std::os::windows::fs::OpenOptionsExt; options.share_mode(0); }
        let lock = options.open(&lock_path).map_err(|e| format!("cache: cannot create {}: {e}", lock_path.display()))?;
        let dir = self.root.join(format!(".tmp-{id}"));
        let temporary = Temporary { dir: dir.clone(), lock_path, lock: Some(lock) };
        fs::create_dir(&dir).map_err(|e| format!("cache: cannot create {}: {e}", dir.display()))?;
        Ok(temporary)
    }

    fn collect(&self, directory: &Path, stem: &str, request: &Request) -> Result<Vec<Stored>> {
        let folder = directory.display().to_string();
        let prefix = format!("{stem}.");
        let mut found = Vec::new();
        for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
            let name = entry.map_err(|e| e.to_string())?.file_name().to_string_lossy().to_string();
            let Some(suffix) = name.strip_prefix(&prefix) else { continue };
            if NOT_PAYLOAD.contains(&suffix) { continue; }
            if !PAYLOAD.contains(&suffix) { return Err(format!("the output folder holds {name}, which the cache does not know")); }
            let path = directory.join(&name);
            plain_file(&path)?;
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            if REPORTS.contains(&suffix) {
                found.push(Stored { bytes: template(&bytes, &folder)?, name, template: true });
            } else {
                if find(&bytes, folder.as_bytes()) || find(&bytes, escaped(&folder).as_bytes()) { return Err(format!("{name} names the output folder")); }
                found.push(Stored { name, bytes, template: false });
            }
        }
        let expected = expected_payload(request);
        for suffix in &expected { if !found.iter().any(|stored| stored.name == format!("{prefix}{suffix}")) { return Err(format!("the build left no {prefix}{suffix}")); } }
        for stored in &found {
            if !expected.iter().any(|suffix| stored.name == format!("{prefix}{suffix}")) { return Err(format!("the build left {}, which this route does not produce", stored.name)); }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    fn store(&self, key: &Key, text: &str, entry: &Path, directory: &Path, prepared: &PreparedRequest) -> Result<String> {
        if self.tool_inputs_changed() { return Err(TOOL_INPUTS_CHANGED.into()); }
        let files = self.collect(directory, &key.stem, &prepared.request)?;
        let temporary = self.temporary()?;
        let dir = temporary.dir.clone();
        fs::create_dir(dir.join("files")).map_err(|e| e.to_string())?;
        fs::create_dir(dir.join("reports")).map_err(|e| e.to_string())?;
        let mut digests = vec![format!("{}  key.json", sha256(text.as_bytes()))];
        fs::write(dir.join("key.json"), text).map_err(|e| e.to_string())?;
        for stored in &files {
            let relative = format!("{}/{}", if stored.template { "reports" } else { "files" }, stored.name);
            fs::write(dir.join(&relative), &stored.bytes).map_err(|e| e.to_string())?;
            digests.push(format!("{}  {relative}", sha256(&stored.bytes)));
        }
        fs::write(dir.join("digests.txt"), digests.join("\n") + "\n").map_err(|e| e.to_string())?;
        self.validate(&dir, key, text, prepared).map_err(|reason| format!("the new entry fails its own check: {reason}"))?;
        if let Some(hook) = &self.hooks.before_rename { hook(&dir); }
        if self.tool_inputs_changed() { return Err(TOOL_INPUTS_CHANGED.into()); }
        match fs::rename(&dir, entry) {
            Ok(()) => Ok(format!("stored {}", entry.display())),
            Err(error) => {
                if plain_directory(entry) == Ok(true) { Ok("another writer's entry kept".into()) }
                else { Err(format!("cannot place the entry: {error}")) }
            }
        }
    }

    fn validate(&self, entry: &Path, key: &Key, text: &str, prepared: &PreparedRequest) -> std::result::Result<Vec<Stored>, String> {
        if !plain_directory(entry)? { return Err("the entry vanished".into()); }
        let mut present: Vec<String> = Vec::new();
        for item in fs::read_dir(entry).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let name = item.file_name().to_string_lossy().to_string();
            match name.as_str() {
                "key.json" | "digests.txt" => { plain_file(&item.path())?; if name == "key.json" { present.push(name); } }
                "files" | "reports" => {
                    if !plain_directory(&item.path())? { return Err(format!("{name} vanished")); }
                    for inner in fs::read_dir(item.path()).map_err(|e| e.to_string())? {
                        let inner = inner.map_err(|e| e.to_string())?;
                        plain_file(&inner.path())?;
                        present.push(format!("{name}/{}", inner.file_name().to_string_lossy()));
                    }
                }
                _ => return Err(format!("the entry holds an unexpected item {name}")),
            }
        }
        let listing = read_digest_listing(&entry.join("digests.txt"), &key.stem)?;
        let mut listed: Vec<(String, String)> = Vec::new();
        for line in listing.lines() {
            let (digest, relative) = line.split_once("  ").ok_or("digests.txt has a malformed line")?;
            if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) { return Err("digests.txt has a malformed digest".into()); }
            if listed.iter().any(|(_, seen)| seen == relative) { return Err(format!("digests.txt lists {relative} twice")); }
            listed.push((digest.to_string(), relative.to_string()));
        }
        for name in &present { if !listed.iter().any(|(_, relative)| relative == name) { return Err(format!("{name} is not in the digest list")); } }
        for (_, relative) in &listed { if !present.contains(relative) { return Err(format!("{relative} is missing")); } }
        let mut files = Vec::new();
        for (digest, relative) in &listed {
            let bytes = fs::read(entry.join(relative)).map_err(|e| format!("{relative}: {e}"))?;
            if timed("digests", || sha256(&bytes)) != *digest { return Err(format!("the digest of {relative} differs")); }
            if relative == "key.json" {
                validate_key_record(key, text, &bytes)?;
                continue;
            }
            let (folder, name) = relative.split_once('/').ok_or("digests.txt has a malformed path")?;
            let suffix = name.strip_prefix(&format!("{}.", key.stem)).ok_or_else(|| format!("{name} belongs to another output stem"))?;
            if !PAYLOAD.contains(&suffix) { return Err(format!("{name} is not a payload file")); }
            if (folder == "reports") != REPORTS.contains(&suffix) { return Err(format!("{name} is stored in the wrong folder")); }
            files.push(Stored { name: name.to_string(), bytes, template: folder == "reports" });
        }
        if !listed.iter().any(|(_, relative)| relative == "key.json") { return Err("key.json is missing".into()); }
        let expected = expected_payload(&prepared.request);
        for suffix in &expected { if !files.iter().any(|stored| stored.name == format!("{}.{suffix}", key.stem)) { return Err(format!("{}.{suffix} is missing", key.stem)); } }
        for stored in &files {
            if !expected.iter().any(|suffix| stored.name == format!("{}.{suffix}", key.stem)) { return Err(format!("{} is not a file this route produces", stored.name)); }
        }
        let named = |suffix: &str| files.iter().find(|stored| stored.name == format!("{}.{suffix}", key.stem)).map(|stored| stored.bytes.as_slice());
        let descriptor = named("descriptor.bin").unwrap_or_default();
        if hex(descriptor) != key.descriptor { return Err("the stored descriptor is not the key's".into()); }
        if sha256(named("plan").unwrap_or_default()) != key.plan { return Err("the stored plan is not the key's".into()); }
        if key.program != "none" && !key.program.starts_with(&format!("dump={} ", sha256(named("program.txt").unwrap_or_default()))) {
            return Err("the stored program is not the key's".into());
        }
        let metadata = String::from_utf8_lossy(named("metadata.json").unwrap_or_default());
        let recorded = |name: &str, value: &str| metadata.contains(&format!("\"{name}\": {value},\n")) || metadata.contains(&format!("\"{name}\":{value},\n"));
        // These Native factories do not invoke the LLVM optimizer.
        let metadata_opt = if prepared.request.allocated_tables().is_some() || prepared.request.scratch_tables().is_some()
            || prepared.request.native_ring().is_some()
        {
            3
        } else { key.llvm_opt };
        if !recorded("backend", &quote(&key.backend)) || !recorded("llvm_opt", &metadata_opt.to_string()) {
            return Err("the stored metadata is not the key's".into());
        }
        for feature in key.features.split(',') {
            if !self.identity.running_features.iter().any(|running| running == feature) { return Err(format!("the running CPU lacks {feature}")); }
        }
        let payload = Payload { descriptor, image: named("dll").unwrap_or_default(), object: named("obj").unwrap_or_default(),
            metadata: named("metadata.json").unwrap_or_default() };
        if let Some(plan) = prepared.request.allocated_tables() {
            timed("allocated Native tables re-check", || artifact::readmit_allocated_table(
                plan, payload.object, payload.image, named("map").ok_or("missing allocated Native table map")?,
                named("table-audit.json").ok_or("missing allocated Native table proof")?, payload.metadata,
                [named("allocation.txt").ok_or("missing allocated Native table text report")?,
                 named("allocation.json").ok_or("missing allocated Native table JSON report")?],
            ))?;
        } else if let Some(plan) = prepared.request.scratch_tables() {
            timed("Native scratch tables re-check", || artifact::readmit_scratch_table(
                plan, payload.object, payload.image, named("map").ok_or("missing Native scratch table map")?,
                named("table-audit.json").ok_or("missing Native scratch table proof")?, payload.metadata,
            ))?;
        } else if let Some(plan) = prepared.request.native_ring() {
            timed("Native ring re-check", || artifact::readmit_native_ring(plan, payload.object, payload.image, payload.metadata))?;
        } else if let Some((plan, backend, opt)) = prepared.request.native_planar() {
            timed("Native planar re-check", || {
                let reports = if backend == Backend::NativeAllocated {
                    Some([named("allocation.txt").ok_or("missing allocated Native planar text report")?,
                          named("allocation.json").ok_or("missing allocated Native planar JSON report")?])
                } else { None };
                artifact::readmit_native_planar(plan, backend, opt, payload.object, payload.image, payload.metadata, reports)
            })?;
        } else if let Some((plan, backend, opt)) = prepared.request.native_exact_scalar() {
            timed("Native scalar numeric re-check", || {
                if backend == Backend::NativeAllocated {
                    artifact::readmit_allocated_numeric(plan, opt, payload.object, payload.image, payload.metadata, [
                        named("allocation.txt").ok_or("missing allocated Native numeric text report")?,
                        named("allocation.json").ok_or("missing allocated Native numeric JSON report")?,
                    ])
                } else {
                    artifact::readmit_native_numeric(plan, opt, payload.object, payload.image, payload.metadata)
                }
            })?;
        } else {
            audit(prepared, &entry.join("files"), &key.stem, &payload, named("map"))?;
            return Ok(files);
        }
        let text_sidecar = named("bin").ok_or("missing Native text sidecar")?;
        crate::table_audit::verify_native_text_sidecar(payload.object, text_sidecar)?;
        Ok(files)
    }

    fn serve(&self, files: Vec<Stored>, key: Key, entry: PathBuf, directory: PathBuf) -> Result<Outcome> {
        let folder = directory.display().to_string();
        let written: Vec<(String, Vec<u8>)> = files.into_iter()
            .map(|stored| { let bytes = if stored.template { render(&stored.bytes, &folder) } else { stored.bytes }; (stored.name, bytes) }).collect();
        let output = timed("output begin", || crate::output::Output::begin(&directory, &key.stem))?;
        let result = timed("output write", || written.iter().try_for_each(|(name, bytes)| fs::write(directory.join(name), bytes).map_err(|e| format!("{name}: {e}"))));
        timed("output finish", || output.finish(result))?;
        timed("output read-back", || -> Result<()> {
            for (name, bytes) in &written {
                if fs::read(directory.join(name)).map_err(|e| e.to_string())? != *bytes { return Err(format!("cache: served {name} changed after it was written")); }
            }
            Ok(())
        })?;
        let stem = key.stem.clone();
        Ok(Outcome { status: Status::Hit, stored: "served from the entry".into(), key: Some(key), entry: Some(entry), quarantined: None,
            dll: directory.join(format!("{stem}.dll")), object: directory.join(format!("{stem}.obj")), directory,
            reports: format!("path-bearing reports ({}) rewritten from the stored build's folder to this one", REPORTS.join(", ")),
            tools: self.identity.tool_source.clone() })
    }
}

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c224_cache_key_timing.rs"]
mod key_timing;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c226_native_cache_timing.rs"]
mod native_cache_timing;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c307_cache_constructor_timing.rs"]
mod constructor_observation_timing;
