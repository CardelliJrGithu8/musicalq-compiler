use crate::plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, Plan};

pub struct Evaluator {
    state: Vec<f32>,
    parameters: Vec<f32>,
    values: Vec<f32>,
    completion: crate::completion::Report,
    /// Ring delay history and the index of each ring's next write; `types` is filled only when rings exist.
    rings: Vec<Vec<f32>>,
    heads: Vec<usize>,
    types: Vec<crate::plan::ScalarType>,
    /// This tick's input samples of a multichannel Plan, set by `tick_channels`.
    channel_inputs: [f32; crate::plan::MAX_CHANNELS],
}

#[cfg(target_arch = "x86_64")]
pub struct ModeGuard(u32);

#[cfg(target_arch = "x86_64")]
impl ModeGuard {
    pub fn enter() -> Self {
        Self::enter_mode(crate::plan::FP_MODE)
    }

    pub(crate) fn enter_frontend() -> Self {
        // Decimal source conversion uses nearest-even with gradual underflow.
        Self::enter_mode(0x1f80)
    }

    fn enter_mode(mode: u32) -> Self {
        let mut previous = 0u32;
        unsafe {
            std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut previous, options(nostack, preserves_flags));
            std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &mode, options(nostack));
        }
        Self(previous)
    }
}

#[cfg(target_arch = "x86_64")]
impl Drop for ModeGuard {
    fn drop(&mut self) {
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &self.0, options(nostack)); }
    }
}

impl Evaluator {
    pub fn new(plan: &Plan) -> Self {
        Self {
            state: plan.state_initial.iter().map(|v| f32::from_bits(*v)).collect(),
            parameters: plan.parameter_initial.iter().map(|v| f32::from_bits(*v)).collect(),
            values: vec![0.0; plan.values.len()],
            completion: crate::completion::Report::default(),
            rings: plan.delays.iter().map(|delay| vec![0.0; delay.capacity as usize]).collect(),
            heads: vec![0; plan.delays.len()],
            types: if plan.delays.is_empty() { Vec::new() } else { plan.value_types().unwrap_or_default() },
            channel_inputs: [0.0; crate::plan::MAX_CHANNELS],
        }
    }

    pub fn completion(&self) -> crate::completion::Report { self.completion }
    pub fn state(&self) -> &[f32] { &self.state }
    pub fn rings(&self) -> Vec<u32> {
        self.rings.iter().zip(&self.heads).flat_map(|(ring, head)| std::iter::once(*head as u32).chain(ring.iter().map(|word| word.to_bits()))).collect()
    }
    pub fn parameters_mut(&mut self) -> &mut [f32] { &mut self.parameters }

    /// One tick of a multichannel Plan (CL10): `inputs` holds this frame's sample of each input channel and
    /// `outputs` receives each output channel's, in the Plan's channel order. Both lengths must equal the Plan's.
    pub fn tick_channels(&mut self, plan: &Plan, inputs: &[f32], sample_rate: f32, outputs: &mut [f32]) {
        let channels = plan.channels.as_ref().expect("tick_channels needs a multichannel Plan");
        assert_eq!((inputs.len(), outputs.len()), (channels.inputs as usize, channels.outputs.len()));
        self.channel_inputs[..inputs.len()].copy_from_slice(inputs);
        // Every output is read after the tick's values and before its commits change anything they read: `tick`
        // leaves `values` as computed, and a value never reads state after it is computed.
        self.tick(plan, 0.0, sample_rate);
        for (output, value) in outputs.iter_mut().zip(&channels.outputs) { *output = self.values[*value]; }
    }

    pub fn tick(&mut self, plan: &Plan, input: f32, sample_rate: f32) -> f32 {
        let _mode = ModeGuard::enter();
        for (i, v) in plan.values.iter().enumerate() {
            self.values[i] = match v.instruction {
                Instruction::Constant(bits) => f32::from_bits(bits),
                Instruction::Input => input,
                Instruction::SampleRate => sample_rate,
                Instruction::Parameter(s) => self.parameters[s],
                Instruction::State(s) => self.state[s],
                Instruction::Neg(a) => f32::from_bits(self.values[a].to_bits() ^ 0x8000_0000),
                Instruction::Binary(op, a, b) => arithmetic(op, self.values[a], self.values[b]),
                Instruction::BoolConstant(v) => f32::from_bits(u32::from(v)),
                Instruction::IntConstant(v) => f32::from_bits(v as u32),
                Instruction::IntNeg(a) => f32::from_bits((self.values[a].to_bits() as i32).wrapping_neg() as u32),
                Instruction::IntBinary(op, a, b) => {
                    let a = self.values[a].to_bits() as i32; let b = self.values[b].to_bits() as i32;
                    f32::from_bits(match op { IntegerArithmetic::Add => a.wrapping_add(b),
                        IntegerArithmetic::Sub => a.wrapping_sub(b), IntegerArithmetic::Mul => a.wrapping_mul(b) } as u32)
                }
                Instruction::IntCompare(op, a, b) => {
                    let a = self.values[a].to_bits() as i32; let b = self.values[b].to_bits() as i32;
                    f32::from_bits(u32::from(match op { Comparison::Eq => a == b, Comparison::Ne => a != b,
                        Comparison::Lt => a < b, Comparison::Le => a <= b, Comparison::Gt => a > b, Comparison::Ge => a >= b }))
                }
                Instruction::ToF32(a) => integer_to_float(self.values[a].to_bits() as i32),
                Instruction::TableRead { resource, index } => {
                    let table = &plan.tables[resource as usize];
                    let index = self.values[index].to_bits() as i32;
                    let bounded = index.clamp(0, (table.len() - 1) as i32);
                    f32::from_bits(table[bounded as usize])
                }
                // CL16: the periodic table operations are the language's own functions, word for word.
                Instruction::TableReadWrap { resource, index } => f32::from_bits(musicalqlang::table_resource::read_wrap(
                    &plan.tables[resource as usize], self.values[index].to_bits() as i32)),
                Instruction::TableLerpWrap { resource, index, fraction } => f32::from_bits(musicalqlang::table_resource::lerp_wrap(
                    &plan.tables[resource as usize], self.values[index].to_bits() as i32, self.values[fraction])),
                Instruction::TableCycle { resource, phase } => f32::from_bits(musicalqlang::table_resource::cycle(
                    &plan.tables[resource as usize], self.values[phase])),
                Instruction::InputChannel(channel) => self.channel_inputs[channel as usize],
                // CL18: the operators of the language's D029 to D035. The f32 forms are the language's own module
                // functions (one SSE instruction each under MXCSR 0x9FC0); the i32 forms are the arithmetic its
                // `fold_node` uses, which `tests/cl18_operators.rs` checks against `fold_node` itself.
                Instruction::Unary(op, a) => {
                    let (word, float) = (self.values[a].to_bits(), self.values[a]);
                    f32::from_bits(match op {
                        crate::plan::UnaryOp::Sqrt => musicalqlang::ir::module_sqrt(float).to_bits(),
                        crate::plan::UnaryOp::Abs => word & 0x7fff_ffff,
                        crate::plan::UnaryOp::IntAbs => (word as i32).wrapping_abs() as u32,
                        crate::plan::UnaryOp::ToI32 => musicalqlang::ir::module_to_i32(float) as u32,
                        crate::plan::UnaryOp::IntNot => !word,
                    })
                }
                Instruction::Pair(op, a, b) => {
                    use crate::plan::PairOp;
                    let (x, y) = (self.values[a].to_bits() as i32, self.values[b].to_bits() as i32);
                    f32::from_bits(match op {
                        PairOp::Min => musicalqlang::ir::module_f32("min", self.values[a], self.values[b]).to_bits(),
                        PairOp::Max => musicalqlang::ir::module_f32("max", self.values[a], self.values[b]).to_bits(),
                        PairOp::IntMin => x.min(y) as u32,
                        PairOp::IntMax => x.max(y) as u32,
                        PairOp::And => (x & y) as u32,
                        PairOp::Or => (x | y) as u32,
                        PairOp::Xor => (x ^ y) as u32,
                        PairOp::Shl => x.wrapping_shl(y as u32 & 31) as u32,
                        PairOp::Sar => x.wrapping_shr(y as u32 & 31) as u32,
                        PairOp::Shr => (x as u32).wrapping_shr(y as u32 & 31),
                    })
                }
                Instruction::Tap { delay, distance } => {
                    // The language's own clamp and rounding decide the distance; the ring is read as it stood
                    // before this tick, because its write happens after every value below.
                    let ring = &self.rings[delay as usize];
                    let raw = self.values[distance];
                    let value = if self.types[distance] == crate::plan::ScalarType::I32 {
                        musicalqlang::ir::Value::I32(raw.to_bits() as i32)
                    } else { musicalqlang::ir::Value::F32(raw) };
                    let back = musicalqlang::ir::tap_delay(value, ring.len() as u32) as usize;
                    ring[(self.heads[delay as usize] + ring.len() - back) % ring.len()]
                }
                Instruction::Compare(op, a, b) => f32::from_bits(u32::from(compare(op, self.values[a], self.values[b]))),
                Instruction::Not(a) => f32::from_bits(self.values[a].to_bits() ^ 1),
                Instruction::Boolean(op, a, b) => {
                    let a = self.values[a].to_bits(); let b = self.values[b].to_bits();
                    f32::from_bits(match op { BooleanOp::And => a & b, BooleanOp::Or => a | b,
                        BooleanOp::Eq => (a ^ b) ^ 1, BooleanOp::Ne => a ^ b })
                }
                Instruction::Select(c, a, b) => self.values[if self.values[c].to_bits() != 0 { a } else { b }],
            };
        }
        let output = self.values[plan.output];
        if let Some(c) = plan.completion {
            self.completion = crate::completion::Report { flags: 1 | (self.values[c.complete].to_bits() << 1),
                on_token_bits:self.values[c.on_token].to_bits(),off_token_bits:self.values[c.off_token].to_bits(),reserved:0 };
        }
        for (slot, value) in &plan.writes { self.state[*slot] = self.values[*value]; }
        for (delay, line) in plan.delays.iter().enumerate() {
            if let Some(value) = line.write {
                let head = self.heads[delay];
                self.rings[delay][head] = self.values[value];
                self.heads[delay] = (head + 1) % self.rings[delay].len();
            }
        }
        output
    }
}

#[cfg(target_arch = "x86_64")]
fn integer_to_float(value: i32) -> f32 {
    let result;
    unsafe { std::arch::asm!("cvtsi2ss {result}, {value:e}", result=out(xmm_reg) result, value=in(reg) value, options(nostack)); }
    result
}

#[cfg(target_arch = "x86_64")]
fn compare(op: Comparison, mut a: f32, mut b: f32) -> bool {
    if matches!(op, Comparison::Gt | Comparison::Ge) { std::mem::swap(&mut a, &mut b); }
    unsafe {
        match op {
            Comparison::Eq => std::arch::asm!("cmpss {a}, {b}, 0", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Comparison::Ne => std::arch::asm!("cmpss {a}, {b}, 4", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Comparison::Lt | Comparison::Gt => std::arch::asm!("cmpss {a}, {b}, 1", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Comparison::Le | Comparison::Ge => std::arch::asm!("cmpss {a}, {b}, 2", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
        }
    }
    a.to_bits() != 0
}

#[cfg(target_arch = "x86_64")]
fn arithmetic(op: Arithmetic, mut a: f32, b: f32) -> f32 {
    unsafe {
        match op {
            Arithmetic::Add => std::arch::asm!("addss {a}, {b}", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Arithmetic::Sub => std::arch::asm!("subss {a}, {b}", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Arithmetic::Mul => std::arch::asm!("mulss {a}, {b}", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
            Arithmetic::Div => std::arch::asm!("divss {a}, {b}", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)),
        }
    }
    a
}

pub fn equivalent(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}
