use crate::{plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, PairOp, Plan, ScalarType, UnaryOp, FP_MODE}, Result};

pub const MAX_FRAMES: usize = 4096;
pub const MAX_EVENTS: usize = 1024;
pub const HEADER_BYTES: usize = 64;
pub const ABI_MAJOR: u32 = 1;
pub const ABI_MINOR: u32 = 0;
pub const MAGIC: u32 = 0x3143514d;
pub(crate) const PLANAR_EXPORTS: [&str; 2] = ["mq_process_channels_v1", "mq_query_v1"];

#[repr(C)]
pub struct BlockV1 {
    pub input: *const f32,
    pub output: *mut f32,
    pub frames: u32,
    pub sample_rate: f32,
}

fn word(bytes: &mut Vec<u8>, value: u32) { bytes.extend_from_slice(&value.to_le_bytes()); }

pub fn identity(plan: &Plan) -> Result<Vec<u8>> {
    plan.verify()?;
    let version = identity_version(plan);
    let mut out = Vec::new();
    for value in [version, u32::from(plan.has_input), plan.values.len() as u32, plan.state_initial.len() as u32,
        plan.parameter_initial.len() as u32, plan.writes.len() as u32, plan.output as u32] { word(&mut out, value); }
    for value in &plan.values {
        let (tag, a, b, c) = match value.instruction {
            Instruction::Constant(bits) => (0, bits, 0, 0),
            Instruction::Input => (1, 0, 0, 0),
            Instruction::SampleRate => (2, 0, 0, 0),
            Instruction::Parameter(slot) => (3, slot as u32, 0, 0),
            Instruction::State(slot) => (4, slot as u32, 0, 0),
            Instruction::Neg(value) => (5, value as u32, 0, 0),
            Instruction::Binary(op, a, b) => (match op { Arithmetic::Add => 6, Arithmetic::Sub => 7,
                Arithmetic::Mul => 8, Arithmetic::Div => 9 }, a as u32, b as u32, 0),
            Instruction::BoolConstant(value) => (10, u32::from(value), 0, 0),
            Instruction::Compare(op, a, b) => (match op { Comparison::Eq => 11, Comparison::Ne => 12,
                Comparison::Lt => 13, Comparison::Le => 14, Comparison::Gt => 15, Comparison::Ge => 16 }, a as u32, b as u32, 0),
            Instruction::Not(a) => (17, a as u32, 0, 0),
            Instruction::Boolean(op, a, b) => (match op { BooleanOp::And => 18, BooleanOp::Or => 19,
                BooleanOp::Eq => 20, BooleanOp::Ne => 21 }, a as u32, b as u32, 0),
            Instruction::Select(c, a, b) => (22, c as u32, a as u32, b as u32),
            Instruction::IntConstant(value) => (23, value as u32, 0, 0),
            Instruction::IntNeg(a) => (24, a as u32, 0, 0),
            Instruction::IntBinary(op, a, b) => (match op { IntegerArithmetic::Add => 25, IntegerArithmetic::Sub => 26,
                IntegerArithmetic::Mul => 27 }, a as u32, b as u32, 0),
            Instruction::IntCompare(op, a, b) => (match op { Comparison::Eq => 28, Comparison::Ne => 29,
                Comparison::Lt => 30, Comparison::Le => 31, Comparison::Gt => 32, Comparison::Ge => 33 }, a as u32, b as u32, 0),
            Instruction::ToF32(a) => (34, a as u32, 0, 0),
            Instruction::TableRead { resource, index } => (35, resource, index as u32, 0),
            Instruction::Tap { delay, distance } => (36, delay, distance as u32, 0),
            Instruction::InputChannel(channel) => (37, channel, 0, 0),
            // CL16: the periodic table operations, in identity version 8 only.
            Instruction::TableReadWrap { resource, index } => (38, resource, index as u32, 0),
            Instruction::TableLerpWrap { resource, index, fraction } => (39, resource, index as u32, fraction as u32),
            Instruction::TableCycle { resource, phase } => (40, resource, phase as u32, 0),
            // CL18: the operators of the language's D029 to D035, in identity version 9 only.
            Instruction::Unary(op, a) => (match op { UnaryOp::Sqrt => 41, UnaryOp::Abs => 42, UnaryOp::IntAbs => 43,
                UnaryOp::ToI32 => 44, UnaryOp::IntNot => 45 }, a as u32, 0, 0),
            Instruction::Pair(op, a, b) => (match op { PairOp::Min => 46, PairOp::Max => 47, PairOp::IntMin => 48,
                PairOp::IntMax => 49, PairOp::And => 50, PairOp::Or => 51, PairOp::Xor => 52, PairOp::Shl => 53,
                PairOp::Sar => 54, PairOp::Shr => 55 }, a as u32, b as u32, 0),
        };
        for value in [tag, a, b] { word(&mut out, value); }
        if version >= 2 { word(&mut out, c); }
    }
    if matches!(version, 3..=10) { for kind in plan.persistent_types()? { word(&mut out, match kind { ScalarType::F32 => 0, ScalarType::I32 => 1, ScalarType::Bool => 2 }); } }
    for value in plan.state_initial.iter().chain(&plan.parameter_initial) { word(&mut out, *value); }
    for (slot, value) in &plan.writes { word(&mut out, *slot as u32); word(&mut out, *value as u32); }
    // CL16: version 8 says first whether the channel section follows, then has version 7's sections.
    if matches!(version, 8..=10) { word(&mut out, u32::from(plan.channels.is_some())); }
    if version == 7 || (matches!(version, 8..=10) && plan.channels.is_some()) {
        // CL10 channels: the input count, the output count, then each output's value. Version 7 is version 6 (ring
        // delays, possibly none) with this section first.
        let channels = plan.channels.as_ref().ok_or("module identity versions 7 and 8 write channels only when the Plan has them")?;
        word(&mut out, channels.inputs);
        word(&mut out, channels.outputs.len() as u32);
        for value in &channels.outputs { word(&mut out, *value as u32); }
    }
    if matches!(version, 6..=10) {
        // Ring delays: the count, then each capacity and written value (all ones when the ring is never written).
        word(&mut out, plan.delays.len() as u32);
        for delay in &plan.delays {
            word(&mut out, delay.capacity);
            word(&mut out, delay.write.map_or(u32::MAX, |value| value as u32));
        }
    }
    if matches!(version, 4..=10) {
        word(&mut out, plan.tables.len() as u32);
        for table in &plan.tables {
            word(&mut out, table.len() as u32);
            for element in table { word(&mut out, *element); }
        }
    }
    if let Some(c) = plan.completion {
        for value in [1,c.complete as u32,c.on_token as u32,c.off_token as u32,c.on_parameter as u32,c.off_parameter as u32] { word(&mut out,value); }
    }
    Ok(out)
}

pub fn identity_version(plan: &Plan) -> u32 {
    // Version 6 is version 4 plus ring delays.
    // Version 7 is version 6 plus channels (CL10) without completion.
    // Version 8 (CL16) is a Plan with a periodic table operation: version 7's sections after one word that says
    // whether it has channels. Every Plan without such an operation keeps the version it had.
    // Version 9 (CL18) is a Plan with an operator of the language's D029 to D035 (`Instruction::Unary`, `Pair`):
    // version 8's sections, whether or not it has a periodic table operation. Every other Plan keeps its version.
    // Version 10 includes the channel flag, rings and an explicit completion tail.
    if plan.completion.is_some() && (plan.channels.is_some() || !plan.delays.is_empty()) { return 10; }
    if plan.values.iter().any(|v| v.instruction.newer_operator()) { return 9; }
    if plan.values.iter().any(|v| v.instruction.periodic_table()) { return 8; }
    if plan.channels.is_some() { return 7; }
    if !plan.delays.is_empty() { return 6; }
    if plan.completion.is_some() { return 5; }
    if !plan.tables.is_empty() { return 4; }
    if plan.state_types.iter().any(|ty| *ty != ScalarType::F32) || plan.values.iter().any(|v| matches!(v.instruction,
        Instruction::IntConstant(_) | Instruction::IntNeg(_) | Instruction::IntBinary(..) | Instruction::IntCompare(..) | Instruction::ToF32(_))) { return 3; }
    if plan.values.iter().any(|v| matches!(v.instruction, Instruction::BoolConstant(_) | Instruction::Compare(..)
        | Instruction::Not(_) | Instruction::Boolean(..) | Instruction::Select(..))) { 2 } else { 1 }
}

pub fn descriptor(plan: &Plan) -> Result<Vec<u8>> {
    let identity = identity(plan)?;
    let size = u32::try_from(HEADER_BYTES + identity.len()).map_err(|_| "module descriptor too large")?;
    let mut out = Vec::with_capacity(size as usize);
    for value in [MAGIC, size, ABI_MAJOR, ABI_MINOR, plan.context_words() as u32, plan.state_initial.len() as u32,
        plan.parameter_initial.len() as u32, MAX_FRAMES as u32, MAX_EVENTS as u32, FP_MODE, u32::from(plan.has_input),
        1, 1, identity.len() as u32, 0, 0] { word(&mut out, value); }
    out.extend_from_slice(&identity);
    Ok(out)
}

fn skip_words(bytes: &mut &[u8], words: usize) -> Option<()> {
    *bytes = bytes.get(words.checked_mul(4)?..)?;
    Some(())
}

fn take_word(bytes: &mut &[u8]) -> Option<usize> {
    let word = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    *bytes = &bytes[4..];
    Some(word)
}

fn extended_completion_tail(descriptor: &[u8]) -> Option<bool> {
    let (header, mut identity) = descriptor.split_at_checked(HEADER_BYTES)?;
    let size = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
    let identity_size = u32::from_le_bytes(header[52..56].try_into().ok()?) as usize;
    if size != descriptor.len() || identity_size != identity.len() {
        return None;
    }

    skip_words(&mut identity, 2)?; // version and input flag
    let values = take_word(&mut identity)?;
    let states = take_word(&mut identity)?;
    let parameters = take_word(&mut identity)?;
    let writes = take_word(&mut identity)?;
    skip_words(&mut identity, 1)?; // output value
    skip_words(&mut identity, values.checked_mul(4)?)?;
    skip_words(&mut identity, states.checked_mul(2)?)?; // types and initial words
    skip_words(&mut identity, parameters)?;
    skip_words(&mut identity, writes.checked_mul(2)?)?;

    match take_word(&mut identity)? {
        0 => {}
        1 => {
            skip_words(&mut identity, 1)?; // input channel count
            let outputs = take_word(&mut identity)?;
            skip_words(&mut identity, outputs)?;
        }
        _ => return None,
    }
    let delays = take_word(&mut identity)?;
    skip_words(&mut identity, delays.checked_mul(2)?)?;
    let tables = take_word(&mut identity)?;
    for _ in 0..tables {
        let words = take_word(&mut identity)?;
        skip_words(&mut identity, words)?;
    }
    if identity.is_empty() {
        Some(false)
    } else if identity.len() == 6 * 4 && take_word(&mut identity)? == 1 {
        Some(true)
    } else {
        None
    }
}

fn require_old_query(bytes: &[u8]) -> Result<()> {
    if bytes.len() < HEADER_BYTES + 4 || bytes[..4] != MAGIC.to_le_bytes() {
        return Ok(());
    }
    let mut identity_prefix = &bytes[HEADER_BYTES..];
    let completion = match take_word(&mut identity_prefix) {
        Some(5 | 10) => true,
        Some(8 | 9) => extended_completion_tail(bytes).ok_or("invalid extended module descriptor extent")?,
        _ => false,
    };
    if completion {
        return Err(crate::completion::EMISSION_UNSUPPORTED.into());
    }
    Ok(())
}

pub fn llvm_query(bytes: &[u8]) -> Result<String> {
    require_old_query(bytes)?;
    use std::fmt::Write;
    let mut literal = String::new();
    for byte in bytes { write!(literal, "\\{byte:02X}").unwrap(); }
    Ok(format!("\n@mq_descriptor_v1 = private constant [{} x i8] c\"{literal}\", align 8\ndefine ptr @mq_query_v1() nounwind {{\nentry:\n  ret ptr @mq_descriptor_v1\n}}\n", bytes.len()))
}

pub fn append_native_query(code: &mut Vec<u8>, bytes: &[u8]) -> Result<u32> {
    require_old_query(bytes)?;
    while code.len() % 16 != 0 { code.push(0x90); }
    let offset = u32::try_from(code.len()).map_err(|_| "module code exceeds COFF bounds")?;
    code.extend_from_slice(&[0x48, 0x8d, 0x05, 1, 0, 0, 0, 0xc3]);
    code.extend_from_slice(bytes);
    Ok(offset)
}
