use musicalqcompiler::{llvm, module, plan::{Plan, ScalarType, FP_MODE}};
use musicalqlang::ir::{Program, Type};
use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SOURCE: &str = include_str!("../../../examples/math_voice.aud");
const ENTRY: &str = "MathVoice";
const OUTPUT: &str = "artifacts/checkpoint-C109-01/emission";
const RETAINED_PLAN: &str = include_str!("../../../artifacts/checkpoint-C104-01/emission/llvm.plan");
const RETAINED_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin");
const APPLIED_VALUES: [usize; 4] = [59, 137, 215, 293];
const PAYLOAD_CAP: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct Evidence {
    stage: &'static str,
    owned_output: bool,
    calls: [usize; 6],
    payloads: Vec<(&'static str, usize)>,
    program: Option<String>,
    plan: Option<String>,
    joins: Option<String>,
    decisions: Option<String>,
    kernel_bytes: usize,
    query_bytes: usize,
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

fn scalar_type(value: ScalarType) -> &'static str {
    match value { ScalarType::F32 => "f32", ScalarType::I32 => "i32", ScalarType::Bool => "bool" }
}

fn program_type(value: Type) -> ScalarType {
    match value { Type::F32 => ScalarType::F32, Type::I32 => ScalarType::I32, Type::Bool => ScalarType::Bool }
}

fn observations(program: &Program, plan: &Plan, evidence: &mut Evidence) {
    evidence.program = Some(format!("{{\"name\":{},\"has_input\":{},\"node_count\":{},\"parameter_count\":{},\"state_count\":{},\"table_count\":{},\"delay_count\":{},\"delay_write_count\":{},\"completion_present\":{},\"voice_group_count\":{},\"write_count\":{},\"output\":{}}}",
        quoted(&program.name), program.has_input, program.nodes.len(), program.params.len(), program.states.len(),
        program.tables.len(), program.delays.len(), program.delay_writes.len(), program.completion.is_some(),
        program.voices.len(), program.writes.len(), program.output));
    evidence.plan = Some(format!("{{\"name\":{},\"has_input\":{},\"value_count\":{},\"parameter_count\":{},\"state_count\":{},\"table_count\":{},\"completion_present\":{},\"write_count\":{},\"output\":{},\"context_words\":{},\"fp_mode\":{FP_MODE},\"parameter_initial_words\":{},\"state_initial_words\":{},\"state_types\":[{}]}}",
        quoted(&plan.name), plan.has_input, plan.values.len(), plan.parameter_initial.len(), plan.state_initial.len(),
        plan.tables.len(), plan.completion.is_some(), plan.writes.len(), plan.output, plan.context_words(),
        words(&plan.parameter_initial), words(&plan.state_initial),
        plan.state_types.iter().map(|value| quoted(scalar_type(*value))).collect::<Vec<_>>().join(",")));
    let parameters: Vec<_> = program.params.iter().map(|slot| slot.initial.bits()).collect();
    let states: Vec<_> = program.states.iter().map(|slot| slot.initial.bits()).collect();
    let types: Vec<_> = program.states.iter().map(|slot| program_type(slot.initial.ty())).collect();
    let writes: Vec<_> = program.writes.iter().map(|value| (value.slot, value.value)).collect();
    evidence.joins = Some(format!("{{\"name\":{},\"input\":{},\"value_count\":{},\"parameter_initial_words\":{},\"state_initial_words\":{},\"state_types\":{},\"ordered_writes\":{},\"output\":{},\"both_completion_none\":{},\"both_table_free\":{},\"program_delay_free\":{}}}",
        program.name == plan.name, program.has_input == plan.has_input, program.nodes.len() == plan.values.len(),
        parameters == plan.parameter_initial, states == plan.state_initial, types == plan.state_types,
        writes == plan.writes, program.output == plan.output,
        program.completion.is_none() && plan.completion.is_none(), program.tables.is_empty() && plan.tables.is_empty(),
        program.delays.is_empty() && program.delay_writes.is_empty()));
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() > PAYLOAD_CAP { return Err(format!("payload exceeds 2MiB: {}", path.display())); }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    let actual = file.metadata().map_err(|e| e.to_string())?.len();
    if actual != bytes.len() as u64 { return Err(format!("written extent differs: {}", path.display())); }
    Ok(bytes.len())
}

fn work(output: &Path, evidence: &mut Evidence) -> Result<(), String> {
    evidence.stage = "arguments";
    if std::env::args_os().len() != 1 { return Err("emission harness accepts no arguments".into()); }
    evidence.stage = "exclusive-output";
    fs::create_dir(output).map_err(|e| e.to_string())?;
    evidence.owned_output = true;
    evidence.stage = "frontend";
    evidence.calls[0] += 1;
    let program = musicalqlang::compile(SOURCE, Some(ENTRY)).map_err(|e| e.to_string())?;
    evidence.stage = "lowering";
    evidence.calls[1] += 1;
    let plan = Plan::lower(&program)?;
    observations(&program, &plan, evidence);
    evidence.stage = "descriptor";
    evidence.calls[2] += 1;
    let descriptor = module::descriptor(&plan)?;
    evidence.stage = "llvm-kernel";
    evidence.calls[3] += 1;
    let emission = llvm::emit_with_interval_divisions_report(&plan, llvm::Options::default(), llvm::IntervalDivisions::FirstFrame)?;
    let decisions = emission.report();
    evidence.decisions = Some(decisions.json(Some("examples/math_voice.aud")));
    let selected = decisions.direct_values() == APPLIED_VALUES && decisions.applied_values() == APPLIED_VALUES
        && decisions.emitted() && decisions.route_refusal().is_none() && decisions.decisions().len() == APPLIED_VALUES.len();
    let kernel = emission.into_parts().0;
    evidence.kernel_bytes = kernel.len();
    evidence.stage = "llvm-query";
    evidence.calls[4] += 1;
    let query = module::llvm_query(&descriptor)?;
    evidence.query_bytes = query.len();
    let ir = kernel + &query;
    evidence.combined_bytes = Some(ir.len());
    evidence.stage = "plan-dump";
    evidence.calls[5] += 1;
    let dump = plan.dump();
    for (name, bytes) in [("llvm.descriptor.bin", descriptor.as_slice()), ("llvm.ll", ir.as_bytes()), ("llvm.plan", dump.as_bytes()),
        ("llvm.decisions.json", evidence.decisions.as_ref().ok_or("missing actual decisions")?.as_bytes())] {
        evidence.stage = name;
        let actual = write_new(&output.join(name), bytes)?;
        evidence.payloads.push((name, actual));
    }
    evidence.stage = "candidate-checks";
    if descriptor != RETAINED_DESCRIPTOR { return Err("candidate descriptor differs from retained default".into()); }
    if dump != RETAINED_PLAN { return Err("candidate Plan differs from retained default".into()); }
    if !selected { return Err("candidate must emit exactly the four retained direct divisions".into()); }
    evidence.stage = "complete";
    Ok(())
}

fn report(evidence: &Evidence, error: Option<&str>) -> String {
    let files = evidence.payloads.iter().map(|(name, bytes)| format!("{{\"name\":{},\"bytes\":{bytes}}}", quoted(name))).collect::<Vec<_>>().join(",");
    let defaults = llvm::Options::default();
    let literals = match defaults.literals { llvm::Literals::Legacy => "legacy", llvm::Literals::Interned => "interned" };
    let combined_bytes = evidence.combined_bytes.map_or_else(|| "null".into(), |value| value.to_string());
    format!("{{\"schema\":\"musicalqcompiler.first-frame-candidate-emission\",\"version\":1,\"status\":{},\"stage\":{},\"error\":{},\"source\":{{\"path\":\"examples/math_voice.aud\",\"embedded\":true,\"utf8_bytes\":{}}},\"entry_request\":{},\"language_revision\":{},\"output_directory\":{},\"output_directory_created\":{},\"payload_files\":[{files}],\"kernel_ir_bytes\":{},\"query_ir_bytes\":{},\"combined_ir_bytes\":{},\"candidate_route\":{{\"api\":\"llvm::emit_with_interval_divisions_report\",\"literals\":{},\"tick_noimplicitfloat\":{},\"interval_divisions\":\"first-frame\",\"query_api\":\"module::llvm_query\",\"compilation_units\":1}},\"intended_exports\":[\"mq_tick_v1\",\"mq_process_v1\",\"mq_query_v1\"],\"program\":{},\"plan\":{},\"program_plan_joins\":{},\"decisions\":{},\"counters\":{{\"frontend_compile_calls\":{},\"plan_lower_calls\":{},\"module_descriptor_calls\":{},\"llvm_emit_with_interval_divisions_report_calls\":{},\"llvm_query_calls\":{},\"plan_dump_calls\":{},\"artifact_build_calls\":0,\"tool_commands\":0,\"reference_ticks\":0,\"host_calls\":0,\"generated_dsp_executions\":0,\"benchmark_calls\":0}},\"counter_scope\":\"explicit harness entrypoints; internal verification calls are not separately counted\",\"object_produced\":false,\"image_produced\":false,\"artifact_admission\":false,\"runtime_admission\":false}}",
        quoted(if error.is_none() { "C109_FIRST_FRAME_CANDIDATE_EMISSION_REPORTED" } else { "C109_FIRST_FRAME_CANDIDATE_EMISSION_FAILED" }),
        quoted(evidence.stage), error.map_or_else(|| "null".into(), quoted), SOURCE.len(), quoted(ENTRY),
        quoted(musicalqcompiler::LANGUAGE_REVISION), quoted(OUTPUT), evidence.owned_output,
        evidence.kernel_bytes, evidence.query_bytes, combined_bytes,
        quoted(literals), defaults.tick_noimplicitfloat,
        evidence.program.as_deref().unwrap_or("null"), evidence.plan.as_deref().unwrap_or("null"), evidence.joins.as_deref().unwrap_or("null"),
        evidence.decisions.as_deref().unwrap_or("null"),
        evidence.calls[0], evidence.calls[1], evidence.calls[2], evidence.calls[3], evidence.calls[4], evidence.calls[5])
}

fn main() -> ExitCode {
    let output: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(OUTPUT);
    let mut evidence = Evidence::default();
    let mut error = work(&output, &mut evidence).err();
    let mut line = report(&evidence, error.as_deref());
    line.push('\n');
    if evidence.owned_output {
        if let Err(failure) = write_new(&output.join("REPORT_01.json"), line.as_bytes()) {
            evidence.stage = "report-write";
            error = Some(match error { Some(previous) => format!("{previous}; report-write: {failure}"), None => failure });
            line = report(&evidence, error.as_deref());
            line.push('\n');
        }
    }
    print!("{line}");
    if error.is_none() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
