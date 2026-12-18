use musicalqcompiler::{decisions::{self, Disposition, Eligibility, Report, Route, RouteRefusal},
    llvm::{self, IntervalDivisions, Literals, Options},
    plan::{Arithmetic, CompletionObservation, Instruction, Located, Plan}};
use musicalqlang::Span;
use std::fmt::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

const FIXTURE: &str = include_str!("fixtures/decisions_01.aud");
const MATH: &str = include_str!("../../../examples/math_voice.aud");
const DEFAULT_IR: &str = include_str!("../../../artifacts/checkpoint-C104-01/emission/llvm.ll");
const DEFAULT_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin");
const LABEL: &str = "voice \"Ω\"\\\n";

#[derive(Default)]
struct Capture {
    records: Vec<String>,
    frontend_compiles: usize,
    fresh_plan_lowers: usize,
    held_plan_lowers: usize,
    inspection_attempts: usize,
    fresh_emission_attempts: usize,
    held_emission_attempts: usize,
    descriptor_calls: usize,
    query_calls: usize,
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"'); out
}

fn need(test: bool, message: &str) -> Result<(), String> {
    if test { Ok(()) } else { Err(message.into()) }
}

fn record_report(c: &mut Capture, label: &str, report: &Report, source: Option<&str>) {
    c.records.push(format!("{{\"kind\":\"report\",\"case\":{},\"report\":{}}}", quoted(label), report.json(source)));
}

fn inspect(c: &mut Capture, plan: &Plan, policy: IntervalDivisions, route: Route) -> Result<Report, String> {
    c.inspection_attempts += 1;
    decisions::inspect_interval_divisions(plan, policy, route)
}

fn validate_rows(report: &Report, ids: &[usize], direct: usize, disposition: Disposition) -> Result<(), String> {
    need(report.decisions().iter().map(|row| row.value).collect::<Vec<_>>() == ids, "division IDs/order changed")?;
    need(report.direct_values() == [direct], "direct match IDs changed")?;
    let expected = [Eligibility::DirectParameterSampleRate, Eligibility::NumeratorNotDirectParameter,
        Eligibility::DenominatorNotSampleRate, Eligibility::NeitherDirectShape];
    for (row, eligibility) in report.decisions().iter().zip(expected) {
        need(row.eligibility == eligibility, "shape classification changed")?;
        let want = if eligibility == Eligibility::DirectParameterSampleRate { disposition } else { Disposition::Refused };
        need(row.disposition == want, "decision disposition changed")?;
    }
    need(report.applied_values() == if disposition == Disposition::Applied { vec![direct] } else { Vec::new() }, "applied ID credit changed")
}

fn run(c: &mut Capture) -> Result<(), String> {
    c.frontend_compiles += 1;
    let program = musicalqlang::compile(FIXTURE, Some("Decisions")).map_err(|e| e.diagnostic("fixture", FIXTURE))?;
    c.fresh_plan_lowers += 1;
    let plan = Plan::lower(&program)?;
    c.held_plan_lowers += 1;
    let held = old_musicalqcompiler::plan::Plan::lower(&program)?;
    need(plan.dump() == held.dump(), "held/fresh fixture lowering differs")?;
    let ids = plan.values.iter().enumerate().filter_map(|(id, located)|
        matches!(located.instruction, Instruction::Binary(Arithmetic::Div, ..)).then_some(id)).collect::<Vec<_>>();
    need(ids.len() == 4, "fixture must contain four source divisions")?;
    let direct = ids[0];
    let facts = ids.iter().map(|id| {
        let Instruction::Binary(Arithmetic::Div, a, b) = plan.values[*id].instruction else { unreachable!() };
        let span = plan.values[*id].span;
        format!("{{\"value\":{id},\"a\":{a},\"b\":{b},\"start\":{},\"end\":{},\"a_operation\":{},\"b_operation\":{}}}",
            span.start, span.end, quoted(&format!("{:?}", plan.values[a].instruction)), quoted(&format!("{:?}", plan.values[b].instruction)))
    }).collect::<Vec<_>>().join(",");
    c.records.push(format!("{{\"kind\":\"fixture\",\"plan_dump\":{},\"held_plan_dump\":{},\"divisions\":[{}]}}", quoted(&plan.dump()), quoted(&held.dump()), facts));
    c.descriptor_calls += 1;
    let fresh_descriptor = musicalqcompiler::module::descriptor(&plan)?;
    c.descriptor_calls += 1;
    let held_descriptor = old_musicalqcompiler::module::descriptor(&held)?;
    need(fresh_descriptor == held_descriptor, "fixture descriptor changed")?;
    let original = format!("{plan:?}");
    let mut emitted = Vec::new();
    for literals in [Literals::Legacy, Literals::Interned] {
        for policy in [IntervalDivisions::Legacy, IntervalDivisions::FirstFrame] {
            let options = Options { literals, tick_noimplicitfloat: false };
            c.fresh_emission_attempts += 1;
            let result = llvm::emit_with_interval_divisions_report(&plan, options, policy)?;
            let snapshot = result.report().clone();
            need(result.ir().starts_with("target triple"), "missing emitted IR")?;
            let (ir, report) = result.into_parts();
            need(report == snapshot && report.emitted() && report.route_refusal().is_none(), "emission report ownership changed")?;
            validate_rows(&report, &ids, direct, if policy == IntervalDivisions::FirstFrame { Disposition::Applied } else { Disposition::Disabled })?;
            c.held_emission_attempts += 1;
            let old = old_musicalqcompiler::llvm::emit_with_interval_divisions(&held,
                old_musicalqcompiler::llvm::Options { literals: if literals == Literals::Legacy { old_musicalqcompiler::llvm::Literals::Legacy } else { old_musicalqcompiler::llvm::Literals::Interned }, tick_noimplicitfloat: false },
                if policy == IntervalDivisions::Legacy { old_musicalqcompiler::llvm::IntervalDivisions::Legacy } else { old_musicalqcompiler::llvm::IntervalDivisions::FirstFrame })?;
            let label = format!("emitted-{:?}-{:?}", literals, policy);
            c.records.push(format!("{{\"kind\":\"emission\",\"case\":{},\"fresh_ir\":{},\"held_ir\":{},\"report\":{}}}", quoted(&label), quoted(&ir), quoted(&old), report.json(Some(LABEL))));
            need(ir == old, "fresh/held fixture emitted bytes differ")?;
            emitted.push(ir);
        }
    }
    for pair in emitted.chunks_exact(2) {
        let tick = |ir: &str| ir.split("\ndefine void @mq_process_v1").next().unwrap().to_owned();
        need(tick(&pair[0]) == tick(&pair[1]), "first-frame changed tick")?;
        let reads = |ir: &str| ir.lines().filter(|line| line.contains("load volatile")).map(str::to_owned).collect::<Vec<_>>();
        need(reads(&pair[0]) == reads(&pair[1]), "first-frame changed volatile reads")?;
        need(!pair[0].contains("%interval_cache"), "legacy gained interval cache")?;
        need(pair[1].contains(&format!("%interval_cache{direct} = phi float")), "applied row lacks emitted capture")?;
    }
    for policy in [IntervalDivisions::FirstFrame, IntervalDivisions::Legacy] {
        let report = inspect(c, &plan, policy, Route::InternalLlvmBlock)?;
        validate_rows(&report, &ids, direct, if policy == IntervalDivisions::FirstFrame { Disposition::Eligible } else { Disposition::Disabled })?;
        need(!report.emitted(), "inspection earned emission")?;
        record_report(c, if policy == IntervalDivisions::FirstFrame { "inspect-first-frame" } else { "inspect-legacy" }, &report, Some(LABEL));
    }
    for route in [Route::InternalLlvmTick, Route::PublicLlvm, Route::Native, Route::NativeAllocated] {
        let report = inspect(c, &plan, IntervalDivisions::FirstFrame, route)?;
        need(report.route() == route && report.route_refusal() == Some(RouteRefusal::UnsupportedRoute)
            && !report.emitted() && report.applied_values().is_empty()
            && report.decisions().iter().all(|row| row.disposition == Disposition::Refused), "unsupported route granted emission")?;
        record_report(c, &format!("inspect-{}", route.name()), &report, Some(LABEL));
    }
    let mut shared_span = plan.clone();
    for id in &ids { shared_span.values[*id].span = Span { start: 17, end: 29 }; }
    let report = inspect(c, &shared_span, IntervalDivisions::FirstFrame, Route::InternalLlvmBlock)?;
    validate_rows(&report, &ids, direct, Disposition::Eligible)?;
    need(report.decisions().iter().all(|row| row.span == Span { start: 17, end: 29 }), "duplicate spans not preserved")?;
    record_report(c, "inspect-duplicate-spans", &report, Some(LABEL));
    let mut missing = plan.clone();
    for located in &mut missing.values { located.span = Span::default(); }
    let report = inspect(c, &missing, IntervalDivisions::FirstFrame, Route::InternalLlvmBlock)?;
    validate_rows(&report, &ids, direct, Disposition::Eligible)?;
    record_report(c, "inspect-missing-spans", &report, None);
    let mut tables = plan.clone(); tables.tables.push(vec![1.0f32.to_bits()]);
    let mut completion = plan.clone();
    completion.parameter_initial.extend([0, 0]);
    let at = completion.values.len();
    for instruction in [Instruction::BoolConstant(true), Instruction::Parameter(1), Instruction::Parameter(2)] {
        completion.values.push(Located { instruction, span: Span::default() });
    }
    completion.completion = Some(CompletionObservation { complete: at, on_token: at + 1, off_token: at + 2, on_parameter: 1, off_parameter: 2 });
    let mut both = completion.clone(); both.tables = tables.tables.clone();
    for (label, variant, refusal, expected_error) in [
        ("inspect-tables", &tables, RouteRefusal::TablesUnsupported, "table-bearing machine emission is unsupported in C028; immutable storage and address qualification are pending; no fallback"),
        ("inspect-completion", &completion, RouteRefusal::CompletionUnsupported, musicalqcompiler::completion::EMISSION_UNSUPPORTED),
        ("inspect-both-resources", &both, RouteRefusal::CompletionUnsupported, musicalqcompiler::completion::EMISSION_UNSUPPORTED),
    ] {
        let report = inspect(c, variant, IntervalDivisions::FirstFrame, Route::InternalLlvmBlock)?;
        need(report.route_refusal() == Some(refusal) && report.direct_values() == [direct]
            && report.decisions().iter().all(|row| row.disposition == Disposition::Refused), "resource inspection refusal changed")?;
        record_report(c, label, &report, None);
        c.fresh_emission_attempts += 1;
        let error = llvm::emit_with_interval_divisions_report(variant, Options::default(), IntervalDivisions::FirstFrame).unwrap_err();
        c.records.push(format!("{{\"kind\":\"emission-refusal\",\"case\":{},\"error\":{}}}", quoted(label), quoted(&error)));
        need(error == expected_error, "existing resource emission error changed")?;
    }
    let report = inspect(c, &both, IntervalDivisions::FirstFrame, Route::Native)?;
    need(report.route_refusal() == Some(RouteRefusal::UnsupportedRoute), "unsupported route precedence changed")?;
    record_report(c, "inspect-unsupported-before-resources", &report, None);
    for (label, wrong_type) in [("invalid-operand-bound", false), ("invalid-operand-type", true)] {
        let mut malformed = plan.clone();
        if wrong_type { malformed.values[direct].instruction = Instruction::BoolConstant(true); }
        else { malformed.values[direct].instruction = Instruction::Binary(Arithmetic::Div, usize::MAX, 0); }
        c.inspection_attempts += 1;
        let error = decisions::inspect_interval_divisions(&malformed, IntervalDivisions::FirstFrame, Route::InternalLlvmBlock).unwrap_err();
        c.records.push(format!("{{\"kind\":\"plan-refusal\",\"case\":{},\"error\":{}}}", quoted(label), quoted(&error)));
        need(error.starts_with("invalid plan dependency/storage/type at value"), "malformed plan was not verified before classification")?;
    }
    let mut no_divisions = plan.clone();
    for id in &ids {
        let Instruction::Binary(_, a, b) = no_divisions.values[*id].instruction else { unreachable!() };
        no_divisions.values[*id].instruction = Instruction::Binary(Arithmetic::Mul, a, b);
    }
    let report = inspect(c, &no_divisions, IntervalDivisions::FirstFrame, Route::InternalLlvmBlock)?;
    need(report.decisions().is_empty() && !report.emitted(), "empty inspection gained decisions")?;
    record_report(c, "inspect-no-divisions", &report, None);
    c.fresh_emission_attempts += 1;
    let empty = llvm::emit_with_interval_divisions_report(&no_divisions, Options::default(), IntervalDivisions::FirstFrame)?;
    need(empty.report().emitted() && empty.report().decisions().is_empty() && !empty.ir().contains("%interval_cache"), "empty emission gained applied work")?;
    record_report(c, "emitted-no-divisions", empty.report(), None);
    need(format!("{plan:?}") == original, "report or emission modified input Plan")?;
    c.frontend_compiles += 1;
    let math_program = musicalqlang::compile(MATH, Some("MathVoice")).map_err(|e| e.diagnostic("math", MATH))?;
    c.fresh_plan_lowers += 1;
    let math = Plan::lower(&math_program)?;
    c.descriptor_calls += 1;
    let descriptor = musicalqcompiler::module::descriptor(&math)?;
    need(descriptor == DEFAULT_DESCRIPTOR, "retained default descriptor bytes changed")?;
    c.fresh_emission_attempts += 1;
    let default = llvm::emit(&math)?;
    c.query_calls += 1;
    let combined = default + &musicalqcompiler::module::llvm_query(&descriptor)?;
    c.records.push(format!("{{\"kind\":\"default-compatibility\",\"combined_ir\":{},\"expected_ir_bytes\":{},\"descriptor_bytes\":{},\"descriptor_equal\":{}}}", quoted(&combined), DEFAULT_IR.len(), descriptor.len(), descriptor == DEFAULT_DESCRIPTOR));
    need(combined == DEFAULT_IR, "retained MathVoice default IR bytes changed")?;
    need(c.inspection_attempts == 15 && c.fresh_emission_attempts == 9 && c.held_emission_attempts == 4
        && c.frontend_compiles == 2 && c.fresh_plan_lowers == 2 && c.held_plan_lowers == 1
        && c.descriptor_calls == 3 && c.query_calls == 1, "fixed operation counters differ")
}

fn main() {
    let mut c = Capture::default();
    let captured = catch_unwind(AssertUnwindSafe(|| run(&mut c)));
    let error = match captured { Ok(Ok(())) => None, Ok(Err(error)) => Some(error), Err(_) => Some("panic during checks".into()) };
    println!(concat!("{{\"schema\":\"C108-decision-report-checks-v1\",\"passed\":{},\"error\":{},",
        "\"frontend_compiles\":{},\"fresh_plan_lowers\":{},\"held_plan_lowers\":{},\"inspection_attempts\":{},",
        "\"fresh_emission_attempts\":{},\"held_emission_attempts\":{},\"descriptor_calls\":{},\"query_calls\":{},",
        "\"artifact_builds\":0,\"host_calls\":0,\"generated_DSP_executions\":0,\"performance_qualification\":false,\"records\":[{}]}}"),
        error.is_none(), error.as_deref().map(quoted).unwrap_or_else(|| "null".into()), c.frontend_compiles,
        c.fresh_plan_lowers, c.held_plan_lowers, c.inspection_attempts, c.fresh_emission_attempts,
        c.held_emission_attempts, c.descriptor_calls, c.query_calls, c.records.join(","));
    if error.is_some() { std::process::exit(1); }
}
