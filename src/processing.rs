use crate::{diagnostics::{quoted, Diagnostic}, module, plan::Plan, public::{self, Layout}};
use musicalqlang::ir::Program;
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, path::Path};

const ENTRY: &str = "aud_process_events";
const BODY: &str = "mq_public_body_v1";
const MAX_MODULE_BYTES: usize = 2 * 1024 * 1024;
const MAX_FUNCTIONS: usize = 64;
const MAX_LINES: usize = 65536;
const MAX_LINE_BYTES: usize = 8192;
const MAX_SYMBOL_BYTES: usize = 128;
const MAX_GRAPH_DEPTH: usize = 32;
const MAX_EFFECTS: usize = 16384;
const MAX_CALL_EDGES: usize = 4096;
const MAX_DIAGNOSTICS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessingRequest {
    pub frames: u32,
    pub events: u32,
}

impl Default for ProcessingRequest {
    fn default() -> Self { Self { frames: public::MAX_FRAMES, events: 4096 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Permitted, Violation, Unknown }

impl Status {
    fn name(self) -> &'static str {
        match self { Self::Permitted => "permitted", Self::Violation => "violation", Self::Unknown => "unknown" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub kind: String,
    pub function: String,
    pub line: usize,
    pub detail: String,
    pub chain: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallEdge {
    pub caller: String,
    pub callee: String,
    pub line: usize,
    pub chain: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
enum EventProfile { Completion, Legacy, MonoTableRings, GeneratorTableRings }

impl EventProfile {
    fn has_tables_and_rings(self) -> bool {
        matches!(self, Self::MonoTableRings | Self::GeneratorTableRings)
    }

    fn scope(self) -> &'static str {
        match self {
            Self::Completion => "llvm-completion-event-source-effects",
            Self::Legacy => "llvm-legacy-event-source-effects",
            Self::MonoTableRings => "llvm-mono-table-ring-completion-event-source-effects",
            Self::GeneratorTableRings => "llvm-generator-table-ring-completion-event-source-effects",
        }
    }

    fn assumption(self) -> &'static str {
        match self {
            Self::Completion => "compiler-generated Legacy completion event profile v1",
            Self::Legacy => "compiler-generated mono Legacy event profile v1",
            Self::MonoTableRings => "compiler-generated mono SSA table and ring completion event profile v1",
            Self::GeneratorTableRings => "compiler-generated input-free mono SSA table and ring completion event profile v1",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessingAnalysis {
    profile: EventProfile,
    plan: Plan,
    layout: Layout,
    descriptor: Vec<u8>,
    request: ProcessingRequest,
    source_path: String,
    module_ir: String,
    event_frame_bytes: usize,
    status: Status,
    effects: Vec<Effect>,
    call_edges: Vec<CallEdge>,
    diagnostics: Vec<Diagnostic>,
    fixed_ir_allocation_bytes: usize,
    fixed_ir_allocation_accounting_complete: bool,
}

impl ProcessingAnalysis {
    pub fn plan(&self) -> &Plan { &self.plan }
    pub fn layout(&self) -> &Layout { &self.layout }
    pub fn descriptor(&self) -> &[u8] { &self.descriptor }
    pub fn request(&self) -> ProcessingRequest { self.request }
    pub fn module_ir(&self) -> &str { &self.module_ir }
    pub fn status(&self) -> Status { self.status }
    pub fn admitted(&self) -> bool { self.status == Status::Permitted }
    pub fn effects(&self) -> &[Effect] { &self.effects }
    pub fn call_edges(&self) -> &[CallEdge] { &self.call_edges }
    pub fn diagnostics(&self) -> &[Diagnostic] { &self.diagnostics }
    pub fn fixed_ir_allocation_bytes(&self) -> usize { self.fixed_ir_allocation_bytes }
    pub fn event_frame_bytes(&self) -> usize { self.event_frame_bytes }

    pub fn json(&self) -> String {
        let effects = self.effects.iter().map(|effect| format!(
            "{{\"kind\":{},\"function\":{},\"ir_line\":{},\"detail\":{},\"chain\":{}}}",
            quoted(&effect.kind), quoted(&effect.function), effect.line, quoted(&effect.detail), strings(&effect.chain)
        )).collect::<Vec<_>>().join(",");
        let edges = self.call_edges.iter().map(|edge| format!(
            "{{\"caller\":{},\"callee\":{},\"ir_line\":{},\"chain\":{}}}",
            quoted(&edge.caller), quoted(&edge.callee), edge.line, strings(&edge.chain)
        )).collect::<Vec<_>>().join(",");
        let diagnostics = self.diagnostics.iter().map(Diagnostic::json).collect::<Vec<_>>().join(",");
        let descriptor = self.descriptor.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
        format!(concat!(
            "{{\"schema\":\"musicalqcompiler.processing\",\"version\":1,",
            "\"scope\":{},\"entry\":\"aud_process_events\",",
            "\"status\":{},\"admitted\":{},\"source_path\":{},\"request\":{{\"frames\":{},\"events\":{}}},",
            "\"resources\":{{\"public_max_frames\":4096,\"public_max_events\":4096,\"state_bytes\":{},",
            "\"context_bytes\":{},\"layout_frame_bookkeeping_bytes\":{},\"event_frame_bookkeeping_bytes\":{},",
            "\"fixed_ir_allocation_bytes\":{},\"fixed_ir_allocation_accounting_complete\":{},\"physical_stack_bytes\":null}},",
            "\"module_descriptor\":[{}],\"module_ir_bytes\":{},\"observation_kind\":\"static-emitted-sites\",\"call_edges\":[{}],\"effects\":[{}],\"diagnostics\":[{}],",
            "\"assumptions\":[{},",
            "\"prepared instance and bounded public frame/event contracts\",",
            "\"caller supplies buffers/event storage satisfying certified public ABI ownership and alias rules\",",
            "\"region ownership is a certified source contract, not an SSA pointer or alias proof\",",
            "\"loop bounds follow the checked generator anchors, not a general termination proof\",",
            "\"closed emitted-format inspection, not general LLVM validity verification\",",
            "\"fixed IR allocation bytes are recognized static extents; incomplete accounting is a lower bound\",",
            "\"constrained FP and scoped MXCSR writes are permitted effects\"],",
            "\"limits\":{{\"module_bytes\":{},\"lines\":{},\"line_bytes\":{},\"symbol_bytes\":{},\"functions\":{},\"graph_depth\":{},\"effects\":{},\"call_edges\":{},\"diagnostics\":{}}},",
            "\"physical_stack_admitted\":false,\"machine_qualified\":false,\"image_qualified\":false,",
            "\"runtime_permitted\":false,\"wcet_established\":false,\"optimizer_report\":\"unestablished\"}}"
        ), quoted(self.profile.scope()), quoted(self.status.name()), self.admitted(), quoted(&self.source_path), self.request.frames, self.request.events,
            self.layout.state_bytes, self.layout.context_words(&self.plan) * 4, self.layout.frame_bytes,
            self.event_frame_bytes, self.fixed_ir_allocation_bytes, self.fixed_ir_allocation_accounting_complete,
            descriptor, self.module_ir.len(), edges, effects, diagnostics, quoted(self.profile.assumption()),
            MAX_MODULE_BYTES, MAX_LINES, MAX_LINE_BYTES, MAX_SYMBOL_BYTES,
            MAX_FUNCTIONS, MAX_GRAPH_DEPTH, MAX_EFFECTS, MAX_CALL_EDGES, MAX_DIAGNOSTICS)
    }

    fn issue(&mut self, status: Status, function: &str, line: usize, chain: &[String], cause: &str) {
        if status == Status::Violation || self.status == Status::Permitted { self.status = status; }
        if status == Status::Unknown { self.fixed_ir_allocation_accounting_complete = false; }
        if self.diagnostics.len() < MAX_DIAGNOSTICS {
            self.diagnostics.push(diagnostic(if status == Status::Violation { "MQC-P0001" } else { "MQC-P0002" },
                &self.source_path, format!("{}: function={function}, ir_line={line}: {cause}", chain.join(" -> "))));
        }
    }

    fn effect(&mut self, kind: &str, function: &str, line: usize, detail: &str, chain: &[String]) {
        if self.effects.len() == MAX_EFFECTS {
            self.issue(Status::Unknown, function, line, chain, "effect inspection limit exceeded");
        } else {
            self.effects.push(Effect { kind: kind.into(), function: function.into(), line, detail: detail.into(), chain: chain.to_vec() });
        }
    }
}

pub fn analyze_llvm_completion_events(program: &Program, request: ProcessingRequest, source_path: &str)
    -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events(program, request, source_path, EventProfile::Completion)
}

/// Analyze the emitted source effects of the public mono Legacy LLVM event path.
pub fn analyze_llvm_legacy_events(program: &Program, request: ProcessingRequest, source_path: &str)
    -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events(program, request, source_path, EventProfile::Legacy)
}

/// Analyze the emitted mono event wrapper for completion with immutable tables and delay rings.
pub fn analyze_llvm_mono_table_ring_events(program: &Program, request: ProcessingRequest, source_path: &str)
    -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events(program, request, source_path, EventProfile::MonoTableRings)
}

/// Analyze the input-free event wrapper for completion with immutable tables and delay rings.
pub fn analyze_llvm_generator_table_ring_events(program: &Program, request: ProcessingRequest, source_path: &str)
    -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events(program, request, source_path, EventProfile::GeneratorTableRings)
}

/// Analyze a completion-event source file and report setup errors at raw source locations.
pub fn analyze_llvm_completion_events_file(source: &str, entry: Option<&str>, source_path: &Path,
    source_root: Option<&Path>, request: ProcessingRequest) -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events_file(source, entry, source_path, source_root, request, EventProfile::Completion)
}

/// Analyze a public mono Legacy event source file with the same location policy.
pub fn analyze_llvm_legacy_events_file(source: &str, entry: Option<&str>, source_path: &Path,
    source_root: Option<&Path>, request: ProcessingRequest) -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events_file(source, entry, source_path, source_root, request, EventProfile::Legacy)
}

/// Analyze a saved mono table and ring source through the rooted frontend.
pub fn analyze_llvm_mono_table_ring_events_file(source: &str, entry: Option<&str>, source_path: &Path,
    source_root: Option<&Path>, request: ProcessingRequest) -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events_file(source, entry, source_path, source_root, request, EventProfile::MonoTableRings)
}

/// Analyze a saved input-free table and ring source through the rooted frontend.
pub fn analyze_llvm_generator_table_ring_events_file(source: &str, entry: Option<&str>, source_path: &Path,
    source_root: Option<&Path>, request: ProcessingRequest) -> Result<ProcessingAnalysis, Diagnostic>
{
    analyze_events_file(source, entry, source_path, source_root, request, EventProfile::GeneratorTableRings)
}

fn analyze_events_file(source: &str, entry: Option<&str>, source_path: &Path, source_root: Option<&Path>,
    request: ProcessingRequest, profile: EventProfile) -> Result<ProcessingAnalysis, Diagnostic>
{
    crate::load_program_file(source, entry, source_path, source_root)
        .map_err(|error| error.diagnostic(source_path, source_root))?
        .with_diagnostic(source_path, source_root, |program, label| analyze_events(program, request, label, profile))
}

fn analyze_events(program: &Program, request: ProcessingRequest, source_path: &str, profile: EventProfile)
    -> Result<ProcessingAnalysis, Diagnostic>
{
    let setup = |message: String| diagnostic("MQC-P0000", source_path, message);
    let (plan, layout) = match profile {
        EventProfile::MonoTableRings => Layout::for_table_ring_completion_effect(program).map_err(&setup)?,
        EventProfile::GeneratorTableRings => Layout::for_table_ring_completion_generator(program).map_err(&setup)?,
        _ => {
            let plan = Plan::lower_diagnostic(program, source_path)?;
            let layout = Layout::new(program, &plan).map_err(&setup)?;
            (plan, layout)
        }
    };
    let event_frame_bytes = public::event_frame_bytes(&plan, &layout).map_err(&setup)?;
    let descriptor = module::descriptor(&plan).map_err(&setup)?;
    let module_ir = match profile {
        EventProfile::Completion => crate::emit_llvm_completion_legacy_events(program),
        EventProfile::Legacy => public::emit_llvm_with_events(&plan, &layout),
        EventProfile::MonoTableRings => public::emit_completion_legacy_effect(
            &plan, &layout, true, crate::completion_body::Profile::MonoTableRings),
        EventProfile::GeneratorTableRings => public::emit_mono_completion(
            &plan, &layout, true, crate::completion_body::Profile::GeneratorTableRings),
    }.map_err(setup)?;
    let mut result = ProcessingAnalysis { profile, plan, layout, descriptor, request, source_path: source_path.into(), module_ir,
        event_frame_bytes, status: Status::Permitted, effects: Vec::new(), call_edges: Vec::new(),
        diagnostics: Vec::new(), fixed_ir_allocation_bytes: 0, fixed_ir_allocation_accounting_complete: true };
    inspect(&mut result);
    Ok(result)
}

fn diagnostic(code: &'static str, path: &str, message: String) -> Diagnostic {
    Diagnostic { code, severity: "error", phase: "processing", source_path: path.into(), message, primary: None, related: Vec::new() }
}

fn strings(values: &[String]) -> String {
    format!("[{}]", values.iter().map(|value| quoted(value)).collect::<Vec<_>>().join(","))
}

#[derive(Clone)]
struct Function<'a> {
    header: &'a str,
    line: usize,
    instructions: Vec<(usize, &'a str, &'a str)>,
    blocks: BTreeMap<&'a str, Vec<&'a str>>,
}

fn name(text: &str) -> Option<&str> {
    let prefix = text.split_once('(')?.0;
    let name = prefix.split_whitespace().last()?.strip_prefix('@')?;
    if name.is_empty() || name.len() > MAX_SYMBOL_BYTES || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'$')) { None } else { Some(name) }
}

fn inspect(result: &mut ProcessingAnalysis) {
    let chain = vec![ENTRY.to_owned()];
    if result.request.frames > public::MAX_FRAMES || result.request.events > 4096
        || (result.request.frames == 0 && result.request.events != 0)
    { result.issue(Status::Violation, ENTRY, 0, &chain, "request exceeds public frame/event bounds or zero-frame event shape"); }
    if result.module_ir.len() > MAX_MODULE_BYTES {
        result.issue(Status::Unknown, ENTRY, 0, &chain, "module byte inspection limit exceeded");
        return;
    }
    let text = result.module_ir.clone();
    let mut definitions = BTreeMap::new();
    let mut declarations = BTreeMap::new();
    let mut current: Option<(&str, Function<'_>)> = None;
    let mut block = "";
    let mut values = BTreeSet::new();
    let mut table_definitions = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        if line > MAX_LINES {
            result.issue(Status::Unknown, ENTRY, line, &chain, "module line inspection limit exceeded");
            return;
        }
        let trimmed = raw.trim();
        if trimmed.len() > MAX_LINE_BYTES {
            result.issue(Status::Unknown, ENTRY, line, &chain, "instruction/header byte inspection limit exceeded");
            return;
        }
        if let Some((function_name, function)) = current.as_mut() {
            if trimmed == "}" {
                let (function_name, function) = current.take().unwrap();
                if definitions.insert(function_name, function).is_some() {
                    result.issue(Status::Unknown, function_name, line, &chain, "duplicate function definition");
                }
                if definitions.len() > MAX_FUNCTIONS {
                    result.issue(Status::Unknown, ENTRY, line, &chain, "function inspection limit exceeded");
                    return;
                }
            } else if trimmed.ends_with(':') && !trimmed.contains(' ') {
                block = &trimmed[..trimmed.len() - 1];
                if block.is_empty() || function.blocks.insert(block, Vec::new()).is_some() {
                    result.issue(Status::Unknown, function_name, line, &chain, "duplicate or malformed basic block");
                }
            } else if trimmed.is_empty() || trimmed.starts_with(';') {
            } else {
                if let Some((value, _)) = trimmed.split_once(" = ") {
                    if !value.starts_with('%') || !values.insert(value) {
                        result.issue(Status::Unknown, function_name, line, &chain, "duplicate or malformed SSA definition");
                    }
                }
                if let Some(instructions) = function.blocks.get_mut(block) { instructions.push(trimmed); }
                else { result.issue(Status::Unknown, function_name, line, &chain, "instruction outside a basic block"); }
                function.instructions.push((line, block, trimmed));
            }
        } else if trimmed.starts_with("define ") {
            if let Some(function_name) = name(trimmed).filter(|_| trimmed.ends_with(" {")) {
                current = Some((function_name, Function { header: trimmed, line, instructions: Vec::new(), blocks: BTreeMap::new() }));
                block = "";
                values.clear();
            } else { result.issue(Status::Unknown, ENTRY, line, &chain, "malformed or unsupported function definition"); }
        } else if trimmed.starts_with("declare ") {
            if let Some(function_name) = name(trimmed) {
                if declarations.insert(function_name, trimmed).is_some() {
                    result.issue(Status::Unknown, ENTRY, line, &chain, "duplicate function declaration");
                }
            } else { result.issue(Status::Unknown, ENTRY, line, &chain, "malformed or unsupported function declaration"); }
        } else if trimmed.starts_with("@aud_table_") && result.profile.has_tables_and_rings() {
            table_definitions.push((line, trimmed));
        } else if !(trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with("target triple = ") || trimmed.starts_with('@')) {
            result.issue(Status::Unknown, ENTRY, line, &chain, "unrecognized module-level form");
        }
    }
    if current.is_some() { result.issue(Status::Unknown, ENTRY, 0, &chain, "unterminated function definition"); }
    if declarations.keys().any(|key| definitions.contains_key(key)) {
        result.issue(Status::Unknown, ENTRY, 0, &chain, "function both declared and defined");
    }
    if result.profile.has_tables_and_rings() {
        check_table_definitions(&table_definitions, result, &chain);
    }
    let mut active = BTreeSet::new();
    let mut visited = BTreeSet::new();
    walk(ENTRY, &definitions, &declarations, &mut active, &mut visited, &chain, result);
    if !result.call_edges.iter().any(|edge| edge.caller == ENTRY && edge.callee == BODY) {
        result.issue(Status::Unknown, ENTRY, 0, &chain, "required actual private body call is absent");
    }
    check_contract(&definitions, result);
}

fn walk<'a>(function_name: &'a str, definitions: &BTreeMap<&'a str, Function<'a>>, declarations: &BTreeMap<&str, &str>,
    active: &mut BTreeSet<&'a str>, visited: &mut BTreeSet<&'a str>, chain: &[String], result: &mut ProcessingAnalysis)
{
    if active.contains(function_name) {
        result.issue(Status::Unknown, function_name, 0, chain, "recursive reachable call cycle");
        return;
    }
    if chain.len() > MAX_GRAPH_DEPTH {
        result.issue(Status::Unknown, function_name, 0, chain, "call graph depth inspection limit exceeded");
        return;
    }
    if !visited.insert(function_name) { return; }
    let Some(function) = definitions.get(function_name) else {
        result.issue(Status::Unknown, function_name, 0, chain, "reachable function has no definition");
        return;
    };
    active.insert(function_name);
    for (block, instructions) in &function.blocks {
        if instructions.is_empty() || !instructions.last().is_some_and(|text| text.starts_with("br ") || text.starts_with("ret ")) {
            result.issue(Status::Unknown, function_name, function.line, chain, &format!("missing supported terminator in {block}"));
        }
        for (position, text) in instructions.iter().enumerate() {
            if (text.starts_with("br ") || text.starts_with("ret ")) && position + 1 != instructions.len() {
                result.issue(Status::Unknown, function_name, function.line, chain, "instruction follows a block terminator");
            }
            if text.starts_with("br ") {
                for target in text.split("label %").skip(1) {
                    let target = target.split(',').next().unwrap_or("");
                    if !function.blocks.contains_key(target) {
                        result.issue(Status::Unknown, function_name, function.line, chain, "branch targets a missing basic block");
                    }
                }
            }
        }
    }
    if function_name != ENTRY && function_name != BODY && helper_cfg_cycle(function) {
        result.issue(Status::Unknown, function_name, function.line, chain, "uncontracted helper CFG cycle");
    }
    for (line, block, text) in &function.instructions {
        let operation = text.split_once(" = ").map_or(*text, |(_, value)| value);
        let opcode = operation.split_whitespace().next().unwrap_or("");
        match opcode {
            "load" | "store" => {
                if !memory_form(operation) {
                    result.issue(Status::Unknown, function_name, *line, chain, "unsupported memory operation form");
                }
                result.effect(opcode, function_name, *line, text, chain);
            }
            "alloca" => {
                result.effect("private-allocation", function_name, *line, text, chain);
                let context = format!("%context = alloca [{} x i32], align 16", result.layout.context_words(&result.plan));
                if let Some(total) = fixed_allocation(operation).and_then(|bytes| result.fixed_ir_allocation_bytes.checked_add(bytes)) {
                    result.fixed_ir_allocation_bytes = total;
                } else {
                    result.fixed_ir_allocation_accounting_complete = false;
                    result.issue(Status::Unknown, function_name, *line, chain, "dynamic/unsupported allocation extent or arithmetic overflow");
                }
                if function_name != ENTRY || *block != "entry" || !(*text == context || *text == "%block = alloca [24 x i8], align 8") {
                    result.issue(Status::Unknown, function_name, *line, chain, "allocation does not match certified context/block type, count, extent and alignment");
                }
            }
            "call" => {
                if operation.contains(" asm ") {
                    if let Some(kind) = inline_asm(operation) {
                        result.effect(kind, function_name, *line, text, chain);
                        if kind.starts_with("mxcsr-") && function_name != BODY {
                            result.issue(Status::Unknown, function_name, *line, chain, "MXCSR operation outside certified private body scope");
                        }
                    }
                    else { result.issue(Status::Unknown, function_name, *line, chain, "unrecognized inline asm effect"); }
                    continue;
                }
                let Some(callee) = name(operation) else {
                    result.issue(Status::Unknown, function_name, *line, chain, "indirect or malformed reachable call");
                    continue;
                };
                if !direct_call_form(operation) {
                    result.issue(Status::Unknown, function_name, *line, chain, "unsupported direct call syntax or attributes");
                }
                let mut next_chain = chain.to_vec();
                next_chain.push(callee.to_owned());
                if result.call_edges.len() == MAX_CALL_EDGES {
                    result.issue(Status::Unknown, function_name, *line, &next_chain, "call edge inspection limit exceeded");
                    continue;
                }
                result.call_edges.push(CallEdge { caller: function_name.into(), callee: callee.into(), line: *line, chain: next_chain.clone() });
                if let Some(kind) = forbidden(callee) {
                    result.effect(kind, function_name, *line, text, &next_chain);
                    result.issue(Status::Violation, function_name, *line, &next_chain, "forbidden processing effect");
                } else if intrinsic(operation, declarations.get(callee).copied())
                    || (result.profile.has_tables_and_rings() && function_name == BODY && *block == "loop"
                        && bounded_tap_conversion(operation, declarations.get(callee).copied())) {
                    result.effect("constrained-fp", function_name, *line, text, &next_chain);
                    if !function.header.contains(" strictfp ") {
                        result.issue(Status::Unknown, function_name, *line, &next_chain, "constrained FP call lacks strictfp function context");
                    }
                } else if callee.starts_with("llvm.") {
                    result.issue(Status::Unknown, function_name, *line, &next_chain, "unrecognized intrinsic call form");
                } else if definitions.contains_key(callee) {
                    walk(callee, definitions, declarations, active, visited, &next_chain, result);
                } else { result.issue(Status::Unknown, function_name, *line, &next_chain, "unresolved or unsupported foreign call"); }
            }
            "invoke" | "callbr" => result.issue(Status::Unknown, function_name, *line, chain, "unsupported exceptional or indirect control transfer"),
            "getelementptr" if result.profile.has_tables_and_rings() && function_name == BODY
                && *block == "loop" && table_address(operation, &result.plan) => {
                result.effect("immutable-table-address", function_name, *line, text, chain);
            }
            "srem" if result.profile.has_tables_and_rings() && function_name == BODY
                && *block == "loop" && bounded_table_remainder(operation, &result.plan) => {}
            "getelementptr" | "ptrtoint" | "bitcast" | "zext" | "trunc" | "icmp" | "and" | "or" | "xor" |
            "add" | "sub" | "mul" | "shl" | "select" | "phi" | "br" | "ret" => {
                if !scalar_form(operation) {
                    result.issue(Status::Unknown, function_name, *line, chain, "unsupported emitted scalar/control instruction form");
                }
            }
            _ => result.issue(Status::Unknown, function_name, *line, chain, "unrecognized emitted instruction opcode"),
        }
    }
    active.remove(function_name);
}

fn check_table_definitions(rows: &[(usize, &str)], result: &mut ProcessingAnalysis, chain: &[String]) {
    if rows.len() != result.plan.tables.len() {
        result.issue(Status::Unknown, ENTRY, 0, chain, "immutable table declaration inventory differs");
        return;
    }
    let changed = rows.iter().zip(&result.plan.tables).enumerate().find_map(|(id, ((line, actual), words))| {
        let contents = words.iter().map(|word| format!("i32 {}", *word as i32)).collect::<Vec<_>>().join(", ");
        let expected = format!("@aud_table_{id} = internal constant [{} x i32] [{contents}], section \".rdata$MQ{id:04}\", align 4", words.len());
        (*actual != expected).then_some(*line)
    });
    if let Some(line) = changed {
        result.issue(Status::Unknown, ENTRY, line, chain, "immutable table declaration differs from the certified Plan");
    }
}

fn table_address(operation: &str, plan: &Plan) -> bool {
    let Some((length, rest)) = operation.strip_prefix("getelementptr [").and_then(|text| text.split_once(" x i32], ptr @aud_table_"))
        else { return false; };
    let Some((id, index)) = rest.split_once(", i64 0, i64 ") else { return false; };
    let Ok(id) = id.parse::<usize>() else { return false; };
    plan.tables.get(id).is_some_and(|words| length == words.len().to_string()) && index.starts_with('%') && operand(index)
}

fn bounded_table_remainder(operation: &str, plan: &Plan) -> bool {
    let Some((value, divisor)) = operation.strip_prefix("srem i32 ").and_then(|text| text.split_once(", "))
        else { return false; };
    let Ok(divisor) = divisor.parse::<usize>() else { return false; };
    operand(value) && divisor > 0 && plan.tables.iter().any(|words| words.len() == divisor)
}

fn bounded_tap_conversion(operation: &str, declaration: Option<&str>) -> bool {
    const DECLARATION: &str = "declare i32 @llvm.experimental.constrained.fptosi.i32.f32(float, metadata) strictfp";
    declaration == Some(DECLARATION) && operation
        .strip_prefix("call i32 @llvm.experimental.constrained.fptosi.i32.f32(float ")
        .and_then(|text| text.strip_suffix(", metadata !\"fpexcept.strict\") strictfp"))
        .is_some_and(operand)
}

fn helper_cfg_cycle(function: &Function<'_>) -> bool {
    let mut incoming = function.blocks.keys().map(|block| (*block, 0usize)).collect::<BTreeMap<_, _>>();
    let mut outgoing = BTreeMap::new();
    for (block, instructions) in &function.blocks {
        let mut targets = Vec::new();
        for instruction in instructions.iter().filter(|line| line.starts_with("br ")) {
            for target in instruction.split("label %").skip(1) {
                let target = target.split(',').next().unwrap_or("");
                if let Some(count) = incoming.get_mut(target) {
                    *count += 1;
                    targets.push(target);
                }
            }
        }
        outgoing.insert(*block, targets);
    }
    let mut ready = incoming.iter().filter_map(|(block, count)| (*count == 0).then_some(*block)).collect::<VecDeque<_>>();
    let mut removed = 0usize;
    while let Some(block) = ready.pop_front() {
        removed += 1;
        if let Some(targets) = outgoing.get(block) {
            for target in targets {
                if let Some(count) = incoming.get_mut(target) {
                    *count -= 1;
                    if *count == 0 { ready.push_back(*target); }
                }
            }
        }
    }
    removed != function.blocks.len()
}

fn fixed_allocation(operation: &str) -> Option<usize> {
    let (kind, alignment) = operation.strip_prefix("alloca ")?.split_once(", align ")?;
    let alignment = alignment.parse::<usize>().ok()?;
    if !alignment.is_power_of_two() { return None; }
    let (count, kind) = if let Some(array) = kind.strip_prefix('[').and_then(|value| value.strip_suffix(']')) {
        let (count, kind) = array.split_once(" x ")?;
        (count.parse::<usize>().ok()?, kind)
    } else { (1, kind) };
    let width = match kind { "i8" => 1, "i32" | "float" => 4, "i64" | "ptr" => 8, _ => return None };
    count.checked_mul(width)
}

fn direct_call_form(operation: &str) -> bool {
    let Some((prefix, args)) = operation.split_once('(') else { return false; };
    let parts = prefix.split_whitespace().collect::<Vec<_>>();
    if parts.len() != 3 || parts[0] != "call" || !matches!(parts[1], "void" | "ptr" | "i1" | "i32" | "i64" | "float") { return false; }
    let Some((args, suffix)) = args.rsplit_once(')') else { return false; };
    if !matches!(suffix, "" | " strictfp") { return false; }
    if parts[2].starts_with("@llvm.") { return true; }
    args.is_empty() || args.split(", ").all(|arg| arg.split_once(' ').is_some_and(|(kind, value)|
        matches!(kind, "ptr" | "i1" | "i32" | "i64" | "float") && operand(value)))
}

fn memory_form(operation: &str) -> bool {
    if operation.contains("atomic") || operation.contains("syncscope") { return false; }
    let Some((operation, alignment)) = operation.rsplit_once(", align ") else { return false; };
    if !matches!(alignment, "4" | "8") { return false; }
    let Some((head, pointer)) = operation.split_once(", ptr ") else { return false; };
    if !operand(pointer) { return false; }
    let words = head.split_whitespace().collect::<Vec<_>>();
    let tail = if words.get(1) == Some(&"volatile") { &words[2..] } else { &words[1..] };
    if words.first() == Some(&"load") { tail.len() == 1 && matches!(tail[0], "i32" | "ptr" | "float") }
    else { tail.len() == 2 && matches!(tail[0], "i32" | "ptr" | "float") && operand(tail[1]) }
}

fn scalar_form(operation: &str) -> bool {
    let Some((opcode, args)) = operation.split_once(' ') else { return false; };
    if operation.contains(';') || operation.contains(" poison") || operation.contains(" undef") { return false; }
    let typed = |value: &str| ["i1 ", "i32 ", "i64 ", "float ", "ptr "].iter().any(|prefix| value.starts_with(prefix));
    match opcode {
        "getelementptr" => ["i8, ptr ", "i32, ptr ", "float, ptr "].iter().any(|prefix| args.starts_with(prefix))
            && args.split(", ").count() == 3 && args.split(", ").skip(1).all(typed),
        "ptrtoint" | "bitcast" | "zext" | "trunc" => args.split_once(" to ").is_some_and(|(source, destination)|
            typed(source) && matches!(destination, "i1" | "i32" | "i64" | "float" | "ptr")),
        "icmp" => args.split_once(' ').is_some_and(|(predicate, tail)| matches!(predicate, "eq" | "ne" | "ult" | "ule" | "ugt" | "uge" | "slt" | "sle" | "sgt" | "sge")
            && typed(tail) && tail.split(", ").count() == 2),
        "add" | "sub" | "mul" | "shl" | "and" | "or" | "xor" => {
            let args = args.strip_prefix("nuw ").filter(|_| opcode == "add").unwrap_or(args);
            ["i1 ", "i32 ", "i64 "].iter().any(|prefix| args.starts_with(prefix)) && args.split(", ").count() == 2
        }
        "select" => args.starts_with("i1 ") && args.split(", ").count() == 3 && args.split(", ").all(typed),
        "phi" => ["i32 [", "i64 ["].iter().any(|prefix| args.starts_with(prefix)) && args.ends_with(']'),
        "br" => args.strip_prefix("label %").is_some_and(operand)
            || (args.starts_with("i1 %") && args.matches(", label %").count() == 2),
        "ret" => args == "void" || args.strip_prefix("i32 ").is_some_and(operand),
        _ => false,
    }
}

fn inline_asm(operation: &str) -> Option<&'static str> {
    match operation {
        "call void asm sideeffect \"stmxcsr $0\", \"=*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp" => Some("mxcsr-save"),
        "call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpmode) strictfp" => Some("mxcsr-working-mode"),
        "call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp" => Some("mxcsr-restore"),
        _ => operation.strip_prefix("call float asm sideeffect \"\", \"=x,0,~{memory}\"(float ")
            .and_then(|tail| tail.strip_suffix(") strictfp")).filter(|value| value.starts_with('%') && operand(value)).map(|_| "opaque-fp-barrier"),
    }
}

fn operand(value: &str) -> bool {
    !value.is_empty() && !matches!(value, "undef" | "poison")
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'%' | b'_' | b'.' | b'-' | b'+'))
}

fn intrinsic(operation: &str, declaration: Option<&str>) -> bool {
    let Some(callee) = name(operation) else { return false; };
    let Some(declaration) = declaration else { return false; };
    let binary = ["fadd", "fsub", "fmul", "fdiv"].iter().any(|op| callee == format!("llvm.experimental.constrained.{op}.f32"));
    let comparison = callee == "llvm.experimental.constrained.fcmp.f32";
    let conversion = callee == "llvm.experimental.constrained.sitofp.f32.i32";
    if !(binary || comparison || conversion) { return false; }
    let result_type = if comparison { "i1" } else { "float" };
    let expected_declaration = if conversion { format!("declare float @{callee}(i32, metadata, metadata) strictfp") }
        else { format!("declare {result_type} @{callee}(float, float, metadata, metadata) strictfp") };
    if declaration != expected_declaration { return false; }
    let prefix = format!("call {result_type} @{callee}(");
    let Some(args) = operation.strip_prefix(&prefix).and_then(|tail| tail.strip_suffix(") strictfp")) else { return false; };
    let args = args.split(", ").collect::<Vec<_>>();
    if conversion {
        args.len() == 3 && args[0].strip_prefix("i32 ").is_some_and(operand)
            && args[1] == "metadata !\"round.dynamic\"" && args[2] == "metadata !\"fpexcept.strict\""
    } else {
        args.len() == 4 && args[0].strip_prefix("float ").is_some_and(operand)
            && args[1].strip_prefix("float ").is_some_and(operand) && args[3] == "metadata !\"fpexcept.strict\""
            && if comparison { ["oeq", "une", "olt", "ole", "ogt", "oge"].iter().any(|value| args[2] == format!("metadata !\"{value}\"")) }
                else { args[2] == "metadata !\"round.dynamic\"" }
    }
}

fn forbidden(name: &str) -> Option<&'static str> {
    match name {
        "malloc" | "calloc" | "realloc" | "free" | "aligned_alloc" | "_aligned_malloc" | "_aligned_free" |
        "__rust_alloc" | "__rust_dealloc" | "__rust_realloc" | "__rust_alloc_zeroed" => Some("heap-allocation-or-deallocation"),
        "Sleep" | "SleepEx" | "WaitForSingleObject" | "WaitForMultipleObjects" | "pthread_mutex_lock" |
        "pthread_cond_wait" | "mtx_lock" | "cnd_wait" | "EnterCriticalSection" | "AcquireSRWLockExclusive" => Some("blocking-or-locking"),
        "printf" | "fprintf" | "puts" | "fputs" | "fopen" | "fread" | "fwrite" | "read" | "write" |
        "ReadFile" | "WriteFile" | "OutputDebugStringA" | "OutputDebugStringW" => Some("io-or-logging"),
        "_Unwind_RaiseException" | "_Unwind_Resume" | "__cxa_throw" | "__CxxThrowException" | "RaiseException" => Some("unwind"),
        "LLVMCreateExecutionEngineForModule" | "LLVMCreateJITCompilerForModule" | "LLVMOrcCreateLLJIT" |
        "LoadLibraryA" | "LoadLibraryW" => Some("dynamic-compilation-or-loading"),
        _ => None,
    }
}

fn check_contract(definitions: &BTreeMap<&str, Function<'_>>, result: &mut ProcessingAnalysis) {
    let chain = vec![ENTRY.to_owned()];
    let Some(root) = definitions.get(ENTRY) else { return; };
    if root.header != "define i32 @aud_process_events(ptr %state, ptr %input, ptr %output, i32 %frames, ptr %events, i32 %count) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {" {
        result.issue(Status::Unknown, ENTRY, root.line, &chain, "selected entry signature/FP contract differs");
    }
    let context = format!("%context = alloca [{} x i32], align 16", result.layout.context_words(&result.plan));
    let mut header = String::new();
    public::state_guard(&mut header, &result.layout);
    template(root, ENTRY, "entry", &header, &chain, result);
    let mut events = String::new();
    public::placement(&mut events, "events", "%events", 12);
    events.push_str("  %count64 = zext i32 %count to i64\n  %eventbytes = mul i64 %count64, 12\n  %eventend = add i64 %eventsaddr, %eventbytes\n  %eventnooverflow = icmp uge i64 %eventend, %eventsaddr\n  %eventhigh = icmp ule i64 %eventend, 140737488355328\n  %eventbeforestate = icmp ule i64 %eventend, %stateaddr\n  %eventafterstate = icmp uge i64 %eventsaddr, %stateend\n  %eventstateok = or i1 %eventbeforestate, %eventafterstate\n  %earlyoutaddr = ptrtoint ptr %output to i64\n  %earlyframes64 = zext i32 %frames to i64\n  %earlyextent = mul i64 %earlyframes64, 4\n  %earlyoutend = add i64 %earlyoutaddr, %earlyextent\n  %eventbeforeout = icmp ule i64 %eventend, %earlyoutaddr\n  %eventafterout = icmp uge i64 %eventsaddr, %earlyoutend\n  %eventoutok = or i1 %eventbeforeout, %eventafterout\n  %ea = and i1 %eventsok, %eventnooverflow\n  %eb = and i1 %eventhigh, %eventstateok\n  %ec = and i1 %ea, %eb\n  %eventplacementok = and i1 %ec, %eventoutok\n  br i1 %eventplacementok, label %preflight_start, label %badevents\n");
    template(root, ENTRY, "event_extent", &events, &chain, result);
    let mut buffers = String::from("  %frames64 = zext i32 %frames to i64\n  %extent = mul i64 %frames64, 4\n");
    public::placement(&mut buffers, "output", "%output", 4);
    buffers.push_str("  %outend = add i64 %outputaddr, %extent\n  %outnooverflow = icmp uge i64 %outend, %outputaddr\n  %outuser = icmp ule i64 %outend, 140737488355328\n  %outbefore = icmp ule i64 %outend, %stateaddr\n  %outafter = icmp uge i64 %outputaddr, %stateend\n  %outdisjoint = or i1 %outbefore, %outafter\n  %oa = and i1 %outputok, %outnooverflow\n  %ob = and i1 %outuser, %outdisjoint\n  %outok = and i1 %oa, %ob\n");
    if result.plan.has_input {
        public::placement(&mut buffers, "input", "%input", 4);
        buffers.push_str(concat!(
            "  %inend = add i64 %inputaddr, %extent\n  %innooverflow = icmp uge i64 %inend, %inputaddr\n",
            "  %inuser = icmp ule i64 %inend, 140737488355328\n  %inbefore = icmp ule i64 %inend, %stateaddr\n",
            "  %inafter = icmp uge i64 %inputaddr, %stateend\n  %indisjoint = or i1 %inbefore, %inafter\n",
            "  %ia = and i1 %inputok, %innooverflow\n  %ib = and i1 %inuser, %indisjoint\n  %inok = and i1 %ia, %ib\n",
            "  %exactalias = icmp eq i64 %inputaddr, %outputaddr\n  %ibeforeo = icmp ule i64 %inend, %outputaddr\n",
            "  %obeforei = icmp ule i64 %outend, %inputaddr\n  %separate = or i1 %ibeforeo, %obeforei\n",
            "  %aliasok = or i1 %exactalias, %separate\n  %both = and i1 %inok, %outok\n  %buffersok = and i1 %both, %aliasok\n",
        ));
    } else {
        buffers.push_str("  %buffersok = and i1 %outok, true\n");
    }
    buffers.push_str("  br i1 %buffersok, label %execute, label %badbuffers\n");
    template(root, ENTRY, "buffers", &buffers, &chain, result);
    if result.plan.has_input {
        for line in ["%inputsegment = getelementptr float, ptr %input, i64 %start64", "store ptr %inputsegment, ptr %block, align 8"] {
            anchor(root, ENTRY, "segment", line, &chain, result);
        }
    }
    if matches!(result.profile, EventProfile::GeneratorTableRings) {
        let forward = "store ptr %input, ptr %block, align 8";
        let block_uses = [
            ("entry", "%block = alloca [24 x i8], align 8"),
            ("execute", "%outfield = getelementptr i8, ptr %block, i64 8"),
            ("execute", "%framesfield = getelementptr i8, ptr %block, i64 16"),
            ("execute", "%ratefield = getelementptr i8, ptr %block, i64 20"),
            ("segment", forward),
            ("segment", "call void @mq_public_body_v1(ptr %context, ptr %params, ptr %block) strictfp"),
        ];
        for (block, text) in block_uses {
            anchor(root, ENTRY, block, text, &chain, result);
        }
        for line in ["%start64 = zext i32 %start to i64", "%outputsegment = getelementptr float, ptr %output, i64 %start64",
            "store ptr %outputsegment, ptr %outfield, align 8"] {
            anchor(root, ENTRY, "segment", line, &chain, result);
        }
        for (line, block, text) in &root.instructions {
            if has_operand(text, "%input") && (*block != "segment" || *text != forward) {
                result.issue(Status::Unknown, ENTRY, *line, &chain, "unexpected input operand in the generator event wrapper");
            }
            if has_operand(text, "%block") && !block_uses.contains(&(*block, *text)) {
                result.issue(Status::Unknown, ENTRY, *line, &chain, "unexpected block operand in the generator event wrapper");
            }
        }
    }
    let expected_bytes = result.layout.context_words(&result.plan).checked_mul(4).and_then(|bytes| bytes.checked_add(24));
    let allocations = root.instructions.iter().filter(|(_, _, line)| line.contains(" = alloca ")).count();
    if allocations != 2 || expected_bytes != Some(result.fixed_ir_allocation_bytes) {
        result.issue(Status::Unknown, ENTRY, root.line, &chain, "fixed IR allocation count/bytes differ from certified context/block contract");
    }
    if result.call_edges.iter().filter(|edge| edge.caller == ENTRY && edge.callee == BODY).count() != 1 {
        result.issue(Status::Unknown, ENTRY, root.line, &chain, "selected entry must contain one static private body call site");
    }
    let prepared = if result.layout.exact_size() { "br i1 %prepared, label %sizecheck, label %invalid" }
        else { "br i1 %prepared, label %ready, label %invalid" };
    for (block, line) in [
        ("entry", context.as_str()), ("entry", "%block = alloca [24 x i8], align 8"),
        ("header", "%hclow = icmp uge i32 %hc, 1"), ("header", "%hchigh = icmp ule i32 %hc, 4096"),
        ("header", "%prepared = and i1 %he, %hd"), ("header", prepared),
        ("ready", "%within = icmp ule i32 %frames, %capacity"), ("ready", "br i1 %within, label %event_count, label %badframes"),
        ("ready", "%capacityptr = getelementptr i32, ptr %state, i64 1"), ("ready", "%capacity = load i32, ptr %capacityptr, align 4"),
        ("event_count", "%countok = icmp ule i32 %count, 4096"), ("event_count", "br i1 %countok, label %empty_test, label %badevents"),
        ("empty_test", "%empty = icmp eq i32 %frames, 0"), ("empty_test", "%noevents = icmp eq i32 %count, 0"),
        ("empty_test", "br i1 %empty, label %zero, label %event_pointer_test"), ("zero", "br i1 %noevents, label %done, label %badevents"),
        ("preflight", "%pre_cursor = phi i32 [0, %preflight_start], [%pre_next, %pre_continue]"),
        ("preflight", "%pre_offsetok = icmp ult i32 %pre_offset, %frames"),
        ("preflight", "%pre_last = phi i32 [0, %preflight_start], [%pre_offset, %pre_continue]"),
        ("preflight", "%pre_a = and i1 %pre_offsetok, %pre_orderok"),
        ("preflight", "%pre_orderok = icmp uge i32 %pre_offset, %pre_last"),
        ("preflight", "%pre_ok = and i1 %pre_a, %pre_indexok"),
        ("preflight", "br i1 %pre_ok, label %pre_continue, label %badevents"),
        ("pre_continue", "%pre_next = add i32 %pre_cursor, 1"),
        ("pre_continue", "%pre_complete = icmp eq i32 %pre_next, %count"),
        ("pre_continue", "br i1 %pre_complete, label %buffers, label %preflight"),
        ("buffers", "br i1 %buffersok, label %execute, label %badbuffers"),
        ("segment_start", "%start = phi i32 [0, %execute], [%segment_end, %segment_finished]"),
        ("segment_start", "%outer_cursor = phi i32 [0, %execute], [%cursor_after, %segment_finished]"),
        ("segment_start", "br label %apply_events"),
        ("apply_events", "%cursor = phi i32 [%outer_cursor, %segment_start], [%next_cursor, %apply_next]"),
        ("apply_events", "%has_event = icmp ult i32 %cursor, %count"),
        ("apply_events", "br i1 %has_event, label %read_event, label %events_exhausted"),
        ("read_event", "%consume = icmp ule i32 %offset, %start"),
        ("read_event", "br i1 %consume, label %consume_event, label %segment_ready_future"),
        ("consume_event", "%same_frame = icmp eq i32 %offset, %start"),
        ("consume_event", "%apply = and i1 %same_frame, %indexok"),
        ("consume_event", "br i1 %apply, label %write_event, label %apply_next"),
        ("apply_next", "%next_cursor = add i32 %cursor, 1"), ("apply_next", "br label %apply_events"),
        ("segment_ready_future", "%offsetwithin = icmp ult i32 %offset, %frames"),
        ("segment_ready_future", "%bounded_end = select i1 %offsetwithin, i32 %offset, i32 %frames"),
        ("segment", "%segment_end = phi i32 [%frames, %events_exhausted], [%bounded_end, %segment_ready_future]"),
        ("segment", "%cursor_after = phi i32 [%cursor, %events_exhausted], [%cursor, %segment_ready_future]"),
        ("segment", "%length = sub i32 %segment_end, %start"),
        ("segment", "store i32 %length, ptr %framesfield, align 4"),
        ("segment", "call void @mq_public_body_v1(ptr %context, ptr %params, ptr %block) strictfp"),
        ("segment", "%finished = icmp eq i32 %segment_end, %frames"),
        ("segment", "br i1 %finished, label %finish_copy, label %segment_finished"),
        ("segment_finished", "br label %segment_start"),
        ("event_pointer_test", "br i1 %noevents, label %buffers, label %event_extent"),
        ("preflight_start", "br label %preflight"), ("events_exhausted", "br label %segment"),
        ("segment_ready_future", "br label %segment"),
        ("badframes", "ret i32 2"), ("badevents", "ret i32 4"), ("badbuffers", "ret i32 3"), ("done", "ret i32 0"),
    ] { anchor(root, ENTRY, block, line, &chain, result); }
    for (block, prefix, bound) in [
        ("header", "%magiceq = icmp eq i32 %magic, ", public::MAGIC),
        ("header", "%tageq = icmp eq i32 %tag, ", result.layout.fingerprint),
        ("preflight", "%pre_indexok = icmp ult i32 %pre_index, ", result.plan.parameter_initial.len() as u32),
        ("consume_event", "%indexok = icmp ult i32 %index, ", result.plan.parameter_initial.len() as u32),
    ] { anchor(root, ENTRY, block, &format!("{prefix}{bound}"), &chain, result); }
    if let Some(body) = definitions.get(BODY) {
        let body_chain = vec![ENTRY.to_owned(), BODY.to_owned()];
        if body.header != "define internal void @mq_public_body_v1(ptr %context, ptr %parameters, ptr %block) alwaysinline strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {" {
            result.issue(Status::Unknown, BODY, body.line, &body_chain, "private body signature/FP contract differs");
        }
        for (block, line) in [
            ("entry", "%frames32 = load i32, ptr %frames_ptr, align 4"),
            ("entry", "%empty = icmp eq i32 %frames32, 0"),
            ("entry", "br i1 %empty, label %done, label %setup"),
            ("setup", "%frames = zext i32 %frames32 to i64"),
            ("setup", "br label %loop"),
            ("loop", "%frame = phi i64 [ 0, %setup ], [ %next, %loop ]"),
            ("loop", "%next = add nuw i64 %frame, 1"),
            ("loop", "%more = icmp ult i64 %next, %frames"),
            ("loop", "br i1 %more, label %loop, label %restore"),
            ("setup", "call void asm sideeffect \"stmxcsr $0\", \"=*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp"),
            ("setup", "call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpmode) strictfp"),
            ("restore", "call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp"),
            ("restore", "br label %done"), ("done", "ret void"),
        ] { anchor(body, BODY, block, line, &body_chain, result); }
        for kind in ["mxcsr-save", "mxcsr-working-mode", "mxcsr-restore"] {
            if result.effects.iter().filter(|effect| effect.function == BODY && effect.kind == kind).count() != 1 {
                result.issue(Status::Unknown, BODY, body.line, &body_chain, "private scoped MXCSR save/work/restore count differs");
            }
        }
        for line in [
            format!("%fpsaved = getelementptr i8, ptr %context, i64 {}", result.layout.saved_mode_offset(&result.plan)),
            format!("%fpmode = getelementptr i8, ptr %context, i64 {}", result.layout.mode_offset(&result.plan)),
            format!("store volatile i32 {}, ptr %fpmode, align 4", crate::plan::FP_MODE),
        ] { anchor(body, BODY, "setup", &line, &body_chain, result); }
        if matches!(result.profile, EventProfile::GeneratorTableRings) {
            let fields = [
                ("entry", "%frames_ptr = getelementptr i8, ptr %block, i64 16"),
                ("setup", "%output_field = getelementptr i8, ptr %block, i64 8"),
                ("setup", "%rate_ptr = getelementptr i8, ptr %block, i64 20"),
            ];
            for (block, text) in fields {
                anchor(body, BODY, block, text, &body_chain, result);
            }
            for (line, block, text) in &body.instructions {
                if has_operand(text, "%block") && !fields.contains(&(*block, *text)) {
                    result.issue(Status::Unknown, BODY, *line, &body_chain, "unexpected block operand in the input-free body");
                }
            }
        }
    }
}

fn has_operand(instruction: &str, value: &str) -> bool {
    instruction.split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '%' | '_' | '.' | '-' | '$')))
        .any(|token| token == value)
}

fn template(function: &Function<'_>, name: &str, initial_block: &str, text: &str, chain: &[String], result: &mut ProcessingAnalysis) {
    let mut block = initial_block;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(label) = line.strip_suffix(':') { block = label; }
        else { anchor(function, name, block, line, chain, result); }
    }
}

fn anchor(function: &Function<'_>, function_name: &str, block: &str, text: &str, chain: &[String], result: &mut ProcessingAnalysis) {
    if !function.blocks.get(block).is_some_and(|lines| lines.contains(&text)) {
        result.issue(Status::Unknown, function_name, function.line, chain, &format!("missing or changed generator guard/progress anchor in {block}: {text}"));
    }
}

#[cfg(test)]
fn inspect_changed(base: &ProcessingAnalysis, ir: &str) -> ProcessingAnalysis {
    let mut result = ProcessingAnalysis { module_ir: ir.into(), status: Status::Permitted, effects: Vec::new(),
        call_edges: Vec::new(), diagnostics: Vec::new(), fixed_ir_allocation_bytes: 0,
        fixed_ir_allocation_accounting_complete: true, ..base.clone() };
    inspect(&mut result);
    result
}

#[cfg(test)]
#[path = "processing_tests.rs"]
mod tests;
