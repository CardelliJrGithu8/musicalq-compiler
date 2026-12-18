use musicalqcompiler::{module, native, plan::{Instruction, IntegerArithmetic, Plan, ScalarType, FP_MODE}};
use musicalqlang::ir::{Op, Program, Type, Value};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write as IoWrite};
use std::path::Path;
use std::process::ExitCode;

const SOURCE: &str = include_str!("fixtures/native_fixed_delay_expression.aud");
const SOURCE_PATH: &str = "docs/development/C117/fixtures/native_fixed_delay_expression.aud";
const ENTRY: &str = "FixedDelay";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\checkpoint-C117-01\native-01";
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

fn observations(program: &Program, plan: &Plan, evidence: &mut Evidence) -> Result<(), String> {
    // Independent widened reference: reduce exact signed arithmetic modulo 2^32.
    // These observations do not call the lowering classifier or execute DSP.
    let mut known: Vec<Option<i32>> = Vec::with_capacity(program.nodes.len());
    let mut integer_nodes = Vec::new();
    let mut operations = [0usize; 4];
    let mut integer_retained = true;
    let mut integer_spans = true;
    let mut wrapped_intermediate = false;
    for (id, node) in program.nodes.iter().enumerate() {
        if node.ty != Type::I32 { known.push(None); continue; }
        let (op, operands, literal, exact): (&str, Vec<usize>, String, Option<i64>) = match &node.op {
            Op::Constant(Value::I32(value)) => ("constant", vec![], format!("\"0x{:08x}\"", *value as u32), Some(i64::from(*value))),
            Op::Unary(op, a) if op == "-" => {
                operations[0] += 1;
                ("neg", vec![*a], "null".into(), known[*a].map(|a| -i64::from(a)))
            }
            Op::Binary(op, a, b) if matches!(op.as_str(), "+" | "-" | "*") => {
                let (name, index) = match op.as_str() { "+" => ("add", 1), "-" => ("sub", 2), _ => ("mul", 3) };
                operations[index] += 1;
                let exact = known[*a].zip(known[*b]).map(|(a, b)| {
                    let (a, b) = (i64::from(a), i64::from(b));
                    match op.as_str() { "+" => a + b, "-" => a - b, _ => a * b }
                });
                (name, vec![*a, *b], "null".into(), exact)
            }
            _ => ("unsupported", vec![], "null".into(), None),
        };
        wrapped_intermediate |= exact.is_some_and(|value| value < i64::from(i32::MIN) || value > i64::from(i32::MAX));
        known.push(exact.map(|value| value.rem_euclid(1i64 << 32) as u32 as i32));
        integer_nodes.push(format!("{{\"frontend_value\":{id},\"op\":{},\"operands\":{},\"literal_word\":{literal},\"span_start\":{},\"span_end\":{}}}",
            quoted(op), integers(&operands), node.span.start, node.span.end));
        let retained = plan.values.get(id).is_some_and(|located| match (&node.op, &located.instruction) {
            (Op::Constant(Value::I32(a)), Instruction::IntConstant(b)) => a == b,
            (Op::Unary(op, a), Instruction::IntNeg(b)) => op == "-" && a == b,
            (Op::Binary(op, a, b), Instruction::IntBinary(actual, x, y)) => a == x && b == y && matches!((op.as_str(), *actual),
                ("+", IntegerArithmetic::Add) | ("-", IntegerArithmetic::Sub) | ("*", IntegerArithmetic::Mul)),
            _ => false,
        });
        integer_retained &= retained;
        integer_spans &= plan.values.get(id).is_some_and(|located| located.span == node.span);
    }
    let all_ring_operations = operations.iter().all(|count| *count > 0);
    let tap_indices: Vec<_> = program.nodes.iter().filter_map(|node| match node.op {
        Op::Tap(delay, index) => Some((delay, index)), _ => None,
    }).collect();
    let shared_tap_index = tap_indices.iter().any(|(delay, index)| tap_indices.iter().any(|(other_delay, other_index)|
        delay != other_delay && index == other_index));
    let slots = |values: &[musicalqlang::ir::Slot]| values.iter().enumerate().map(|(index, slot)| {
        format!("{{\"index\":{index},\"name\":{},\"owner\":{},\"type\":{},\"initial_word\":\"0x{:08x}\"}}",
            quoted(&slot.name), quoted(&slot.owner), quoted(kind(slot.initial.ty())), slot.initial.bits())
    }).collect::<Vec<_>>().join(",");
    let delays = program.delays.iter().enumerate().map(|(index, delay)| {
        format!("{{\"index\":{index},\"name\":{},\"owner\":{},\"capacity\":{}}}",
            quoted(&delay.name), quoted(&delay.owner), delay.capacity)
    }).collect::<Vec<_>>().join(",");
    let user_writes: Vec<_> = program.writes.iter().map(|value| (value.slot, value.value)).collect();
    let delay_writes: Vec<_> = program.delay_writes.iter().map(|value| (value.slot, value.value)).collect();
    let taps = program.nodes.iter().enumerate().filter_map(|(value, node)| {
        if let Op::Tap(delay, index) = node.op {
            Some(format!("{{\"frontend_value\":{value},\"delay\":{delay},\"index_value\":{index},\"resolved_distance\":{},\"lowered_instruction\":{}}}",
                known[index].map_or_else(|| "null".into(), |distance| distance.to_string()),
                plan.values.get(value).map_or_else(|| "null".into(), |located| quoted(&format!("{:?}", located.instruction)))))
        } else { None }
    }).collect::<Vec<_>>();
    evidence.program = Some(format!("{{\"name\":{},\"has_input\":{},\"node_count\":{},\"parameters\":[{}],\"states\":[{}],\"delays\":[{}],\"user_writes\":{},\"delay_writes\":{},\"taps\":[{}],\"integer_nodes\":[{}],\"table_count\":{},\"voice_group_count\":{},\"completion_present\":{},\"output\":{}}}",
        quoted(&program.name), program.has_input, program.nodes.len(), slots(&program.params), slots(&program.states), delays,
        writes(&user_writes), writes(&delay_writes), taps.join(","), integer_nodes.join(","), program.tables.len(), program.voices.len(), program.completion.is_some(), program.output));
    let appended = plan.values.iter().enumerate().skip(program.nodes.len()).map(|(index, located)| {
        format!("{{\"value\":{index},\"instruction\":{}}}", quoted(&format!("{:?}", located.instruction)))
    }).collect::<Vec<_>>().join(",");
    evidence.plan = Some(format!("{{\"name\":{},\"has_input\":{},\"value_count\":{},\"state_count\":{},\"parameter_count\":{},\"state_initial_words\":{},\"parameter_initial_words\":{},\"state_types\":[{}],\"writes\":{},\"appended_values\":[{}],\"output\":{},\"context_words\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"fp_mode\":{FP_MODE},\"table_count\":{},\"completion_present\":{}}}",
        quoted(&plan.name), plan.has_input, plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len(),
        words(&plan.state_initial), words(&plan.parameter_initial),
        plan.state_types.iter().map(|value| quoted(scalar(*value))).collect::<Vec<_>>().join(","), writes(&plan.writes), appended,
        plan.output, plan.context_words(), plan.saved_mode_offset(), plan.mode_offset(), plan.tables.len(), plan.completion.is_some()));
    let expected_initial = [0x3e80_0000, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let write_slots: Vec<_> = plan.writes.iter().map(|(slot, _)| *slot).collect();
    let ordered_slots = write_slots == (0..10).collect::<Vec<_>>();
    let shape = program.name == ENTRY && plan.name == program.name && program.has_input && plan.has_input
        && program.params.len() == 1 && program.states.len() == 1 && program.delays.len() == 2
        && program.writes.len() == 1 && program.delay_writes.len() == 2 && taps.len() == 3
        && program.tables.is_empty() && program.voices.is_empty() && program.completion.is_none()
        && plan.tables.is_empty() && plan.completion.is_none();
    let declarations = shape && program.params[0].name == "FixedDelay.gain" && program.params[0].owner == ENTRY
        && program.params[0].initial.ty() == Type::F32 && program.params[0].initial.bits() == 0x3f00_0000
        && program.states[0].name == "FixedDelay.held" && program.states[0].owner == ENTRY
        && program.states[0].initial.ty() == Type::F32 && program.states[0].initial.bits() == 0x3e80_0000
        && program.delays[0].name == "FixedDelay.short" && program.delays[0].owner == ENTRY && program.delays[0].capacity == 1
        && program.delays[1].name == "FixedDelay.history" && program.delays[1].owner == ENTRY && program.delays[1].capacity == 8;
    let expansion = plan.values.len() == program.nodes.len().checked_add(7).ok_or("frontend value extent overflow")?
        && plan.state_initial == expected_initial && plan.parameter_initial == [0x3f00_0000]
        && plan.state_types == vec![ScalarType::F32; 10] && plan.writes.len() == 10 && ordered_slots
        && plan.output == program.output;
    let write_values = shape && plan.writes.len() == 10 && user_writes[0] == plan.writes[0]
        && delay_writes[0].0 == 0 && delay_writes[0].1 == plan.writes[1].1
        && delay_writes[1].0 == 1 && delay_writes[1].1 == plan.writes[2].1;
    let shift_reads = expansion && plan.values[program.nodes.len()..].iter().enumerate().all(|(index, located)| {
        matches!(located.instruction, Instruction::State(slot) if slot == 2 + index)
            && plan.writes[3 + index] == (3 + index, program.nodes.len() + index)
    });
    evidence.joins = Some(format!("{{\"fixture_shape\":{shape},\"qualified_declarations\":{declarations},\"expanded_layout_and_defaults\":{expansion},\"ordered_user_and_delay_head_values\":{write_values},\"seven_old_state_shift_reads\":{shift_reads},\"all_integer_nodes_retained\":{integer_retained},\"integer_spans_retained\":{integer_spans},\"all_ring_operations_present\":{all_ring_operations},\"wrapped_intermediate_present\":{wrapped_intermediate},\"shared_tap_index_present\":{shared_tap_index},\"integer_node_count\":{},\"write_slots\":{},\"actual_frontend_node_count\":{},\"appended_shift_read_count\":{}}}",
        integer_nodes.len(), integers(&write_slots), program.nodes.len(), plan.values.len().saturating_sub(program.nodes.len())));
    if !(shape && declarations && expansion && write_values && shift_reads && integer_retained && integer_spans
        && all_ring_operations && wrapped_intermediate && shared_tap_index) {
        return Err("actual Program/Plan does not meet the ten-word/seven-shift/retained-ring-expression source contract; actual observations retained".into());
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
    text.push_str(".globl mq_query_v1\nmq_query_v1:\n  lea rax, [rip + .Lc117_descriptor]\n  ret\n.Lc117_descriptor:\n");
    for row in descriptor.chunks(16) {
        writeln!(text, "  .byte {}", row.iter().map(|byte| format!("0x{byte:02x}")).collect::<Vec<_>>().join(", ")).unwrap();
    }
    text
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
    evidence.descriptor = Some(format!("{{\"bytes\":{},\"header_words\":{},\"identity_version\":{},\"identity_bytes\":{}}}",
        descriptor.len(), words(&header), identity_version.map_or_else(|| "null".into(), |value| value.to_string()), descriptor.len().saturating_sub(64)));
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
        plan.context_words() as u32, 10, 1, module::MAX_FRAMES as u32, module::MAX_EVENTS as u32,
        FP_MODE, 1, 1, 1, descriptor.len().saturating_sub(64) as u32, 0, 0];
    if tick_end == 0 || kernel_end <= tick_end || padding > 15 || query_start % 16 != 0
        || code.get(kernel_end..query_start) != Some(vec![0x90; padding].as_slice())
        || code.get(query_start..query_end) != Some([0x48, 0x8d, 0x05, 1, 0, 0, 0, 0xc3].as_slice())
        || code.get(query_end..) != Some(descriptor.as_slice()) || header != expected_header || identity_version != Some(3) {
        return Err("constructed code/query/descriptor differs from the declared boundary and identity3 contract; payloads retained".into());
    }
    evidence.stage = "complete";
    Ok(())
}

fn report(evidence: &Evidence, error: Option<&str>) -> String {
    let count = |value: Option<usize>| value.map_or_else(|| "null".into(), |value| value.to_string());
    let files = evidence.payloads.iter().map(|(name, bytes)| format!("{{\"name\":{},\"bytes\":{bytes}}}", quoted(name))).collect::<Vec<_>>().join(",");
    format!("{{\"schema\":\"musicalqcompiler.native-fixed-delay-expression-construction\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"source\":{{\"path\":{},\"embedded\":true,\"utf8_bytes\":{}}},\"entry_request\":{},\"language_revision\":{},\"output_directory\":{},\"output_directory_created\":{},\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"report_name\":\"REPORT_01.json\",\"expected_success_namespace\":[\"native.plan\",\"native.descriptor.bin\",\"native.bin\",\"native.kernels.s\",\"trusted.s\",\"native.obj\",\"REPORT_01.json\"],\"published_nonreport_bytes\":{},\"published_byte_count_scope\":\"sum of completed verified nonreport writes; report and incomplete writes excluded\",\"individual_payload_cap_bytes\":{PAYLOAD_CAP},\"report_cap_bytes\":{REPORT_CAP},\"total_payload_cap_bytes\":{TOTAL_CAP},\"tick_bytes\":{},\"process_bytes\":{},\"query_offset\":{},\"combined_bytes\":{},\"object_bytes\":{},\"trusted_witness_bytes\":{},\"regions\":{},\"program\":{},\"plan\":{},\"program_plan_joins\":{},\"descriptor\":{},\"intended_exports\":[\"mq_tick_v1\",\"mq_process_v1\",\"mq_query_v1\"],\"counters\":{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"native_encode_calls\":{},\"native_encode_block_calls\":{},\"module_descriptor_calls\":{},\"append_native_query_calls\":{},\"native_coff_with_symbols_calls\":{},\"plan_dump_calls\":{},\"artifact_build_calls\":0,\"tool_commands\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"benchmark_calls\":0}},\"counter_scope\":\"explicit construction entrypoints; nested verification and identity calls are not separately instrumented\",\"object_serialized\":{},\"object_file_published\":{},\"image_produced\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false,\"production_host_qualification\":false}}",
        quoted(if error.is_none() { "C117_NATIVE_CONSTRUCTION_REPORTED" } else { "C117_NATIVE_CONSTRUCTION_FAILED" }),
        quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), quoted(SOURCE_PATH), SOURCE.len(), quoted(ENTRY),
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
    let fallback = format!("{{\"schema\":\"musicalqcompiler.native-fixed-delay-expression-construction\",\"version\":1,\"status\":\"C117_NATIVE_CONSTRUCTION_FAILED\",\"stage\":\"bounded-report-fallback\",\"construction_stage\":{},\"error\":\"detailed normal or failure report exceeds report cap\",\"original_full_report_bytes\":{original_bytes},\"report_cap_bytes\":{REPORT_CAP},\"error_prefix\":{},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":{retained_error_bytes},\"error_prefix_complete\":{},\"omitted_detail_scope\":\"oversized detailed report omitted from report/stdout; error prefix explicitly partial when marked; existing files and default panic-hook stderr retained\",\"payload_files\":[{files}],\"payload_rows_scope\":\"completed exclusive writes with successful full readback; partial I/O files may remain for outer inventory\",\"published_nonreport_bytes\":{},\"object_serialized\":{},\"object_file_published\":{},\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        quoted(evidence.stage), prefix.map_or_else(|| "null".into(), quoted), retained_error_bytes == full_error_bytes,
        evidence.published_bytes, evidence.object_bytes.is_some(), evidence.payloads.iter().any(|(name, _)| *name == "native.obj"));
    if fallback.len() <= REPORT_CAP { return (fallback, true); }
    let minimal = format!("{{\"schema\":\"musicalqcompiler.native-fixed-delay-expression-construction\",\"version\":1,\"status\":\"C117_NATIVE_CONSTRUCTION_FAILED\",\"stage\":\"bounded-minimal-report\",\"original_full_report_bytes\":{original_bytes},\"original_full_error_bytes\":{full_error_bytes},\"retained_error_prefix_bytes\":0,\"report_cap_bytes\":{REPORT_CAP},\"omitted_detail_scope\":\"detailed and fallback JSON exceed cap; report details omitted, existing files and available stderr retained\",\"runtime_admission\":false}}\n");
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
