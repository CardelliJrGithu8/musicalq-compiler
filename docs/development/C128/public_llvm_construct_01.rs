use musicalqcompiler::{module, public::{self, Layout, Storage}, plan::{Arithmetic, Comparison, Instruction, Plan, ScalarType, FP_MODE}};
use musicalqlang::ir::{Op, Program, Type, Value};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;
use std::process::ExitCode;

const SOURCE: &str = include_str!("../C123/fixtures/public_child_delay_01.aud");
const SOURCE_PATH: &str = "docs/development/C123/fixtures/public_child_delay_01.aud";
const ENTRY: &str = "Parent";
const LANGUAGE_REVISION: &str = "55551872c837bba9b8aef4390ea86ed459f607aa";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C128-llvm-construction-01\payload";
const PAYLOAD_CAP: usize = 2 * 1024 * 1024;
const REPORT_CAP: usize = 64 * 1024;
const ERROR_PREFIX_CAP: usize = 1024;
const TOTAL_CAP: usize = 8 * 1024 * 1024;
const EXPECTED_SUCCESS_NAMESPACE: [&str; 9] = [
    "source.aud", "public-llvm.program.txt", "public-llvm.plan", "public-llvm.program.json",
    "public-llvm.plan.json", "public-llvm.layout.json", "public-llvm.descriptor.bin", "public-llvm.ll", "REPORT_01.json",
];

#[derive(Default)]
struct Evidence {
    stage: &'static str,
    owned_output: bool,
    calls: [usize; 7],
    payloads: Vec<(&'static str, usize)>,
    published_bytes: usize,
    program: Option<String>,
    plan: Option<String>,
    joins: Option<String>,
    descriptor: Option<String>,
    layout: Option<String>,
    llvm_ir: Option<String>,
    program_debug_bytes: Option<usize>,
    plan_dump_bytes: Option<usize>,
    ir_utf8_bytes: Option<usize>,
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn words(values: &[u32]) -> String {
    format!("[{}]", values.iter().map(|value| format!("\"0x{value:08x}\"")).collect::<Vec<_>>().join(","))
}

fn integers(values: &[usize]) -> String {
    format!("[{}]", values.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
}

fn writes(values: &[(usize, usize)]) -> String {
    format!("[{}]", values.iter().map(|(slot, value)| format!("{{\"slot\":{slot},\"value\":{value}}}")).collect::<Vec<_>>().join(","))
}

fn kind(value: Type) -> &'static str {
    match value { Type::F32 => "f32", Type::I32 => "i32", Type::Bool => "bool" }
}

fn scalar(value: ScalarType) -> &'static str {
    match value { ScalarType::F32 => "f32", ScalarType::I32 => "i32", ScalarType::Bool => "bool" }
}

fn span_json(span: musicalqlang::Span) -> String {
    format!("{{\"start\":{},\"end\":{},\"source_fragment\":{}}}", span.start, span.end,
        SOURCE.get(span.start..span.end).map_or_else(|| "null".into(), quoted))
}

fn node_json(id: usize, node: &musicalqlang::ir::Node) -> String {
    let (tag, operator, operands, literal, slot, delay, resource):
        (&str, Option<&str>, Vec<usize>, Option<u32>, Option<usize>, Option<usize>, Option<u32>) = match &node.op {
        Op::Constant(value) => ("constant", None, vec![], Some(value.bits()), None, None, None),
        Op::Input => ("input", None, vec![], None, None, None, None),
        Op::SampleRate => ("sample_rate", None, vec![], None, None, None, None),
        Op::Parameter(slot) => ("parameter", None, vec![], None, Some(*slot), None, None),
        Op::State(slot) => ("state", None, vec![], None, Some(*slot), None, None),
        Op::Unary(op, a) => ("unary", Some(op), vec![*a], None, None, None, None),
        Op::Binary(op, a, b) => ("binary", Some(op), vec![*a, *b], None, None, None, None),
        Op::Select(c, a, b) => ("select", None, vec![*c, *a, *b], None, None, None, None),
        Op::ToF32(a) => ("to_f32", None, vec![*a], None, None, None, None),
        Op::Tap(delay, index) => ("tap", None, vec![*index], None, None, Some(*delay), None),
        Op::TableRead { resource, index } => ("table_read", None, vec![*index], None, None, None, Some(*resource)),
    };
    let number = |value: Option<usize>| value.map_or_else(|| "null".into(), |value| value.to_string());
    format!("{{\"value\":{id},\"type\":{},\"rate\":{},\"owner\":{},\"span\":{},\"tag\":{},\"operator\":{},\"operands\":{},\"literal_word\":{},\"slot\":{},\"delay\":{},\"resource\":{}}}",
        quoted(kind(node.ty)), quoted(&format!("{:?}", node.rate)), node.owner.as_deref().map_or_else(|| "null".into(), quoted),
        span_json(node.span), quoted(tag), operator.map_or_else(|| "null".into(), quoted), integers(&operands),
        literal.map_or_else(|| "null".into(), |value| format!("\"0x{value:08x}\"")), number(slot), number(delay),
        resource.map_or_else(|| "null".into(), |value| value.to_string()))
}

fn instruction_json(id: usize, located: &musicalqcompiler::plan::Located, ty: ScalarType) -> String {
    let (tag, operation, operands, literal, slot, resource):
        (&str, Option<String>, Vec<usize>, Option<u32>, Option<usize>, Option<u32>) = match &located.instruction {
        Instruction::Constant(value) => ("constant", None, vec![], Some(*value), None, None),
        Instruction::Input => ("input", None, vec![], None, None, None),
        Instruction::SampleRate => ("sample_rate", None, vec![], None, None, None),
        Instruction::Parameter(slot) => ("parameter", None, vec![], None, Some(*slot), None),
        Instruction::State(slot) => ("state", None, vec![], None, Some(*slot), None),
        Instruction::Neg(a) => ("neg", None, vec![*a], None, None, None),
        Instruction::Binary(op, a, b) => ("binary", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::BoolConstant(value) => ("bool_constant", None, vec![], Some(u32::from(*value)), None, None),
        Instruction::Compare(op, a, b) => ("compare", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::Not(a) => ("not", None, vec![*a], None, None, None),
        Instruction::Boolean(op, a, b) => ("boolean", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::Select(c, a, b) => ("select", None, vec![*c, *a, *b], None, None, None),
        Instruction::IntConstant(value) => ("int_constant", None, vec![], Some(*value as u32), None, None),
        Instruction::IntNeg(a) => ("int_neg", None, vec![*a], None, None, None),
        Instruction::IntBinary(op, a, b) => ("int_binary", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::IntCompare(op, a, b) => ("int_compare", Some(format!("{op:?}")), vec![*a, *b], None, None, None),
        Instruction::ToF32(a) => ("to_f32", None, vec![*a], None, None, None),
        Instruction::TableRead { resource, index } => ("table_read", None, vec![*index], None, None, Some(*resource)),
    };
    format!("{{\"value\":{id},\"type\":{},\"span\":{},\"tag\":{},\"operation\":{},\"operands\":{},\"literal_word\":{},\"slot\":{},\"resource\":{}}}",
        quoted(scalar(ty)), span_json(located.span), quoted(tag), operation.as_deref().map_or_else(|| "null".into(), quoted), integers(&operands),
        literal.map_or_else(|| "null".into(), |value| format!("\"0x{value:08x}\"")),
        slot.map_or_else(|| "null".into(), |value| value.to_string()), resource.map_or_else(|| "null".into(), |value| value.to_string()))
}

fn observations(program: &Program, plan: &Plan, evidence: &mut Evidence) -> Result<bool, String> {
    let types = plan.value_types()?;
    let nodes = program.nodes.iter().enumerate().map(|(id, node)| node_json(id, node)).collect::<Vec<_>>().join(",");
    let values = plan.values.iter().zip(&types).enumerate().map(|(id, (located, ty))|
        instruction_json(id, located, *ty)).collect::<Vec<_>>().join(",");
    let slots = |values: &[musicalqlang::ir::Slot]| values.iter().enumerate().map(|(index, slot)| {
        format!("{{\"index\":{index},\"name\":{},\"owner\":{},\"type\":{},\"initial_word\":\"0x{:08x}\",\"span\":{}}}",
            quoted(&slot.name), quoted(&slot.owner), quoted(kind(slot.initial.ty())), slot.initial.bits(), span_json(slot.span))
    }).collect::<Vec<_>>().join(",");
    let mut bases = Vec::new();
    let mut state_end = program.states.len();
    let mut shifts = 0usize;
    for delay in &program.delays {
        bases.push(state_end);
        state_end = state_end.checked_add(delay.capacity as usize).ok_or("state extent overflow")?;
        shifts = shifts.checked_add((delay.capacity as usize).checked_sub(1).ok_or("zero delay capacity")?).ok_or("shift extent overflow")?;
    }
    let delays = program.delays.iter().enumerate().map(|(index, delay)| {
        format!("{{\"index\":{index},\"name\":{},\"owner\":{},\"capacity\":{},\"base_state_word\":{},\"span\":{}}}",
            quoted(&delay.name), quoted(&delay.owner), delay.capacity, bases[index], span_json(delay.span))
    }).collect::<Vec<_>>().join(",");
    let source_writes = |values: &[musicalqlang::ir::Write]| values.iter().enumerate().map(|(order, value)| {
        format!("{{\"order\":{order},\"slot\":{},\"value\":{},\"owner\":{},\"span\":{}}}",
            value.slot, value.value, quoted(&value.owner), span_json(value.span))
    }).collect::<Vec<_>>().join(",");
    let mut tap_rows = Vec::new();
    let mut taps = Vec::new();
    for (id, node) in program.nodes.iter().enumerate() {
        if let Op::Tap(delay, index) = node.op {
            let distance = match program.nodes.get(index).map(|node| &node.op) {
                Some(Op::Constant(Value::I32(value))) => Some(*value), _ => None,
            };
            let slot = distance.filter(|distance| *distance >= 1).and_then(|distance|
                bases.get(delay).and_then(|base| base.checked_add(distance as usize - 1)));
            tap_rows.push(format!("{{\"frontend_value\":{id},\"delay\":{delay},\"index_value\":{index},\"resolved_distance\":{},\"expected_state_word\":{},\"actual_lowered_instruction\":{}}}",
                distance.map_or_else(|| "null".into(), |value| value.to_string()), slot.map_or_else(|| "null".into(), |value| value.to_string()),
                plan.values.get(id).map_or_else(|| "null".into(), |value| quoted(&format!("{:?}", value.instruction)))));
            taps.push((id, delay, index, distance, slot));
        }
    }
    evidence.program = Some(format!("{{\"name\":{},\"has_input\":{},\"node_count\":{},\"nodes\":[{nodes}],\"parameters\":[{}],\"states\":[{}],\"delays\":[{delays}],\"user_writes\":[{}],\"delay_writes\":[{}],\"taps\":[{}],\"table_count\":{},\"voice_group_count\":{},\"completion_present\":{},\"output\":{}}}",
        quoted(&program.name), program.has_input, program.nodes.len(), slots(&program.params), slots(&program.states),
        source_writes(&program.writes), source_writes(&program.delay_writes), tap_rows.join(","),
        program.tables.len(), program.voices.len(), program.completion.is_some(), program.output));
    evidence.plan = Some(format!("{{\"name\":{},\"has_input\":{},\"value_count\":{},\"values\":[{values}],\"state_count\":{},\"parameter_count\":{},\"state_initial_words\":{},\"parameter_initial_words\":{},\"state_types\":[{}],\"writes\":{},\"output\":{},\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"fp_mode\":{FP_MODE},\"table_count\":{},\"completion_present\":{}}}",
        quoted(&plan.name), plan.has_input, plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len(), words(&plan.state_initial),
        words(&plan.parameter_initial), plan.state_types.iter().map(|value| quoted(scalar(*value))).collect::<Vec<_>>().join(","),
        writes(&plan.writes), plan.output, plan.context_words(), plan.saved_mode_offset(), plan.mode_offset(), plan.tables.len(), plan.completion.is_some()));
    let expected_banks = [("Parent.root", "Parent", 1u32), ("Parent.b.inner.memory", "Parent.b.inner", 3), ("Parent.a.memory", "Parent.a", 1)];
    let shape = program.name == ENTRY && plan.name == program.name && program.has_input && plan.has_input
        && program.nodes.len() == 15 && plan.values.len() == 17
        && program.params.len() == 1 && program.states.len() == 1 && program.delays.len() == expected_banks.len()
        && program.writes.len() == 1 && program.delay_writes.len() == expected_banks.len() && taps.len() == expected_banks.len()
        && program.tables.is_empty() && program.voices.is_empty() && program.completion.is_none()
        && plan.tables.is_empty() && plan.completion.is_none();
    let declarations = shape && program.states[0].name == "Parent.held" && program.states[0].owner == ENTRY
        && program.states[0].initial.ty() == Type::F32 && program.states[0].initial.bits() == 0x3e80_0000
        && program.params[0].name == "Parent.gain" && program.params[0].owner == ENTRY
        && program.params[0].initial.ty() == Type::F32 && program.params[0].initial.bits() == 0x3f00_0000
        && program.delays.iter().zip(expected_banks).all(|(actual, (name, owner, capacity))|
            actual.name == name && actual.owner == owner && actual.capacity == capacity);
    let all_spans = program.nodes.iter().map(|value| value.span).chain(program.states.iter().map(|value| value.span))
        .chain(program.params.iter().map(|value| value.span)).chain(program.delays.iter().map(|value| value.span)).chain(program.writes.iter().map(|value| value.span))
        .chain(program.delay_writes.iter().map(|value| value.span)).chain(plan.values.iter().map(|value| value.span))
        .all(|span| SOURCE.get(span.start..span.end).is_some());
    let preserved = program.nodes.iter().enumerate().all(|(id, node)| {
        let Some(located) = plan.values.get(id) else { return false; };
        let same = match (&node.op, &located.instruction) {
            (Op::Constant(Value::F32(a)), Instruction::Constant(b)) => a.to_bits() == *b,
            (Op::Constant(Value::I32(a)), Instruction::IntConstant(b)) => a == b,
            (Op::Input, Instruction::Input) => true,
            (Op::State(a), Instruction::State(b)) => a == b,
            (Op::Parameter(a), Instruction::Parameter(b)) => a == b,
            (Op::Tap(delay, index), Instruction::State(slot)) => match program.nodes.get(*index).map(|node| &node.op) {
                Some(Op::Constant(Value::I32(distance))) if *distance >= 1 && *distance as u32 <= program.delays[*delay].capacity =>
                    bases[*delay].checked_add(*distance as usize - 1) == Some(*slot), _ => false,
            },
            (Op::Binary(op, a, b), Instruction::Binary(actual, x, y)) => a == x && b == y
                && matches!((op.as_str(), *actual), ("+", Arithmetic::Add) | ("*", Arithmetic::Mul)),
            (Op::Binary(op, a, b), Instruction::Compare(Comparison::Gt, x, y)) => op == ">" && a == x && b == y,
            (Op::Select(c, a, b), Instruction::Select(x, y, z)) => c == x && a == y && b == z,
            _ => false,
        };
        same && located.span == node.span && types.get(id).is_some_and(|ty| scalar(*ty) == kind(node.ty))
    });
    let mut expected_writes = program.writes.iter().map(|write| (write.slot, write.value)).collect::<Vec<_>>();
    let mut appended = program.nodes.len();
    let mut shifts_retained = true;
    for (delay, declaration) in program.delays.iter().enumerate() {
        if let Some(write) = program.delay_writes.iter().find(|write| write.slot == delay) {
            expected_writes.push((bases[delay], write.value));
            for age in 1..declaration.capacity as usize {
                shifts_retained &= plan.values.get(appended).is_some_and(|value|
                    matches!(value.instruction, Instruction::State(slot) if slot == bases[delay] + age - 1) && value.span == declaration.span);
                expected_writes.push((bases[delay] + age, appended));
                appended = appended.checked_add(1).ok_or("appended value extent overflow")?;
            }
        } else { shifts_retained = false; }
    }
    let expansion = state_end == 6 && plan.state_initial == [0x3e80_0000, 0, 0, 0, 0, 0]
        && plan.state_types == vec![ScalarType::F32; 6] && plan.parameter_initial == [0x3f00_0000]
        && plan.values.len() == program.nodes.len().checked_add(shifts).ok_or("frontend extent overflow")?
        && appended == plan.values.len() && plan.writes == expected_writes && plan.output == program.output;
    let tap_order = taps.iter().enumerate().all(|(delay, (_, actual, _, distance, _))|
        *actual == delay && *distance == Some(expected_banks.get(delay).map_or(0, |value| value.2 as i32)));
    let input = |id: usize| matches!(program.nodes.get(id).map(|node| &node.op), Some(Op::Input));
    let literal = |id: usize, bits: u32| matches!(program.nodes.get(id).map(|node| &node.op), Some(Op::Constant(Value::F32(value))) if value.to_bits() == bits);
    let parameter = |id: usize| matches!(program.nodes.get(id).map(|node| &node.op), Some(Op::Parameter(0)));
    let gain_drive = |id: usize| match program.nodes.get(id).map(|node| &node.op) {
        Some(Op::Binary(op, a, b)) => op == "*" && input(*a) && parameter(*b), _ => false,
    };
    let drives = program.nodes.iter().enumerate().filter_map(|(id, _)| gain_drive(id).then_some(id)).collect::<Vec<_>>();
    let gain_values = program.nodes.iter().enumerate().filter_map(|(id, _)| parameter(id).then_some(id)).collect::<Vec<_>>();
    let shared_drive = drives.len() == 1 && program.delay_writes.iter().filter(|write| write.slot < 2)
        .all(|write| write.value == drives[0]) && program.delay_writes.iter().filter(|write| write.slot < 2).count() == 2;
    let gain_dependency = gain_values.len() == 1 && drives.len() == 1
        && matches!(plan.values.get(gain_values[0]).map(|value| &value.instruction), Some(Instruction::Parameter(0)))
        && matches!(plan.values.get(drives[0]).map(|value| &value.instruction), Some(Instruction::Binary(Arithmetic::Mul, a, b)) if input(*a) && *b == gain_values[0]);
    let mut commit_rows = Vec::new();
    let eager_writes = declarations && program.writes[0].slot == 0 && program.writes[0].owner == ENTRY && input(program.writes[0].value)
        && program.delays.iter().enumerate().all(|(delay, declaration)| {
            let Some(write) = program.delay_writes.iter().find(|write| write.slot == delay) else { return false; };
            let operand_ok = if delay == 2 { input(write.value) } else { gain_drive(write.value) };
            commit_rows.push(format!("{{\"delay\":{delay},\"owner\":{},\"source_value\":{},\"head_state_word\":{},\"eager_operand_matches_source\":{operand_ok}}}",
                quoted(&write.owner), write.value, bases[delay]));
            write.owner == declaration.owner && operand_ok
        });
    let select_nodes: Vec<_> = program.nodes.iter().enumerate().filter_map(|(id, node)| match node.op {
        Op::Select(c, a, b) => Some((id, c, a, b)), _ => None,
    }).collect();
    let output_semantics = taps.len() == 3 && select_nodes.len() == 1 && {
        let (selected, condition, when_true, when_false) = select_nodes[0];
        let predicate = match program.nodes.get(condition).map(|node| &node.op) {
            Some(Op::Binary(op, a, b)) => op == ">" && input(*a) && literal(*b, 0), _ => false,
        };
        let output = match program.nodes.get(program.output).map(|node| &node.op) {
            Some(Op::Binary(op, left, right)) if op == "+" && *right == selected => match program.nodes.get(*left).map(|node| &node.op) {
                Some(Op::Binary(op, held, root)) => op == "+" && *root == taps[0].0
                    && matches!(program.nodes.get(*held).map(|node| &node.op), Some(Op::State(0))), _ => false,
            }, _ => false,
        };
        predicate && when_true == taps[1].0 && when_false == taps[2].0 && output
    };
    let write_slots = plan.writes.iter().map(|(slot, _)| *slot).collect::<Vec<_>>();
    let ordered_slots = write_slots == (0..6).collect::<Vec<_>>();
    evidence.joins = Some(format!("{{\"fixture_shape\":{shape},\"qualified_banks_and_defaults\":{declarations},\"all_spans_within_embedded_source\":{all_spans},\"all_original_nodes_typed_operands_spans_retained\":{preserved},\"expanded_six_word_layout\":{expansion},\"old_state_shift_reads_and_spans\":{shifts_retained},\"source_tap_order_and_distances\":{tap_order},\"eager_commit_operands\":{eager_writes},\"single_shared_gain_drive\":{shared_drive},\"gain_parameter_data_dependency\":{gain_dependency},\"compare_select_output_graph\":{output_semantics},\"ordered_write_slots\":{ordered_slots},\"write_slots\":{},\"expected_ordered_writes\":{},\"commit_operand_rows\":[{}],\"actual_frontend_node_count\":{},\"appended_shift_read_count\":{},\"delay_bases\":{}}}",
        integers(&write_slots), writes(&expected_writes), commit_rows.join(","), program.nodes.len(), shifts, integers(&bases)));
    Ok(shape && declarations && all_spans && preserved && expansion && shifts_retained && tap_order
        && eager_writes && shared_drive && gain_dependency && output_semantics && ordered_slots)
}

fn ordinary_directory(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!("nonordinary output ancestor: {}", path.display()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(format!("reparse output ancestor: {}", path.display()));
        }
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8], evidence: &mut Evidence, name: &'static str, report: bool) -> Result<(), String> {
    let cap = if report { REPORT_CAP } else { PAYLOAD_CAP };
    let total = evidence.published_bytes.checked_add(bytes.len()).ok_or("payload total overflow")?;
    let reserve = if report { 0 } else { REPORT_CAP };
    if bytes.len() > cap || total.checked_add(reserve).ok_or("report reserve overflow")? > TOTAL_CAP {
        return Err(format!("bounded payload/total refused: {name}; bytes={}; prior={}", bytes.len(), evidence.published_bytes));
    }
    ordinary_directory(path.parent().ok_or("output file lacks parent")?)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.flush().map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() != bytes.len() as u64 {
        return Err(format!("written extent differs: {name}"));
    }
    let mut actual = Vec::new();
    fs::File::open(path).map_err(|error| error.to_string())?.take(cap as u64 + 1)
        .read_to_end(&mut actual).map_err(|error| error.to_string())?;
    if actual != bytes { return Err(format!("complete published readback differs: {name}")); }
    evidence.published_bytes = total;
    if !report { evidence.payloads.push((name, bytes.len())); }
    Ok(())
}

fn word(bytes: &[u8], index: usize) -> Option<u32> {
    let part = bytes.get(index.checked_mul(4)?..index.checked_mul(4)?.checked_add(4)?)?;
    Some(u32::from_le_bytes(part.try_into().ok()?))
}

fn expected_identity_version(plan: &Plan) -> u32 {
    if plan.completion.is_some() { return 5; }
    if !plan.tables.is_empty() { return 4; }
    if plan.state_types.iter().any(|ty| *ty != ScalarType::F32) || plan.values.iter().any(|value| matches!(value.instruction,
        Instruction::IntConstant(_) | Instruction::IntNeg(_) | Instruction::IntBinary(..) | Instruction::IntCompare(..) | Instruction::ToF32(_))) { return 3; }
    if plan.values.iter().any(|value| matches!(value.instruction,
        Instruction::BoolConstant(_) | Instruction::Compare(..) | Instruction::Not(_) | Instruction::Boolean(..) | Instruction::Select(..))) { 2 } else { 1 }
}

fn work(output: &Path, evidence: &mut Evidence) -> Result<(), String> {
    evidence.stage = "arguments-target-and-revision";
    if std::env::args_os().len() != 1 || !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("construction accepts no arguments and requires Windows x64".into());
    }
    if musicalqcompiler::LANGUAGE_REVISION != LANGUAGE_REVISION {
        return Err("compiler's pinned frontend revision differs from the closed source contract".into());
    }
    if SOURCE.len() > 64 * 1024 { return Err("embedded fixed fixture exceeds 64KiB".into()); }
    evidence.stage = "exclusive-output";
    for ancestor in output.ancestors().skip(1) { ordinary_directory(ancestor)?; }
    fs::create_dir(output).map_err(|error| error.to_string())?;
    evidence.owned_output = true;
    evidence.stage = "source.aud";
    write_new(&output.join("source.aud"), SOURCE.as_bytes(), evidence, "source.aud", false)?;
    evidence.stage = "frontend";
    evidence.calls[0] += 1;
    let program = musicalqlang::compile(SOURCE, Some(ENTRY)).map_err(|error| error.to_string())?;
    // Retain the complete raw Program before lowering or typed observation predicates.
    evidence.stage = "public-llvm.program.txt";
    let debug = format!("{program:#?}\n");
    evidence.program_debug_bytes = Some(debug.len());
    write_new(&output.join("public-llvm.program.txt"), debug.as_bytes(), evidence, "public-llvm.program.txt", false)?;
    evidence.stage = "lowering";
    evidence.calls[1] += 1;
    let plan = Plan::lower(&program)?;
    evidence.stage = "public-llvm.plan";
    evidence.calls[6] += 1;
    let dump = plan.dump();
    evidence.plan_dump_bytes = Some(dump.len());
    write_new(&output.join("public-llvm.plan"), dump.as_bytes(), evidence, "public-llvm.plan", false)?;
    evidence.stage = "actual-program-plan-observations";
    let source_contract = observations(&program, &plan, evidence)?;
    let program_json = evidence.program.clone().ok_or("Program observation unavailable")? + "\n";
    let plan_json = evidence.plan.clone().ok_or("Plan observation unavailable")? + "\n";
    for (name, bytes) in [("public-llvm.program.json", program_json.as_bytes()), ("public-llvm.plan.json", plan_json.as_bytes())] {
        evidence.stage = name;
        write_new(&output.join(name), bytes, evidence, name, false)?;
    }
    if !source_contract { return Err("actual Program/Plan fails the exact six-word shared-gain eager-commit contract; bounded raw observations retained".into()); }
    evidence.stage = "public-layout";
    evidence.calls[2] += 1;
    let layout = Layout::new(&program, &plan)?;
    let layout_json = format!("{{\"storage\":\"{:?}\",\"state_bytes\":{},\"parameter_offset\":{},\"fingerprint\":{},\"fingerprint_word_count\":{},\"frame_bytes\":{},\"frame_bytes_scope\":\"Layout's context-derived Native bookkeeping bound; not an observed LLVM machine frame\",\"llvm_machine_frame_bytes\":null,\"llvm_machine_frame_admitted\":false,\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"compact_present\":{},\"completion_binding_present\":{},\"tag_scope\":\"short source-layout compatibility tag, not exact descriptor or universal provenance certificate\"}}\n",
        layout.storage, layout.state_bytes, layout.parameter_offset, layout.fingerprint, layout.fingerprint >> 20,
        layout.frame_bytes, layout.context_words(&plan), layout.saved_mode_offset(&plan), layout.mode_offset(&plan),
        layout.compact.is_some(), layout.completion_binding.is_some());
    evidence.layout = Some(layout_json.trim_end().to_owned());
    write_new(&output.join("public-llvm.layout.json"), layout_json.as_bytes(), evidence, "public-llvm.layout.json", false)?;
    evidence.stage = "verify-public-layout";
    evidence.calls[3] += 1;
    layout.verify_program(&program, &plan)?;
    if layout.storage != Storage::Legacy || layout.state_bytes != 44 || layout.parameter_offset != 40
        || layout.fingerprint >> 20 != 11 || layout.compact.is_some() || layout.completion_binding.is_some()
        || layout.frame_bytes >= public::MAX_STACK_BYTES {
        return Err("actual public Legacy layout fails six-state/one-parameter storage or Native bookkeeping bounds; raw layout retained; LLVM machine stack remains unmeasured".into());
    }
    evidence.stage = "offline-descriptor";
    evidence.calls[5] += 1;
    let descriptor = module::descriptor(&plan)?;
    // Preserve original bytes before parsing descriptor observations or testing its contract.
    write_new(&output.join("public-llvm.descriptor.bin"), &descriptor, evidence, "public-llvm.descriptor.bin", false)?;
    let header: Vec<_> = descriptor.chunks_exact(4).take(16).map(|part| u32::from_le_bytes(part.try_into().unwrap())).collect();
    let identity_version = word(&descriptor, 16);
    evidence.descriptor = Some(format!("{{\"bytes\":{},\"header_words\":{},\"identity_version\":{},\"identity_bytes\":{},\"all_words\":{},\"scope\":\"offline exact internal Plan descriptor; not an extra exported query\"}}",
        descriptor.len(), words(&header), identity_version.map_or_else(|| "null".into(), |value| value.to_string()),
        descriptor.len().saturating_sub(64), words(&descriptor.chunks_exact(4).map(|part| u32::from_le_bytes(part.try_into().unwrap())).collect::<Vec<_>>())));
    evidence.stage = "public-llvm-emission";
    evidence.calls[4] += 1;
    let ir = public::emit_llvm(&plan, &layout)?;
    evidence.ir_utf8_bytes = Some(ir.len());
    evidence.stage = "public-llvm.ll";
    write_new(&output.join("public-llvm.ll"), ir.as_bytes(), evidence, "public-llvm.ll", false)?;
    // This finite inventory is an emission-shape check, not LLVM or machine semantics admission.
    let definitions: Vec<_> = ir.lines().filter(|line| line.starts_with("define ")).collect();
    let exports: Vec<_> = definitions.iter().filter_map(|line| line.strip_prefix("define i32 @")
        .and_then(|line| line.split_once('(').map(|(name, _)| name))).collect();
    let internal_bodies = definitions.iter().filter(|line| line.starts_with("define internal void @mq_public_body_v1(")).count();
    let public_body_calls = ir.matches("  call void @mq_public_body_v1(").count();
    let inventory = exports.as_slice() == public::EXPORTS.as_slice() && definitions.len() == public::EXPORTS.len() + 1
        && internal_bodies == 1 && public_body_calls == 1;
    evidence.llvm_ir = Some(format!("{{\"utf8_bytes\":{},\"line_count\":{},\"api\":\"public::emit_llvm\",\"storage\":\"Legacy\",\"literals\":\"Legacy\",\"recompute_copy_pointers\":false,\"option_scope\":\"existing API defaults; no option overrides\",\"definition_lines\":[{}],\"public_definition_names\":[{}],\"internal_body_definition_count\":{internal_bodies},\"public_body_call_spelling_count\":{public_body_calls},\"six_export_emission_inventory_matches\":{inventory},\"inventory_scope\":\"exact line-prefix emission inventory only; no LLVM parser, optimizer, instruction decoder or numerical validation\",\"ir_file_published\":true,\"llvm_machine_frame_bytes\":null,\"llvm_machine_frame_admitted\":false,\"object_produced\":false,\"machine_admission\":false}}",
        ir.len(), ir.lines().count(), definitions.iter().map(|line| quoted(line)).collect::<Vec<_>>().join(","),
        exports.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",")));
    evidence.stage = "constructed-source-and-emission-contract";
    let expected_header = [module::MAGIC, descriptor.len() as u32, module::ABI_MAJOR, module::ABI_MINOR,
        plan.context_words() as u32, 6, 1, module::MAX_FRAMES as u32, module::MAX_EVENTS as u32,
        FP_MODE, 1, 1, 1, descriptor.len().saturating_sub(64) as u32, 0, 0];
    if descriptor.len() % 4 != 0 || header != expected_header || identity_version != Some(expected_identity_version(&plan)) || !inventory {
        return Err("actual descriptor or LLVM definition inventory fails the source-derived construction contract; original descriptor/IR retained within declared bounds".into());
    }
    evidence.stage = "complete";
    Ok(())
}

fn report(evidence: &Evidence, error: Option<&str>) -> String {
    let files = evidence.payloads.iter().map(|(name, bytes)| format!("{{\"name\":{},\"bytes\":{bytes}}}", quoted(name))).collect::<Vec<_>>().join(",");
    let namespace = EXPECTED_SUCCESS_NAMESPACE.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
    let count = |value: Option<usize>| value.map_or_else(|| "null".into(), |value| value.to_string());
    let counters = format!("{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"public_layout_new_calls\":{},\"public_layout_verify_program_calls\":{},\"public_emit_llvm_calls\":{},\"module_descriptor_calls\":{},\"plan_dump_calls\":{},\"native_public_encode_calls\":0,\"artifact_build_calls\":0,\"public_build_calls\":0,\"tool_commands\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"benchmark_calls\":0}}",
        evidence.calls[0], evidence.calls[1], evidence.calls[2], evidence.calls[3], evidence.calls[4], evidence.calls[5], evidence.calls[6]);
    format!("{{\"schema\":\"musicalqcompiler.public-llvm-child-delay-construction\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"source\":{{\"path\":{},\"include_dependency\":\"../C123/fixtures/public_child_delay_01.aud\",\"embedded\":true,\"utf8_bytes\":{},\"utf8_text\":{}}},\"entry_request\":{},\"language_revision\":{},\"required_language_revision\":{},\"output_directory\":{},\"output_directory_created\":{},\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"report_name\":\"REPORT_01.json\",\"expected_success_namespace\":[{namespace}],\"expected_success_namespace_scope\":\"consumer-only immediately after invocation; array is publication order with report last; later tool products are separately frozen\",\"published_nonreport_bytes\":{},\"published_byte_count_scope\":\"sum of completed verified nonreport writes; report and incomplete writes excluded\",\"individual_payload_cap_bytes\":{PAYLOAD_CAP},\"report_cap_bytes\":{REPORT_CAP},\"total_payload_cap_bytes\":{TOTAL_CAP},\"program_debug_bytes\":{},\"plan_dump_bytes\":{},\"program\":{},\"plan\":{},\"program_plan_joins\":{},\"descriptor\":{},\"layout\":{},\"llvm_ir\":{},\"ir_returned_utf8_bytes\":{},\"ir_file_published\":{},\"intended_exports\":[\"aud_query\",\"aud_prepare\",\"aud_reset\",\"aud_release\",\"aud_set_param\",\"aud_process\"],\"counters\":{counters},\"counter_scope\":\"explicit construction entrypoints only; nested relowering, descriptor, verification and LLVM emitter internals are not separately instrumented\",\"llvm_machine_frame_bytes\":null,\"llvm_machine_frame_admitted\":false,\"llvm_tool_compilation_performed\":false,\"object_produced\":false,\"image_produced\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false,\"llvm_runner_authority\":false,\"production_host_qualification\":false}}",
        quoted(if error.is_none() { "C128_PUBLIC_LLVM_CONSTRUCTION_REPORTED" } else { "C128_PUBLIC_LLVM_CONSTRUCTION_FAILED" }),
        quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), quoted(SOURCE_PATH), SOURCE.len(), quoted(SOURCE), quoted(ENTRY),
        quoted(musicalqcompiler::LANGUAGE_REVISION), quoted(LANGUAGE_REVISION), quoted(OUTPUT), evidence.owned_output, evidence.published_bytes,
        count(evidence.program_debug_bytes), count(evidence.plan_dump_bytes), evidence.program.as_deref().unwrap_or("null"),
        evidence.plan.as_deref().unwrap_or("null"), evidence.joins.as_deref().unwrap_or("null"), evidence.descriptor.as_deref().unwrap_or("null"),
        evidence.layout.as_deref().unwrap_or("null"), evidence.llvm_ir.as_deref().unwrap_or("null"), count(evidence.ir_utf8_bytes),
        evidence.payloads.iter().any(|(name, _)| *name == "public-llvm.ll"))
}

fn bounded_report(evidence: &Evidence, error: Option<&str>) -> (String, bool) {
    let detailed = report(evidence, error) + "\n";
    if detailed.len() <= REPORT_CAP { return (detailed, false); }
    let original_bytes = detailed.len();
    let full_error_bytes = error.map_or(0, str::len);
    let prefix = error.map(|value| {
        let mut end = value.len().min(ERROR_PREFIX_CAP);
        while !value.is_char_boundary(end) { end -= 1; }
        &value[..end]
    });
    let retained_error_bytes = prefix.map_or(0, str::len);
    let files = evidence.payloads.iter().map(|(name, bytes)| format!("{{\"name\":{},\"bytes\":{bytes}}}", quoted(name))).collect::<Vec<_>>().join(",");
    let fallback = format!("{{\"schema\":\"musicalqcompiler.public-llvm-child-delay-construction\",\"version\":1,\"status\":\"C128_PUBLIC_LLVM_CONSTRUCTION_FAILED\",\"stage\":\"bounded-report-fallback\",\"construction_stage\":{},\"error\":\"detailed normal or failure report exceeds report cap\",\"original_full_report_bytes\":{original_bytes},\"report_cap_bytes\":{REPORT_CAP},\"error_prefix\":{},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":{retained_error_bytes},\"error_prefix_complete\":{},\"omitted_detail_scope\":\"oversized detailed report omitted from report/stdout; error prefix explicitly partial when marked; existing files and default panic-hook stderr retained\",\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"published_nonreport_bytes\":{},\"ir_returned\":{},\"ir_file_published\":{},\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        quoted(evidence.stage), prefix.map_or_else(|| "null".into(), quoted), retained_error_bytes == full_error_bytes,
        evidence.published_bytes, evidence.ir_utf8_bytes.is_some(), evidence.payloads.iter().any(|(name, _)| *name == "public-llvm.ll"));
    if fallback.len() <= REPORT_CAP { return (fallback, true); }
    let minimal = format!("{{\"schema\":\"musicalqcompiler.public-llvm-child-delay-construction\",\"version\":1,\"status\":\"C128_PUBLIC_LLVM_CONSTRUCTION_FAILED\",\"stage\":\"bounded-minimal-report\",\"original_full_report_bytes\":{original_bytes},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":0,\"report_cap_bytes\":{REPORT_CAP},\"omitted_detail_scope\":\"detailed and fallback JSON exceed cap; report details omitted, existing files and available stderr retained\",\"runtime_admission\":false}}\n");
    assert!(minimal.len() <= REPORT_CAP, "minimal failure envelope exceeds report cap");
    (minimal, true)
}

fn main() -> ExitCode {
    let output = Path::new(OUTPUT);
    let mut evidence = Evidence::default();
    let mut error = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(output, &mut evidence))) {
        Ok(value) => value.err(),
        Err(value) => Some(if let Some(text) = value.downcast_ref::<String>() { text.clone() }
            else if let Some(text) = value.downcast_ref::<&str>() { (*text).to_owned() }
            else { "non-string panic payload; default panic hook retains stderr diagnostic".to_owned() }),
    };
    let (mut line, mut report_refused) = bounded_report(&evidence, error.as_deref());
    if evidence.owned_output {
        if let Err(failure) = write_new(&output.join("REPORT_01.json"), line.as_bytes(), &mut evidence, "REPORT_01.json", true) {
            evidence.stage = "report-write";
            error = Some(match error { Some(previous) => format!("{previous}; report-write: {failure}"), None => failure });
            let (replacement, capped) = bounded_report(&evidence, error.as_deref());
            line = replacement;
            report_refused |= capped;
        }
    }
    let stdout = std::io::stdout().lock().write_all(line.as_bytes());
    if let Err(failure) = stdout {
        let _ = std::io::stderr().lock().write_all(line.as_bytes());
        eprintln!("complete report stdout write failed: {failure}");
        return ExitCode::FAILURE;
    }
    if error.is_none() && !report_refused { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
