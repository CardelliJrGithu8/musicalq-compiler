pub mod artifact;
pub mod cache;
pub mod completion;
pub mod completion_queries;
mod completion_query_native;
pub mod completion_query_audit;
mod completion_query_object;
pub mod table_audit;
pub mod compact;
pub mod diagnostics;
pub mod decisions;
pub mod guards;
pub mod host;
pub mod invariants;
pub mod lanes;
pub mod llvm;
pub mod llvm_lanes;
pub mod module;
pub mod native;
pub mod numerics;
pub mod native_public;
pub mod plan;
pub mod processing;
pub mod public;
pub mod public_handoff;
mod public_image;
mod public_object;
mod llvm_table_object;
pub mod llvm_table_audit;
mod output;
mod public_events;
pub mod reference;
mod report_source;
pub mod specialize;
pub mod wav;
mod voice;

// CL09 (Claude, 2026-11-11): the language's `main`, from the pin `55551872c837bba9b8aef4390ea86ed459f607aa`.
// CL18 (Claude, 2026-11-14): a snapshot commit in Claude's own repository (`Claude Projects\MusicalQCompiler\
// Language pin.git`): the language's `main` `5d5136472f778c7fdaa08b3036e5271d36e66242` plus the language session's
// uncommitted D029 to D036, exactly as they stood in the language checkout on 2026-11-14. When those are committed
// in the language's own repository, this pin moves to that commit.
// CL20 (Claude, 2026-11-15): a second snapshot in the same repository, branch `snapshot-2026-11-15`: the same
// `main` with the language session's package `musicalqlang-d029-d040.patch` applied (D029 to D040 and four fixes
// to the realtime and table audits and the module loader). Its files equal the language session's tested tree.
pub const LANGUAGE_REVISION: &str = "92a9a07c04f36af034839e90415157a72ad70714";
pub type Result<T> = std::result::Result<T, String>;

pub fn compile(source: &str, entry: Option<&str>) -> Result<plan::Plan> {
    let program = musicalqlang::compile(source, entry).map_err(|e| e.diagnostic("source", source))?;
    plan::Plan::lower(&program)
}

pub fn compile_diagnostic(source: &str, entry: Option<&str>, source_path: &str)
    -> std::result::Result<plan::Plan, diagnostics::Diagnostic>
{
    let program = musicalqlang::compile(source, entry)
        .map_err(|error| diagnostics::Diagnostic::frontend(error, source_path))?;
    plan::Plan::lower_diagnostic(&program, source_path)
}

/// The frontend's refusal for a source that imports other modules when no provider was given.
const IMPORTS_NEED_PROVIDER: &str = "imports require an explicit source provider";

/// Compile a source file to the frontend Program, resolving its imports from the file system.
///
/// A source without imports, with no explicit `source_root`, takes exactly the path `compile` takes, so its
/// Program, spans and every artifact derived from them are unchanged. A source with imports is loaded through the
/// frontend's own `FilesystemProvider` and `load_module`, rooted at `source_root` or, when that is absent, at the
/// directory holding `source_path` - the rule the language's own CLI uses. Imports never reach outside the root.
/// `source` is the text of `source_path` already read by the caller; the module path re-reads it from disk.
pub fn compile_program_file(source: &str, entry: Option<&str>, source_path: &std::path::Path,
    source_root: Option<&std::path::Path>) -> Result<musicalqlang::ir::Program>
{
    match load_program_file(source, entry, source_path, source_root) {
        Ok(file) => Ok(file.into_program()),
        Err(ProgramFileError::Standalone(error)) => Err(error.diagnostic("source", source)),
        Err(ProgramFileError::Rooted(error)) => Err(error.message),
    }
}

enum ProgramFile {
    Standalone(musicalqlang::ir::Program),
    Rooted(musicalqlang::source_modules::ModuleCompilation),
}

impl ProgramFile {
    fn into_program(self) -> musicalqlang::ir::Program {
        match self {
            Self::Standalone(program) => program,
            Self::Rooted(module) => module.program,
        }
    }

    fn lower_diagnostic(&self, source_path: &std::path::Path, source_root: Option<&std::path::Path>,
        delays: plan::DelayPolicy) -> std::result::Result<plan::Plan, diagnostics::Diagnostic>
    {
        self.with_diagnostic(source_path, source_root, |program, label|
            plan::Plan::lower_diagnostic_with_delays(program, label, delays))
    }

    fn with_diagnostic<T>(&self, source_path: &std::path::Path, source_root: Option<&std::path::Path>,
        operation: impl FnOnce(&musicalqlang::ir::Program, &str) -> std::result::Result<T, diagnostics::Diagnostic>)
        -> std::result::Result<T, diagnostics::Diagnostic>
    {
        let label = source_path.to_string_lossy();
        match self {
            Self::Standalone(program) => operation(program, &label),
            Self::Rooted(module) => operation(&module.program, &label)
                .map_err(|mut diagnostic| {
                    let root = module_root(source_path, source_root);
                    diagnostic.remap_module_locations(&module.source_map, &module.dependencies.root_id, root);
                    diagnostic
                }),
        }
    }
}

enum ProgramFileError {
    Standalone(musicalqlang::Error),
    Rooted(ModuleFileError),
}

fn load_program_file(source: &str, entry: Option<&str>, source_path: &std::path::Path,
    source_root: Option<&std::path::Path>) -> std::result::Result<ProgramFile, ProgramFileError>
{
    if source_root.is_none() {
        match musicalqlang::compile(source, entry) {
            Ok(program) => return Ok(ProgramFile::Standalone(program)),
            Err(error) if !error.message.contains(IMPORTS_NEED_PROVIDER) =>
                return Err(ProgramFileError::Standalone(error)),
            Err(_) => {}
        }
    }
    compile_modules(entry, source_path, module_root(source_path, source_root))
        .map(ProgramFile::Rooted)
        .map_err(ProgramFileError::Rooted)
}

impl ProgramFileError {
    fn diagnostic(self, source_path: &std::path::Path, source_root: Option<&std::path::Path>)
        -> diagnostics::Diagnostic
    {
        let label = source_path.to_string_lossy();
        match self {
            Self::Standalone(error) => diagnostics::Diagnostic::frontend(error, &label),
            Self::Rooted(error) => error.diagnostic(module_root(source_path, source_root), &label),
        }
    }
}

fn module_root<'a>(
    source_path: &'a std::path::Path,
    source_root: Option<&'a std::path::Path>,
) -> &'a std::path::Path {
    source_root.unwrap_or_else(|| {
        source_path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."))
    })
}

fn compile_modules(entry: Option<&str>, source_path: &std::path::Path, root: &std::path::Path)
    -> std::result::Result<musicalqlang::source_modules::ModuleCompilation, ModuleFileError>
{
    use musicalqlang::source_modules::{load_module, FilesystemProvider};
    let provider = FilesystemProvider::new(root)
        .map_err(|error| ModuleFileError::unlocated(error.to_string()))?;
    let request = provider.entry_request(source_path)
        .map_err(|error| ModuleFileError::unlocated(error.to_string()))?;
    #[cfg(target_arch = "x86_64")]
    let _fp = reference::ModeGuard::enter_frontend();
    let bundle = load_module(&provider, &request)
        .map_err(|error| ModuleFileError::frontend(error, &request))?;
    bundle.compile(entry).map_err(|error| ModuleFileError::frontend(error, &request))
}

struct ModuleFileError {
    message: String,
    primary: Option<ModulePrimary>,
}

struct ModulePrimary {
    imported_module: Option<String>,
    span: musicalqlang::Span,
}

impl ModuleFileError {
    fn unlocated(message: String) -> Self {
        Self { message, primary: None }
    }

    fn frontend(error: musicalqlang::source_modules::SourceError, root_id: &str) -> Self {
        let message = error.diagnostic();
        let primary = error.primary.map(|location| ModulePrimary {
            imported_module: (location.module_id != root_id).then_some(location.module_id),
            span: location.raw_span,
        });
        Self { message, primary }
    }

    fn diagnostic(self, root: &std::path::Path, entry: &str) -> diagnostics::Diagnostic {
        let source_path = self.primary.as_ref().and_then(|location| location.imported_module.as_deref())
            .map_or_else(|| entry.to_owned(), |module| root.join(module).to_string_lossy().into_owned());
        diagnostics::Diagnostic {
            code: "MQC-F0002",
            severity: "error",
            phase: "frontend",
            source_path,
            message: self.message,
            primary: self.primary.map(|location| location.span),
            related: Vec::new(),
        }
    }
}

/// `compile_program_file` followed by Plan lowering under `delays`: the file form of `compile`, which lowers
/// under `DelayPolicy::Fixed`.
pub fn compile_file(source: &str, entry: Option<&str>, source_path: &std::path::Path,
    source_root: Option<&std::path::Path>, delays: plan::DelayPolicy) -> Result<plan::Plan>
{
    plan::Plan::lower_with_delays(&compile_program_file(source, entry, source_path, source_root)?, delays)
}

/// The typed file form of frontend compilation, with source locations on failure.
pub fn compile_program_diagnostic_file(
    source: &str, entry: Option<&str>, source_path: &std::path::Path, source_root: Option<&std::path::Path>,
) -> std::result::Result<musicalqlang::ir::Program, diagnostics::Diagnostic> {
    Ok(load_program_file(source, entry, source_path, source_root)
        .map_err(|error| error.diagnostic(source_path, source_root))?.into_program())
}

/// The file form of `compile_diagnostic`. A rooted source failure retains
/// the frontend's rendered module context and its raw location when available.
pub fn compile_diagnostic_file(source: &str, entry: Option<&str>, source_path: &std::path::Path,
    source_root: Option<&std::path::Path>, delays: plan::DelayPolicy) -> std::result::Result<plan::Plan, diagnostics::Diagnostic>
{
    load_program_file(source, entry, source_path, source_root)
        .map_err(|error| error.diagnostic(source_path, source_root))?
        .lower_diagnostic(source_path, source_root, delays)
}

mod completion_body;
mod completion_body_audit;

/// Emit an ordinary Legacy Native public wrapper for a certified completion Program.
///
/// Accepts input-free, table-free Programs with a completion declaration under
/// the Legacy layout policy. Returns x86-64 Windows COFF object bytes, instruction
/// bytes and assembly without writing files, linking or loading. General builders
/// and the CLI retain their existing admission rules.
pub fn emit_native_completion_legacy(
    program: &musicalqlang::ir::Program,
) -> Result<native_public::PublicEncoding> {
    if program.completion.is_none() {
        return Err("Native completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    native_public::encode_completion_legacy(&plan, &layout)
}

/// Emit a Legacy Native public wrapper with events for a certified completion Program.
///
/// Accepts input-free, table-free Programs with a completion declaration under
/// the Legacy layout policy. Returns x86-64 Windows COFF object bytes, instruction
/// bytes and assembly without writing files, linking or loading. General builders
/// and the CLI retain their existing admission rules.
pub fn emit_native_completion_legacy_events(
    program: &musicalqlang::ir::Program,
) -> Result<native_public::PublicEncoding> {
    if program.completion.is_none() {
        return Err("Native completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    native_public::encode_completion_legacy_events(&plan, &layout)
}

/// Emit a table-free mono effect with a certified completion report using the
/// Legacy Native public ABI. The caller selects ordinary or direct-event entry
/// points. Returns object bytes for separate machine and linked-image admission.
pub fn emit_native_completion_legacy_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    if program.completion.is_none() {
        return Err("Native completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    native_public::encode_completion_legacy_effect(&plan, &layout, events)
}

/// Emit a Native Legacy completion COFF for a mono effect with immutable
/// tables. Linked images require the matching completion-table admission.
pub fn emit_native_completion_legacy_table_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    if program.completion.is_none() {
        return Err("Native completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    native_public::encode_completion_table_effect(&plan, &layout, events)
}

/// Emit the Native Legacy completion COFF for an input-free mono Program with immutable tables.
pub fn emit_native_completion_legacy_table_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    native_public::encode_completion_table_generator(&plan, &layout, events)
}

/// Emit an explicit Legacy Native completion effect with bounded fixed-delay
/// state slots. The exact COFF and linked image require separate admission.
pub fn emit_native_completion_legacy_fixed_delay_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_fixed_delay_completion(program)?;
    native_public::encode_completion_legacy_effect(&plan, &layout, events)
}

pub fn emit_llvm_completion_legacy(
    program: &musicalqlang::ir::Program,
) -> Result<String> {
    if program.completion.is_none() {
        return Err("LLVM completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    public::emit_completion_legacy(&plan, &layout)
}

pub fn emit_llvm_completion_legacy_events(
    program: &musicalqlang::ir::Program,
) -> Result<String> {
    if program.completion.is_none() {
        return Err("LLVM completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    let ordinary = public::emit_completion_legacy(&plan, &layout)?;
    public_events::emit_completion(&plan, &layout, ordinary, completion_body::Profile::Generator)
}

/// Emit LLVM IR for a table-free mono effect with a certified Legacy completion
/// report. The caller selects ordinary or direct-event entry points and admits
/// the resulting machine code and linked image before executing the module.
pub fn emit_llvm_completion_legacy_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    emit_llvm_completion_effect(program, events, completion_body::Profile::Mono)
}

/// Emit the Legacy completion IR for a mono effect with verified immutable
/// tables. Callers admit the emitted objects and linked images before use.
pub fn emit_llvm_completion_legacy_table_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    emit_llvm_completion_effect(program, events, completion_body::Profile::MonoTables)
}

/// Emit the LLVM Legacy completion IR for an input-free mono Program with immutable tables.
pub fn emit_llvm_completion_legacy_table_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    public::emit_mono_completion(&plan, &layout, events, completion_body::Profile::GeneratorTables)
}

/// Emit the explicit LLVM Legacy completion effect with bounded fixed-delay
/// state slots for separate object and linked-image admission.
pub fn emit_llvm_completion_legacy_fixed_delay_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_fixed_delay_completion(program)?;
    public::emit_completion_legacy_effect(&plan, &layout, events, completion_body::Profile::Mono)
}

/// Emit the explicit LLVM mono ring-delay completion effect. Its ring
/// histories and completion report use disjoint regions of the public state.
/// The emitted IR requires object and linked-image admission before loading.
pub fn emit_llvm_completion_ring_delay_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_ring_delay_completion(program)?;
    public::emit_completion_legacy_effect(&plan, &layout, events, completion_body::Profile::MonoRings)
}

/// Emit the LLVM SSA ring-completion IR for an input-free mono generator.
pub fn emit_llvm_completion_ring_delay_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_generator_ring_delay_completion(program)?;
    public::emit_mono_completion(&plan, &layout, events, completion_body::Profile::GeneratorRings)
}

/// Emit the opt-in LLVM SSA schedule that carries written ring cursors across a generator segment.
/// Access to an instance must be serialized as for the ordinary public ABI. Admit the exact object
/// and linked image before loading. The qualified timing scope uses LLVM O3.
pub fn emit_llvm_completion_ring_delay_generator_with_carried_cursors(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_generator_ring_delay_completion(program)?;
    public::emit_mono_completion_with_carried_cursors(&plan, &layout, events, completion_body::Profile::GeneratorRings)
}

/// Emit explicit LLVM mono completion with immutable tables and ring histories.
/// Admit each exact object and linked image before loading it.
pub fn emit_llvm_completion_table_ring_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_table_ring_completion_effect(program)?;
    public::emit_completion_legacy_effect(&plan, &layout, events, completion_body::Profile::MonoTableRings)
}

/// Emit explicit LLVM input-free mono completion with immutable tables and rings.
/// Admit each exact object and linked image before loading it.
pub fn emit_llvm_completion_table_ring_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_table_ring_completion_generator(program)?;
    public::emit_mono_completion(&plan, &layout, events, completion_body::Profile::GeneratorTableRings)
}

/// Emit the opt-in LLVM SSA schedule for an input-free mono completion generator with immutable tables and rings.
/// The first tap uses the stored cursor while the first write uses its normalized value. Later frames share the
/// wrapped successor. Serialize access to the instance and admit the exact object and linked image before loading.
/// The qualified timing scope uses LLVM O3.
pub fn emit_llvm_completion_table_ring_generator_with_carried_cursors(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_table_ring_completion_generator(program)?;
    public::emit_mono_completion_with_carried_cursors(&plan, &layout, events, completion_body::Profile::GeneratorTableRings)
}

/// Emit explicit Native input-free mono completion with immutable tables and rings.
/// Admit each exact object and linked image before loading it.
pub fn emit_native_completion_table_ring_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_table_ring_completion_generator(program)?;
    native_public::encode_generator_table_ring_completion(&plan, &layout, events)
}

/// Emit an explicit Native mono completion effect with immutable tables and ring
/// histories. Admit the exact object and linked image before execution.
pub fn emit_native_completion_table_ring_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_table_ring_completion_effect(program)?;
    native_public::encode_completion_table_ring_effect(&plan, &layout, events)
}

/// Emit an explicit Native mono ring-delay completion object.
/// Admit the exact object and linked image before execution.
pub fn emit_native_completion_ring_delay_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_ring_delay_completion(program)?;
    native_public::encode_completion_ring_effect(&plan, &layout, events)
}

/// Emit the Native Legacy ring-completion COFF for an input-free mono generator.
pub fn emit_native_completion_ring_delay_generator(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_generator_ring_delay_completion(program)?;
    native_public::encode_completion_ring_generator(&plan, &layout, events)
}

/// Emit explicit planar completion through the public LLVM channel ABI.
/// Admit each exact object and linked image before execution.
pub fn emit_llvm_planar_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_planar_completion(program)?;
    public::emit_planar_completion(&plan, &layout, events, completion_body::Profile::Planar)
}

/// Emit explicit immutable-table planar completion through the LLVM channel ABI.
/// Admit the exact read-only table storage and linked image before execution.
pub fn emit_llvm_planar_table_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_planar_table_completion(program)?;
    public::emit_planar_completion(&plan, &layout, events, completion_body::Profile::PlanarTables)
}

/// Emit explicit LLVM planar completion with immutable tables and ring delays.
/// Admit the exact object and linked image before loading the module.
pub fn emit_llvm_planar_table_ring_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_planar_table_ring_completion(program)?;
    public::emit_planar_completion(&plan, &layout, events, completion_body::Profile::PlanarTableRings)
}

/// Emit the explicit planar table-and-ring profile with one direct-parameter table cycle prepared per span.
/// The original volatile phase read still runs per sample. Admit each exact object and image before loading.
pub fn emit_llvm_planar_table_ring_completion_with_span_cycle(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_planar_table_ring_completion(program)?;
    public::emit_planar_table_ring_completion_with_span(&plan, &layout, events, false)
}

/// Prepare a direct-parameter table cycle and delay distance once per positive span.
/// Publish completion from the final frame of that span. The original volatile
/// reads and ring accesses still occur per sample. C664 measured the LLVM O3
/// profile at 4,096 frames. Admit the exact object and image before execution.
pub fn emit_llvm_planar_table_ring_completion_with_span_preparation(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<String> {
    let (plan, layout) = public::Layout::for_planar_table_ring_completion(program)?;
    public::emit_planar_table_ring_completion_with_span(&plan, &layout, events, true)
}

/// Emit an explicit table-free Native planar completion object.
/// Admit the exact object and linked image before execution.
pub fn emit_native_planar_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_planar_completion(program)?;
    native_public::encode_planar_completion(&plan, &layout, events)
}

/// Emit an explicit Native planar completion object with immutable tables.
/// The object passes the table decoder. Admit the exact linked image before use.
pub fn emit_native_planar_table_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_planar_table_completion(program)?;
    native_public::encode_planar_table_completion(&plan, &layout, events)
}

/// Emit Native planar completion with immutable tables and ring histories.
/// Admit the exact linked image before loading the module.
pub fn emit_native_planar_table_ring_completion(
    program: &musicalqlang::ir::Program,
    events: bool,
) -> Result<native_public::PublicEncoding> {
    let (plan, layout) = public::Layout::for_native_planar_table_ring_completion(program)?;
    native_public::encode_planar_table_ring_completion(&plan, &layout, events)
}

fn emit_llvm_completion_effect(
    program: &musicalqlang::ir::Program,
    events: bool,
    profile: completion_body::Profile,
) -> Result<String> {
    if program.completion.is_none() {
        return Err("LLVM completion emission requires a completion declaration".into());
    }
    let plan = plan::Plan::lower(program)?;
    let layout = public::Layout::new(program, &plan)?;
    public::emit_completion_legacy_effect(&plan, &layout, events, profile)
}
