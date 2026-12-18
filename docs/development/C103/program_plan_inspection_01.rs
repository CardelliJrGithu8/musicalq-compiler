use musicalqcompiler::plan::{Plan, ScalarType, FP_MODE};
use musicalqlang::ir::{Program, Slot, Type};
use std::fmt::Write;
use std::process::ExitCode;

const SOURCE: &str = include_str!("../../../examples/math_voice.aud");
const ENTRY: &str = "MathVoice";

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

fn array(values: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", values.into_iter().collect::<Vec<_>>().join(","))
}

fn indices(values: &[usize]) -> String {
    array(values.iter().map(|value| value.to_string()))
}

fn words(values: &[u32]) -> String {
    array(values.iter().map(|value| format!("\"0x{value:08x}\"")))
}

fn optional_index(value: Option<usize>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

fn frontend_type(value: Type) -> &'static str {
    match value { Type::F32 => "f32", Type::I32 => "i32", Type::Bool => "bool" }
}

fn scalar_type(value: ScalarType) -> &'static str {
    match value { ScalarType::F32 => "f32", ScalarType::I32 => "i32", ScalarType::Bool => "bool" }
}

fn slots(values: &[Slot]) -> String {
    array(values.iter().enumerate().map(|(index, slot)| {
        format!("{{\"index\":{index},\"name\":{},\"owner\":{},\"type\":{},\"initial_word\":\"0x{:08x}\"}}",
            quoted(&slot.name), quoted(&slot.owner), quoted(frontend_type(slot.initial.ty())), slot.initial.bits())
    }))
}

fn program_json(program: &Program) -> String {
    let voices = array(program.voices.iter().map(|group| {
        let members = array(group.voices.iter().enumerate().map(|(index, voice)| {
            format!("{{\"index\":{index},\"owner\":{},\"states\":{},\"delays\":{},\"output\":{},\"rest\":{}}}",
                quoted(&voice.owner), indices(&voice.states), indices(&voice.delays), voice.output, optional_index(voice.rest))
        }));
        format!("{{\"name\":{},\"processor\":{},\"notes\":{},\"shared\":{},\"member_count\":{},\"members\":{members},\"sum\":{}}}",
            quoted(&group.name), quoted(&group.processor), array(group.notes.iter().map(|row| indices(row))),
            indices(&group.shared), group.voices.len(), group.sum)
    }));
    let tables = array(program.tables.iter().map(|table| {
        format!("{{\"id\":{},\"name\":{},\"element_count\":{}}}", table.id, quoted(&table.name), table.elements.len())
    }));
    let delays = array(program.delays.iter().map(|delay| {
        format!("{{\"name\":{},\"owner\":{},\"capacity\":{}}}", quoted(&delay.name), quoted(&delay.owner), delay.capacity)
    }));
    let completion = program.completion.as_ref().map_or_else(|| "null".into(), |value| {
        format!("{{\"complete\":{},\"on_token\":{},\"off_token\":{},\"on_parameter\":{},\"off_parameter\":{}}}",
            value.complete, value.on_token, value.off_token, value.on_parameter, value.off_parameter)
    });
    let writes = array(program.writes.iter().map(|value| {
        format!("{{\"slot\":{},\"value\":{},\"owner\":{}}}", value.slot, value.value, quoted(&value.owner))
    }));
    format!("{{\"name\":{},\"has_input\":{},\"node_count\":{},\"parameter_count\":{},\"parameters\":{},\"state_count\":{},\"states\":{},\"table_count\":{},\"tables\":{tables},\"delay_count\":{},\"delays\":{delays},\"delay_write_count\":{},\"completion\":{completion},\"voice_group_count\":{},\"voice_groups\":{voices},\"write_count\":{},\"writes\":{writes},\"output\":{}}}",
        quoted(&program.name), program.has_input, program.nodes.len(), program.params.len(), slots(&program.params),
        program.states.len(), slots(&program.states), program.tables.len(), program.delays.len(), program.delay_writes.len(),
        program.voices.len(), program.writes.len(), program.output)
}

fn plan_json(plan: &Plan) -> Result<String, String> {
    let persistent_types = plan.persistent_types()?;
    let completion = plan.completion.map_or_else(|| "null".into(), |value| {
        format!("{{\"complete\":{},\"on_token\":{},\"off_token\":{},\"on_parameter\":{},\"off_parameter\":{}}}",
            value.complete, value.on_token, value.off_token, value.on_parameter, value.off_parameter)
    });
    let writes = array(plan.writes.iter().map(|(slot, value)| format!("[{slot},{value}]")));
    Ok(format!("{{\"name\":{},\"has_input\":{},\"value_count\":{},\"parameter_count\":{},\"parameter_initial_words\":{},\"state_count\":{},\"state_initial_words\":{},\"state_types\":{},\"persistent_types\":{},\"table_count\":{},\"table_element_counts\":{},\"completion\":{completion},\"write_count\":{},\"writes\":{writes},\"output\":{},\"context_words\":{},\"fp_mode\":{FP_MODE}}}",
        quoted(&plan.name), plan.has_input, plan.values.len(), plan.parameter_initial.len(), words(&plan.parameter_initial),
        plan.state_initial.len(), words(&plan.state_initial), array(plan.state_types.iter().map(|value| quoted(scalar_type(*value)))),
        array(persistent_types.iter().map(|value| quoted(scalar_type(*value)))), plan.tables.len(),
        array(plan.tables.iter().map(|table| table.len().to_string())), plan.writes.len(), plan.output, plan.context_words()))
}

fn report(status: &str, stage: &str, error: Option<&str>, program: Option<&str>, plan: Option<&str>, compile_calls: usize, lower_calls: usize) -> String {
    format!("{{\"schema\":\"musicalqcompiler.program-plan-inspection\",\"version\":1,\"kind\":\"inspection\",\"status\":{},\"stage\":{},\"error\":{},\"source\":{{\"path\":\"examples/math_voice.aud\",\"embedded\":true,\"utf8_bytes\":{}}},\"entry_request\":{},\"language_revision\":{},\"program\":{},\"plan\":{},\"counters\":{{\"frontend_compile_calls\":{compile_calls},\"plan_lower_calls\":{lower_calls},\"emitter_calls\":0,\"descriptor_calls\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"benchmark_calls\":0}},\"runtime_admission\":false,\"artifact_admission\":false}}",
        quoted(status), quoted(stage), error.map_or_else(|| "null".into(), quoted), SOURCE.len(), quoted(ENTRY),
        quoted(musicalqcompiler::LANGUAGE_REVISION), program.unwrap_or("null"), plan.unwrap_or("null"))
}

fn main() -> ExitCode {
    let mut compile_calls = 0usize;
    let mut lower_calls = 0usize;
    if std::env::args_os().len() != 1 {
        println!("{}", report("C103_PROGRAM_PLAN_INSPECTION_FAILED", "arguments", Some("inspection accepts no arguments"), None, None, compile_calls, lower_calls));
        return ExitCode::FAILURE;
    }
    compile_calls += 1;
    let program = match musicalqlang::compile(SOURCE, Some(ENTRY)) {
        Ok(value) => value,
        Err(error) => {
            println!("{}", report("C103_PROGRAM_PLAN_INSPECTION_FAILED", "frontend", Some(&error.to_string()), None, None, compile_calls, lower_calls));
            return ExitCode::FAILURE;
        }
    };
    let program_report = program_json(&program);
    lower_calls += 1;
    let plan = match Plan::lower(&program) {
        Ok(value) => value,
        Err(error) => {
            println!("{}", report("C103_PROGRAM_PLAN_INSPECTION_FAILED", "lowering", Some(&error), Some(&program_report), None, compile_calls, lower_calls));
            return ExitCode::FAILURE;
        }
    };
    let plan_report = match plan_json(&plan) {
        Ok(value) => value,
        Err(error) => {
            println!("{}", report("C103_PROGRAM_PLAN_INSPECTION_FAILED", "plan-report", Some(&error), Some(&program_report), None, compile_calls, lower_calls));
            return ExitCode::FAILURE;
        }
    };
    println!("{}", report("C103_PROGRAM_PLAN_INSPECTION_REPORTED", "complete", None, Some(&program_report), Some(&plan_report), compile_calls, lower_calls));
    ExitCode::SUCCESS
}
