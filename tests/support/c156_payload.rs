use musicalqcompiler::{plan::{BooleanOp, Comparison, Instruction, Plan, ScalarType, FP_MODE}, native_public::PublicEncoding};
use musicalqlang::ir::{Op, Program, Slot, Type};
use std::fmt::Write as _;
use super::SOURCE;

const EXPORTS: [&str; 10] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param",
    "aud_process", "aud_query_events", "aud_process_events", "aud_completion_info_v1", "aud_completion_read_v1"];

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
        Op::Input(_) => panic!("input channel outside the closed input-free F03 source profile"),
        Op::SampleRate => ("sample_rate", None, vec![], None, None, None, None),
        Op::Parameter(i) => ("parameter", None, vec![], None, Some(*i), None, None),
        Op::State(i) => ("state", None, vec![], None, Some(*i), None, None),
        Op::Unary(op, a) => ("unary", Some(op), vec![*a], None, None, None, None),
        Op::Binary(op, a, b) => ("binary", Some(op), vec![*a, *b], None, None, None, None),
        Op::Select(a, b, c) => ("select", None, vec![*a, *b, *c], None, None, None, None),
        Op::ToF32(a) => ("to_f32", None, vec![*a], None, None, None, None),
        Op::Tap(d, i) => ("tap", None, vec![*i], None, None, Some(*d), None),
        Op::TableRead { resource, index } => ("table_read", None, vec![*index], None, None, None, Some(*resource)),
        Op::HostTime(_) | Op::SampleRead { .. } | Op::ScratchRead { .. } =>
            panic!("host context or instance resources outside the closed F03 source profile"),
        Op::TableReadWrap { .. } | Op::TableLerpWrap { .. } | Op::TableCycle { .. } =>
            panic!("periodic resources outside the closed F03 source profile"),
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
        Instruction::TableReadWrap { .. } | Instruction::TableLerpWrap { .. } | Instruction::TableCycle { .. }
        | Instruction::Tap { .. } | Instruction::InputChannel(_) | Instruction::Unary(..) | Instruction::Pair(..) =>
            panic!("operator/resource/channel outside the closed F03 lowered profile"),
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
pub(super) fn program_json(p: &Program) -> String {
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
    format!("{{\"schema\":\"C156-f03-typed-program-v1\",\"name\":{},\"has_input\":{},\"nodes\":[{}],\"states\":{},\"parameters\":{},\"parameter_metadata\":[{metadata}],\"writes\":[{writes}],\"output\":{},\"completion\":{completion},\"delay_count\":{},\"delay_write_count\":{},\"voice_group_count\":{},\"table_count\":{},\"inputs\":[{}],\"outputs\":[{}]}}\n",
        q(&p.name), p.has_input(), p.nodes.iter().enumerate().map(|(i,n)| node(i,n)).collect::<Vec<_>>().join(","),
        slots(&p.states), slots(&p.params), p.outputs[0].node, p.delays.len(), p.delay_writes.len(), p.voices.len(), p.tables.len(),
        p.inputs.iter().map(|s| q(s)).collect::<Vec<_>>().join(","),
        p.outputs.iter().map(|o| format!("{{\"name\":{},\"node\":{}}}", q(&o.name), o.node)).collect::<Vec<_>>().join(","))
}
pub(super) fn plan_json(p: &Plan, types: &[ScalarType]) -> String {
    let completion = p.completion.map_or_else(|| "null".into(), |c| {
        let kinds = c.roots().iter().map(|i| types.get(*i).map_or_else(|| "null".into(), |t| q(scalar(*t)))).collect::<Vec<_>>().join(",");
        format!("{{\"complete\":{},\"on_token\":{},\"off_token\":{},\"on_parameter\":{},\"off_parameter\":{},\"roots\":{},\"root_types\":[{kinds}]}}",
            c.complete, c.on_token, c.off_token, c.on_parameter, c.off_parameter, numbers(&c.roots()))
    });
    format!("{{\"schema\":\"C156-f03-typed-plan-v1\",\"name\":{},\"has_input\":{},\"values\":[{}],\"state_initial_words\":{},\"state_types\":[{}],\"parameter_initial_words\":{},\"writes\":[{}],\"output\":{},\"completion\":{completion},\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"private_report_offset\":{},\"fp_mode\":{FP_MODE},\"table_count\":{},\"ring_delay_count\":{},\"channels\":{}}}\n",
        q(&p.name), p.has_input, p.values.iter().zip(types).enumerate().map(|(i,(n,t))| instruction(i,n,*t)).collect::<Vec<_>>().join(","),
        words(&p.state_initial), p.state_types.iter().map(|t| q(scalar(*t))).collect::<Vec<_>>().join(","), words(&p.parameter_initial),
        p.writes.iter().map(|(s,v)| format!("[{s},{v}]")).collect::<Vec<_>>().join(","), p.output, p.context_words(), p.saved_mode_offset(), p.mode_offset(),
        p.report_offset().map_or_else(|| "null".into(), |v| v.to_string()), p.tables.len(), p.delays.len(),
        p.channels.as_ref().map_or_else(|| "null".into(), |c| format!("{{\"inputs\":{},\"outputs\":{}}}", c.inputs, numbers(&c.outputs))))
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
pub(super) fn source_contract(p: &Program, plan: &Plan, types: &[ScalarType]) -> bool {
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
    p.name == "Latched" && plan.name == p.name && !p.has_input() && !plan.has_input && p.nodes.len() == 18
        && p.states.len() == 2 && p.params.len() == 3 && parameters && states && spans && completion && lowered
        && p.inputs.is_empty() && plan.channels.is_none() && plan.delays.is_empty() && p.tables.is_empty() && p.delays.is_empty() && p.delay_writes.is_empty() && p.voices.is_empty() && plan.tables.is_empty()
        && p.writes.len() == 2 && p.writes[0].slot == 0 && p.writes[0].value == 7 && p.writes[0].owner == "Latched"
        && p.writes[1].slot == 1 && p.writes[1].value == 12 && p.writes[1].owner == "Latched"
        && plan.state_initial == [0,0] && plan.parameter_initial == [0,0,0]
        && (plan.state_types.is_empty() || plan.state_types == [ScalarType::F32,ScalarType::F32])
        && plan.writes == [(0,7),(1,12)] && p.outputs.len() == 1 && p.outputs[0].name == "y" && p.outputs[0].node == 17 && plan.output == 17 && literal_graph(plan)
        && types.len() == 18 && [types[16],types[7],types[12]] == [ScalarType::Bool,ScalarType::F32,ScalarType::F32]
}
pub(super) fn functions(encoded: &PublicEncoding) -> String {
    format!("[{}]\n", encoded.functions.iter().map(|f| format!("{{\"name\":{},\"start\":{},\"end\":{},\"prolog_bytes\":{},\"stack_bytes\":{},\"epilog_start\":{}}}",
        q(f.name), f.start, f.end, f.prolog_bytes, f.stack_bytes, f.epilog_start.map_or_else(|| "null".into(), |v| v.to_string()))).collect::<Vec<_>>().join(","))
}
pub(super) fn encoding_contract(encoded: &PublicEncoding) -> bool {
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
