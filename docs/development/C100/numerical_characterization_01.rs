use musicalqcompiler::{plan::{Instruction, Plan}, reference::Evaluator};
use musicalqlang::ir::{fold_node, Op, Program, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(not(target_arch = "x86_64"))]
compile_error!("C100 characterization requires the admitted x86_64 target");

#[derive(Clone, Copy)]
struct Vector {
    label: &'static str,
    value: i32,
    nearest: u32,
    down: u32,
    up: u32,
    zero: u32,
}

const VECTORS: [Vector; 6] = [
    Vector { label: "positive-tie-even", value: 16777217, nearest: 0x4b800000, down: 0x4b800000, up: 0x4b800001, zero: 0x4b800000 },
    Vector { label: "positive-tie-odd", value: 16777219, nearest: 0x4b800002, down: 0x4b800001, up: 0x4b800002, zero: 0x4b800001 },
    Vector { label: "negative-tie-even", value: -16777217, nearest: 0xcb800000, down: 0xcb800001, up: 0xcb800000, zero: 0xcb800000 },
    Vector { label: "negative-tie-odd", value: -16777219, nearest: 0xcb800002, down: 0xcb800002, up: 0xcb800001, zero: 0xcb800001 },
    Vector { label: "i32-maximum", value: i32::MAX, nearest: 0x4f000000, down: 0x4effffff, up: 0x4f000000, zero: 0x4effffff },
    Vector { label: "i32-minimum", value: i32::MIN, nearest: 0xcf000000, down: 0xcf000000, up: 0xcf000000, zero: 0xcf000000 },
];
const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

unsafe fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }
}

struct CallerMode(u32);
impl CallerMode {
    fn install(mode: u32) -> Self {
        let saved = mxcsr();
        unsafe { set_mxcsr(mode); }
        Self(saved)
    }
}
impl Drop for CallerMode {
    fn drop(&mut self) { unsafe { set_mxcsr(self.0); } }
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""), '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"), '\r' => result.push_str("\\r"), '\t' => result.push_str("\\t"),
            ch if ch < '\u{20}' => result.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => result.push(ch),
        }
    }
    result.push('"'); result
}

fn words(value: &[u32]) -> String { format!("[{}]", value.iter().map(u32::to_string).collect::<Vec<_>>().join(",")) }
fn optional(value: Option<u32>) -> String { value.map_or_else(|| "null".into(), |v| v.to_string()) }
fn strings(value: &[&str]) -> String { format!("[{}]", value.iter().map(|v| quoted(v)).collect::<Vec<_>>().join(",")) }

fn integer_oracle(value: i32) -> u32 {
    if value == 0 { return 0; }
    let sign = if value < 0 { 0x80000000 } else { 0 };
    let magnitude = if value < 0 { -(value as i64) as u64 } else { value as u64 };
    let mut exponent = 63 - magnitude.leading_zeros();
    let mut significand = if exponent <= 23 { magnitude << (23 - exponent) } else {
        let shift = exponent - 23; let kept = magnitude >> shift;
        let remainder = magnitude & ((1u64 << shift) - 1); let half = 1u64 << (shift - 1);
        kept + u64::from(remainder > half || (remainder == half && kept & 1 != 0))
    };
    if significand == 1 << 24 { significand >>= 1; exponent += 1; }
    sign | ((exponent + 127) << 23) | (significand as u32 & 0x007fffff)
}

fn directed(vector: Vector, mode: u32) -> u32 {
    match mode & 0x6000 { 0x2000 => vector.down, 0x4000 => vector.up, 0x6000 => vector.zero, _ => vector.nearest }
}

struct Captured<T> {
    result: Result<T, String>,
    before: Option<u32>,
    after: Option<u32>,
    outer_before: u32,
    outer_after: u32,
}

fn capture<T>(mode: u32, action: impl FnOnce() -> Result<T, String>) -> Captured<T> {
    let outer_before = mxcsr();
    let mut before = None; let mut after = None;
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _caller = CallerMode::install(mode);
        before = Some(mxcsr());
        let result = action();
        after = Some(mxcsr());
        result
    })).unwrap_or_else(|payload| {
        let message = payload.downcast_ref::<&str>().copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str)).unwrap_or("non-string panic");
        Err(format!("panic: {}", message.chars().take(1536).collect::<String>()))
    });
    Captured { result, before, after, outer_before, outer_after: mxcsr() }
}

#[derive(Default)]
struct Totals {
    observations: usize,
    discrepancy_observations: usize,
    discrepancies: usize,
    infrastructure_errors: usize,
    skipped: usize,
    source_compiles: usize,
    plan_lower_calls: usize,
    fold_node_calls: usize,
    fold_constants_calls: usize,
    reference_ticks: usize,
}

fn record<T>(totals: &mut Totals, kind: &str, vector: Vector, mode: u32, capture: &Captured<T>,
             actual: Option<u32>, details: &str, mut differences: Vec<&str>) {
    if capture.before != Some(mode) { differences.push("installed-caller-word-mismatch"); }
    if capture.after.is_some_and(|value| value != mode) { differences.push("caller-mxcsr-changed"); }
    if capture.outer_before != capture.outer_after { differences.push("outer-mxcsr-cleanup-mismatch"); }
    let error = capture.result.as_ref().err();
    totals.observations += 1;
    totals.discrepancies += differences.len();
    totals.discrepancy_observations += usize::from(!differences.is_empty());
    totals.infrastructure_errors += usize::from(error.is_some() || capture.before != Some(mode) ||
        capture.outer_before != capture.outer_after);
    let changed = capture.after.zip(capture.before).map(|(a, b)| a ^ b);
    let newly_raised = capture.after.zip(capture.before).map(|(a, b)| (a & !b) & 0x3f);
    println!("{{\"schema\":\"C100-numerical-observation-v1\",\"kind\":{},\"case\":{},\"input_i32\":{},\"caller_mxcsr\":{},\"expected_nearest_word\":{},\"directed_counterfactual_word\":{},\"actual_word\":{},\"actual_matches_distinct_directed_word\":{},\"attempted\":true,\"before_mxcsr\":{},\"after_mxcsr\":{},\"changed_mxcsr_bits\":{},\"new_status_bits\":{},\"outer_before_mxcsr\":{},\"outer_after_mxcsr\":{},\"cleanup_restored\":{},\"discrepancies\":{},\"infrastructure_error\":{},\"details\":{}}}",
        quoted(kind), quoted(vector.label), vector.value, mode, vector.nearest, directed(vector, mode), optional(actual),
        actual == Some(directed(vector, mode)) && directed(vector, mode) != vector.nearest,
        optional(capture.before), optional(capture.after), optional(changed), optional(newly_raised),
        capture.outer_before, capture.outer_after, capture.outer_before == capture.outer_after, strings(&differences),
        error.map_or_else(|| "null".into(), |e| quoted(&e.chars().take(2048).collect::<String>())), details);
}

fn skipped(totals: &mut Totals, kind: &str, vector: Vector, mode: u32) {
    totals.observations += 1; totals.skipped += 1;
    println!("{{\"schema\":\"C100-numerical-observation-v1\",\"kind\":{},\"case\":{},\"input_i32\":{},\"caller_mxcsr\":{},\"expected_nearest_word\":{},\"attempted\":false,\"before_mxcsr\":null,\"after_mxcsr\":null,\"actual_word\":null,\"discrepancies\":[],\"infrastructure_error\":\"source prerequisite unavailable; not executed\"}}",
        quoted(kind), quoted(vector.label), vector.value, mode, vector.nearest);
}

fn source(vector: Vector) -> String {
    format!("processor NumericalBoundary {{ state integer: i32 = {}; state known: f32 = {}.0; state folded: f32 = 0.0; output y: f32; process {{ integer <- integer; known <- known; folded <- to_f32({}); y = to_f32(integer); }} }}", vector.value, vector.value, vector.value)
}

fn write_value(program: &Program) -> Option<usize> {
    let values: Vec<_> = program.writes.iter().filter(|write| write.slot == 2).map(|write| write.value).collect();
    (values.len() == 1).then(|| values[0])
}

fn dynamic_output(program: &Program) -> bool {
    matches!(program.nodes.get(program.output).map(|node| &node.op), Some(Op::ToF32(value))
        if matches!(program.nodes.get(*value).map(|node| &node.op), Some(Op::State(0))))
}

fn run() -> i32 {
    if VECTORS.iter().any(|vector| integer_oracle(vector.value) != vector.nearest) {
        println!("{{\"kind\":\"summary\",\"status\":\"C100_HARNESS_INFRASTRUCTURE_FAILURE\",\"infrastructure_errors\":1,\"reason\":\"manual expected literal and integer oracle disagree\",\"observations\":0,\"generated_DSP_executions\":0}}");
        return 1;
    }
    let mut totals = Totals::default();
    for vector in VECTORS { for mode in MODES {
        totals.fold_node_calls += 1;
        let folded_node = capture(mode, || Ok(fold_node(&Op::ToF32(0), &[Some(Value::I32(std::hint::black_box(vector.value)))])));
        let actual = folded_node.result.as_ref().ok().and_then(|value| match value { Some(Value::F32(value)) => Some(value.to_bits()), _ => None });
        let mut differences = Vec::new();
        if actual != Some(vector.nearest) && folded_node.result.is_ok() { differences.push("known-fold-node-word-or-kind"); }
        let actual_kind = match &folded_node.result { Ok(Some(Value::F32(_))) => "f32", Ok(Some(Value::I32(_))) => "i32",
            Ok(Some(Value::Bool(_))) => "bool", Ok(None) => "none", Err(_) => "unavailable" };
        let details = format!("{{\"known_operand_type\":\"i32\",\"expected_result_type\":\"f32\",\"actual_result_type\":{}}}", quoted(actual_kind));
        record(&mut totals, "fold_node", vector, mode, &folded_node, actual, &details, differences);

        totals.source_compiles += 1;
        let text = source(vector); let lowered = std::cell::Cell::new(false);
        let compiled = capture(mode, || {
            let program = musicalqlang::compile(&text, None).map_err(|error| error.to_string())?;
            lowered.set(true);
            let plan = Plan::lower(&program)?;
            Ok((program, plan))
        });
        totals.plan_lower_calls += usize::from(lowered.get());
        let mut differences = Vec::new(); let mut actual = None;
        let details = if let Ok((program, plan)) = &compiled.result {
            let expected_initial = [vector.value as u32, vector.nearest, 0];
            let source_initial: Vec<_> = program.states.iter().map(|slot| slot.initial.bits()).collect();
            actual = plan.state_initial.get(1).copied();
            if source_initial != expected_initial { differences.push("source-initializer-words"); }
            if plan.state_initial != source_initial { differences.push("plan-initializer-transport"); }
            if !dynamic_output(program) { differences.push("source-runtime-to-f32-not-retained"); }
            if !write_value(program).is_some_and(|value| matches!(program.nodes[value].op, Op::ToF32(_))) { differences.push("source-constant-to-f32-already-replaced"); }
            if !matches!(plan.values.get(plan.output).map(|value| &value.instruction), Some(Instruction::ToF32(_))) { differences.push("raw-plan-to-f32-not-retained"); }
            format!("{{\"source\":{},\"expected_initial_words\":{},\"program_initial_words\":{},\"plan_initial_words\":{},\"raw_value_count\":{},\"runtime_to_f32_retained\":{},\"compiler_worker_mxcsr\":null}}", quoted(&text), words(&expected_initial), words(&source_initial), words(&plan.state_initial), program.nodes.len(), dynamic_output(program))
        } else { "{}".into() };
        record(&mut totals, "source_pipeline", vector, mode, &compiled, actual, &details, differences);

        let Ok((program, plan)) = &compiled.result else {
            skipped(&mut totals, "fold_constants", vector, mode);
            skipped(&mut totals, "reference_tick", vector, mode);
            continue;
        };
        let mut clone = program.clone();
        totals.fold_constants_calls += 1;
        let folded = capture(mode, || clone.fold_constants().map_err(|error| error.to_string()));
        let actual = write_value(&clone).and_then(|value| match clone.nodes[value].op { Op::Constant(Value::F32(value)) => Some(value.to_bits()), _ => None });
        let initial_words: Vec<_> = clone.states.iter().map(|slot| slot.initial.bits()).collect();
        let mut differences = Vec::new();
        if initial_words != plan.state_initial { differences.push("fold-changed-initializer-words"); }
        if folded.result.is_ok() {
            if actual != Some(vector.nearest) { differences.push("known-fold-constants-word-or-kind"); }
            if !dynamic_output(&clone) { differences.push("dynamic-state-conversion-was-folded"); }
            if folded.result.as_ref().is_ok_and(|changed| *changed == 0) { differences.push("constant-fold-did-no-work"); }
        }
        let changed = folded.result.as_ref().ok().map_or_else(|| "null".into(), usize::to_string);
        let details = format!("{{\"changed_nodes\":{},\"constant_write_slot\":2,\"dynamic_output_retained\":{},\"original_state_initial_words\":{},\"folded_state_initial_words\":{}}}", changed, dynamic_output(&clone), words(&plan.state_initial), words(&initial_words));
        record(&mut totals, "fold_constants", vector, mode, &folded, actual, &details, differences);

        let mut evaluator = Evaluator::new(plan);
        totals.reference_ticks += 1;
        let tick = capture(mode, || Ok(evaluator.tick(plan, 0.0, 48000.0).to_bits()));
        let actual = tick.result.as_ref().ok().copied();
        let actual_state: Vec<_> = evaluator.state().iter().map(|value| value.to_bits()).collect();
        let expected_state = [vector.value as u32, vector.nearest, vector.nearest];
        let mut differences = Vec::new();
        if tick.result.is_ok() {
            if actual != Some(vector.nearest) { differences.push("runtime-reference-conversion-word"); }
            if actual_state != expected_state { differences.push("runtime-reference-state-words"); }
        }
        let details = format!("{{\"expected_state_words\":{},\"actual_state_words\":{},\"ticks\":1,\"generated_code_execution\":false}}", words(&expected_state), words(&actual_state));
        record(&mut totals, "reference_tick", vector, mode, &tick, actual, &details, differences);
    }}
    let status = if totals.infrastructure_errors != 0 || totals.skipped != 0 { "C100_HARNESS_INFRASTRUCTURE_FAILURE" }
        else if totals.discrepancies != 0 { "C100_CHARACTERIZATION_COMPLETE_WITH_DIFFERENCES" } else { "C100_CHARACTERIZATION_COMPLETE_NO_DIFFERENCES" };
    println!("{{\"schema\":\"C100-numerical-characterization-v1\",\"kind\":\"summary\",\"status\":{},\"vectors\":6,\"caller_modes\":6,\"expected_observations\":144,\"observations\":{},\"fold_node_calls\":{},\"source_compiles\":{},\"plan_lower_calls\":{},\"fold_constants_calls\":{},\"reference_ticks\":{},\"discrepancy_observations\":{},\"discrepancies\":{},\"infrastructure_errors\":{},\"skipped_observations\":{},\"numerical_differences_are_characterization_findings\":true,\"frontend_worker_mxcsr_observed\":false,\"generated_DSP_executions\":0,\"runtime_qualification\":false}}",
        quoted(status), totals.observations, totals.fold_node_calls, totals.source_compiles, totals.plan_lower_calls,
        totals.fold_constants_calls, totals.reference_ticks, totals.discrepancy_observations, totals.discrepancies,
        totals.infrastructure_errors, totals.skipped);
    i32::from(totals.infrastructure_errors != 0 || totals.skipped != 0)
}

fn main() { std::process::exit(run()); }
