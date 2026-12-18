use crate::{Error, Result, Span};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_NODES: usize = 65_536;
pub const MAX_STATES: usize = 1024;
pub const MAX_PARAMS: usize = 1024;
pub const MAX_STATE_BYTES: usize = 16_380;
pub const MAX_DELAYS: usize = 1024;
pub const MAX_DELAY_CAPACITY: u32 = 1 << 20;
pub const MAX_EXACT_STATE_BYTES: usize = 1 << 24;
pub const MAX_VOICES: u32 = 128;
pub const MAX_CHANNELS: usize = 8;
const _: () = assert!(MAX_DELAY_CAPACITY < 1 << 24);
const _: () = assert!(MAX_EXACT_STATE_BYTES <= u32::MAX as usize);
const _: () = assert!(MAX_STATE_BYTES / 4 < 4096);
const _: () = assert!((16 + 4 * (MAX_STATES + MAX_PARAMS)) / 4 < 4096);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    F32,
    I32,
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    F32(f32),
    I32(i32),
    Bool(bool),
}

impl Value {
    pub fn ty(self) -> Type {
        match self {
            Self::F32(_) => Type::F32,
            Self::I32(_) => Type::I32,
            Self::Bool(_) => Type::Bool,
        }
    }
    pub fn bits(self) -> u32 {
        match self {
            Self::F32(v) => v.to_bits(),
            Self::I32(v) => v as u32,
            Self::Bool(v) => v as u32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rate {
    Constant,
    Prepare,
    Parameter,
    Sample,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleAddress {
    Clamp,
    Wrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleBankShape {
    lanes: u32,
    address_mask: u32,
}

impl SampleBankShape {
    pub const fn new(lanes: u32, address_mask: u32) -> Option<Self> {
        if lanes == 0 || address_mask == 0 || address_mask & !3 != 0 {
            return None;
        }
        Some(Self { lanes, address_mask })
    }

    pub const fn query_words(self) -> [u32; 8] {
        [1, 32, self.lanes, 1, 4, 1, self.address_mask, 0]
    }

    fn permits(self, lane: u32, address: SampleAddress) -> bool {
        let mode = match address {
            SampleAddress::Clamp => 1,
            SampleAddress::Wrap => 2,
        };
        lane < self.lanes && self.address_mask & mode != 0
    }
}

#[cfg(test)]
#[path = "sample_ir_tests.rs"]
mod sample_ir_tests;
#[cfg(test)]
#[path = "scratch_ir_tests.rs"]
mod scratch_ir_tests;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostTimeField {
    Tempo = 0,
    TempoValid = 1,
    Playing = 2,
    PlayingValid = 3,
    Beat = 4,
    BeatPhase = 5,
    BeatValid = 6,
    Generation = 7,
}

impl HostTimeField {
    pub const ALL: [Self; 8] = [Self::Tempo, Self::TempoValid, Self::Playing, Self::PlayingValid,
        Self::Beat, Self::BeatPhase, Self::BeatValid, Self::Generation];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Tempo => "tempo",
            Self::TempoValid => "tempo_valid",
            Self::Playing => "playing",
            Self::PlayingValid => "playing_valid",
            Self::Beat => "beat",
            Self::BeatPhase => "beat_phase",
            Self::BeatValid => "beat_valid",
            Self::Generation => "generation",
        }
    }

    pub const fn ty(self) -> Type {
        match self {
            Self::Tempo | Self::BeatPhase => Type::F32,
            Self::Beat | Self::Generation => Type::I32,
            Self::TempoValid | Self::Playing | Self::PlayingValid | Self::BeatValid => Type::Bool,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostTimeFields(u8);

impl HostTimeFields {
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, field: HostTimeField) -> bool {
        self.0 & (1 << field as u8) != 0
    }
}

#[cfg(test)]
#[path = "host_time_ir_tests.rs"]
mod host_time_ir_tests;

#[derive(Clone, Debug)]
pub enum Op {
    Constant(Value),
    Input(u32),
    HostTime(HostTimeField),
    SampleRate,
    Parameter(usize),
    State(usize),
    Unary(String, usize),
    Binary(String, usize, usize),
    Select(usize, usize, usize),
    ToF32(usize),
    Tap(usize, usize),
    SampleRead { lane: u32, index: usize, address: SampleAddress },
    ScratchRead { slot: usize, index: usize },
    TableRead { resource: u32, index: usize },
    TableReadWrap { resource: u32, index: usize },
    TableLerpWrap { resource: u32, index: usize, fraction: usize },
    TableCycle { resource: u32, phase: usize },
}

impl Op {
    pub fn deps(&self) -> Vec<usize> {
        match self {
            Self::Unary(_, a)
            | Self::ToF32(a)
            | Self::Tap(_, a)
            | Self::SampleRead { index: a, .. }
            | Self::ScratchRead { index: a, .. }
            | Self::TableRead { index: a, .. }
            | Self::TableReadWrap { index: a, .. }
            | Self::TableCycle { phase: a, .. } => vec![*a],
            Self::Binary(_, a, b) | Self::TableLerpWrap { index: a, fraction: b, .. } => vec![*a, *b],
            Self::Select(a, b, c) => vec![*a, *b, *c],
            _ => vec![],
        }
    }
    fn remap(&mut self, map: &[usize]) {
        match self {
            Self::Unary(_, a)
            | Self::ToF32(a)
            | Self::Tap(_, a)
            | Self::SampleRead { index: a, .. }
            | Self::ScratchRead { index: a, .. }
            | Self::TableRead { index: a, .. }
            | Self::TableReadWrap { index: a, .. }
            | Self::TableCycle { phase: a, .. } => *a = map[*a],
            Self::Binary(_, a, b) | Self::TableLerpWrap { index: a, fraction: b, .. } => {
                *a = map[*a];
                *b = map[*b];
            }
            Self::Select(a, b, c) => {
                *a = map[*a];
                *b = map[*b];
                *c = map[*c];
            }
            _ => (),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub op: Op,
    pub ty: Type,
    pub rate: Rate,
    pub span: Span,
    pub owner: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub name: String,
    pub owner: String,
    pub initial: Value,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Delay {
    pub name: String,
    pub owner: String,
    pub capacity: u32,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Write {
    pub slot: usize,
    pub value: usize,
    pub span: Span,
    pub owner: String,
}

#[derive(Clone, Debug)]
pub struct ScratchSlot {
    pub name: String,
    pub owner: String,
    pub capacity: u32,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ScratchWrite {
    pub slot: usize,
    pub index: usize,
    pub value: usize,
    pub when: Option<usize>,
    pub span: Span,
    pub owner: String,
}

impl ScratchWrite {
    pub(crate) fn roots(&self) -> impl Iterator<Item = usize> {
        [Some(self.index), Some(self.value), self.when].into_iter().flatten()
    }

    fn remap(&mut self, map: &[usize]) {
        self.index = map[self.index];
        self.value = map[self.value];
        self.when = self.when.map(|guard| map[guard]);
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    pub owner: String,
    pub states: Vec<usize>,
    pub delays: Vec<usize>,
    pub outputs: Vec<usize>,
    pub rest: Option<usize>,
    pub completion: Option<CompletionObservation>,
}

#[derive(Clone, Debug)]
pub struct VoiceGroup {
    pub name: String,
    pub processor: String,
    pub notes: Vec<Vec<usize>>,
    pub shared: Vec<usize>,
    pub voices: Vec<Voice>,
    pub sums: Vec<usize>,
    pub span: Span,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParamInfo {
    pub range: Option<(f32, f32)>,
    pub log: bool,
    pub steps: Option<u32>,
    pub labels: Vec<String>,
    pub unit: Option<String>,
    pub title: Option<String>,
    pub id: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Output {
    pub name: String,
    pub node: usize,
}

#[derive(Clone, Debug)]
pub struct TableResource {
    pub id: u32,
    pub name: String,
    pub elements: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct CompletionObservation {
    pub complete: usize,
    pub on_token: usize,
    pub off_token: usize,
    pub on_parameter: usize,
    pub off_parameter: usize,
    pub span: Span,
}

impl CompletionObservation {
    pub fn roots(&self) -> [usize; 3] {
        [self.complete, self.on_token, self.off_token]
    }

    fn remap(&mut self, map: &[usize]) {
        self.complete = map[self.complete];
        self.on_token = map[self.on_token];
        self.off_token = map[self.off_token];
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub inputs: Vec<String>,
    pub host_time: HostTimeFields,
    pub nodes: Vec<Node>,
    pub states: Vec<Slot>,
    pub params: Vec<Slot>,
    pub writes: Vec<Write>,
    pub outputs: Vec<Output>,
    pub delays: Vec<Delay>,
    pub delay_writes: Vec<Write>,
    pub voices: Vec<VoiceGroup>,
    pub param_info: BTreeMap<usize, ParamInfo>,
    pub tables: Vec<TableResource>,
    pub sample_bank: Option<SampleBankShape>,
    pub sample_lanes: Vec<String>,
    pub scratch: Vec<ScratchSlot>,
    pub scratch_writes: Vec<ScratchWrite>,
    pub completion: Option<CompletionObservation>,
}

pub fn binary_type(op: &str, a: Type, b: Type, span: Span) -> Result<Type> {
    if a != b {
        return Err(Error::new(
            span,
            "binary operands must have the same type; conversions are explicit",
        ));
    }
    match op {
        "+" | "-" | "*" | "min" | "max" if a != Type::Bool => Ok(a),
        "/" if a == Type::F32 => Ok(a),
        "==" | "!=" => Ok(Type::Bool),
        "<" | "<=" | ">" | ">=" if a != Type::Bool => Ok(Type::Bool),
        "&&" | "||" if a == Type::Bool => Ok(Type::Bool),
        "&" | "|" | "^" | "<<" | ">>" | ">>>" if a == Type::I32 => Ok(Type::I32),
        "&" | "|" if a == Type::Bool => Err(Error::new(
            span,
            format!("operator '{op}' works on the bits of an i32; for bool write '{op}{op}'"),
        )),
        _ => Err(Error::new(
            span,
            format!("operator '{op}' is unsupported for {a:?}"),
        )),
    }
}

pub fn unary_type(op: &str, ty: Type, span: Span) -> Result<Type> {
    match (op, ty) {
        ("-", Type::F32 | Type::I32) | ("!", Type::Bool | Type::I32) | ("sqrt" | "abs", Type::F32) | ("abs", Type::I32) => Ok(ty),
        ("to_i32", Type::F32) => Ok(Type::I32),
        _ => Err(Error::new(span, "invalid unary operand")),
    }
}

pub fn tap_delay(d: Value, capacity: u32) -> u32 {
    match d {
        Value::I32(v) => v.clamp(1, capacity as i32) as u32,
        Value::F32(v) => {
            let c = capacity as f32;
            let low = if v >= 1.0 { v } else { 1.0 };
            let clamped = if low <= c { low } else { c };
            clamped.round_ties_even() as u32
        }
        Value::Bool(_) => unreachable!("a tap delay is i32 or f32"),
    }
}

pub const MAX_PARAM_ID: u32 = (1 << 31) - 1;
pub const MAX_PARAM_STEPS: u32 = 1 << 20;
pub const ROUNDING: f32 = 12_582_912.0;
pub const MIN_PARAM_STEP: f32 = f32::from_bits(0x0d80_0000);

pub fn range_problem(low: f32, high: f32, default: f32) -> Option<String> {
    if !low.is_finite() || !high.is_finite() || low.is_subnormal() || high.is_subnormal() {
        return Some("range bounds must be finite and not subnormal".into());
    }
    if !(low < high) {
        return Some(format!(
            "the range must rise: from {low} is not below to {high}"
        ));
    }
    if !module_f32("-", high, low).is_finite() {
        return Some(format!(
            "the range from {low} to {high} is wider than f32 can hold"
        ));
    }
    if !(low <= default && default <= high) {
        return Some(format!(
            "the default {default} lies outside the range from {low} to {high}"
        ));
    }
    None
}

pub fn step_constants(low: f32, high: f32, steps: u32) -> (f32, f32) {
    let n = steps as f32;
    let width = module_f32("-", high, low);
    (module_f32("/", n, width), module_f32("/", width, n))
}

pub fn snap_param(value: f32, low: f32, high: f32, steps: u32) -> f32 {
    let (scale, step) = step_constants(low, high, steps);
    let t = module_f32("*", module_f32("-", value, low), scale);
    let k = module_f32("-", module_f32("+", t, ROUNDING), ROUNDING);
    if k >= steps as f32 {
        return high;
    }
    let snapped = module_f32("+", low, module_f32("*", k, step));
    if snapped > high {
        high
    } else {
        snapped
    }
}

pub fn collapsed_step(low: f32, high: f32, steps: u32) -> Option<(u32, f32)> {
    let (_, step) = step_constants(low, high, steps);
    let largest = 4.0 * f64::from(low.abs().max(high.abs()));
    let spacing = 2f64.powi(largest.log2().floor() as i32 + 1 - 24);
    if f64::from(step) > 2.0 * spacing {
        return None;
    }
    let mut previous = low;
    for k in 1..steps {
        let point = low + k as f32 * step;
        if point <= previous {
            return Some((k - 1, previous));
        }
        previous = point;
    }
    if high <= previous {
        return Some((steps - 1, high));
    }
    None
}

pub fn steps_problem(low: f32, high: f32, steps: u32, default: f32) -> Option<String> {
    if steps == 0 || steps > MAX_PARAM_STEPS {
        return Some(format!("steps must be from 1 to {MAX_PARAM_STEPS}"));
    }
    let (scale, step) = step_constants(low, high, steps);
    if !scale.is_normal() || !step.is_normal() || step < MIN_PARAM_STEP {
        return Some(format!(
            "{steps} steps between {low} and {high} are too fine for f32"
        ));
    }
    let snapped = snap_param(default, low, high, steps);
    if snapped != default {
        return Some(format!(
            "the default {default} is not on a step; the nearest step is {snapped}"
        ));
    }
    None
}

pub fn fold_node(op: &Op, known: &[Option<Value>]) -> Option<Value> {
    match op {
        Op::Constant(v) => Some(canonical(*v)),
        Op::Unary(o, a) => known[*a].map(|x| fold_unary(o, x)),
        Op::Binary(o, a, b) => match (known[*a], known[*b]) {
            (Some(x), Some(y)) => Some(fold_binary(o, x, y)),
            _ => None,
        },
        Op::ToF32(a) => known[*a].map(|x| match x {
            Value::I32(v) => Value::F32(v as f32),
            other => other,
        }),
        Op::Select(c, a, b) => match known[*c] {
            Some(Value::Bool(true)) => known[*a],
            Some(Value::Bool(false)) => known[*b],
            _ => None,
        },
        _ => None,
    }
}

impl Program {
    pub fn has_voice_completion(&self) -> bool {
        self.voices.iter().flat_map(|group| &group.voices).any(|voice| voice.completion.is_some())
    }

    pub fn state_bytes(&self) -> usize {
        let words = self.ring_word(self.delays.len()).saturating_add(self.scratch_words());
        words.saturating_mul(4).saturating_add(if self.completion.is_some() { 16 } else { 0 })
    }

    pub fn header_words(&self) -> usize {
        if self.delays.is_empty() && self.scratch.is_empty() {
            4
        } else {
            5
        }
    }

    pub fn ring_words(&self) -> usize {
        self.delays.iter().map(|d| d.capacity as usize).sum()
    }

    pub fn write_index_word(&self, delay: usize) -> usize {
        self.header_words() + self.states.len() + self.params.len() + delay
    }

    pub fn ring_word(&self, delay: usize) -> usize {
        self.write_index_word(self.delays.len())
            + self.delays[..delay]
                .iter()
                .map(|d| d.capacity as usize)
                .sum::<usize>()
    }

    fn scratch_words(&self) -> usize {
        self.scratch.iter().fold(0usize, |sum, slot| sum.saturating_add(slot.capacity as usize))
    }

    pub fn scratch_word(&self, slot: usize) -> usize {
        self.scratch[..slot].iter().fold(self.ring_word(self.delays.len()), |base, buffer| {
            base.saturating_add(buffer.capacity as usize)
        })
    }

    pub fn verify(&self) -> Result<()> {
        let fail = |m| Error::new(Span::default(), m);
        if !self.sample_lanes.is_empty() {
            let mut unique = HashSet::new();
            if self.sample_bank.is_none_or(|shape| shape.lanes as usize != self.sample_lanes.len())
                || self.sample_lanes.iter().any(|name| name.is_empty() || !unique.insert(name))
            {
                return Err(fail("IR sample lane names must be nonempty, unique and match the prepared shape"));
            }
        }
        if let Some(slot) = self.scratch.iter().find(|slot| !(1..=i32::MAX as u32).contains(&slot.capacity)) {
            return Err(Error::new(slot.span, "IR scratch capacity must fit a positive signed index extent"));
        }
        if !self.scratch.is_empty() && self.state_bytes() > MAX_EXACT_STATE_BYTES {
            return Err(fail("IR scratch state exceeds the exact-sized native state extent"));
        }
        if !self.delays.is_empty() {
            if self.delays.len() > MAX_DELAYS {
                return Err(fail("IR delay count exceeds 1024"));
            }
            if let Some(d) = self
                .delays
                .iter()
                .find(|d| d.capacity == 0 || d.capacity > MAX_DELAY_CAPACITY)
            {
                return Err(Error::new(
                    d.span,
                    format!(
                        "IR delay capacity {} is outside 1..={MAX_DELAY_CAPACITY}",
                        d.capacity
                    ),
                ));
            }
            if self.state_bytes() > MAX_EXACT_STATE_BYTES {
                return Err(Error::new(
                    Span::default(),
                    format!(
                        "IR state size {} bytes exceeds the {MAX_EXACT_STATE_BYTES}-byte bound for modules with delay state",
                        self.state_bytes()
                    ),
                ));
            }
        } else if self.scratch.is_empty() && self.state_bytes() > MAX_STATE_BYTES {
            return Err(Error::new(
                Span::default(),
                format!(
                    "IR state size {} bytes exceeds the {MAX_STATE_BYTES}-byte bound",
                    self.state_bytes()
                ),
            ));
        }
        if self.nodes.len() > MAX_NODES
            || self.states.len() > MAX_STATES
            || self.params.len() > MAX_PARAMS
        {
            return Err(fail("IR declared resource bound exceeded"));
        }
        crate::table_resource::verify(&self.tables).map_err(|e| Error::new(Span::default(), e))?;
        if self.outputs.is_empty()
            || self.outputs.len() > MAX_CHANNELS
            || self.inputs.len() > MAX_CHANNELS
        {
            return Err(fail(
                "IR channel count is outside 0..=8 inputs and 1..=8 outputs",
            ));
        }
        for output in &self.outputs {
            if output.node >= self.nodes.len() {
                return Err(fail("IR output missing"));
            }
            if self.nodes[output.node].ty != Type::F32 {
                return Err(fail("IR output must be f32"));
            }
        }
        let mut names = HashSet::new();
        for slot in self.states.iter().chain(&self.params) {
            if slot.owner.is_empty()
                || !slot.name.starts_with(&format!("{}.", slot.owner))
                || !names.insert(&slot.name)
            {
                return Err(Error::new(
                    slot.span,
                    "IR state identity/ownership is invalid",
                ));
            }
        }
        for delay in &self.delays {
            if delay.owner.is_empty()
                || !delay.name.starts_with(&format!("{}.", delay.owner))
                || !names.insert(&delay.name)
            {
                return Err(Error::new(
                    delay.span,
                    "IR state identity/ownership is invalid",
                ));
            }
        }
        for slot in &self.scratch {
            if slot.owner.is_empty() || !slot.name.starts_with(&format!("{}.", slot.owner)) || !names.insert(&slot.name) {
                return Err(Error::new(slot.span, "IR scratch identity/ownership is invalid"));
            }
        }
        if self.params.iter().any(|p| p.initial.ty() != Type::F32) {
            return Err(fail("IR parameters must be f32"));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            let expected_owner = match &n.op {
                Op::State(index) => self.states.get(*index).map(|s| &s.owner),
                Op::Parameter(index) => self.params.get(*index).map(|s| &s.owner),
                Op::Tap(index, _) => self.delays.get(*index).map(|d| &d.owner),
                Op::ScratchRead { slot, .. } => self.scratch.get(*slot).map(|buffer| &buffer.owner),
                _ => None,
            };
            if n.owner.as_ref() != expected_owner {
                return Err(Error::new(
                    n.span,
                    "IR read owner does not match storage owner",
                ));
            }
            let deps = n.op.deps();
            if deps.iter().any(|d| *d >= i) {
                return Err(Error::new(
                    n.span,
                    "IR forward dependency or zero-delay cycle",
                ));
            }
            let rate = deps
                .iter()
                .map(|d| self.nodes[*d].rate)
                .max()
                .unwrap_or(Rate::Constant);
            let (ty, rate) = match &n.op {
                Op::ScratchRead { slot, index } => {
                    if self.scratch.get(*slot).is_none() || self.nodes[*index].ty != Type::I32 {
                        return Err(Error::new(n.span, "IR scratch read requires a declared slot and earlier i32 index"));
                    }
                    (Type::F32, Rate::Sample)
                }
                Op::SampleRead { lane, index, address } => {
                    if !self.sample_bank.is_some_and(|shape| shape.permits(*lane, *address)) || self.nodes[*index].ty != Type::I32 {
                        return Err(Error::new(n.span, "IR sample read requires a declared lane, allowed address mode and earlier i32 index"));
                    }
                    (Type::F32, Rate::Sample)
                }
                Op::TableRead { resource, index } | Op::TableReadWrap { resource, index } => {
                    if self.tables.get(*resource as usize).is_none()
                        || self.nodes[*index].ty != Type::I32
                    {
                        return Err(Error::new(
                            n.span,
                            "IR table read requires a valid resource and earlier i32 index",
                        ));
                    }
                    (Type::F32, rate)
                }
                Op::TableLerpWrap { resource, index, fraction } => {
                    if self.tables.get(*resource as usize).is_none()
                        || self.nodes[*index].ty != Type::I32
                        || self.nodes[*fraction].ty != Type::F32
                    {
                        return Err(Error::new(n.span, "IR periodic interpolation requires a valid resource and earlier i32 index/f32 fraction"));
                    }
                    (Type::F32, rate)
                }
                Op::TableCycle { resource, phase } => {
                    if self.tables.get(*resource as usize).is_none()
                        || self.nodes[*phase].ty != Type::F32
                    {
                        return Err(Error::new(n.span, "IR table cycle requires a valid resource and earlier f32 phase"));
                    }
                    (Type::F32, rate)
                }
                Op::Constant(v) => (v.ty(), Rate::Constant),
                Op::Input(c) if (*c as usize) < self.inputs.len() => (Type::F32, Rate::Sample),
                Op::Input(_) if self.inputs.is_empty() => {
                    return Err(Error::new(n.span, "IR input on generator"))
                }
                Op::Input(c) => {
                    return Err(Error::new(
                        n.span,
                        format!(
                            "IR input channel {c} outside the {} input channels",
                            self.inputs.len()
                        ),
                    ))
                }
                Op::HostTime(field) => {
                    if !self.host_time.contains(*field) {
                        return Err(Error::new(n.span, "IR read of an undeclared host-time field"));
                    }
                    (field.ty(), Rate::Sample)
                }
                Op::SampleRate => (Type::F32, Rate::Prepare),
                Op::Parameter(s) => (
                    self.params
                        .get(*s)
                        .ok_or_else(|| Error::new(n.span, "IR parameter ownership invalid"))?
                        .initial
                        .ty(),
                    Rate::Parameter,
                ),
                Op::State(s) => (
                    self.states
                        .get(*s)
                        .ok_or_else(|| Error::new(n.span, "IR uninitialized state read"))?
                        .initial
                        .ty(),
                    Rate::Sample,
                ),
                Op::Unary(op, a) => (unary_type(op, self.nodes[*a].ty, n.span)?, rate),
                Op::Binary(op, a, b) => (
                    binary_type(op, self.nodes[*a].ty, self.nodes[*b].ty, n.span)?,
                    rate,
                ),
                Op::Select(c, a, b) => {
                    if self.nodes[*c].ty != Type::Bool || self.nodes[*a].ty != self.nodes[*b].ty {
                        return Err(Error::new(n.span, "IR select type mismatch"));
                    }
                    (self.nodes[*a].ty, rate)
                }
                Op::ToF32(a) => {
                    if self.nodes[*a].ty != Type::I32 {
                        return Err(Error::new(n.span, "IR conversion requires i32"));
                    }
                    (Type::F32, rate)
                }
                Op::Tap(k, d) => {
                    if *k >= self.delays.len() {
                        return Err(Error::new(n.span, "IR tap outside delay state"));
                    }
                    if !matches!(self.nodes[*d].ty, Type::I32 | Type::F32) {
                        return Err(Error::new(n.span, "IR tap delay must be i32 or f32"));
                    }
                    (Type::F32, Rate::Sample)
                }
            };
            if n.ty != ty || n.rate != rate {
                return Err(Error::new(n.span, "IR type/rate annotation mismatch"));
            }
        }
        let mut written = HashSet::new();
        for w in &self.writes {
            let slot = self
                .states
                .get(w.slot)
                .ok_or_else(|| Error::new(w.span, "IR write outside state"))?;
            if w.owner != slot.owner {
                return Err(Error::new(
                    w.span,
                    "IR write owner does not match storage owner",
                ));
            }
            if !written.insert(w.slot)
                || self
                    .nodes
                    .get(w.value)
                    .is_none_or(|n| n.ty != slot.initial.ty())
            {
                return Err(Error::new(
                    w.span,
                    "IR conflicting or mistyped next-state write",
                ));
            }
        }
        let mut delays_written = vec![false; self.delays.len()];
        for w in &self.delay_writes {
            let delay = self
                .delays
                .get(w.slot)
                .ok_or_else(|| Error::new(w.span, "IR write outside delay state"))?;
            if w.owner != delay.owner {
                return Err(Error::new(
                    w.span,
                    "IR write owner does not match storage owner",
                ));
            }
            if std::mem::replace(&mut delays_written[w.slot], true)
                || self.nodes.get(w.value).is_none_or(|n| n.ty != Type::F32)
            {
                return Err(Error::new(w.span, "IR conflicting or mistyped delay write"));
            }
        }
        if let Some(k) = delays_written.iter().position(|w| !w) {
            return Err(Error::new(
                self.delays[k].span,
                "IR delay is not written exactly once per tick",
            ));
        }
        let mut scratch_written = HashSet::new();
        for write in &self.scratch_writes {
            let valid_owner = self.scratch.get(write.slot).is_some_and(|slot| slot.owner == write.owner);
            let node_has_type = |node: usize, ty| self.nodes.get(node).is_some_and(|node| node.ty == ty);
            if !valid_owner || !scratch_written.insert(write.slot)
                || !node_has_type(write.index, Type::I32) || !node_has_type(write.value, Type::F32)
                || write.when.is_some_and(|guard| !node_has_type(guard, Type::Bool))
            {
                return Err(Error::new(write.span, "IR conflicting, mistyped or misowned scratch store"));
            }
        }
        self.verify_voices()?;
        self.verify_params()?;
        self.verify_completion()
    }

    fn verify_completion(&self) -> Result<()> {
        let Some(c) = &self.completion else {
            return Ok(());
        };
        let fail = |m| Error::new(c.span, m);
        self.verify_completion_roots(c)?;
        if !self.voices.is_empty() {
            return Err(fail(
                "IR completion root cannot contain voices or rest/skip",
            ));
        }
        if c.on_parameter == c.off_parameter {
            return Err(fail(
                "IR completion controls must be distinct root parameters",
            ));
        }
        for index in [c.on_parameter, c.off_parameter] {
            let Some(p) = self.params.get(index) else {
                return Err(fail("IR completion control index is outside parameters"));
            };
            if p.owner != self.name || p.initial.ty() != Type::F32 {
                return Err(fail(
                    "IR completion controls must be f32 parameters owned by the selected root",
                ));
            }
            if self
                .param_info
                .get(&index)
                .is_some_and(|i| i.range.is_some() || i.steps.is_some())
            {
                return Err(fail("IR completion controls cannot have a range or steps"));
            }
        }
        Ok(())
    }

    fn verify_completion_roots(&self, completion: &CompletionObservation) -> Result<()> {
        for (root, ty) in completion.roots().into_iter().zip([Type::Bool, Type::F32, Type::F32]) {
            if self.nodes.get(root).is_none_or(|node| node.ty != ty) {
                return Err(Error::new(completion.span, "IR completion roots must be valid BOOL/F32/F32 nodes"));
            }
        }
        Ok(())
    }

    fn verify_params(&self) -> Result<()> {
        let mut ids: HashMap<u32, usize> = HashMap::new();
        for (&k, info) in &self.param_info {
            let Some(slot) = self.params.get(k) else {
                return Err(Error::new(
                    Span::default(),
                    "IR parameter info outside the parameter list",
                ));
            };
            let bad = |m: &str| {
                Err(Error::new(
                    slot.span,
                    format!("IR parameter info for '{}': {m}", slot.name),
                ))
            };
            let Value::F32(default) = slot.initial else {
                return bad("the parameter is not f32");
            };
            if let Some((low, high)) = info.range {
                if let Some(problem) = range_problem(low, high, default) {
                    return bad(&problem);
                }
                if info.log && low <= 0.0 {
                    return bad("a log range must start above zero");
                }
                if let Some(steps) = info.steps {
                    if let Some(problem) = steps_problem(low, high, steps, default) {
                        return bad(&problem);
                    }
                }
            } else if info.log || info.steps.is_some() {
                return bad("log and steps need a range");
            }
            if !info.labels.is_empty()
                && info.steps.map(|n| n as usize + 1) != Some(info.labels.len())
            {
                return bad("labels need steps, one label per step point");
            }
            let texts = info.labels.iter().chain(&info.unit).chain(&info.title);
            if texts.into_iter().any(|t| {
                t.len() > 64
                    || t.bytes()
                        .any(|b| !(0x20..=0x7e).contains(&b) || b == b'"' || b == b'\\')
            }) {
                return bad("text must be printable ASCII of at most 64 bytes");
            }
            if let Some(id) = info.id {
                if id > MAX_PARAM_ID {
                    return bad("the id exceeds 2^31 - 1");
                }
                if let Some(other) = ids.insert(id, k) {
                    return bad(&format!(
                        "id {id} is also the id of '{}'",
                        self.params[other].name
                    ));
                }
            }
        }
        Ok(())
    }

    fn verify_voices(&self) -> Result<()> {
        let typed = |id: usize, ty: Type| self.nodes.get(id).is_some_and(|n| n.ty == ty);
        for g in &self.voices {
            let bad = |m: &str| {
                Err(Error::new(
                    g.span,
                    format!("IR voice group '{}': {m}", g.name),
                ))
            };
            let count = g.voices.len();
            if count == 0 || count > MAX_VOICES as usize || g.notes.len() != count {
                return bad("voice count and note table disagree");
            }
            if g.sums.is_empty()
                || g.sums.len() > crate::syntax::MAX_PORTS
                || g.sums.iter().any(|s| !typed(*s, Type::F32))
            {
                return bad("sums must be 1 to 64 f32 nodes");
            }
            let width = g.notes[0].len();
            for (voice, notes) in g.voices.iter().zip(&g.notes) {
                if voice.completion.is_some() != g.voices[0].completion.is_some() {
                    return bad("all members must agree on voice completion presence");
                }
                if notes.len() != width
                    || notes
                        .iter()
                        .any(|i| self.params.get(*i).is_none_or(|s| s.owner != voice.owner))
                {
                    return bad("note parameters are not one per voice");
                }
                if let Some(c) = &voice.completion {
                    self.verify_completion_roots(c)?;
                    if c.on_parameter == c.off_parameter || [c.on_parameter, c.off_parameter].iter().any(|index| {
                        !notes.contains(index) || self.params[*index].initial.ty() != Type::F32
                            || self.param_info.get(index).is_some_and(|info| info.range.is_some() || info.steps.is_some())
                    }) {
                        return Err(Error::new(c.span, "IR voice completion controls must be distinct raw f32 notes of this member"));
                    }
                }
                if voice.outputs.len() != g.sums.len()
                    || voice.outputs.iter().any(|o| !typed(*o, Type::F32))
                    || voice.rest.is_some_and(|r| !typed(r, Type::Bool))
                {
                    return bad("voice outputs must be f32, one per sum, and rest bool");
                }
                let mine = format!("{}.", voice.owner);
                if voice.states.iter().any(|i| {
                    self.states
                        .get(*i)
                        .is_none_or(|s| s.owner != voice.owner && !s.owner.starts_with(&mine))
                }) || voice.delays.iter().any(|i| {
                    self.delays
                        .get(*i)
                        .is_none_or(|d| d.owner != voice.owner && !d.owner.starts_with(&mine))
                }) {
                    return bad("voice state outside its voice");
                }
            }
            let group = format!("{}.", g.name);
            if g.shared.iter().any(|i| {
                self.params
                    .get(*i)
                    .is_none_or(|s| s.owner != g.name && !s.owner.starts_with(&group))
            }) {
                return bad("shared parameter outside the group");
            }
        }
        Ok(())
    }

    fn remap_voices(&mut self, map: &[usize]) {
        for g in &mut self.voices {
            for s in &mut g.sums {
                *s = map[*s];
            }
            for v in &mut g.voices {
                for o in &mut v.outputs {
                    *o = map[*o];
                }
                v.rest = v.rest.map(|r| map[r]);
                if let Some(completion) = &mut v.completion {
                    completion.remap(map);
                }
            }
        }
    }

    pub fn fold_constants(&mut self) -> Result<usize> {
        self.verify()?;
        let n = self.nodes.len();
        let mut alias: Vec<usize> = (0..n).collect();
        let mut known: Vec<Option<Value>> = vec![None; n];
        let mut changed = 0;
        for i in 0..n {
            let mut op = self.nodes[i].op.clone();
            op.remap(&alias);
            let folded = match &op {
                Op::TableRead { resource, index } => match known[*index] {
                    Some(Value::I32(v)) => Some(Value::F32(f32::from_bits(
                        crate::table_resource::read(&self.tables[*resource as usize].elements, v),
                    ))),
                    _ => None,
                },
                Op::TableReadWrap { resource, index } => match known[*index] {
                    Some(Value::I32(v)) => Some(Value::F32(f32::from_bits(
                        crate::table_resource::read_wrap(&self.tables[*resource as usize].elements, v),
                    ))),
                    _ => None,
                },
                Op::TableLerpWrap { resource, index, fraction } => match (known[*index], known[*fraction]) {
                    (Some(Value::I32(index)), Some(Value::F32(fraction))) => Some(Value::F32(f32::from_bits(
                        crate::table_resource::lerp_wrap(&self.tables[*resource as usize].elements, index, fraction),
                    ))),
                    _ => None,
                },
                Op::TableCycle { resource, phase } => match known[*phase] {
                    Some(Value::F32(phase)) => Some(Value::F32(f32::from_bits(
                        crate::table_resource::cycle(&self.tables[*resource as usize].elements, phase),
                    ))),
                    _ => None,
                },
                Op::Constant(v) => Some(canonical(*v)),
                Op::Unary(o, a) => known[*a].map(|x| fold_unary(o, x)),
                Op::Binary(o, a, b) => match (known[*a], known[*b]) {
                    (Some(x), Some(y)) => Some(fold_binary(o, x, y)),
                    _ => None,
                },
                Op::ToF32(a) => known[*a].map(|x| match x {
                    Value::I32(v) => Value::F32(v as f32),
                    other => other,
                }),
                Op::Select(c, a, b) => {
                    let same_constant = matches!((known[*a], known[*b]), (Some(x), Some(y)) if x.ty() == y.ty() && x.bits() == y.bits());
                    match known[*c] {
                        Some(Value::Bool(true)) => alias[i] = *a,
                        Some(Value::Bool(false)) => alias[i] = *b,
                        _ if a == b || same_constant => alias[i] = *a,
                        _ => (),
                    }
                    None
                }
                _ => None,
            };
            if alias[i] != i {
                known[i] = known[alias[i]];
                changed += 1;
            } else if let Some(v) = folded {
                if !matches!(op, Op::Constant(c) if c.bits() == v.bits()) {
                    changed += 1;
                }
                op = Op::Constant(v);
                known[i] = Some(v);
            }
            self.nodes[i].op = op;
        }
        for output in &mut self.outputs {
            output.node = alias[output.node];
        }
        for w in self.writes.iter_mut().chain(&mut self.delay_writes) {
            w.value = alias[w.value];
        }
        for write in &mut self.scratch_writes { write.remap(&alias); }
        self.remap_voices(&alias);
        if let Some(c) = &mut self.completion {
            c.remap(&alias);
        }
        for i in 0..n {
            let rate = match &self.nodes[i].op {
                Op::Constant(_) => Rate::Constant,
                Op::Input(_) | Op::HostTime(_) | Op::State(_) | Op::Tap(..) | Op::SampleRead { .. } | Op::ScratchRead { .. } => Rate::Sample,
                Op::SampleRate => Rate::Prepare,
                Op::Parameter(_) => Rate::Parameter,
                op => op
                    .deps()
                    .iter()
                    .map(|d| self.nodes[*d].rate)
                    .max()
                    .unwrap_or(Rate::Constant),
            };
            self.nodes[i].rate = rate;
        }
        self.verify()?;
        Ok(changed)
    }

    pub fn eliminate_dead(&mut self) -> Result<usize> {
        self.verify()?;
        let mut live = vec![false; self.nodes.len()];
        for output in &self.outputs {
            live[output.node] = true;
        }
        if let Some(c) = &self.completion {
            for root in c.roots() {
                live[root] = true;
            }
        }
        for w in self.writes.iter().chain(&self.delay_writes) {
            live[w.value] = true;
        }
        for root in self.scratch_writes.iter().flat_map(ScratchWrite::roots) { live[root] = true; }
        for g in &self.voices {
            for s in &g.sums {
                live[*s] = true;
            }
            for v in &g.voices {
                for o in &v.outputs {
                    live[*o] = true;
                }
                if let Some(r) = v.rest {
                    live[r] = true;
                }
                if let Some(completion) = &v.completion {
                    for root in completion.roots() {
                        live[root] = true;
                    }
                }
            }
        }
        for i in (0..self.nodes.len()).rev() {
            if live[i] {
                for d in self.nodes[i].op.deps() {
                    live[d] = true;
                }
            }
        }
        let old = self.nodes.len();
        let mut map = vec![usize::MAX; old];
        let mut next = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if live[i] {
                map[i] = next.len();
                let mut n = n.clone();
                n.op.remap(&map);
                next.push(n);
            }
        }
        for output in &mut self.outputs {
            output.node = map[output.node];
        }
        for w in self.writes.iter_mut().chain(&mut self.delay_writes) {
            w.value = map[w.value];
        }
        for write in &mut self.scratch_writes { write.remap(&map); }
        self.remap_voices(&map);
        if let Some(c) = &mut self.completion {
            c.remap(&map);
        }
        self.nodes = next;
        self.verify()?;
        Ok(old - self.nodes.len())
    }

    pub fn has_input(&self) -> bool {
        !self.inputs.is_empty()
    }

    pub fn mono(&self) -> bool {
        self.inputs.len() <= 1 && self.outputs.len() == 1
    }

    pub fn dump(&self) -> String {
        let channels = if self.mono() {
            format!("input={}", self.has_input())
        } else {
            format!(
                "inputs={} outputs={}",
                self.inputs.len(),
                self.outputs.len()
            )
        };
        let mut s = format!(
            "audio-ir v1 {} {channels} state={}B scratch=0B max_frames=4096\n",
            self.name,
            self.state_bytes()
        );
        if let Some(shape) = self.sample_bank {
            s.push_str(&format!("sample-bank query={:?}\n", shape.query_words()));
            for (index, lane) in self.sample_lanes.iter().enumerate() {
                s.push_str(&format!("sample-lane {index}: {lane:?}\n"));
            }
        }
        if self.host_time.bits() != 0 {
            s.push_str(&format!("host-time v1 mask=0x{:02x}\n", self.host_time.bits()));
        }
        if !self.mono() {
            for (k, name) in self.inputs.iter().enumerate() {
                s.push_str(&format!("input {k}: {name}\n"));
            }
        }
        for (i, slot) in self.states.iter().enumerate() {
            s.push_str(&format!("state {i}: {slot:?}\n"));
        }
        for (i, slot) in self.params.iter().enumerate() {
            s.push_str(&format!("parameter {i}: {slot:?}\n"));
            if let Some(info) = self.param_info.get(&i) {
                s.push_str(&format!("parameter {i} info: {info:?}\n"));
            }
        }
        for (i, delay) in self.delays.iter().enumerate() {
            s.push_str(&format!("delay {i}: {delay:?}\n"));
        }
        for (index, slot) in self.scratch.iter().enumerate() {
            s.push_str(&format!("scratch {index}: {slot:?}\n"));
        }
        for write in &self.scratch_writes {
            s.push_str(&format!("scratch store: {write:?}\n"));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            let op = match n.op {
                Op::Input(0) if self.mono() => "Input".to_string(),
                ref op => format!("{op:?}"),
            };
            s.push_str(&format!(
                "%{i}: {:?} @{:?} = {op} deps={:?} owner={:?} source={}..{}\n",
                n.ty,
                n.rate,
                n.op.deps(),
                n.owner,
                n.span.start,
                n.span.end
            ));
        }
        for w in &self.writes {
            s.push_str(&format!(
                "commit state[{}] <- %{} owner={} source={}\n",
                w.slot, w.value, w.owner, w.span.start
            ));
        }
        for w in &self.delay_writes {
            s.push_str(&format!(
                "commit delay[{}] <- %{} owner={} source={}\n",
                w.slot, w.value, w.owner, w.span.start
            ));
        }
        let nodes = |label: &str, ids: &[usize]| match ids {
            [one] => format!("{label}=%{one}"),
            many => format!(
                "{label}s=[{}]",
                many.iter()
                    .map(|i| format!("%{i}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        for g in &self.voices {
            s.push_str(&format!(
                "voices {}: {} x{} {} shared={:?} notes={:?}\n",
                g.name,
                g.processor,
                g.voices.len(),
                nodes("sum", &g.sums),
                g.shared,
                g.notes
            ));
            for v in &g.voices {
                let rest = v
                    .rest
                    .map_or_else(|| "none".to_string(), |r| format!("%{r}"));
                s.push_str(&format!(
                    "voice {} {} rest={} states={:?} delays={:?}\n",
                    v.owner,
                    nodes("output", &v.outputs),
                    rest,
                    v.states,
                    v.delays
                ));
                if let Some(c) = &v.completion {
                    s.push_str(&format!(
                        "voice_completion {} %{}, %{}, %{} using parameter[{}], parameter[{}] source={}..{}\n",
                        v.owner, c.complete, c.on_token, c.off_token, c.on_parameter, c.off_parameter, c.span.start, c.span.end,
                    ));
                }
            }
        }
        for table in &self.tables {
            s.push_str(&format!(
                "table {} {} count={} sha256={}\n",
                table.id,
                table.name,
                table.elements.len(),
                crate::table_resource::content_sha256(&table.elements)
            ));
        }
        if let Some(c) = &self.completion {
            s.push_str(&format!(
                "completion %{}, %{}, %{} using parameter[{}], parameter[{}] source={}..{}\n",
                c.complete,
                c.on_token,
                c.off_token,
                c.on_parameter,
                c.off_parameter,
                c.span.start,
                c.span.end
            ));
        }
        if self.mono() {
            s.push_str(&format!("output %{}\n", self.outputs[0].node));
        } else {
            for (k, output) in self.outputs.iter().enumerate() {
                s.push_str(&format!("output {k}: {} %{}\n", output.name, output.node));
            }
        }

        s
    }
}

fn canonical(v: Value) -> Value {
    match v {
        Value::F32(x) if x.is_subnormal() => Value::F32(f32::from_bits(x.to_bits() & 0x8000_0000)),
        other => other,
    }
}

pub fn module_f32(op: &str, x: f32, y: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    {
        let mode = crate::backend::FP_ENVIRONMENT;
        let mut saved = 0u32;
        let mut r = x;
        let saved_ptr = std::ptr::addr_of_mut!(saved);
        let mode_ptr = std::ptr::addr_of!(mode);
        unsafe {
            match op {
                "+" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "addss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                "-" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "subss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                "*" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "mulss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                "/" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "divss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                "min" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "minss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                "max" => {
                    std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "maxss {r}, {y}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, y = in(xmm_reg) y, options(nostack))
                }
                _ => unreachable!("not an f32 arithmetic operator: {op}"),
            }
        }
        r
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        compile_error!("compile-time f32 evaluation must reproduce x86 MXCSR 0x9FC0 exactly; audioc builds only for x86_64 (D001, D011)");
        unreachable!("{op} {x} {y}")
    }
}

pub fn module_sqrt(x: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    {
        let mode = crate::backend::FP_ENVIRONMENT;
        let mut saved = 0u32;
        let mut r = x;
        let saved_ptr = std::ptr::addr_of_mut!(saved);
        let mode_ptr = std::ptr::addr_of!(mode);
        unsafe {
            std::arch::asm!("stmxcsr [{s}]", "ldmxcsr [{m}]", "sqrtss {r}, {r}", "ldmxcsr [{s}]", s = in(reg) saved_ptr, m = in(reg) mode_ptr, r = inout(xmm_reg) r, options(nostack))
        }
        r
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        compile_error!("compile-time f32 evaluation must reproduce x86 MXCSR 0x9FC0 exactly; audioc builds only for x86_64 (D001, D011)");
        unreachable!("sqrt {x}")
    }
}

pub fn module_to_i32(x: f32) -> i32 {
    #[cfg(target_arch = "x86_64")]
    {
        let r: i32;
        unsafe {
            std::arch::asm!("cvttss2si {r:e}, {x}", r = out(reg) r, x = in(xmm_reg) x, options(pure, nomem, nostack))
        }
        r
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        compile_error!("compile-time conversion must reproduce x86 cvttss2si exactly; audioc builds only for x86_64 (D001, D011)");
        unreachable!("to_i32 {x}")
    }
}

fn fold_unary(op: &str, x: Value) -> Value {
    match (op, x) {
        ("sqrt", Value::F32(v)) => Value::F32(module_sqrt(v)),
        ("abs", Value::F32(v)) => Value::F32(f32::from_bits(v.to_bits() & 0x7fff_ffff)),
        ("abs", Value::I32(v)) => Value::I32(v.wrapping_abs()),
        ("to_i32", Value::F32(v)) => Value::I32(module_to_i32(v)),
        ("-", Value::F32(v)) => Value::F32(-v),
        ("-", Value::I32(v)) => Value::I32(v.wrapping_neg()),
        ("!", Value::Bool(v)) => Value::Bool(!v),
        ("!", Value::I32(v)) => Value::I32(!v),
        (_, other) => other,
    }
}

fn fold_binary(op: &str, x: Value, y: Value) -> Value {
    match (x, y) {
        (Value::F32(a), Value::F32(b)) => {
            let (a0, b0) = (canonical(Value::F32(a)), canonical(Value::F32(b)));
            let (Value::F32(ca), Value::F32(cb)) = (a0, b0) else {
                unreachable!()
            };
            match op {
                "+" | "-" | "*" | "/" | "min" | "max" => canonical(Value::F32(module_f32(op, a, b))),
                "==" => Value::Bool(ca == cb),
                "!=" => Value::Bool(ca != cb),
                "<" => Value::Bool(ca < cb),
                "<=" => Value::Bool(ca <= cb),
                ">" => Value::Bool(ca > cb),
                ">=" => Value::Bool(ca >= cb),
                _ => unreachable!("operator {op} on f32"),
            }
        }
        (Value::I32(a), Value::I32(b)) => match op {
            "+" => Value::I32(a.wrapping_add(b)),
            "-" => Value::I32(a.wrapping_sub(b)),
            "*" => Value::I32(a.wrapping_mul(b)),
            "min" => Value::I32(a.min(b)),
            "max" => Value::I32(a.max(b)),
            "&" => Value::I32(a & b),
            "|" => Value::I32(a | b),
            "^" => Value::I32(a ^ b),
            "<<" => Value::I32(a.wrapping_shl(b as u32 & 31)),
            ">>" => Value::I32(a.wrapping_shr(b as u32 & 31)),
            ">>>" => Value::I32(((a as u32).wrapping_shr(b as u32 & 31)) as i32),
            "==" => Value::Bool(a == b),
            "!=" => Value::Bool(a != b),
            "<" => Value::Bool(a < b),
            "<=" => Value::Bool(a <= b),
            ">" => Value::Bool(a > b),
            ">=" => Value::Bool(a >= b),
            _ => unreachable!("operator {op} on i32"),
        },
        (Value::Bool(a), Value::Bool(b)) => match op {
            "==" => Value::Bool(a == b),
            "!=" => Value::Bool(a != b),
            "&&" => Value::Bool(a & b),
            "||" => Value::Bool(a | b),
            _ => unreachable!("operator {op} on bool"),
        },
        _ => unreachable!("ill-typed operands for {op}"),
    }
}
