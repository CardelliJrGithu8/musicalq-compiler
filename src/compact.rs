//! Offline private-context storage for explicitly selected public modules.
//! Every Plan definition still executes in source order. Persistent words and
//! MXCSR words never share storage with values; commits remain deferred.
use crate::{module, plan::{Instruction, Plan}, Result};
use std::{cmp::Reverse, collections::BinaryHeap, fmt::Write};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    /// Byte offsets from the private context base, including its state prefix.
    pub offsets: Vec<u32>,
    pub scratch_words: usize,
    /// Closed interval endpoints. Every output/commit is pinned through END=N.
    pub last_uses: Vec<usize>,
    /// The unchanged complete mq descriptor binds the original admitted Plan.
    pub descriptor: Vec<u8>,
}

impl Context {
    pub fn new(plan: &Plan) -> Result<Self> {
        plan.verify()?;
        let end = plan.values.len();
        let mut last_uses: Vec<usize> = (0..end).collect();
        for (definition, value) in plan.values.iter().enumerate() {
            let (dependencies, count) = match value.instruction {
                Instruction::Neg(a) | Instruction::Not(a) | Instruction::IntNeg(a)
                    | Instruction::ToF32(a) | Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. }
                    | Instruction::Tap { distance: a, .. } | Instruction::Unary(_, a) => ([a, 0, 0], 1),
                Instruction::Binary(_, a, b) | Instruction::Compare(_, a, b)
                    | Instruction::Boolean(_, a, b) | Instruction::IntBinary(_, a, b)
                    | Instruction::IntCompare(_, a, b) | Instruction::TableLerpWrap { index: a, fraction: b, .. }
                    | Instruction::Pair(_, a, b) => ([a, b, 0], 2),
                Instruction::Select(c, a, b) => ([c, a, b], 3),
                Instruction::Constant(_) | Instruction::Input | Instruction::InputChannel(_) | Instruction::SampleRate
                    | Instruction::Parameter(_) | Instruction::State(_)
                    | Instruction::BoolConstant(_) | Instruction::IntConstant(_) => ([0; 3], 0),
            };
            for dependency in &dependencies[..count] { last_uses[*dependency] = definition; }
        }
        for (_, value) in &plan.writes { last_uses[*value] = end; }
        last_uses[plan.output] = end;
        if let Some(c) = plan.completion { for root in c.roots() { last_uses[root] = end; } }

        let mut active: BinaryHeap<Reverse<(usize, usize)>> = BinaryHeap::new();
        let mut free: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
        let mut scratch_words = 0;
        let mut offsets = Vec::with_capacity(end);
        for (definition, last) in last_uses.iter().copied().enumerate() {
            // A value used by this definition remains live during its store.
            while active.peek().is_some_and(|Reverse((last, _))| *last < definition) {
                let Reverse((_, slot)) = active.pop().unwrap();
                free.push(Reverse(slot));
            }
            let slot = if let Some(Reverse(slot)) = free.pop() { slot } else {
                let slot = scratch_words; scratch_words += 1; slot
            };
            let offset = (plan.state_initial.len() + slot).checked_mul(4)
                .and_then(|bytes| u32::try_from(bytes).ok()).ok_or("compact context offset overflow")?;
            offsets.push(offset);
            active.push(Reverse((last, slot)));
        }
        Ok(Self { offsets, scratch_words, last_uses, descriptor: module::descriptor(plan)? })
    }

    /// Recompute the canonical certificate from the complete original Plan.
    /// Independent acceptance tests separately inspect overlapping intervals.
    pub fn verify(&self, plan: &Plan) -> Result<()> {
        if *self != Self::new(plan)? { return Err("inconsistent compact private context certificate".into()); }
        Ok(())
    }

    pub fn context_words(&self, plan: &Plan) -> usize { plan.state_initial.len() + self.scratch_words + 2 + if plan.completion.is_some() { 4 } else { 0 } }
    pub fn saved_mode_offset(&self, plan: &Plan) -> u32 { ((plan.state_initial.len() + self.scratch_words) * 4) as u32 }
    pub fn mode_offset(&self, plan: &Plan) -> u32 { self.saved_mode_offset(plan) + 4 }
    pub fn report_offset(&self, plan: &Plan) -> Option<u32> { plan.completion.map(|_| self.mode_offset(plan) + 4) }

    pub fn report(&self, plan: &Plan) -> Result<String> {
        self.verify(plan)?;
        let mut text = format!("compact-context-v1\nvalues={}\nstate_words={}\nscratch_words={}\ncontext_words={}\nsaved_mode_offset={}\nmode_offset={}\nterminal={}\npolicy=closed-interval-lowest-free\n",
            plan.values.len(), plan.state_initial.len(), self.scratch_words, self.context_words(plan),
            self.saved_mode_offset(plan), self.mode_offset(plan), plan.values.len());
        text.push_str("descriptor=");
        for byte in &self.descriptor { write!(text, "{byte:02x}").unwrap(); }
        text.push('\n');
        for (value, (offset, last)) in self.offsets.iter().zip(&self.last_uses).enumerate() {
            writeln!(text, "value {value} def={value} last={last} offset={offset}").unwrap();
        }
        Ok(text)
    }
}
