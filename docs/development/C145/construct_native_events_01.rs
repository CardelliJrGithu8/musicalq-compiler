//! C145 F03 Native event construction/data observation only.
//! The root supervisor owns tool jobs, source hashes and later admission.
//! This program never links, loads or executes returned machine instructions.
use musicalqcompiler::{module, plan::{BooleanOp, Comparison, Instruction, Plan, ScalarType, FP_MODE},
    public::{Layout, Storage}, native_public::PublicEncoding};
use musicalqlang::ir::{Op, Program, Slot, Type};
use std::{fmt::Write as _, fs::{self, OpenOptions}, io::{Read as _, Seek as _, SeekFrom, Write as _},
    panic::{catch_unwind, AssertUnwindSafe}, path::{Path, PathBuf}};

const SOURCE: &str = include_str!("F03-latched_01.aud");
const DESCRIPTOR: &[u8] = include_bytes!("F03-descriptor_baseline_01.bin");
const IDENTITY: &[u8] = include_bytes!("F03-identity_baseline_01.bin");
const REVISION: &str = "55551872c837bba9b8aef4390ea86ed459f607aa";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C145-f03-native-construction-01\outputs";
const FILE_CAP: usize = 1_048_576;
const TOTAL_CAP: usize = 4_194_304;
const MAX_FILES: usize = 32;
const REPORT_CAP: usize = 131_072;
const PREFIX_CAP: usize = 4096;
const TERMINAL_RESERVE: usize = REPORT_CAP + 2 * PREFIX_CAP;
const EXPORTS: [&str; 10] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param",
    "aud_process", "aud_query_events", "aud_process_events", "aud_completion_info_v1", "aud_completion_read_v1"];
const NAMES: [&str; 27] = ["source.aud", "FRONTEND_RESULT.txt", "PROGRAM_VERIFY.txt",
    "public-native-events.program.json", "PLAN_LOWER_RESULT.txt", "PLAN_VERIFY.txt", "PLAN_TYPES_RESULT.txt",
    "public-native-events.plan", "public-native-events.plan.json", "IDENTITY_RESULT.txt",
    "public-native-events.identity.bin", "DESCRIPTOR_RESULT.txt", "public-native-events.descriptor.bin",
    "LAYOUT_RESULT.txt", "LAYOUT_VERIFY.txt", "public-native-events.layout.json", "SOURCE_PLAN_OBSERVATION.json",
    "EMISSION_RESULT.txt", "public-native-events.bin", "public-native-events.obj", "public-native-events.s",
    "public-native-events.functions.json", "public-native-events.encoding.json", "EMISSION_REPORT_01.json",
    "ENCODING_CONTRACT_01.json", "REPORT_01.json", "VERDICT_01.txt"];

#[derive(Default)]
struct Calls { frontend: u32, program_verify: u32, lower: u32, plan_verify: u32, types: u32,
    dump: u32, identity: u32, descriptor: u32, layout: u32, layout_verify: u32, emit: u32 }
struct Evidence {
    output: PathBuf, owned: bool, stage: &'static str, used: usize, files: Vec<(&'static str, usize)>,
    calls: Calls, failed_write: Option<String>, checks: Vec<(&'static str, bool)>,
    encoding: Option<String>, functions: Option<String>, returned_encoding: bool,
}
impl Evidence {
    fn new() -> Self { Self { output: PathBuf::from(OUTPUT), owned: false, stage: "arguments-and-output",
        used: 0, files: vec![], calls: Calls::default(), failed_write: None, checks: vec![],
        encoding: None, functions: None, returned_encoding: false } }
    fn save(&mut self, name: &'static str, raw: &[u8]) -> Result<(), String> {
        let outcome = self.write(name, raw);
        if let Err(reason) = &outcome {
            if self.failed_write.is_none() { self.failed_write = Some(format!("{name}: attempted {} bytes; {reason}", raw.len())); }
        }
        outcome
    }
    fn write(&mut self, name: &'static str, raw: &[u8]) -> Result<(), String> {
        let terminal = matches!(name, "REPORT_01.json" | "VERDICT_01.txt" | "FAILURE_PREFIX_01.txt");
        let cap = if name == "REPORT_01.json" { REPORT_CAP }
            else if name == "VERDICT_01.txt" || name == "FAILURE_PREFIX_01.txt" { PREFIX_CAP } else { FILE_CAP };
        let next = self.used.checked_add(raw.len()).ok_or("aggregate byte overflow")?;
        let reserve = if terminal { 0 } else { TERMINAL_RESERVE };
        if !self.owned || name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || raw.len() > cap || next.checked_add(reserve).ok_or("terminal reserve overflow")? > TOTAL_CAP
            || self.files.len() >= if terminal { MAX_FILES } else { MAX_FILES - 3 } {
            return Err(format!("bounded owned publication refused: {name}, bytes={}", raw.len()));
        }
        ordinary_directory(&self.output)?;
        let path = self.output.join(name);
        let mut options = OpenOptions::new(); options.read(true).write(true).create_new(true);
        #[cfg(windows)] { use std::os::windows::fs::OpenOptionsExt; options.share_mode(1); }
        let mut file = options.open(&path).map_err(|e| format!("exclusive {name}: {e}"))?;
        file.write_all(raw).map_err(|e| format!("write {name}: {e}"))?;
        file.flush().map_err(|e| format!("flush {name}: {e}"))?;
        file.sync_all().map_err(|e| format!("sync {name}: {e}"))?;
        let before = file.metadata().map_err(|e| format!("metadata {name}: {e}"))?;
        if !ordinary_file(&before) || before.len() != raw.len() as u64 { return Err(format!("written extent/type {name}")); }
        file.seek(SeekFrom::Start(0)).map_err(|e| format!("seek {name}: {e}"))?;
        let mut actual = Vec::with_capacity(raw.len() + 1);
        (&mut file).take(raw.len() as u64 + 1).read_to_end(&mut actual).map_err(|e| format!("readback {name}: {e}"))?;
        let after = file.metadata().map_err(|e| format!("readback metadata {name}: {e}"))?;
        if actual != raw || after.len() != before.len() || after.modified().ok() != before.modified().ok() {
            return Err(format!("complete same-handle readback differs: {name}"));
        }
        drop(file);
        let observed = fs::symlink_metadata(&path).map_err(|e| format!("physical {name}: {e}"))?;
        if !ordinary_file(&observed) || observed.len() != raw.len() as u64 { return Err(format!("physical extent/type {name}")); }
        self.used = next; self.files.push((name, raw.len())); Ok(())
    }
    fn result<T: std::fmt::Debug>(&mut self, name: &'static str, value: &T) -> Result<(), String> {
        self.save(name, format!("{value:#?}\n").as_bytes())
    }
    fn check(&mut self, name: &'static str, value: bool) { self.checks.push((name, value)); }
}

fn ordinary_file(meta: &fs::Metadata) -> bool {
    if !meta.is_file() || meta.file_type().is_symlink() { return false; }
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if meta.file_attributes() & 0x400 != 0 { return false; } }
    true
}
fn ordinary_directory(path: &Path) -> Result<(), String> {
    for item in path.ancestors() {
        let meta = fs::symlink_metadata(item).map_err(|e| format!("ordinary directory {}: {e}", item.display()))?;
        if !meta.is_dir() || meta.file_type().is_symlink() { return Err("ordinary directory required".into()); }
        #[cfg(windows)] { use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 { return Err("non-reparse directory required".into()); } }
    }
    Ok(())
}
fn q(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() { match c {
        '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
        c if c < '\u{20}' => { write!(out, "\\u{:04x}", c as u32).unwrap(); }, c => out.push(c),
    }}
    out.push('"'); out
}
fn numbers(values: &[usize]) -> String { format!("[{}]", values.iter().map(usize::to_string).collect::<Vec<_>>().join(",")) }
fn words(values: &[u32]) -> String { format!("[{}]", values.iter().map(|v| format!("\"0x{v:08x}\"")).collect::<Vec<_>>().join(",")) }
fn kind(ty: Type) -> &'static str { match ty { Type::F32 => "f32", Type::Bool => "bool", Type::I32 => "i32" } }
fn scalar(ty: ScalarType) -> &'static str { match ty { ScalarType::F32 => "f32", ScalarType::Bool => "bool", ScalarType::I32 => "i32" } }
fn span(span: musicalqlang::Span) -> String {
    format!("{{\"start\":{},\"end\":{},\"source_fragment\":{}}}", span.start, span.end,
        SOURCE.get(span.start..span.end).map_or_else(|| "null".into(), q))
}
fn node(id: usize, n: &musicalqlang::ir::Node) -> String {
    let (tag, operator, operands, literal, slot, delay, resource):
        (&str, Option<&str>, Vec<usize>, Option<u32>, Option<usize>, Option<usize>, Option<u32>) = match &n.op {
        Op::Constant(v) => ("constant", None, vec![], Some(v.bits()), None, None, None),
        Op::Input => ("input", None, vec![], None, None, None, None),
        Op::SampleRate => ("sample_rate", None, vec![], None, None, None, None),
        Op::Parameter(i) => ("parameter", None, vec![], None, Some(*i), None, None),
        Op::State(i) => ("state", None, vec![], None, Some(*i), None, None),
        Op::Unary(op, a) => ("unary", Some(op), vec![*a], None, None, None, None),
        Op::Binary(op, a, b) => ("binary", Some(op), vec![*a, *b], None, None, None, None),
        Op::Select(a, b, c) => ("select", None, vec![*a, *b, *c], None, None, None, None),
        Op::ToF32(a) => ("to_f32", None, vec![*a], None, None, None, None),
        Op::Tap(d, i) => ("tap", None, vec![*i], None, None, Some(*d), None),
        Op::TableRead { resource, index } => ("table_read", None, vec![*index], None, None, None, Some(*resource)),
    };
    let optional = |v: Option<usize>| v.map_or_else(|| "null".into(), |x| x.to_string());
    format!("{{\"value\":{id},\"type\":{},\"rate\":{},\"owner\":{},\"span\":{},\"tag\":{},\"operator\":{},\"operands\":{},\"literal_word\":{},\"slot\":{},\"delay\":{},\"resource\":{}}}",
        q(kind(n.ty)), q(&format!("{:?}", n.rate)), n.owner.as_deref().map_or_else(|| "null".into(), q), span(n.span),
        q(tag), operator.map_or_else(|| "null".into(), q), numbers(&operands),
        literal.map_or_else(|| "null".into(), |v| format!("\"0x{v:08x}\"")), optional(slot), optional(delay),
        resource.map_or_else(|| "null".into(), |v| v.to_string()))
}
fn instruction(id: usize, n: &musicalqcompiler::plan::Located, ty: ScalarType) -> String {
    let (tag, operation, operands, literal, slot, resource):
        (&str, Option<String>, Vec<usize>, Option<u32>, Option<usize>, Option<u32>) = match &n.instruction {
        Instruction::Constant(v) => ("constant", None, vec![], Some(*v), None, None),
        Instruction::Input => ("input", None, vec![], None, None, None),
        Instruction::SampleRate => ("sample_rate", None, vec![], None, None, None),
        Instruction::Parameter(i) => ("parameter", None, vec![], None, Some(*i), None),
        Instruction::State(i) => ("state", None, vec![], None, Some(*i), None),
        Instruction::Neg(a) => ("neg", None, vec![*a], None, None, None),
        Instruction::Binary(op, a, b) => ("binary", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::BoolConstant(v) => ("bool_constant", None, vec![], Some(u32::from(*v)), None, None),
        Instruction::Compare(op, a, b) => ("compare", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::Not(a) => ("not", None, vec![*a], None, None, None),
        Instruction::Boolean(op, a, b) => ("boolean", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::Select(c, a, b) => ("select", None, vec![*c, *a, *b], None, None, None),
        Instruction::IntConstant(v) => ("int_constant", None, vec![], Some(*v as u32), None, None),
        Instruction::IntNeg(a) => ("int_neg", None, vec![*a], None, None, None),
        Instruction::IntBinary(op, a, b) => ("int_binary", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::IntCompare(op, a, b) => ("int_compare", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::ToF32(a) => ("to_f32", None, vec![*a], None, None, None),
        Instruction::TableRead { resource, index } => ("table_read", None, vec![*index], None, None, Some(*resource)),
    };
    format!("{{\"value\":{id},\"type\":{},\"span\":{},\"tag\":{},\"operator\":{},\"operands\":{},\"literal_word\":{},\"slot\":{},\"resource\":{}}}",
        q(scalar(ty)), span(n.span), q(tag), operation.as_deref().map_or_else(|| "null".into(), q), numbers(&operands),
        literal.map_or_else(|| "null".into(), |v| format!("\"0x{v:08x}\"")),
        slot.map_or_else(|| "null".into(), |v| v.to_string()), resource.map_or_else(|| "null".into(), |v| v.to_string()))
}
fn slots(values: &[Slot]) -> String {
    format!("[{}]", values.iter().enumerate().map(|(i, s)| format!("{{\"index\":{i},\"name\":{},\"owner\":{},\"type\":{},\"initial_word\":\"0x{:08x}\",\"span\":{}}}",
        q(&s.name), q(&s.owner), q(kind(s.initial.ty())), s.initial.bits(), span(s.span))).collect::<Vec<_>>().join(","))
}
fn program_json(p: &Program) -> String {
    let completion = p.completion.as_ref().map_or_else(|| "null".into(), |c| {
        let types = c.roots().iter().map(|i| p.nodes.get(*i).map_or_else(|| "null".into(), |n| q(kind(n.ty)))).collect::<Vec<_>>().join(",");
        format!("{{\"complete\":{},\"on_token\":{},\"off_token\":{},\"on_parameter\":{},\"off_parameter\":{},\"roots\":{},\"root_types\":[{types}],\"span\":{}}}",
            c.complete, c.on_token, c.off_token, c.on_parameter, c.off_parameter, numbers(&c.roots()), span(c.span))
    });
    let writes = p.writes.iter().enumerate().map(|(i, w)| format!("{{\"order\":{i},\"slot\":{},\"value\":{},\"owner\":{},\"span\":{}}}",
        w.slot, w.value, q(&w.owner), span(w.span))).collect::<Vec<_>>().join(",");
    let metadata = p.param_info.iter().map(|(i, m)| format!("{{\"index\":{i},\"id\":{},\"range_words\":{},\"steps\":{},\"log\":{},\"labels\":[{}],\"unit\":{},\"title\":{}}}",
        m.id.map_or_else(|| "null".into(), |v| v.to_string()), m.range.map_or_else(|| "null".into(), |(a,b)| words(&[a.to_bits(), b.to_bits()])),
        m.steps.map_or_else(|| "null".into(), |v| v.to_string()), m.log, m.labels.iter().map(|s| q(s)).collect::<Vec<_>>().join(","),
        m.unit.as_deref().map_or_else(|| "null".into(), q), m.title.as_deref().map_or_else(|| "null".into(), q))).collect::<Vec<_>>().join(",");
    format!("{{\"schema\":\"C145-f03-typed-program-v1\",\"name\":{},\"has_input\":{},\"nodes\":[{}],\"states\":{},\"parameters\":{},\"parameter_metadata\":[{metadata}],\"writes\":[{writes}],\"output\":{},\"completion\":{completion},\"delay_count\":{},\"delay_write_count\":{},\"voice_group_count\":{},\"table_count\":{}}}\n",
        q(&p.name), p.has_input, p.nodes.iter().enumerate().map(|(i,n)| node(i,n)).collect::<Vec<_>>().join(","),
        slots(&p.states), slots(&p.params), p.output, p.delays.len(), p.delay_writes.len(), p.voices.len(), p.tables.len())
}
fn plan_json(p: &Plan, types: &[ScalarType]) -> String {
    let completion = p.completion.map_or_else(|| "null".into(), |c| {
        let kinds = c.roots().iter().map(|i| types.get(*i).map_or_else(|| "null".into(), |t| q(scalar(*t)))).collect::<Vec<_>>().join(",");
        format!("{{\"complete\":{},\"on_token\":{},\"off_token\":{},\"on_parameter\":{},\"off_parameter\":{},\"roots\":{},\"root_types\":[{kinds}]}}",
            c.complete, c.on_token, c.off_token, c.on_parameter, c.off_parameter, numbers(&c.roots()))
    });
    format!("{{\"schema\":\"C145-f03-typed-plan-v1\",\"name\":{},\"has_input\":{},\"values\":[{}],\"state_initial_words\":{},\"state_types\":[{}],\"parameter_initial_words\":{},\"writes\":[{}],\"output\":{},\"completion\":{completion},\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"private_report_offset\":{},\"fp_mode\":{FP_MODE},\"table_count\":{}}}\n",
        q(&p.name), p.has_input, p.values.iter().zip(types).enumerate().map(|(i,(n,t))| instruction(i,n,*t)).collect::<Vec<_>>().join(","),
        words(&p.state_initial), p.state_types.iter().map(|t| q(scalar(*t))).collect::<Vec<_>>().join(","), words(&p.parameter_initial),
        p.writes.iter().map(|(s,v)| format!("[{s},{v}]")).collect::<Vec<_>>().join(","), p.output, p.context_words(), p.saved_mode_offset(), p.mode_offset(),
        p.report_offset().map_or_else(|| "null".into(), |v| v.to_string()), p.tables.len())
}
fn literal_graph(p: &Plan) -> bool {
    use Instruction as I;
    p.values.len() == 18 && p.values.iter().enumerate().all(|(i,n)| match i {
        0 => matches!(n.instruction, I::Parameter(0)), 1 => matches!(n.instruction, I::Parameter(1)),
        2 => matches!(n.instruction, I::Parameter(2)), 3 => matches!(n.instruction, I::State(0)),
        4 => matches!(n.instruction, I::State(1)), 5 | 8 | 13 | 17 => matches!(n.instruction, I::Constant(0)),
        6 => matches!(n.instruction, I::Compare(Comparison::Gt,2,5)),
        7 => matches!(n.instruction, I::Select(6,0,3)), 9 => matches!(n.instruction, I::Compare(Comparison::Gt,2,8)),
        10 => matches!(n.instruction, I::Compare(Comparison::Eq,1,7)),
        11 => matches!(n.instruction, I::Boolean(BooleanOp::And,9,10)),
        12 => matches!(n.instruction, I::Select(11,1,4)), 14 => matches!(n.instruction, I::Compare(Comparison::Ne,7,13)),
        15 => matches!(n.instruction, I::Compare(Comparison::Eq,7,12)),
        16 => matches!(n.instruction, I::Boolean(BooleanOp::And,14,15)), _ => false,
    })
}
fn source_contract(p: &Program, plan: &Plan, types: &[ScalarType]) -> bool {
    let completion = p.completion.as_ref().is_some_and(|c| c.roots() == [16,7,12] && c.on_parameter == 0 && c.off_parameter == 1
        && SOURCE.get(c.span.start..c.span.end).is_some());
    let lowered = plan.completion.is_some_and(|c| c.roots() == [16,7,12] && c.on_parameter == 0 && c.off_parameter == 1);
    let parameters = p.params.iter().zip(["Latched.on_id", "Latched.off_id", "Latched.confirm"]).enumerate().all(|(i,(s,name))|
        s.name == name && s.owner == "Latched" && s.initial.ty() == Type::F32 && s.initial.bits() == 0
        && p.param_info.get(&i).is_some_and(|m| m.id == Some(900+i as u32) && m.range.is_none() && m.steps.is_none()));
    let states = p.states.iter().zip(["Latched.seen_on", "Latched.seen_off"]).all(|(s,name)| s.name == name && s.owner == "Latched"
        && s.initial.ty() == Type::F32 && s.initial.bits() == 0);
    let spans = p.nodes.iter().map(|n| n.span).chain(p.params.iter().map(|s| s.span)).chain(p.states.iter().map(|s| s.span))
        .chain(p.writes.iter().map(|w| w.span)).chain(plan.values.iter().map(|v| v.span))
        .all(|s| SOURCE.get(s.start..s.end).is_some());
    p.name == "Latched" && plan.name == p.name && !p.has_input && !plan.has_input && p.nodes.len() == 18
        && p.states.len() == 2 && p.params.len() == 3 && parameters && states && spans && completion && lowered
        && p.tables.is_empty() && p.delays.is_empty() && p.delay_writes.is_empty() && p.voices.is_empty() && plan.tables.is_empty()
        && p.writes.len() == 2 && p.writes[0].slot == 0 && p.writes[0].value == 7 && p.writes[0].owner == "Latched"
        && p.writes[1].slot == 1 && p.writes[1].value == 12 && p.writes[1].owner == "Latched"
        && plan.state_initial == [0,0] && plan.parameter_initial == [0,0,0]
        && (plan.state_types.is_empty() || plan.state_types == [ScalarType::F32,ScalarType::F32])
        && plan.writes == [(0,7),(1,12)] && p.output == 17 && plan.output == 17 && literal_graph(plan)
        && types.len() == 18 && [types[16],types[7],types[12]] == [ScalarType::Bool,ScalarType::F32,ScalarType::F32]
}
fn functions(encoded: &PublicEncoding) -> String {
    format!("[{}]\n", encoded.functions.iter().map(|f| format!("{{\"name\":{},\"start\":{},\"end\":{},\"prolog_bytes\":{},\"stack_bytes\":{},\"epilog_start\":{}}}",
        q(f.name), f.start, f.end, f.prolog_bytes, f.stack_bytes, f.epilog_start.map_or_else(|| "null".into(), |v| v.to_string()))).collect::<Vec<_>>().join(","))
}
fn encoding_contract(encoded: &PublicEncoding) -> bool {
    let mut end = 0usize;
    let correct = encoded.functions.iter().zip(EXPORTS).all(|(f,name)| {
        let frame = match name { "aud_process" => 184, "aud_process_events" => 216, _ => 0 };
        let unwind = if frame == 0 { f.prolog_bytes == 0 && f.epilog_start.is_none() }
            else { f.prolog_bytes == 7 && f.epilog_start.is_some_and(|ep| ep >= f.start.saturating_add(7) && f.end.checked_sub(ep) == Some(8)) };
        let valid = f.name == name && f.start as usize == end && f.end > f.start && f.end as usize <= encoded.bytes.len()
            && f.stack_bytes == frame && unwind;
        end = f.end as usize; valid
    });
    encoded.functions.len() == 10 && correct && end == encoded.bytes.len() && !encoded.bytes.is_empty()
        && !encoded.object.is_empty() && !encoded.assembly.is_empty() && encoded.stack_bytes == 216
}
fn report(e: &Evidence, phase: &str, error: Option<&str>) -> String {
    let c = &e.calls;
    let files = e.files.iter().map(|(n,b)| format!("{{\"name\":{},\"bytes\":{b},\"same_handle_readback\":true}}", q(n))).collect::<Vec<_>>().join(",");
    let expected = NAMES.iter().map(|n| q(n)).collect::<Vec<_>>().join(",");
    let checks = e.checks.iter().map(|(n,v)| format!("{}:{v}",q(n))).collect::<Vec<_>>().join(",");
    let error_prefix = error.map(|s| prefix(s,PREFIX_CAP));
    format!("{{\"schema\":\"C145-f03-native-event-construction-report-v1\",\"phase\":{},\"stage\":{},\"output\":{},\"output_owned\":{},\"language_revision\":{},\"source_bytes\":{},\"expected_source_sha256\":\"3a1c6ad74a80588810a73864745d1c2cd46901f5c60272af92c2ba1583c1ecb8\",\"payload_files\":[{files}],\"payload_scope\":\"completed exclusive writes and same-handle readback; later terminal files and partial I/O require supervisor inventory\",\"expected_success_namespace\":[{expected}],\"namespace_scope\":\"consumer-only before later declared assembler/inspection products\",\"payload_bytes\":{},\"file_cap_bytes\":{FILE_CAP},\"aggregate_cap_bytes\":{TOTAL_CAP},\"file_count_cap\":{MAX_FILES},\"terminal_reserve_bytes\":{TERMINAL_RESERVE},\"first_failed_write\":{},\"checks\":{{{checks}}},\"returned_encoding\":{},\"encoding\":{},\"functions\":{},\"explicit_calls\":{{\"frontend_compile\":{},\"program_verify\":{},\"plan_lower\":{},\"plan_verify\":{},\"plan_value_types\":{},\"plan_dump\":{},\"module_identity\":{},\"module_descriptor\":{},\"layout_new\":{},\"layout_verify_program\":{},\"emit_native_completion_legacy_events\":{}}},\"counter_scope\":\"explicit consumer entrypoints only; facade/certificate/layout relowering and internal helpers are not globally instrumented\",\"artifact_build_calls\":0,\"public_build_calls\":0,\"nested_tool_commands\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"image_produced\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false,\"ordinary_exact_export_family_credit\":false,\"completion_requires\":\"exit0, exact complete final consumer namespace and independent supervisor review\",\"error_prefix\":{},\"error_utf8_bytes\":{},\"error_prefix_complete\":{},\"physical_hashes_owned_by_supervisor\":true}}\n",
        q(phase),q(e.stage),q(OUTPUT),e.owned,q(musicalqcompiler::LANGUAGE_REVISION),SOURCE.len(),e.used,
        e.failed_write.as_deref().map_or_else(|| "null".into(),q),e.returned_encoding,
        e.encoding.as_deref().unwrap_or("null"),e.functions.as_deref().unwrap_or("null"),
        c.frontend,c.program_verify,c.lower,c.plan_verify,c.types,c.dump,c.identity,c.descriptor,c.layout,c.layout_verify,c.emit,
        error_prefix.map_or_else(|| "null".into(),q),error.map_or(0,str::len),error.is_none_or(|s|s.len()<=PREFIX_CAP))
}
fn prefix(value: &str, cap: usize) -> &str { let mut end=value.len().min(cap); while !value.is_char_boundary(end) {end-=1;} &value[..end] }

fn construct(e: &mut Evidence) -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().collect();
    if !cfg!(all(target_os="windows",target_arch="x86_64")) || args.len()!=3 || args[1]!="--output"
        || PathBuf::from(&args[2]) != e.output || !e.output.is_absolute() { return Err("exact Windows x64 --output path required".into()); }
    ordinary_directory(&e.output)?;
    if fs::read_dir(&e.output).map_err(|x| x.to_string())?.next().is_some() { return Err("root-prepared output directory must be empty".into()); }
    e.owned=true;
    if SOURCE.len()!=634 || DESCRIPTOR.len()!=452 || IDENTITY.len()!=388 || musicalqcompiler::LANGUAGE_REVISION!=REVISION {
        return Err("exact frozen source/baseline extents and frontend revision required".into());
    }
    e.stage="source"; e.save("source.aud",SOURCE.as_bytes())?;
    e.stage="frontend-result";e.calls.frontend+=1;
    let frontend=musicalqlang::compile(SOURCE,None);e.result("FRONTEND_RESULT.txt",&frontend)?;
    let program=frontend.map_err(|x|format!("frontend refused: {x:?}"))?;
    e.calls.program_verify+=1;let verified=program.verify();e.result("PROGRAM_VERIFY.txt",&verified)?;
    e.save("public-native-events.program.json",program_json(&program).as_bytes())?;
    verified.map_err(|x|format!("Program verification refused: {x:?}"))?;
    e.stage="plan-lower-result";e.calls.lower+=1;
    let lowered=Plan::lower(&program);e.result("PLAN_LOWER_RESULT.txt",&lowered)?;
    let plan=lowered?;
    e.calls.plan_verify+=1;let verified=plan.verify();e.result("PLAN_VERIFY.txt",&verified)?;verified?;
    e.calls.types+=1;let typed=plan.value_types();e.result("PLAN_TYPES_RESULT.txt",&typed)?;let types=typed?;
    e.calls.dump+=1;let dump=plan.dump();e.save("public-native-events.plan",dump.as_bytes())?;
    e.save("public-native-events.plan.json",plan_json(&plan,&types).as_bytes())?;
    e.stage="identity-result";e.calls.identity+=1;
    let identity=module::identity(&plan);e.result("IDENTITY_RESULT.txt",&identity)?;let identity=identity?;
    e.save("public-native-events.identity.bin",&identity)?;
    e.stage="descriptor-result";e.calls.descriptor+=1;
    let descriptor=module::descriptor(&plan);e.result("DESCRIPTOR_RESULT.txt",&descriptor)?;let descriptor=descriptor?;
    e.save("public-native-events.descriptor.bin",&descriptor)?;
    e.stage="layout-result";e.calls.layout+=1;
    let layout=Layout::new(&program,&plan);e.result("LAYOUT_RESULT.txt",&layout)?;let layout=layout?;
    e.calls.layout_verify+=1;let verified=layout.verify_program(&program,&plan);e.result("LAYOUT_VERIFY.txt",&verified)?;
    let layout_json=format!("{{\"storage\":{},\"state_bytes\":{},\"parameter_offset\":{},\"public_report_offset\":{},\"context_words\":{},\"private_report_offset\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"frame_bytes\":{},\"predicted_event_frame_bytes\":{},\"fingerprint\":{},\"completion_binding_present\":{},\"compact_present\":{},\"actual_machine_stack_admitted\":false}}\n",
        q(&format!("{:?}",layout.storage)),layout.state_bytes,layout.parameter_offset,
        layout.completion_offset(&plan).map_or_else(||"null".into(),|x|x.to_string()),layout.context_words(&plan),
        layout.report_offset(&plan).map_or_else(||"null".into(),|x|x.to_string()),layout.saved_mode_offset(&plan),layout.mode_offset(&plan),
        layout.frame_bytes,layout.frame_bytes.saturating_add(32),layout.fingerprint,layout.completion_binding.is_some(),layout.compact.is_some());
    e.save("public-native-events.layout.json",layout_json.as_bytes())?;
    verified?;
    e.check("source_program_plan_literal_graph",source_contract(&program,&plan,&types));
    e.check("exact_descriptor_baseline",descriptor.as_slice()==DESCRIPTOR);
    e.check("exact_identity_baseline",identity.as_slice()==IDENTITY);
    e.check("certified_physical_layout",layout.storage==Storage::Legacy && layout.state_bytes==52 && layout.parameter_offset==24
        && layout.completion_offset(&plan)==Some(36) && layout.context_words(&plan)==26 && layout.report_offset(&plan)==Some(88)
        && layout.saved_mode_offset(&plan)==80 && layout.mode_offset(&plan)==84 && layout.frame_bytes==184
        && layout.fingerprint==0x00df_f015 && layout.compact.is_none() && layout.completion_binding.is_some() && FP_MODE==0x9fc0);
    let observations=format!("{{\"checks\":{{{}}},\"query_words_source_model\":[1,48,52,4,3,0,1,4096,0,0,8000,192000],\"completion_info_words_source_model\":[1,16,1,0,1,0],\"event_query_words_source_model\":[1,20,12,4,4096],\"query_models_executed\":false,\"source_completion_span\":{},\"scope\":\"source/Plan/layout expectations; no machine or host execution\"}}\n",
        e.checks.iter().map(|(n,v)|format!("{}:{v}",q(n))).collect::<Vec<_>>().join(","),
        program.completion.as_ref().map_or_else(||"null".into(),|c|span(c.span)));
    e.save("SOURCE_PLAN_OBSERVATION.json",observations.as_bytes())?;
    if !e.checks.iter().all(|(_,v)|*v) {return Err("frozen F03 source/Plan/layout/baseline contract differs; reached observations retained".into());}
    e.stage="native-event-emission-result";e.calls.emit+=1;
    let emitted=musicalqcompiler::emit_native_completion_legacy_events(&program);
    let summary=match &emitted { Ok(v)=>format!("Ok(PublicEncoding lengths: instructions={}, object={}, assembly={}, functions={}, stack_bytes={})\n",v.bytes.len(),v.object.len(),v.assembly.len(),v.functions.len(),v.stack_bytes), Err(x)=>format!("Err({x:?})\n") };
    e.save("EMISSION_RESULT.txt",summary.as_bytes())?;
    let encoded=emitted?;e.returned_encoding=true;
    let manifest=functions(&encoded);e.functions=Some(manifest.trim_end().to_owned());
    let encoding=format!("{{\"instruction_bytes\":{},\"object_bytes\":{},\"assembly_utf8_bytes\":{},\"function_count\":{},\"stack_bytes\":{},\"bytes_format\":\"x86-64 machine instruction bytes, not bytecode\",\"returned_object_transformation\":\"none\",\"returned_assembly_transformation\":\"none\",\"decoded_no_call_proof\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        encoded.bytes.len(),encoded.object.len(),encoded.assembly.len(),encoded.functions.len(),encoded.stack_bytes);
    e.encoding=Some(encoding.trim_end().to_owned());
    for (name,raw) in [("public-native-events.bin",encoded.bytes.as_slice()),("public-native-events.obj",encoded.object.as_slice()),
        ("public-native-events.s",encoded.assembly.as_bytes()),("public-native-events.functions.json",manifest.as_bytes()),
        ("public-native-events.encoding.json",encoding.as_bytes())] {e.stage=name;e.save(name,raw)?;}
    e.stage="encoding-observation-before-verdict";
    e.save("EMISSION_REPORT_01.json",report(e,"ENCODING_OBSERVATION_BEFORE_CHECKS",None).as_bytes())?;
    let valid=encoding_contract(&encoded);
    e.save("ENCODING_CONTRACT_01.json",format!("{{\"ten_contiguous_functions_and_declared_frames\":{valid},\"scope\":\"returned data contract; no independent raw-machine admission\"}}\n").as_bytes())?;
    e.check("returned_encoding_function_contract",valid);
    if !valid {return Err("returned ten-function/extent/frame contract differs; all reached raw encoding retained".into());}
    e.stage="construction-checks-complete";Ok(())
}

fn main() -> Result<(), &'static str> {
    let mut evidence=Evidence::new();
    let outcome=catch_unwind(AssertUnwindSafe(||construct(&mut evidence)));
    let mut error=match outcome { Ok(Ok(()))=>None,Ok(Err(e))=>Some(e),Err(p)=>Some(format!("consumer panic: {}",p.downcast_ref::<String>().map(String::as_str).or_else(||p.downcast_ref::<&str>().copied()).unwrap_or("non-string panic"))) };
    if evidence.owned {
        if let Some(reason)=&error {
            let raw=format!("C145_CONSTRUCTION_FAILURE_PREFIX\n{}\nfull_error_utf8_bytes={}\nprefix_complete={}\n",prefix(reason,3500),reason.len(),reason.len()<=3500);
            if let Err(e)=evidence.save("FAILURE_PREFIX_01.txt",raw.as_bytes()) {error=Some(format!("{}; failure-prefix publication: {e}",error.as_deref().unwrap_or("failure")));}
        }
        let phase=if error.is_none(){"C145_NATIVE_EVENT_CONSTRUCTION_OBSERVED"}else{"C145_NATIVE_EVENT_CONSTRUCTION_FAILED"};
        let raw=report(&evidence,phase,error.as_deref());
        if raw.len()>REPORT_CAP {error=Some("complete final consumer report exceeds reserved cap; no completion claimed".into());}
        else if let Err(e)=evidence.save("REPORT_01.json",raw.as_bytes()) {error=Some(format!("final report publication: {e}"));}
        else {
            let verdict=if error.is_none(){b"C145_NATIVE_EVENT_CONSTRUCTION_CORE_PASS\n".as_slice()}else{b"C145_NATIVE_EVENT_CONSTRUCTION_FAILED\n".as_slice()};
            if let Err(e)=evidence.save("VERDICT_01.txt",verdict) {error=Some(format!("final verdict publication: {e}"));}
            else if std::io::stdout().write_all(raw.as_bytes()).and_then(|_|std::io::stdout().flush()).is_ok() {
                return if error.is_none(){Ok(())}else{Err("C145_CONSUMER_FAILED_SEE_RETAINED_EVIDENCE")};
            } else {error=Some("complete stdout delivery failed".into());}
        }
    }
    let failure=format!("{{\"schema\":\"C145-consumer-terminal-publication-failure-v1\",\"stage\":{},\"output_owned\":{},\"error_prefix\":{},\"complete_consumer_report_delivered\":false,\"machine_admission\":false,\"runtime_admission\":false}}\n",
        q(evidence.stage),evidence.owned,q(prefix(error.as_deref().unwrap_or("entry failure"),PREFIX_CAP)));
    let _=std::io::stdout().write_all(failure.as_bytes());let _=std::io::stdout().flush();Err("C145_CONSUMER_TERMINAL_PUBLICATION_FAILED")
}
