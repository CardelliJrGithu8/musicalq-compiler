use crate::{diagnostics::{Diagnostic, LoweringError}, Result};
use musicalqlang::ir::{Op, Program, Type, Value};
use musicalqlang::{Error, Span};
use std::collections::HashSet;

/// The compiler's explicit source-node and lowered-value bound matches the reviewed language frontier.
/// Fixed-delay expansion must also fit this value budget; its state budget remains separate.
pub const MAX_VALUES: usize = 65_536;
const _: () = assert!(MAX_VALUES <= musicalqlang::ir::MAX_NODES);
pub const MAX_TABLES: usize = 256;
pub const MAX_TABLE_ELEMENTS: usize = 65_536;
pub const MAX_TABLE_BYTES: usize = 1_048_576;
pub const FP_MODE: u32 = 0x9fc0;
/// Aggregate history of all ring delays in one Plan: 16 MiB of f32 words.
pub const MAX_RING_WORDS: usize = 1 << 22;
/// The language's own bound on one delay (`musicalqlang::ir::MAX_DELAY_CAPACITY`).
pub const MAX_RING_CAPACITY: u32 = 1 << 20;

/// How `Plan::lower_with_delays` treats language delays.
///
/// `Fixed` is the historical lowering and what `Plan::lower` uses: a delay becomes `capacity` state words that
/// shift every tick, every tap distance must be a literal i32 expression, and anything else is refused.
/// `Ring` admits exactly the same Programs with exactly the same Plans, and lowers the Programs `Fixed` refuses for
/// a delay reason (a computed or f32 tap distance, a capacity beyond the state or value bounds, a delay that is
/// never written) to ring delays: `Plan::delays` and `Instruction::Tap`.
/// `RingAlways` (CL12) lowers every delay of every Program to a ring, also those `Fixed` admits. It is what a public
/// multichannel module uses, whose state then has the language's own layout: one write-index word and `capacity`
/// history words per delay, and no shifting state words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelayPolicy { Fixed, Ring, RingAlways }

/// One ring delay. Its storage follows the two MXCSR words of the context: one write-index word, then `capacity`
/// f32 words, all zero after preparation and after reset. `write` is the value stored each tick, after every value
/// of the tick is computed; `None` leaves the ring silent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelayLine {
    pub capacity: u32,
    pub write: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arithmetic {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType { F32, Bool, I32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegerArithmetic { Add, Sub, Mul }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison { Eq, Ne, Lt, Le, Gt, Ge }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanOp { And, Or, Eq, Ne }

/// CL18 (Claude): the language's one-operand operators added by its D029, D031, D033 and D035, with the language's
/// meaning (`musicalqlang::ir::fold_node`, `module_sqrt`, `module_to_i32`).
/// - `Sqrt`: f32 to f32, `sqrtss` under the module's MXCSR (a subnormal operand counts as a zero of its sign).
/// - `Abs`: f32 to f32, the operand's word with the sign bit cleared; a subnormal or a NaN keeps its other bits.
/// - `IntAbs`: i32 to i32, wrapping: the absolute value of `i32::MIN` is `i32::MIN`.
/// - `ToI32`: f32 to i32, `cvttss2si`: truncation toward zero; a NaN or a value outside i32 gives `i32::MIN`.
/// - `IntNot`: i32 to i32, every bit flipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp { Sqrt, Abs, IntAbs, ToI32, IntNot }

/// CL18 (Claude): the language's two-operand operators added by its D030 and D033.
/// - `Min`, `Max`: f32, exactly `minss a, b` and `maxss a, b` under the module's MXCSR: when the operands compare
///   equal (both zeros included) or either is a NaN the result is `b`, and a chosen subnormal comes out as a zero.
/// - `IntMin`, `IntMax`: i32, signed.
/// - `And`, `Or`, `Xor`: i32, bit by bit.
/// - `Shl`, `Sar`, `Shr`: i32 shifted by the low five bits of the count: left, right keeping the sign, right
///   filling with zeros.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairOp { Min, Max, IntMin, IntMax, And, Or, Xor, Shl, Sar, Shr }

impl PairOp {
    /// `Min` and `Max` take and give f32; every other operator i32.
    pub fn float(self) -> bool { matches!(self, PairOp::Min | PairOp::Max) }
}

impl Instruction {
    /// CL18: one of the operators of the language's D029 to D035.
    pub fn newer_operator(&self) -> bool { matches!(self, Instruction::Unary(..) | Instruction::Pair(..)) }

    /// CL16: one of the language's three periodic table operations.
    pub fn periodic_table(&self) -> bool {
        matches!(self, Instruction::TableReadWrap { .. } | Instruction::TableLerpWrap { .. } | Instruction::TableCycle { .. })
    }
}

#[derive(Clone, Debug)]
pub enum Instruction {
    Constant(u32),
    Input,
    SampleRate,
    Parameter(usize),
    State(usize),
    Neg(usize),
    Binary(Arithmetic, usize, usize),
    BoolConstant(bool),
    Compare(Comparison, usize, usize),
    Not(usize),
    Boolean(BooleanOp, usize, usize),
    Select(usize, usize, usize),
    IntConstant(i32),
    IntNeg(usize),
    IntBinary(IntegerArithmetic, usize, usize),
    IntCompare(Comparison, usize, usize),
    ToF32(usize),
    TableRead { resource: u32, index: usize },
    /// CL16: the language's three periodic table operations (its T002 to T004), with the language's meaning
    /// (`musicalqlang::table_resource`). `TableReadWrap` reads the word at `index` modulo the table's length, for
    /// every i32 `index`.
    TableReadWrap { resource: u32, index: usize },
    /// The word at `index` modulo the length, interpolated toward the next word (the first, after the last) by
    /// `fraction`: a fraction that is negative, zero, subnormal or not finite reads the first word exactly, one at
    /// or above 1.0 the second, and equal neighbours give their word whatever the fraction.
    TableLerpWrap { resource: u32, index: usize, fraction: usize },
    /// One cycle of the table over `phase` in [0, 1): the phase is reduced to its fractional part, scaled by the
    /// length and interpolated as `TableLerpWrap`. A phase that is subnormal, not finite or of magnitude 2^23 or
    /// more reads as phase 0.
    TableCycle { resource: u32, phase: usize },
    /// The value ring `delay` received `d` ticks earlier, as the ring stood before this tick. `distance` is an I32
    /// or F32 value; `d` is the language's `tap_delay`: an I32 clamps to `1..=capacity`, an F32 clamps the same way
    /// (a NaN or anything below 1 gives 1) and then rounds to nearest, ties to even.
    Tap { delay: u32, distance: usize },
    /// This frame's sample of input channel `0..Channels::inputs` of a multichannel Plan (CL10). A Plan with one
    /// input keeps `Input`.
    InputChannel(u32),
    /// CL18: a one-operand operator of the language's D029 to D035 (`UnaryOp`).
    Unary(UnaryOp, usize),
    /// CL18: a two-operand operator of the language's D030 and D033 (`PairOp`).
    Pair(PairOp, usize, usize),
}

/// The shape of a multichannel Plan (language D027; CL10): 0 to 8 input channels and 1 to 8 outputs, one value per
/// output channel in the Program's declaration order. `Plan::channels` is `None` for every Plan with one input or
/// none and one output, which keeps `has_input`, `Instruction::Input` and `output` exactly as they were. In a
/// multichannel Plan `has_input` is `inputs > 0` and `output` is `outputs[0]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channels {
    pub inputs: u32,
    pub outputs: Vec<usize>,
}

pub const MAX_CHANNELS: usize = 8;

#[derive(Clone, Debug)]
pub struct Located {
    pub instruction: Instruction,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionObservation {
    pub complete: usize,
    pub on_token: usize,
    pub off_token: usize,
    pub on_parameter: usize,
    pub off_parameter: usize,
}
impl CompletionObservation {
    pub fn roots(self) -> [usize; 3] { [self.complete, self.on_token, self.off_token] }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub name: String,
    pub has_input: bool,
    pub values: Vec<Located>,
    pub state_initial: Vec<u32>,
    /// Empty is the legacy all-F32 shorthand; otherwise one kind per state word.
    pub state_types: Vec<ScalarType>,
    pub parameter_initial: Vec<u32>,
    /// Declaration-order exact words, separate from mutable instance storage.
    pub tables: Vec<Vec<u32>>,
    /// Five semantic bindings; diagnostic spans remain frontend-owned.
    pub completion: Option<CompletionObservation>,
    /// Ring delays, in the Program's declaration order. Empty for every Plan the `Fixed` policy produces.
    pub delays: Vec<DelayLine>,
    /// `Some` only for a Plan with more than one input or more than one output.
    pub channels: Option<Channels>,
    pub writes: Vec<(usize, usize)>,
    pub output: usize,
}

impl Plan {
    pub fn lower(program: &Program) -> Result<Self> {
        Self::lower_checked(program, DelayPolicy::Fixed).map_err(LoweringError::legacy)
    }

    pub fn lower_diagnostic(program: &Program, source_path: &str) -> std::result::Result<Self, Diagnostic> {
        Self::lower_checked(program, DelayPolicy::Fixed).map_err(|error| error.diagnostic(source_path))
    }

    /// `lower` under an explicit delay policy. `DelayPolicy::Fixed` is `lower`.
    pub fn lower_with_delays(program: &Program, delays: DelayPolicy) -> Result<Self> {
        Self::lower_checked(program, delays).map_err(LoweringError::legacy)
    }

    /// `lower_diagnostic` under an explicit delay policy.
    pub fn lower_diagnostic_with_delays(program: &Program, source_path: &str, delays: DelayPolicy)
        -> std::result::Result<Self, Diagnostic>
    {
        Self::lower_checked(program, delays).map_err(|error| error.diagnostic(source_path))
    }

    /// Whether the historical shift-register lowering admits every delay of `program`: each capacity fits the
    /// state and value bounds, each delay is written, and each tap distance is a literal i32 expression in
    /// `1..=capacity`. This repeats, without side effects, the checks `lower_checked` makes on that path.
    fn fixed_delays_admitted(program: &Program) -> bool {
        let mut state_count = program.states.len();
        let mut value_count = program.nodes.len();
        for (id, delay) in program.delays.iter().enumerate() {
            if delay.capacity == 0 || !program.delay_writes.iter().any(|write| write.slot == id) { return false; }
            state_count = match state_count.checked_add(delay.capacity as usize) {
                Some(count) if count <= 1024 => count, _ => return false };
            value_count = match value_count.checked_add(delay.capacity as usize - 1) {
                Some(count) if count <= MAX_VALUES => count, _ => return false };
        }
        let mut distances: Vec<Option<i32>> = Vec::with_capacity(program.nodes.len());
        for node in &program.nodes {
            let known = |index: usize| distances.get(index).copied().flatten();
            let distance = if node.ty == Type::I32 {
                match &node.op {
                    Op::Constant(Value::I32(value)) => Some(*value),
                    Op::Unary(op, a) if op == "-" => known(*a).map(i32::wrapping_neg),
                    Op::Binary(op, a, b) => match (known(*a), known(*b)) {
                        (Some(a), Some(b)) => match op.as_str() {
                            "+" => Some(a.wrapping_add(b)),
                            "-" => Some(a.wrapping_sub(b)),
                            "*" => Some(a.wrapping_mul(b)),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                }
            } else { None };
            if let Op::Tap(delay, index) = node.op {
                let admitted = match (program.delays.get(delay), known(index)) {
                    (Some(delay), Some(distance)) => distance >= 1 && distance as u32 <= delay.capacity,
                    _ => false,
                };
                if !admitted { return false; }
            }
            distances.push(distance);
        }
        true
    }

    pub(crate) fn lower_checked(program: &Program, policy: DelayPolicy) -> std::result::Result<Self, LoweringError> {
        Self::lower_with_policy(program, policy, false)
    }

    pub(crate) fn lower_fixed_delay_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || program.delays.is_empty() || !program.mono()
            || !program.has_input() || !program.tables.is_empty()
        {
            return Err("fixed-delay completion requires a table-free mono effect with delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::Fixed, true).map_err(LoweringError::legacy)
    }

    /// Verify a table-free mono ring-delay completion Program and derive its
    /// semantic Plan. This entry point is available for reference evaluation.
    pub fn lower_ring_delay_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || program.delays.is_empty() || !program.mono()
            || !program.has_input() || !program.tables.is_empty()
        {
            return Err("ring-delay completion requires a table-free mono effect with delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    /// Verify an input-free mono completion generator with ring histories.
    pub fn lower_generator_ring_delay_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || !program.mono() || program.has_input()
            || !program.tables.is_empty() || program.delays.is_empty()
        {
            return Err("ring-delay completion requires a table-free input-free mono generator with delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    /// Verify a one-input, one-output completion effect with immutable tables
    /// and ring histories for reference evaluation.
    pub fn lower_table_ring_completion_effect(program: &Program) -> Result<Self> {
        if program.completion.is_none() || !program.mono() || !program.has_input()
            || program.tables.is_empty() || program.delays.is_empty()
        {
            return Err("table ring completion requires a mono effect with immutable tables, delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    /// Verify an input-free mono completion generator with immutable tables
    /// and ring histories for reference evaluation.
    pub fn lower_table_ring_completion_generator(program: &Program) -> Result<Self> {
        if program.completion.is_none() || !program.mono() || program.has_input()
            || program.tables.is_empty() || program.delays.is_empty()
        {
            return Err("table ring completion requires an input-free mono generator with immutable tables, delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    /// Verify a table-free planar completion Program and retain its channel
    /// order and any delay rings for reference evaluation.
    pub fn lower_planar_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || program.mono() || !program.tables.is_empty() {
            return Err("planar completion requires a table-free multichannel Program with completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    /// Verify an immutable-table planar completion Program for reference evaluation.
    pub fn lower_planar_table_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || program.mono() || program.tables.is_empty()
            || !program.delays.is_empty() || !program.delay_writes.is_empty()
        {
            return Err("planar table completion requires a multichannel Program with immutable tables, completion and no delays".into());
        }
        Self::lower_with_policy(program, DelayPolicy::Fixed, true).map_err(LoweringError::legacy)
    }

    /// Verify the combined planar completion Program and retain both immutable
    /// table resources and delay histories in the semantic Plan.
    pub fn lower_planar_table_ring_completion(program: &Program) -> Result<Self> {
        if program.completion.is_none() || program.mono() || program.tables.is_empty()
            || program.delays.is_empty()
        {
            return Err("planar table ring completion requires a multichannel Program with immutable tables, delay storage and completion".into());
        }
        Self::lower_with_policy(program, DelayPolicy::RingAlways, true).map_err(LoweringError::legacy)
    }

    fn lower_with_policy(program: &Program, policy: DelayPolicy, allow_extended_completion: bool)
        -> std::result::Result<Self, LoweringError>
    {
        if program.nodes.len() > MAX_VALUES {
            // Check the compiler's source budget before source verification or lowering allocation.
            return Err(format!("invalid compiler Program value/output bound: {} values exceed this compiler's limit of {MAX_VALUES} (the language admits up to {})",
                program.nodes.len(), musicalqlang::ir::MAX_NODES).into());
        }
        // The language's Program has 0-8 inputs and 1-8 outputs (D027). CL09 refused all but one input or none and
        // one output; CL10 lowers the rest to a multichannel Plan (`Plan::channels`), which the internal LLVM
        // block kernel builds and every other emitter refuses by name. A Program with no output at all is
        // malformed and keeps the historical message.
        if program.outputs.is_empty() {
            return Err("invalid compiler Program value/output bound".into());
        }
        if program.inputs.len() > MAX_CHANNELS || program.outputs.len() > MAX_CHANNELS {
            return Err(format!("invalid compiler Program channel bound: {} inputs and {} outputs; at most {MAX_CHANNELS} of each",
                program.inputs.len(), program.outputs.len()).into());
        }
        let multichannel = !program.mono();
        let output = program.outputs[0].node;
        if program.nodes.is_empty() || program.outputs.iter().any(|output| output.node >= program.nodes.len()) {
            return Err("invalid compiler Program value/output bound".into());
        }
        if program.states.len() > 1024 || program.params.len() > 1024 {
            return Err("invalid compiler Program storage bound".into());
        }
        // Independent compiler admission precedes all lowering/resource copies.
        verify_tables(program.tables.iter().map(|table| table.elements.as_slice()))?;
        for (id, table) in program.tables.iter().enumerate() {
            if table.id as usize != id { return Err("invalid compiler Program table IDs: expected dense declaration order".into()); }
        }
        program.verify().map_err(|e| e.to_string())?;
        if program.host_time.bits() != 0 {
            let span = program.nodes.iter().find_map(|node| matches!(node.op, Op::HostTime(_)).then_some(node.span));
            return Err(LoweringError::unsupported_capability("host time", span));
        }
        if program.sample_bank.is_some() || !program.sample_lanes.is_empty() {
            let span = program.nodes.iter().find_map(|node| matches!(node.op, Op::SampleRead { .. }).then_some(node.span));
            return Err(LoweringError::unsupported_capability("sample banks", span));
        }
        if let Some(span) = program.scratch.first().map(|slot| slot.span)
            .or_else(|| program.scratch_writes.first().map(|write| write.span))
        {
            return Err(LoweringError::unsupported_capability("scratch buffers", Some(span)));
        }
        if let Some(observation) = program.voices.iter().flat_map(|group| &group.voices)
            .find_map(|voice| voice.completion.as_ref())
        {
            return Err(LoweringError::unsupported_capability("voice-group completion", Some(observation.span)));
        }
        crate::voice::verify(program, policy != DelayPolicy::Fixed)?;
        crate::completion::verify_program(program)?;
        if program.completion.is_some() && !allow_extended_completion {
            if !program.delays.is_empty() {
                return Err(LoweringError::unsupported_delay(program));
            }
            if multichannel {
                return Err("invalid plan: channels cannot accompany a completion observation".into());
            }
        }
        let voiced = program.delays.iter().any(|delay| program.voices.iter().any(|group| delay.owner.strip_prefix(group.name.as_str())
            .is_some_and(|tail| tail.starts_with('['))));
        for (id, delay) in program.delays.iter().enumerate() {
            if policy == DelayPolicy::Fixed && program.voices.iter().any(|group| delay.owner.strip_prefix(group.name.as_str())
                .is_some_and(|tail| tail.starts_with('['))) {
                let span = program.nodes.iter().find_map(|node| match node.op {
                    Op::Tap(index, _) if index == id => Some(node.span),
                    _ => None,
                }).or_else(|| program.delay_writes.iter().find(|write| write.slot == id).map(|write| write.span))
                    .unwrap_or(delay.span);
                return Err(LoweringError::unsupported_delay_at(program, id, span));
            }
        }
        // Ring delays replace the shift-register lowering only for Programs that lowering refuses. (Claude,
        // 2026-11-11; see CODEX HANDOFF.md.)
        let ring = !program.delays.is_empty() && match policy {
            DelayPolicy::Fixed => false,
            DelayPolicy::Ring => voiced || !Self::fixed_delays_admitted(program),
            DelayPolicy::RingAlways => true,
        };
        if ring {
            let mut words = 0usize;
            for (id, delay) in program.delays.iter().enumerate() {
                words = words.saturating_add(delay.capacity as usize + 1);
                if delay.capacity == 0 || delay.capacity > MAX_RING_CAPACITY || words > MAX_RING_WORDS {
                    let mut error = LoweringError::unsupported_delay_at(program, id, delay.span);
                    error.set_message(format!("unsupported compiler feature: ring delay storage; one delay holds at most {MAX_RING_CAPACITY} samples and all delays together at most {MAX_RING_WORDS} words; no backend fallback"));
                    return Err(error);
                }
            }
        }
        let fixed_delays: &[musicalqlang::ir::Delay] = if ring { &[] } else { &program.delays };
        let mut state_count = program.states.len();
        let mut value_count = program.nodes.len();
        let mut delay_bases = Vec::with_capacity(fixed_delays.len());
        for delay in fixed_delays {
            delay_bases.push(state_count);
            state_count = state_count.checked_add(delay.capacity as usize).filter(|count| *count <= 1024)
                .ok_or_else(|| LoweringError::unsupported_delay(program))?;
            value_count = value_count.checked_add(delay.capacity as usize - 1).filter(|count| *count <= MAX_VALUES)
                .ok_or_else(|| LoweringError::unsupported_delay(program))?;
        }
        let mut fixed_distances: Vec<Option<i32>> = Vec::new();
        if !fixed_delays.is_empty() {
            fixed_distances.reserve(program.nodes.len());
            for node in &program.nodes {
                let distance = if node.ty == Type::I32 {
                    match &node.op {
                        Op::Constant(Value::I32(value)) => Some(*value),
                        Op::Unary(op, a) if op == "-" => fixed_distances[*a].map(i32::wrapping_neg),
                        Op::Binary(op, a, b) => match (fixed_distances[*a], fixed_distances[*b]) {
                            (Some(a), Some(b)) => match op.as_str() {
                                "+" => Some(a.wrapping_add(b)),
                                "-" => Some(a.wrapping_sub(b)),
                                "*" => Some(a.wrapping_mul(b)),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    }
                } else { None };
                fixed_distances.push(distance);
            }
        }
        let fixed_tap = |delay: usize, index: usize, span: Span| -> std::result::Result<usize, LoweringError> {
            match fixed_distances[index] {
                Some(distance) if distance >= 1
                    && distance as u32 <= program.delays[delay].capacity =>
                    Ok(delay_bases[delay] + distance as usize - 1),
                _ => Err(LoweringError::unsupported_delay_at(program, delay, span)),
            }
        };
        if !ring {
            for node in &program.nodes {
                if let Op::Tap(delay, index) = node.op { fixed_tap(delay, index, node.span)?; }
            }
        }
        let initial = |slots: &[musicalqlang::ir::Slot]| -> Result<Vec<u32>> {
            Ok(slots.iter().map(|s| s.initial.bits()).collect())
        };
        let mut values = Vec::with_capacity(value_count);
        for n in &program.nodes {
            let instruction = match &n.op {
                Op::Constant(Value::F32(v)) => Instruction::Constant(v.to_bits()),
                Op::Constant(Value::Bool(v)) => Instruction::BoolConstant(*v),
                Op::Constant(Value::I32(v)) => Instruction::IntConstant(*v),
                Op::Input(channel) if multichannel && (*channel as usize) < program.inputs.len() => Instruction::InputChannel(*channel),
                Op::Input(0) if !multichannel => Instruction::Input,
                Op::Input(channel) => return Err(Error::new(n.span, format!("invalid compiler Program input channel {channel}")).to_string().into()),
                // CL16: the language's three periodic table operations (T002-T004) lower one to one. CL09 refused
                // them by name here; emitters with narrower support refuse them during admission.
                Op::TableReadWrap { resource, index } => Instruction::TableReadWrap { resource: *resource, index: *index },
                Op::TableLerpWrap { resource, index, fraction } => Instruction::TableLerpWrap { resource: *resource, index: *index, fraction: *fraction },
                Op::TableCycle { resource, phase } => Instruction::TableCycle { resource: *resource, phase: *phase },
                Op::SampleRate => Instruction::SampleRate,
                Op::Parameter(i) => Instruction::Parameter(*i),
                Op::State(i) => Instruction::State(*i),
                Op::Tap(delay, index) if ring => Instruction::Tap { delay: *delay as u32, distance: *index },
                Op::Tap(delay, index) => Instruction::State(fixed_tap(*delay, *index, n.span)?),
                Op::Unary(op, a) if op == "-" && n.ty == Type::I32 => Instruction::IntNeg(*a),
                Op::Unary(op, a) if op == "-" => Instruction::Neg(*a),
                // The language's D033 will give "!" an i32 form (every bit flipped). Only the bool form is lowered
                // here; an i32 operand falls to the named refusal below instead of becoming a bool `Not`.
                Op::Unary(op, a) if op == "!" && program.nodes[*a].ty == Type::Bool => Instruction::Not(*a),
                // CL18: the operators of the language's D029 (sqrt, abs), D031 (to_i32), D033 ("!" on an i32) and
                // D035 (abs on an i32), chosen by the operand's type.
                Op::Unary(op, a) if op == "!" && program.nodes[*a].ty == Type::I32 => Instruction::Unary(UnaryOp::IntNot, *a),
                Op::Unary(op, a) if op == "sqrt" && program.nodes[*a].ty == Type::F32 => Instruction::Unary(UnaryOp::Sqrt, *a),
                Op::Unary(op, a) if op == "abs" && program.nodes[*a].ty == Type::F32 => Instruction::Unary(UnaryOp::Abs, *a),
                Op::Unary(op, a) if op == "abs" && program.nodes[*a].ty == Type::I32 => Instruction::Unary(UnaryOp::IntAbs, *a),
                Op::Unary(op, a) if op == "to_i32" && program.nodes[*a].ty == Type::F32 => Instruction::Unary(UnaryOp::ToI32, *a),
                // The language adds unary operators as new strings (D029: "sqrt", "abs"); name the one refused.
                Op::Unary(op, _) => return Err(Error::new(n.span, format!("unsupported compiler operation '{op}'; no backend fallback")).to_string().into()),
                Op::Select(c, a, b) => Instruction::Select(*c, *a, *b),
                Op::ToF32(a) => Instruction::ToF32(*a),
                Op::TableRead { resource, index } => Instruction::TableRead { resource: *resource, index: *index },
                Op::Binary(op, a, b) => match op.as_str() {
                    "+" if n.ty == Type::I32 => Instruction::IntBinary(IntegerArithmetic::Add, *a, *b),
                    "-" if n.ty == Type::I32 => Instruction::IntBinary(IntegerArithmetic::Sub, *a, *b),
                    "*" if n.ty == Type::I32 => Instruction::IntBinary(IntegerArithmetic::Mul, *a, *b),
                    "+" => Instruction::Binary(Arithmetic::Add, *a, *b),
                    "-" => Instruction::Binary(Arithmetic::Sub, *a, *b),
                    "*" => Instruction::Binary(Arithmetic::Mul, *a, *b),
                    "/" => Instruction::Binary(Arithmetic::Div, *a, *b),
                    "&&" => Instruction::Boolean(BooleanOp::And, *a, *b),
                    "||" => Instruction::Boolean(BooleanOp::Or, *a, *b),
                    "==" if program.nodes[*a].ty == Type::Bool => Instruction::Boolean(BooleanOp::Eq, *a, *b),
                    "!=" if program.nodes[*a].ty == Type::Bool => Instruction::Boolean(BooleanOp::Ne, *a, *b),
                    "==" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Eq, *a, *b),
                    "!=" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Ne, *a, *b),
                    "<" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Lt, *a, *b),
                    "<=" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Le, *a, *b),
                    ">" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Gt, *a, *b),
                    ">=" if program.nodes[*a].ty == Type::I32 => Instruction::IntCompare(Comparison::Ge, *a, *b),
                    "==" => Instruction::Compare(Comparison::Eq, *a, *b),
                    "!=" => Instruction::Compare(Comparison::Ne, *a, *b),
                    "<" => Instruction::Compare(Comparison::Lt, *a, *b),
                    "<=" => Instruction::Compare(Comparison::Le, *a, *b),
                    ">" => Instruction::Compare(Comparison::Gt, *a, *b),
                    ">=" => Instruction::Compare(Comparison::Ge, *a, *b),
                    // CL18: the language's D030 (min, max, on f32 and i32) and D033 (the i32 bit operators).
                    "min" if n.ty == Type::F32 => Instruction::Pair(PairOp::Min, *a, *b),
                    "max" if n.ty == Type::F32 => Instruction::Pair(PairOp::Max, *a, *b),
                    "min" if n.ty == Type::I32 => Instruction::Pair(PairOp::IntMin, *a, *b),
                    "max" if n.ty == Type::I32 => Instruction::Pair(PairOp::IntMax, *a, *b),
                    "&" if n.ty == Type::I32 => Instruction::Pair(PairOp::And, *a, *b),
                    "|" if n.ty == Type::I32 => Instruction::Pair(PairOp::Or, *a, *b),
                    "^" if n.ty == Type::I32 => Instruction::Pair(PairOp::Xor, *a, *b),
                    "<<" if n.ty == Type::I32 => Instruction::Pair(PairOp::Shl, *a, *b),
                    ">>" if n.ty == Type::I32 => Instruction::Pair(PairOp::Sar, *a, *b),
                    ">>>" if n.ty == Type::I32 => Instruction::Pair(PairOp::Shr, *a, *b),
                    _ => return Err(Error::new(n.span, format!("unsupported compiler operation '{op}'")).to_string().into()),
                },
                _ => return Err(Error::new(n.span, "unsupported compiler operation; no backend fallback").to_string().into()),
            };
            values.push(Located { instruction, span: n.span });
        }
        let mut state_initial = initial(&program.states)?;
        state_initial.resize(state_count, 0);
        let mut state_types: Vec<_> = program.states.iter().map(|slot| match slot.initial {
            Value::F32(_) => ScalarType::F32, Value::I32(_) => ScalarType::I32, Value::Bool(_) => ScalarType::Bool }).collect();
        state_types.resize(state_count, ScalarType::F32);
        let mut writes: Vec<_> = program.writes.iter().map(|write| (write.slot, write.value)).collect();
        for (id, delay) in fixed_delays.iter().enumerate() {
            let base = delay_bases[id];
            let write = program.delay_writes.iter().find(|write| write.slot == id)
                .ok_or_else(|| LoweringError::unsupported_delay(program))?;
            writes.push((base, write.value));
            for age in 1..delay.capacity as usize {
                let value = values.len();
                values.push(Located { instruction: Instruction::State(base + age - 1), span: delay.span });
                writes.push((base + age, value));
            }
        }
        let plan = Self {
            name: program.name.clone(), has_input: program.has_input(), values,
            state_initial, parameter_initial: initial(&program.params)?, state_types,
            tables: program.tables.iter().map(|table| table.elements.clone()).collect(),
            completion: program.completion.as_ref().map(|c| CompletionObservation {
                complete:c.complete,on_token:c.on_token,off_token:c.off_token,on_parameter:c.on_parameter,off_parameter:c.off_parameter }),
            delays: if ring {
                program.delays.iter().enumerate().map(|(id, delay)| DelayLine { capacity: delay.capacity,
                    write: program.delay_writes.iter().find(|write| write.slot == id).map(|write| write.value) }).collect()
            } else { Vec::new() },
            channels: multichannel.then(|| Channels { inputs: program.inputs.len() as u32,
                outputs: program.outputs.iter().map(|output| output.node).collect() }),
            writes, output,
        };
        plan.verify()?;
        Ok(plan)
    }

    pub fn verify(&self) -> Result<()> {
        self.value_types().map(|_| ())
    }

    pub fn value_types(&self) -> Result<Vec<ScalarType>> {
        if self.values.is_empty() || self.values.len() > MAX_VALUES || self.output >= self.values.len() {
            return Err("invalid plan value/output bound".into());
        }
        if self.state_initial.len() > 1024 || self.parameter_initial.len() > 1024 {
            return Err("invalid plan storage bound".into());
        }
        verify_tables(self.tables.iter().map(Vec::as_slice))?;
        let state_types = self.persistent_types()?;
        let mut types = Vec::with_capacity(self.values.len());
        for (i, v) in self.values.iter().enumerate() {
            let kind = |a: usize, ty| types.get(a) == Some(&ty);
            let ty = match v.instruction {
                Instruction::Constant(_) | Instruction::SampleRate => Some(ScalarType::F32),
                Instruction::BoolConstant(_) => Some(ScalarType::Bool),
                Instruction::IntConstant(_) => Some(ScalarType::I32),
                Instruction::Input if self.has_input && self.channels.is_none() => Some(ScalarType::F32),
                Instruction::InputChannel(channel) if self.channels.as_ref().is_some_and(|c| channel < c.inputs) => Some(ScalarType::F32),
                Instruction::Parameter(s) if s < self.parameter_initial.len() => Some(ScalarType::F32),
                Instruction::State(s) if s < self.state_initial.len() => Some(state_types[s]),
                Instruction::Neg(a) if kind(a, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::Binary(_, a, b) if kind(a, ScalarType::F32) && kind(b, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::Compare(_, a, b) if kind(a, ScalarType::F32) && kind(b, ScalarType::F32) => Some(ScalarType::Bool),
                Instruction::Not(a) if kind(a, ScalarType::Bool) => Some(ScalarType::Bool),
                Instruction::Boolean(_, a, b) if kind(a, ScalarType::Bool) && kind(b, ScalarType::Bool) => Some(ScalarType::Bool),
                Instruction::IntNeg(a) if kind(a, ScalarType::I32) => Some(ScalarType::I32),
                Instruction::IntBinary(_, a, b) if kind(a, ScalarType::I32) && kind(b, ScalarType::I32) => Some(ScalarType::I32),
                Instruction::IntCompare(_, a, b) if kind(a, ScalarType::I32) && kind(b, ScalarType::I32) => Some(ScalarType::Bool),
                Instruction::ToF32(a) if kind(a, ScalarType::I32) => Some(ScalarType::F32),
                Instruction::Unary(UnaryOp::Sqrt | UnaryOp::Abs, a) if kind(a, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::Unary(UnaryOp::IntAbs | UnaryOp::IntNot, a) if kind(a, ScalarType::I32) => Some(ScalarType::I32),
                Instruction::Unary(UnaryOp::ToI32, a) if kind(a, ScalarType::F32) => Some(ScalarType::I32),
                Instruction::Pair(op, a, b) if op.float() && kind(a, ScalarType::F32) && kind(b, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::Pair(op, a, b) if !op.float() && kind(a, ScalarType::I32) && kind(b, ScalarType::I32) => Some(ScalarType::I32),
                Instruction::TableRead { resource, index } | Instruction::TableReadWrap { resource, index } if self.tables.get(resource as usize).is_some()
                    && kind(index, ScalarType::I32) => Some(ScalarType::F32),
                Instruction::TableLerpWrap { resource, index, fraction } if self.tables.get(resource as usize).is_some()
                    && kind(index, ScalarType::I32) && kind(fraction, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::TableCycle { resource, phase } if self.tables.get(resource as usize).is_some()
                    && kind(phase, ScalarType::F32) => Some(ScalarType::F32),
                Instruction::Tap { delay, distance } if self.delays.get(delay as usize).is_some()
                    && (kind(distance, ScalarType::I32) || kind(distance, ScalarType::F32)) => Some(ScalarType::F32),
                Instruction::Select(c, a, b) if kind(c, ScalarType::Bool) && a < i && b < i && types[a] == types[b] => Some(types[a]),
                _ => None,
            };
            types.push(ty.ok_or_else(|| format!("invalid plan dependency/storage/type at value {i}"))?);
        }
        if types[self.output] != ScalarType::F32 { return Err("invalid plan output type: expected f32".into()); }
        if let Some(channels) = &self.channels {
            // CL10. A one-channel shape must be written the historical way, so a Plan has one spelling.
            let one = channels.inputs <= 1 && channels.outputs.len() == 1;
            if one || channels.inputs as usize > MAX_CHANNELS || channels.outputs.is_empty() || channels.outputs.len() > MAX_CHANNELS
                || self.has_input != (channels.inputs > 0) || channels.outputs[0] != self.output
                || channels.outputs.iter().any(|value| types.get(*value) != Some(&ScalarType::F32)) {
                return Err("invalid plan channels: expected 0..=8 inputs, 1..=8 bounded f32 outputs, more than one of either, and the first output as the Plan output".into());
            }
        }
        let mut written = HashSet::new();
        for (slot, value) in &self.writes {
            if *slot >= self.state_initial.len() || *value >= self.values.len() || types[*value] != state_types[*slot] || !written.insert(*slot) {
                return Err("invalid or duplicate plan state commit".into());
            }
        }
        if !self.delays.is_empty() {
            if self.delays.len() > 1024 { return Err("invalid plan ring delay count: maximum 1024".into()); }
            let mut words = 0usize;
            for delay in &self.delays {
                words = words.saturating_add(delay.capacity as usize + 1);
                if delay.capacity == 0 || delay.capacity > MAX_RING_CAPACITY || words > MAX_RING_WORDS {
                    return Err("invalid plan ring delay capacity".into());
                }
                if delay.write.is_some_and(|value| types.get(value) != Some(&ScalarType::F32)) {
                    return Err("invalid plan ring delay write: expected a bounded f32 value".into());
                }
            }
        }
        if let Some(c) = self.completion {
            if types.get(c.complete) != Some(&ScalarType::Bool)
                || types.get(c.on_token) != Some(&ScalarType::F32) || types.get(c.off_token) != Some(&ScalarType::F32) {
                return Err("invalid plan completion roots: expected bounded BOOL/F32/F32".into());
            }
            if c.on_parameter == c.off_parameter || c.on_parameter >= self.parameter_initial.len()
                || c.off_parameter >= self.parameter_initial.len() {
                return Err("invalid plan completion controls: expected distinct bounded parameters".into());
            }
        }
        Ok(types)
    }

    pub fn persistent_types(&self) -> Result<Vec<ScalarType>> {
        let types = if self.state_types.is_empty() { vec![ScalarType::F32; self.state_initial.len()] }
            else if self.state_types.len() == self.state_initial.len() { self.state_types.clone() }
            else { return Err("invalid plan state type extent".into()); };
        for (kind, word) in types.iter().zip(&self.state_initial) {
            if *kind == ScalarType::Bool && *word > 1 { return Err("invalid plan Bool initial word: expected 0 or 1".into()); }
        }
        Ok(types)
    }

    pub fn scratch_offset(&self, value: usize) -> u32 { ((self.state_initial.len() + value) * 4) as u32 }
    pub fn saved_mode_offset(&self) -> u32 { self.scratch_offset(self.values.len()) }
    pub fn mode_offset(&self) -> u32 { self.saved_mode_offset() + 4 }
    pub fn context_words(&self) -> usize { self.ring_start_word() + self.ring_words() }
    /// Context words before any ring storage: state, one scratch word per value, the two MXCSR words and the
    /// completion report. This is the whole context of a Plan without ring delays.
    pub fn ring_start_word(&self) -> usize { self.state_initial.len() + self.values.len() + 2 + if self.completion.is_some() { 4 } else { 0 } }
    /// One write-index word and `capacity` history words per ring delay.
    pub fn ring_words(&self) -> usize { self.delays.iter().map(|delay| delay.capacity as usize + 1).sum() }
    /// Byte offset of ring `delay`'s write-index word; its history follows at `+ 4`.
    pub fn ring_head_offset(&self, delay: usize) -> u64 {
        let before: usize = self.delays[..delay].iter().map(|delay| delay.capacity as usize + 1).sum();
        ((self.ring_start_word() + before) * 4) as u64
    }
    /// Dedicated canonical transport begins after both exclusive MXCSR words.
    pub fn report_offset(&self) -> Option<u32> { self.completion.map(|_| self.mode_offset() + 4) }

    pub fn dump(&self) -> String {
        let version = crate::module::identity_version(self);
        let mut text = format!("scalar-tick-v{version} {} input={} context_words={} fp_mode=0x{FP_MODE:04x}\n", self.name, self.has_input, self.context_words());
        if matches!(version, 4 | 5 | 6 | 7 | 8 | 9) && self.state_types.is_empty() {
            text.push_str(&format!("state_types {:?}\n", vec![ScalarType::F32; self.state_initial.len()]));
        } else if matches!(version, 3 | 4 | 5 | 6 | 7 | 8 | 9) { text.push_str(&format!("state_types {:?}\n", self.state_types)); }
        if matches!(version, 4 | 5 | 6 | 7 | 8 | 9) { text.push_str(&format!("tables {:?}\n", self.tables)); }
        if version == 6 || (matches!(version, 7 | 8 | 9) && !self.delays.is_empty()) { text.push_str(&format!("ring_delays {:?}\n", self.delays)); }
        if let Some(channels) = &self.channels { text.push_str(&format!("channels inputs={} outputs={:?}\n", channels.inputs, channels.outputs)); }
        for (i, v) in self.values.iter().enumerate() { text.push_str(&format!("v{i} = {:?} @ {}..{}\n", v.instruction, v.span.start, v.span.end)); }
        if let Some(c) = self.completion { text.push_str(&format!("completion {:?} controls [{},{}]\n", c.roots(),c.on_parameter,c.off_parameter)); }
        text.push_str(&format!("output v{}; commits {:?}\n", self.output, self.writes));
        text
    }
}

// Do not delegate this gate to frontend verification: hand-built Plans also enter it.
fn verify_tables<'a>(tables: impl ExactSizeIterator<Item = &'a [u32]>) -> Result<()> {
    if tables.len() > MAX_TABLES { return Err("invalid plan table count: maximum 256".into()); }
    let mut bytes = 0usize;
    for table in tables {
        if !(1..=MAX_TABLE_ELEMENTS).contains(&table.len()) {
            return Err("invalid plan table length: expected 1..65536".into());
        }
        bytes = table.len().checked_mul(4).and_then(|extent| bytes.checked_add(extent))
            .ok_or("plan table byte overflow")?;
        if bytes > MAX_TABLE_BYTES { return Err("invalid plan aggregate table bytes: maximum 1048576".into()); }
        if table.iter().any(|word| {
            let exponent = word & 0x7f80_0000;
            exponent == 0x7f80_0000 || (exponent == 0 && word & 0x007f_ffff != 0)
        }) {
            return Err("invalid plan table word: expected finite normal f32 or signed zero".into());
        }
    }
    Ok(())
}
