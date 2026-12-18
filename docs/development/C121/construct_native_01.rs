use musicalqcompiler::{module, native, plan::{Arithmetic, Comparison, Instruction, Plan, ScalarType, FP_MODE}};
use musicalqlang::ir::{Op, Program, Type, Value};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;
use std::process::ExitCode;

const SOURCE: &str = include_str!("fixtures/child_fixed_delay_01.aud");
const SOURCE_PATH: &str = "docs/development/C121/fixtures/child_fixed_delay_01.aud";
const ENTRY: &str = "Parent";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C121-native-construction-01\payload";
const PAYLOAD_CAP: usize = 2 * 1024 * 1024;
const REPORT_CAP: usize = 64 * 1024;
const ERROR_PREFIX_CAP: usize = 1024;
const TOTAL_CAP: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Evidence {
    stage: &'static str,
    owned_output: bool,
    calls: [usize; 8],
    payloads: Vec<(&'static str, usize)>,
    published_bytes: usize,
    program: Option<String>,
    plan: Option<String>,
    joins: Option<String>,
    descriptor: Option<String>,
    regions: Option<String>,
    tick_bytes: Option<usize>,
    process_bytes: Option<usize>,
    object_bytes: Option<usize>,
    witness_bytes: Option<usize>,
    query_offset: Option<usize>,
    combined_bytes: Option<usize>,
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

fn observations(program: &Program, plan: &Plan, evidence: &mut Evidence) -> Result<(), String> {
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
        && program.params.is_empty() && program.states.len() == 1 && program.delays.len() == expected_banks.len()
        && program.writes.len() == 1 && program.delay_writes.len() == expected_banks.len() && taps.len() == expected_banks.len()
        && program.tables.is_empty() && program.voices.is_empty() && program.completion.is_none()
        && plan.tables.is_empty() && plan.completion.is_none();
    let declarations = shape && program.states[0].name == "Parent.held" && program.states[0].owner == ENTRY
        && program.states[0].initial.ty() == Type::F32 && program.states[0].initial.bits() == 0x3e80_0000
        && program.delays.iter().zip(expected_banks).all(|(actual, (name, owner, capacity))|
            actual.name == name && actual.owner == owner && actual.capacity == capacity);
    let all_spans = program.nodes.iter().map(|value| value.span).chain(program.states.iter().map(|value| value.span))
        .chain(program.delays.iter().map(|value| value.span)).chain(program.writes.iter().map(|value| value.span))
        .chain(program.delay_writes.iter().map(|value| value.span)).chain(plan.values.iter().map(|value| value.span))
        .all(|span| SOURCE.get(span.start..span.end).is_some());
    let preserved = program.nodes.iter().enumerate().all(|(id, node)| {
        let Some(located) = plan.values.get(id) else { return false; };
        let same = match (&node.op, &located.instruction) {
            (Op::Constant(Value::F32(a)), Instruction::Constant(b)) => a.to_bits() == *b,
            (Op::Constant(Value::I32(a)), Instruction::IntConstant(b)) => a == b,
            (Op::Input, Instruction::Input) => true,
            (Op::State(a), Instruction::State(b)) => a == b,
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
        && plan.state_types == vec![ScalarType::F32; 6] && plan.parameter_initial.is_empty()
        && plan.values.len() == program.nodes.len().checked_add(shifts).ok_or("frontend extent overflow")?
        && appended == plan.values.len() && plan.writes == expected_writes && plan.output == program.output;
    let tap_order = taps.iter().enumerate().all(|(delay, (_, actual, _, distance, _))|
        *actual == delay && *distance == Some(expected_banks.get(delay).map_or(0, |value| value.2 as i32)));
    let input = |id: usize| matches!(program.nodes.get(id).map(|node| &node.op), Some(Op::Input));
    let literal = |id: usize, bits: u32| matches!(program.nodes.get(id).map(|node| &node.op), Some(Op::Constant(Value::F32(value))) if value.to_bits() == bits);
    let twice_input = |id: usize| match program.nodes.get(id).map(|node| &node.op) {
        Some(Op::Binary(op, a, b)) => op == "*" && input(*a) && literal(*b, 0x4000_0000), _ => false,
    };
    let mut commit_rows = Vec::new();
    let eager_writes = declarations && program.writes[0].slot == 0 && program.writes[0].owner == ENTRY && input(program.writes[0].value)
        && program.delays.iter().enumerate().all(|(delay, declaration)| {
            let Some(write) = program.delay_writes.iter().find(|write| write.slot == delay) else { return false; };
            let operand_ok = if delay == 2 { input(write.value) } else { twice_input(write.value) };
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
    evidence.joins = Some(format!("{{\"fixture_shape\":{shape},\"qualified_banks_and_defaults\":{declarations},\"all_spans_within_embedded_source\":{all_spans},\"all_original_nodes_typed_operands_spans_retained\":{preserved},\"expanded_six_word_layout\":{expansion},\"old_state_shift_reads_and_spans\":{shifts_retained},\"source_tap_order_and_distances\":{tap_order},\"eager_commit_operands\":{eager_writes},\"compare_select_output_graph\":{output_semantics},\"ordered_write_slots\":{ordered_slots},\"write_slots\":{},\"expected_ordered_writes\":{},\"commit_operand_rows\":[{}],\"actual_frontend_node_count\":{},\"appended_shift_read_count\":{},\"delay_bases\":{}}}",
        integers(&write_slots), writes(&expected_writes), commit_rows.join(","), program.nodes.len(), shifts, integers(&bases)));
    if !(shape && declarations && all_spans && preserved && expansion && shifts_retained && tap_order && eager_writes && output_semantics && ordered_slots) {
        return Err("actual Program/Plan fails the six-word root/nested/sibling eager-commit source contract; actual observations retained".into());
    }
    Ok(())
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

fn trusted(kernel: &str, padding: usize, descriptor: &[u8]) -> String {
    let mut text = kernel.lines().map(|line| {
        if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
    }).collect::<Vec<_>>().join("\n") + "\n";
    for _ in 0..padding { text.push_str("  .byte 0x90\n"); }
    text.push_str(".globl mq_query_v1\nmq_query_v1:\n  lea rax, [rip + .Lc121_descriptor]\n  ret\n.Lc121_descriptor:\n");
    for row in descriptor.chunks(16) {
        writeln!(text, "  .byte {}", row.iter().map(|byte| format!("0x{byte:02x}")).collect::<Vec<_>>().join(", ")).unwrap();
    }
    text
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
    evidence.stage = "arguments-and-target";
    if std::env::args_os().len() != 1 || !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("construction accepts no arguments and requires Windows x64".into());
    }
    if SOURCE.len() > 64 * 1024 { return Err("embedded fixed fixture exceeds 64KiB".into()); }
    evidence.stage = "exclusive-output";
    for ancestor in output.ancestors().skip(1) { ordinary_directory(ancestor)?; }
    fs::create_dir(output).map_err(|error| error.to_string())?;
    evidence.owned_output = true;
    evidence.stage = "frontend";
    evidence.calls[0] += 1;
    let program = musicalqlang::compile(SOURCE, Some(ENTRY)).map_err(|error| error.to_string())?;
    evidence.stage = "lowering";
    evidence.calls[1] += 1;
    let plan = Plan::lower(&program)?;
    evidence.stage = "actual-program-plan-contract";
    observations(&program, &plan, evidence)?;
    evidence.stage = "native-tick";
    evidence.calls[2] += 1;
    let tick = native::encode(&plan)?;
    evidence.tick_bytes = Some(tick.bytes.len());
    evidence.stage = "native-process";
    evidence.calls[3] += 1;
    let process = native::encode_block(&plan)?;
    evidence.process_bytes = Some(process.bytes.len());
    let tick_end = tick.bytes.len();
    let mut code = tick.bytes;
    code.extend_from_slice(&process.bytes);
    let kernel_end = code.len();
    let kernels = tick.assembly + &process.assembly;
    evidence.stage = "descriptor";
    evidence.calls[4] += 1;
    let descriptor = module::descriptor(&plan)?;
    let header: Vec<_> = descriptor.chunks_exact(4).take(16).map(|part| u32::from_le_bytes(part.try_into().unwrap())).collect();
    let identity_version = word(&descriptor, 16);
    evidence.descriptor = Some(format!("{{\"bytes\":{},\"header_words\":{},\"identity_version\":{},\"identity_bytes\":{},\"all_words\":{}}}",
        descriptor.len(), words(&header), identity_version.map_or_else(|| "null".into(), |value| value.to_string()), descriptor.len().saturating_sub(64), words(&descriptor.chunks_exact(4).map(|part| u32::from_le_bytes(part.try_into().unwrap())).collect::<Vec<_>>())));
    evidence.stage = "append-native-query";
    evidence.calls[5] += 1;
    let query = module::append_native_query(&mut code, &descriptor)?;
    let query_start = query as usize;
    evidence.query_offset = Some(query_start);
    evidence.combined_bytes = Some(code.len());
    let query_end = query_start.checked_add(8).ok_or("query boundary overflow")?;
    let padding = query_start.checked_sub(kernel_end).ok_or("query precedes kernels")?;
    evidence.regions = Some(format!("[{{\"role\":\"tick\",\"start\":0,\"end\":{tick_end}}},{{\"role\":\"process\",\"start\":{tick_end},\"end\":{kernel_end}}},{{\"role\":\"query_alignment_padding\",\"start\":{kernel_end},\"end\":{query_start}}},{{\"role\":\"query\",\"start\":{query_start},\"end\":{query_end}}},{{\"role\":\"descriptor_data\",\"start\":{query_end},\"end\":{}}}]", code.len()));
    evidence.stage = "native-coff";
    let process_offset = u32::try_from(tick_end).map_err(|_| "process offset exceeds COFF range")?;
    evidence.calls[6] += 1;
    let object = native::coff_with_symbols(&code, &[("mq_tick_v1", 0), ("mq_process_v1", process_offset), ("mq_query_v1", query)])?;
    evidence.object_bytes = Some(object.len());
    evidence.stage = "plan-dump";
    evidence.calls[7] += 1;
    let dump = plan.dump();
    let witness = trusted(&kernels, padding, &descriptor);
    evidence.witness_bytes = Some(witness.len());
    for (name, bytes) in [("native.plan", dump.as_bytes()), ("native.descriptor.bin", descriptor.as_slice()),
        ("native.bin", code.as_slice()), ("native.kernels.s", kernels.as_bytes()), ("trusted.s", witness.as_bytes()),
        ("native.obj", object.as_slice())] {
        evidence.stage = name;
        write_new(&output.join(name), bytes, evidence, name, false)?;
    }
    evidence.stage = "constructed-byte-contract";
    let expected_header = [module::MAGIC, descriptor.len() as u32, module::ABI_MAJOR, module::ABI_MINOR,
        plan.context_words() as u32, 6, 0, module::MAX_FRAMES as u32, module::MAX_EVENTS as u32,
        FP_MODE, 1, 1, 1, descriptor.len().saturating_sub(64) as u32, 0, 0];
    if tick_end == 0 || kernel_end <= tick_end || padding > 15 || query_start % 16 != 0
        || code.get(kernel_end..query_start) != Some(vec![0x90; padding].as_slice())
        || code.get(query_start..query_end) != Some([0x48, 0x8d, 0x05, 1, 0, 0, 0, 0xc3].as_slice())
        || code.get(query_end..) != Some(descriptor.as_slice()) || header != expected_header || identity_version != Some(expected_identity_version(&plan)) {
        return Err("constructed code/query/descriptor differs from the declared boundaries and feature-derived identity contract; payloads retained".into());
    }
    evidence.stage = "complete";
    Ok(())
}

fn report(evidence: &Evidence, error: Option<&str>) -> String {
    let count = |value: Option<usize>| value.map_or_else(|| "null".into(), |value| value.to_string());
    let files = evidence.payloads.iter().map(|(name, bytes)| format!("{{\"name\":{},\"bytes\":{bytes}}}", quoted(name))).collect::<Vec<_>>().join(",");
    format!("{{\"schema\":\"musicalqcompiler.native-child-fixed-delay-construction\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"source\":{{\"path\":{},\"embedded\":true,\"utf8_bytes\":{},\"utf8_text\":{}}},\"entry_request\":{},\"language_revision\":{},\"output_directory\":{},\"output_directory_created\":{},\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"report_name\":\"REPORT_01.json\",\"expected_success_namespace\":[\"native.plan\",\"native.descriptor.bin\",\"native.bin\",\"native.kernels.s\",\"trusted.s\",\"native.obj\",\"REPORT_01.json\"],\"published_nonreport_bytes\":{},\"published_byte_count_scope\":\"sum of completed verified nonreport writes; report and incomplete writes excluded\",\"individual_payload_cap_bytes\":{PAYLOAD_CAP},\"report_cap_bytes\":{REPORT_CAP},\"total_payload_cap_bytes\":{TOTAL_CAP},\"tick_bytes\":{},\"process_bytes\":{},\"query_offset\":{},\"combined_bytes\":{},\"object_bytes\":{},\"trusted_witness_bytes\":{},\"regions\":{},\"program\":{},\"plan\":{},\"program_plan_joins\":{},\"descriptor\":{},\"intended_exports\":[\"mq_tick_v1\",\"mq_process_v1\",\"mq_query_v1\"],\"counters\":{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"native_encode_calls\":{},\"native_encode_block_calls\":{},\"module_descriptor_calls\":{},\"append_native_query_calls\":{},\"native_coff_with_symbols_calls\":{},\"plan_dump_calls\":{},\"artifact_build_calls\":0,\"tool_commands\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"benchmark_calls\":0}},\"counter_scope\":\"explicit construction entrypoints; nested verification and identity calls are not separately instrumented\",\"object_serialized\":{},\"object_file_published\":{},\"image_produced\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false,\"production_host_qualification\":false}}",
        quoted(if error.is_none() { "C121_NATIVE_CONSTRUCTION_REPORTED" } else { "C121_NATIVE_CONSTRUCTION_FAILED" }),
        quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), quoted(SOURCE_PATH), SOURCE.len(), quoted(SOURCE), quoted(ENTRY),
        quoted(musicalqcompiler::LANGUAGE_REVISION), quoted(OUTPUT), evidence.owned_output, evidence.published_bytes,
        count(evidence.tick_bytes), count(evidence.process_bytes), count(evidence.query_offset), count(evidence.combined_bytes),
        count(evidence.object_bytes), count(evidence.witness_bytes), evidence.regions.as_deref().unwrap_or("null"),
        evidence.program.as_deref().unwrap_or("null"), evidence.plan.as_deref().unwrap_or("null"), evidence.joins.as_deref().unwrap_or("null"),
        evidence.descriptor.as_deref().unwrap_or("null"), evidence.calls[0], evidence.calls[1], evidence.calls[2], evidence.calls[3],
        evidence.calls[4], evidence.calls[5], evidence.calls[6], evidence.calls[7], evidence.object_bytes.is_some(),
        evidence.payloads.iter().any(|(name, _)| *name == "native.obj"))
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
    let fallback = format!("{{\"schema\":\"musicalqcompiler.native-child-fixed-delay-construction\",\"version\":1,\"status\":\"C121_NATIVE_CONSTRUCTION_FAILED\",\"stage\":\"bounded-report-fallback\",\"construction_stage\":{},\"error\":\"detailed normal or failure report exceeds report cap\",\"original_full_report_bytes\":{original_bytes},\"report_cap_bytes\":{REPORT_CAP},\"error_prefix\":{},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":{retained_error_bytes},\"error_prefix_complete\":{},\"omitted_detail_scope\":\"oversized detailed report omitted from report/stdout; error prefix explicitly partial when marked; existing files and default panic-hook stderr retained\",\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"published_nonreport_bytes\":{},\"object_serialized\":{},\"object_file_published\":{},\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        quoted(evidence.stage), prefix.map_or_else(|| "null".into(), quoted), retained_error_bytes == full_error_bytes,
        evidence.published_bytes, evidence.object_bytes.is_some(), evidence.payloads.iter().any(|(name, _)| *name == "native.obj"));
    if fallback.len() <= REPORT_CAP { return (fallback, true); }
    let minimal = format!("{{\"schema\":\"musicalqcompiler.native-child-fixed-delay-construction\",\"version\":1,\"status\":\"C121_NATIVE_CONSTRUCTION_FAILED\",\"stage\":\"bounded-minimal-report\",\"original_full_report_bytes\":{original_bytes},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":0,\"report_cap_bytes\":{REPORT_CAP},\"omitted_detail_scope\":\"detailed and fallback JSON exceed cap; report details omitted, existing files and available stderr retained\",\"runtime_admission\":false}}\n");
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
