//! Offline structural dependencies, never a scheduling or caching permission.
//! All eager operands and all retained Plan values are included. No FP evaluates.
use crate::{plan::{Instruction, Plan, ScalarType}, Result, LANGUAGE_REVISION};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope { Static, EventInterval, Sample }
impl Scope {
    pub fn name(self) -> &'static str { match self { Self::Static => "static", Self::EventInterval => "event-interval", Self::Sample => "sample" } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slots(Vec<u64>);
impl Slots {
    fn new(count: usize) -> Self { Self(vec![0; count.div_ceil(64)]) }
    fn insert(&mut self, slot: usize) { self.0[slot / 64] |= 1u64 << (slot % 64); }
    fn union(&mut self, other: &Self) { for (a, b) in self.0.iter_mut().zip(&other.0) { *a |= *b; } }
    fn any(&self) -> bool { self.0.iter().any(|word| *word != 0) }
    fn iter(&self) -> impl Iterator<Item=usize> + '_ {
        self.0.iter().enumerate().flat_map(|(index, &word)|
            (0..64).filter_map(move |bit| (word & (1u64 << bit) != 0).then_some(index * 64 + bit)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueFacts {
    ty: ScalarType, start: usize, end: usize, input: bool, sample_rate: bool,
    parameters: Slots, states: Slots, local_strict_fp: bool, local_storage_read: bool, strict_fp_dependency: bool,
}
impl ValueFacts {
    pub fn scope(&self) -> Scope {
        if self.input || self.states.any() { Scope::Sample }
        else if self.sample_rate || self.parameters.any() { Scope::EventInterval }
        else { Scope::Static }
    }
    pub fn input(&self) -> bool { self.input }
    pub fn sample_rate(&self) -> bool { self.sample_rate }
    pub fn parameters(&self) -> impl Iterator<Item=usize> + '_ { self.parameters.iter() }
    pub fn states(&self) -> impl Iterator<Item=usize> + '_ { self.states.iter() }
    /// Source opcode that the current LLVM lowering handles with a constrained
    /// operation; this is not an exception-count or machine-instruction claim.
    pub fn local_strict_fp(&self) -> bool { self.local_strict_fp }
    /// Parameter/State opcode, currently a per-frame LLVM volatile load. Input
    /// dependency is separate: the block shares its one input read per frame.
    pub fn local_storage_read(&self) -> bool { self.local_storage_read }
    pub fn strict_fp_dependency(&self) -> bool { self.strict_fp_dependency }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis { processor: String, values: Vec<ValueFacts>, written_states: Vec<usize>, completion: Option<crate::plan::CompletionObservation> }
impl Analysis {
    pub fn completion_roots(&self) -> Option<[usize;3]> { self.completion.map(|c| c.roots()) }
    pub fn values(&self) -> &[ValueFacts] { &self.values }
    pub fn written_states(&self) -> &[usize] { &self.written_states }
    /// Deterministic diagnostic data. Exact slot identities are structural
    /// provenance, not actual values, runtime counts, or permission to move work.
    pub fn json(&self) -> String {
        let counts = [Scope::Static, Scope::EventInterval, Scope::Sample].map(|scope|
            self.values.iter().filter(|value| value.scope() == scope).count());
        let mut out = format!("{{\n  \"schema\":1,\n  \"analysis\":\"scalar-dependencies\",\n  \"processor\":{},\n  \"language_revision\":\"{LANGUAGE_REVISION}\",\n  \"scheduling_permission\":\"none\",\n  \"plan_modified\":false,\n  \"written_states\":{},\n  \"scope_counts\":{{\"static\":{},\"event_interval\":{},\"sample\":{}}},\n  \"values\":[\n", quote(&self.processor), indices(self.written_states.iter().copied()), counts[0], counts[1], counts[2]);
        for (i, value) in self.values.iter().enumerate() {
            let ty = match value.ty { ScalarType::F32 => "f32", ScalarType::Bool => "bool", ScalarType::I32 => "i32" };
            writeln!(out, "    {{\"value\":{i},\"type\":\"{ty}\",\"span\":[{},{}],\"scope\":\"{}\",\"input\":{},\"sample_rate\":{},\"parameters\":{},\"states\":{},\"local_strict_fp\":{},\"local_storage_read\":{},\"strict_fp_dependency\":{}}}{}",
                value.start, value.end, value.scope().name(), value.input, value.sample_rate,
                indices(value.parameters()), indices(value.states()), value.local_strict_fp, value.local_storage_read,
                value.strict_fp_dependency, if i + 1 == self.values.len() { "" } else { "," }).unwrap();
        }
        if let Some(c) = self.completion {
            write!(out,"  ],\n  \"completion_roots\":{},\n  \"completion_controls\":{}\n}}\n",indices(c.roots().into_iter()),indices([c.on_parameter,c.off_parameter].into_iter())).unwrap();
        } else { out.push_str("  ]\n}\n"); }
        out
    }
}

/// Analyze a verified Plan without executing/evaluating it or altering its
/// descriptors, emitters, caches, ABI, or frontend annotations. EventInterval is
/// conditional value stability in a nonempty interval with fixed parameters and
/// rate under the existing serialized caller contract. All State stays Sample.
pub fn analyze(plan: &Plan) -> Result<Analysis> {
    let types = plan.value_types()?; // Validate bounds/types before indexing.
    let mut values: Vec<ValueFacts> = Vec::with_capacity(plan.values.len());
    for (i, located) in plan.values.iter().enumerate() {
        let instruction = &located.instruction;
        // CL18: `sqrt`, `min`, `max` and `to_i32` are SSE instructions under the kernel's MXCSR, as the arithmetic is.
        let local_strict_fp = matches!(instruction, Instruction::Binary(..) | Instruction::Compare(..) | Instruction::ToF32(_)
            | Instruction::Unary(crate::plan::UnaryOp::Sqrt | crate::plan::UnaryOp::ToI32, _)
            | Instruction::Pair(crate::plan::PairOp::Min | crate::plan::PairOp::Max, ..));
        let mut value = ValueFacts { ty: types[i], start: located.span.start, end: located.span.end, input: false, sample_rate: false,
            parameters: Slots::new(plan.parameter_initial.len()), states: Slots::new(plan.state_initial.len()), local_strict_fp,
            local_storage_read: matches!(instruction, Instruction::Parameter(_) | Instruction::State(_)), strict_fp_dependency: local_strict_fp };
        let (operands, count) = match *instruction {
            Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_) => ([0; 3], 0),
            Instruction::Input | Instruction::InputChannel(_) => { value.input = true; ([0; 3], 0) },
            Instruction::SampleRate => { value.sample_rate = true; ([0; 3], 0) },
            Instruction::Parameter(slot) => { value.parameters.insert(slot); ([0; 3], 0) },
            Instruction::State(slot) => { value.states.insert(slot); ([0; 3], 0) },
            Instruction::Neg(a) | Instruction::Not(a) | Instruction::IntNeg(a) | Instruction::ToF32(a)
                | Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } | Instruction::Tap { distance: a, .. }
                | Instruction::Unary(_, a) => ([a, 0, 0], 1),
            Instruction::Binary(_, a, b) | Instruction::Compare(_, a, b) | Instruction::Boolean(_, a, b)
                | Instruction::IntBinary(_, a, b) | Instruction::IntCompare(_, a, b) | Instruction::TableLerpWrap { index: a, fraction: b, .. }
                | Instruction::Pair(_, a, b) => ([a, b, 0], 2),
            Instruction::Select(c, a, b) => ([c, a, b], 3),
        };
        for operand in &operands[..count] {
            let parent = &values[*operand];
            value.input |= parent.input; value.sample_rate |= parent.sample_rate;
            value.parameters.union(&parent.parameters); value.states.union(&parent.states);
            value.strict_fp_dependency |= parent.strict_fp_dependency;
        }
        values.push(value);
    }
    let mut written_states: Vec<_> = plan.writes.iter().map(|(slot, _)| *slot).collect(); written_states.sort_unstable();
    Ok(Analysis { processor: plan.name.clone(), values, written_states, completion:plan.completion })
}

fn indices(values: impl Iterator<Item=usize>) -> String {
    let mut out = String::from("[");
    for (i, value) in values.enumerate() { if i != 0 { out.push(','); } write!(out, "{value}").unwrap(); }
    out.push(']'); out
}
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() { match c {
        '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
        c if c <= '\u{1f}' => { write!(out, "\\u{:04x}", c as u32).unwrap(); }, c => out.push(c),
    } }
    out.push('"'); out
}
