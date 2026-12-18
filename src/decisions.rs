use crate::{diagnostics::{quoted, Diagnostic}, llvm::{self, IntervalDivisions}, load_program_file, numerics,
    plan::{Arithmetic, BooleanOp, Comparison, DelayPolicy, Instruction, IntegerArithmetic, Plan, ScalarType},
    report_source::ReportSource, Result, LANGUAGE_REVISION};
use musicalqlang::Span;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route { InternalLlvmBlock, InternalLlvmTick, PublicLlvm, Native, NativeAllocated }

impl Route {
    pub fn name(self) -> &'static str {
        match self {
            Self::InternalLlvmBlock => "internal-llvm-block",
            Self::InternalLlvmTick => "internal-llvm-tick",
            Self::PublicLlvm => "public-llvm",
            Self::Native => "native",
            Self::NativeAllocated => "native-allocated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteRefusal { UnsupportedRoute, CompletionUnsupported, TablesUnsupported }

impl RouteRefusal {
    pub fn name(self) -> &'static str {
        match self {
            Self::UnsupportedRoute => "unsupported-route",
            Self::CompletionUnsupported => "completion-unsupported",
            Self::TablesUnsupported => "tables-unsupported",
        }
    }

    fn reason(self) -> Reason {
        match self {
            Self::UnsupportedRoute => Reason::UnsupportedRoute,
            Self::CompletionUnsupported => Reason::CompletionUnsupported,
            Self::TablesUnsupported => Reason::TablesUnsupported,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    DirectParameterSampleRate,
    NumeratorNotDirectParameter,
    DenominatorNotSampleRate,
    NeitherDirectShape,
}

impl Eligibility {
    pub fn name(self) -> &'static str {
        match self {
            Self::DirectParameterSampleRate => "direct-parameter-over-sample-rate",
            Self::NumeratorNotDirectParameter => "numerator-not-direct-parameter",
            Self::DenominatorNotSampleRate => "denominator-not-sample-rate",
            Self::NeitherDirectShape => "neither-direct-shape",
        }
    }

    fn refusal(self) -> Option<Reason> {
        match self {
            Self::DirectParameterSampleRate => None,
            Self::NumeratorNotDirectParameter => Some(Reason::NumeratorNotDirectParameter),
            Self::DenominatorNotSampleRate => Some(Reason::DenominatorNotSampleRate),
            Self::NeitherDirectShape => Some(Reason::NeitherDirectShape),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition { Eligible, Disabled, Applied, Refused }

impl Disposition {
    pub fn name(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::Disabled => "disabled",
            Self::Applied => "applied",
            Self::Refused => "refused",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    AwaitingInternalEmission,
    PolicyLegacy,
    FirstFrameCaptureReuseEmitted,
    NumeratorNotDirectParameter,
    DenominatorNotSampleRate,
    NeitherDirectShape,
    UnsupportedRoute,
    CompletionUnsupported,
    TablesUnsupported,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Self::AwaitingInternalEmission => "awaiting-internal-emission",
            Self::PolicyLegacy => "policy-legacy",
            Self::FirstFrameCaptureReuseEmitted => "first-frame-capture-reuse-emitted",
            Self::NumeratorNotDirectParameter => "numerator-not-direct-parameter",
            Self::DenominatorNotSampleRate => "denominator-not-sample-rate",
            Self::NeitherDirectShape => "neither-direct-shape",
            Self::UnsupportedRoute => "unsupported-route",
            Self::CompletionUnsupported => "completion-unsupported",
            Self::TablesUnsupported => "tables-unsupported",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operand {
    pub value: usize,
    pub operation: &'static str,
    pub ty: ScalarType,
    pub span: Span,
    pub parameter_slot: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DivisionDecision {
    pub value: usize,
    pub ty: ScalarType,
    pub span: Span,
    pub operands: [Operand; 2],
    pub parameter_slot: Option<usize>,
    pub eligibility: Eligibility,
    pub disposition: Disposition,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    processor: String,
    policy: IntervalDivisions,
    route: Route,
    route_refusal: Option<RouteRefusal>,
    emitted: bool,
    decisions: Vec<DivisionDecision>,
}

impl Report {
    pub fn policy(&self) -> IntervalDivisions { self.policy }
    pub fn route(&self) -> Route { self.route }
    pub fn route_refusal(&self) -> Option<RouteRefusal> { self.route_refusal }
    pub fn emitted(&self) -> bool { self.emitted }
    pub fn decisions(&self) -> &[DivisionDecision] { &self.decisions }

    pub fn direct_values(&self) -> Vec<usize> {
        self.decisions.iter().filter(|row| row.eligibility == Eligibility::DirectParameterSampleRate)
            .map(|row| row.value).collect()
    }

    pub fn applied_values(&self) -> Vec<usize> {
        self.decisions.iter().filter(|row| row.disposition == Disposition::Applied)
            .map(|row| row.value).collect()
    }

    pub fn json(&self, source_path: Option<&str>) -> String {
        self.json_with_source(source_path, None)
    }

    fn json_with_source(&self, source_path: Option<&str>, source: Option<&ReportSource<'_>>) -> String {
        let version = if source.is_some() { 2 } else { 1 };
        let origin = source.map_or_else(String::new, |source| format!(r#""source":{},"#, source.origin()));
        let provenance = match (source, source_path) {
            (Some(_), _) => "source-snapshot",
            (None, Some(_)) => "caller-supplied-path",
            (None, None) => "absent",
        };
        let policy = numerics::policy();
        let count = |disposition| self.decisions.iter().filter(|row| row.disposition == disposition).count();
        let rows = self.decisions.iter().map(|row| format!(concat!(
            "{{\"value\":{},\"operation\":\"f32-div\",\"type\":{},\"span\":{},",
            "\"operands\":[{},{}],\"parameter_slot\":{},\"eligibility\":{},\"disposition\":{},\"reason\":{}{}}}"
        ), row.value, quoted(type_name(row.ty)), span_json(row.span),
            operand_json(&row.operands[0], source), operand_json(&row.operands[1], source), optional_index(row.parameter_slot),
            quoted(row.eligibility.name()), quoted(row.disposition.name()), quoted(row.reason.name()),
            location_field(source, row.span)))
            .collect::<Vec<_>>().join(",");
        format!(concat!(
            "{{\"schema\":\"musicalqcompiler.emitter-decisions\",\"version\":{},",
            "\"pass\":\"c022-first-frame-parameter-sample-rate\",\"row_scope\":\"all-f32-divisions\",\"processor\":{},\"language_revision\":{},",
            "\"policy\":{},\"route\":{},\"route_status\":{},\"route_reason\":{},\"emission\":{},",
            "\"source_path\":{},\"source_provenance\":{},\"span_units\":\"utf8-bytes\",{}",
            "\"numerical_policy\":{{\"policy_id\":{},\"policy_version\":{},\"fp_mode\":{}}},",
            "\"counts\":{{\"divisions\":{},\"direct_matches\":{},\"eligible\":{},\"disabled\":{},\"applied\":{},\"refused\":{}}},",
            "\"decisions\":[{}],\"evidence\":{{\"scope\":\"selected-source-emission\",\"plan_modified\":false,",
            "\"source_content_binding_verified\":{},\"span_ranges_validated_against_source\":false,",
            "\"span_utf8_boundaries_validated_against_source\":false,\"machine_retention_verified\":false,",
            "\"native_execution_permitted\":false,\"performance_established\":false}}}}"
        ), version, quoted(&self.processor), quoted(LANGUAGE_REVISION), quoted(policy_name(self.policy)), quoted(self.route.name()),
            quoted(if self.route_refusal.is_some() { "refused" } else { "permitted" }),
            self.route_refusal.map(|reason| quoted(reason.name())).unwrap_or_else(|| "null".into()),
            quoted(if self.emitted { "emitted" } else { "inspection" }),
            source_path.map(quoted).unwrap_or_else(|| "null".into()),
            quoted(provenance), origin,
            quoted(policy.policy_id()), policy.policy_version(), policy.fp_mode(), self.decisions.len(),
            self.decisions.iter().filter(|row| row.eligibility == Eligibility::DirectParameterSampleRate).count(),
            count(Disposition::Eligible), count(Disposition::Disabled), count(Disposition::Applied), count(Disposition::Refused),
            rows, source.is_some())
    }

    pub(crate) fn selected_values(&self) -> Vec<usize> {
        if self.route_refusal.is_none() && self.route == Route::InternalLlvmBlock
            && self.policy == IntervalDivisions::FirstFrame { self.direct_values() } else { Vec::new() }
    }

    pub(crate) fn complete_emission(&mut self, applied: &[usize]) -> Result<()> {
        if self.route != Route::InternalLlvmBlock || self.route_refusal.is_some() || self.emitted {
            return Err("internal interval division report route invariant".into());
        }
        if applied != self.selected_values().as_slice() {
            return Err("internal interval division emission/report mismatch".into());
        }
        for row in &mut self.decisions {
            if row.disposition == Disposition::Eligible {
                row.disposition = Disposition::Applied;
                row.reason = Reason::FirstFrameCaptureReuseEmitted;
            }
        }
        self.emitted = true;
        Ok(())
    }
}

pub fn inspect_interval_divisions(plan: &Plan, policy: IntervalDivisions, route: Route) -> Result<Report> {
    classify(plan, policy, route).map(|(_, report)| report)
}

#[derive(Clone, Copy, Debug)]
pub enum SourceReportMode {
    Inspect(Route),
    Emit(llvm::Options),
}

#[derive(Debug)]
pub enum SourceReportError {
    Source(Diagnostic),
    Report(String),
}

/// Generate a v2 decision report with locations from the same source snapshot used to lower the Plan.
pub fn interval_division_report_file(
    source: &str, entry: Option<&str>, path: &Path, root: Option<&Path>, delays: DelayPolicy,
    policy: IntervalDivisions, mode: SourceReportMode,
) -> std::result::Result<String, SourceReportError> {
    let input = load_program_file(source, entry, path, root)
        .map_err(|error| SourceReportError::Source(error.diagnostic(path, root)))?;
    let plan = input.lower_diagnostic(path, root, delays).map_err(SourceReportError::Source)?;
    let report = match mode {
        SourceReportMode::Inspect(route) => inspect_interval_divisions(&plan, policy, route),
        SourceReportMode::Emit(options) =>
            llvm::emit_with_interval_divisions_report(&plan, options, policy).map(|output| output.into_parts().1),
    }.map_err(SourceReportError::Report)?;
    let binding = ReportSource::new(&input, source);
    Ok(report.json_with_source(Some(&path.to_string_lossy()), Some(&binding)))
}

pub(crate) fn classify(plan: &Plan, policy: IntervalDivisions, route: Route) -> Result<(Vec<ScalarType>, Report)> {
    let types = plan.value_types()?;
    let route_refusal = if route != Route::InternalLlvmBlock { Some(RouteRefusal::UnsupportedRoute) }
        else if plan.completion.is_some() { Some(RouteRefusal::CompletionUnsupported) }
        else if !plan.tables.is_empty() { Some(RouteRefusal::TablesUnsupported) } else { None };
    let mut decisions = Vec::new();
    for (value, located) in plan.values.iter().enumerate() {
        let Instruction::Binary(Arithmetic::Div, a, b) = located.instruction else { continue; };
        let parameter_slot = match plan.values[a].instruction { Instruction::Parameter(slot) => Some(slot), _ => None };
        let eligibility = match (parameter_slot.is_some(), matches!(plan.values[b].instruction, Instruction::SampleRate)) {
            (true, true) => Eligibility::DirectParameterSampleRate,
            (false, true) => Eligibility::NumeratorNotDirectParameter,
            (true, false) => Eligibility::DenominatorNotSampleRate,
            (false, false) => Eligibility::NeitherDirectShape,
        };
        let (disposition, reason) = if let Some(refusal) = route_refusal {
            (Disposition::Refused, refusal.reason())
        } else if let Some(reason) = eligibility.refusal() {
            (Disposition::Refused, reason)
        } else if policy == IntervalDivisions::Legacy {
            (Disposition::Disabled, Reason::PolicyLegacy)
        } else { (Disposition::Eligible, Reason::AwaitingInternalEmission) };
        let operand = |id: usize| Operand { value: id, operation: operation_name(&plan.values[id].instruction),
            ty: types[id], span: plan.values[id].span, parameter_slot: match plan.values[id].instruction {
                Instruction::Parameter(slot) => Some(slot), _ => None,
            } };
        decisions.push(DivisionDecision { value, ty: types[value], span: located.span, operands: [operand(a), operand(b)],
            parameter_slot, eligibility, disposition, reason });
    }
    Ok((types, Report { processor: plan.name.clone(), policy, route, route_refusal, emitted: false, decisions }))
}

fn policy_name(policy: IntervalDivisions) -> &'static str {
    match policy { IntervalDivisions::Legacy => "legacy", IntervalDivisions::FirstFrame => "first-frame" }
}

fn type_name(ty: ScalarType) -> &'static str {
    match ty { ScalarType::F32 => "f32", ScalarType::Bool => "bool", ScalarType::I32 => "i32" }
}

fn optional_index(index: Option<usize>) -> String { index.map(|value| value.to_string()).unwrap_or_else(|| "null".into()) }

fn span_json(span: Span) -> String {
    format!("{{\"start\":{},\"end\":{},\"provenance\":{}}}", span.start, span.end,
        quoted(if span.start == 0 && span.end == 0 { "default-or-missing" } else { "plan-span" }))
}

fn location_field(source: Option<&ReportSource<'_>>, span: Span) -> String {
    source.map_or_else(String::new, |source| {
        let location = source.location(span);
        format!(",\"location\":{}", location.as_deref().unwrap_or("null"))
    })
}

fn operand_json(operand: &Operand, source: Option<&ReportSource<'_>>) -> String {
    format!("{{\"value\":{},\"operation\":{},\"type\":{},\"span\":{},\"parameter_slot\":{}{}}}",
        operand.value, quoted(operand.operation), quoted(type_name(operand.ty)), span_json(operand.span),
        optional_index(operand.parameter_slot), location_field(source, operand.span))
}

pub(crate) fn operation_name(instruction: &Instruction) -> &'static str {
    match instruction {
        Instruction::Constant(_) => "f32-constant",
        Instruction::Input => "input",
        Instruction::SampleRate => "sample-rate",
        Instruction::Parameter(_) => "parameter",
        Instruction::State(_) => "state",
        Instruction::Neg(_) => "f32-neg",
        Instruction::Binary(Arithmetic::Add, ..) => "f32-add",
        Instruction::Binary(Arithmetic::Sub, ..) => "f32-sub",
        Instruction::Binary(Arithmetic::Mul, ..) => "f32-mul",
        Instruction::Binary(Arithmetic::Div, ..) => "f32-div",
        Instruction::BoolConstant(_) => "bool-constant",
        Instruction::Compare(Comparison::Eq, ..) => "f32-eq",
        Instruction::Compare(Comparison::Ne, ..) => "f32-ne",
        Instruction::Compare(Comparison::Lt, ..) => "f32-lt",
        Instruction::Compare(Comparison::Le, ..) => "f32-le",
        Instruction::Compare(Comparison::Gt, ..) => "f32-gt",
        Instruction::Compare(Comparison::Ge, ..) => "f32-ge",
        Instruction::Not(_) => "bool-not",
        Instruction::Boolean(BooleanOp::And, ..) => "bool-and",
        Instruction::Boolean(BooleanOp::Or, ..) => "bool-or",
        Instruction::Boolean(BooleanOp::Eq, ..) => "bool-eq",
        Instruction::Boolean(BooleanOp::Ne, ..) => "bool-ne",
        Instruction::Select(..) => "select",
        Instruction::IntConstant(_) => "i32-constant",
        Instruction::IntNeg(_) => "i32-neg",
        Instruction::IntBinary(IntegerArithmetic::Add, ..) => "i32-add",
        Instruction::IntBinary(IntegerArithmetic::Sub, ..) => "i32-sub",
        Instruction::IntBinary(IntegerArithmetic::Mul, ..) => "i32-mul",
        Instruction::IntCompare(Comparison::Eq, ..) => "i32-eq",
        Instruction::IntCompare(Comparison::Ne, ..) => "i32-ne",
        Instruction::IntCompare(Comparison::Lt, ..) => "i32-lt",
        Instruction::IntCompare(Comparison::Le, ..) => "i32-le",
        Instruction::IntCompare(Comparison::Gt, ..) => "i32-gt",
        Instruction::IntCompare(Comparison::Ge, ..) => "i32-ge",
        Instruction::ToF32(_) => "i32-to-f32",
        Instruction::TableRead { .. } => "table-read",
        Instruction::TableReadWrap { .. } => "table-read-wrap",
        Instruction::TableLerpWrap { .. } => "table-lerp-wrap",
        Instruction::TableCycle { .. } => "table-cycle",
        Instruction::Tap { .. } => "delay-tap",
        Instruction::InputChannel(_) => "input-channel",
        // CL18: the operators of the language's D029 to D035.
        Instruction::Unary(crate::plan::UnaryOp::Sqrt, _) => "f32-sqrt",
        Instruction::Unary(crate::plan::UnaryOp::Abs, _) => "f32-abs",
        Instruction::Unary(crate::plan::UnaryOp::IntAbs, _) => "i32-abs",
        Instruction::Unary(crate::plan::UnaryOp::ToI32, _) => "f32-to-i32",
        Instruction::Unary(crate::plan::UnaryOp::IntNot, _) => "i32-not",
        Instruction::Pair(crate::plan::PairOp::Min, ..) => "f32-min",
        Instruction::Pair(crate::plan::PairOp::Max, ..) => "f32-max",
        Instruction::Pair(crate::plan::PairOp::IntMin, ..) => "i32-min",
        Instruction::Pair(crate::plan::PairOp::IntMax, ..) => "i32-max",
        Instruction::Pair(crate::plan::PairOp::And, ..) => "i32-and",
        Instruction::Pair(crate::plan::PairOp::Or, ..) => "i32-or",
        Instruction::Pair(crate::plan::PairOp::Xor, ..) => "i32-xor",
        Instruction::Pair(crate::plan::PairOp::Shl, ..) => "i32-shl",
        Instruction::Pair(crate::plan::PairOp::Sar, ..) => "i32-sar",
        Instruction::Pair(crate::plan::PairOp::Shr, ..) => "i32-shr",
    }
}
