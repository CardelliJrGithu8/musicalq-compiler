use crate::plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, PairOp, Plan, ScalarType, UnaryOp, FP_MODE};
use crate::Result;
use std::fmt::Write;

#[path = "native_alloc.rs"]
mod allocated;
pub use allocated::{allocation_report, encode_allocated, encode_allocated_tables, encode_block_allocated, AllocationReport};
pub(crate) use allocated::encode_allocated_entries;

#[path = "native_tables.rs"]
mod tables;
pub use tables::{coff_with_tables, TableEncoding, TableRelocation};

#[path = "native_ring.rs"]
mod rings;

/// CL18 diagnostic for Native routes that still use only the original operators.
pub(crate) const NEWER_OPERATOR_EMISSION_UNSUPPORTED: &str = "the operators sqrt, abs, min, max, to_i32 and the i32 bit operators are emitted only by the llvm and llvm-lanes backends; no fallback";

/// Admission for Native routes that require the original operator set.
pub(crate) fn require_original_operators(plan: &Plan) -> Result<()> {
    if plan.values.iter().any(|v| v.instruction.newer_operator()) { return Err(NEWER_OPERATOR_EMISSION_UNSUPPORTED.into()); }
    Ok(())
}

/// The table-free scratch body uses R8 for the integer sign mask, signed
/// selection operands, and the context save across the CL-based shifts.
pub(crate) fn scalar_body_clobbers_r8(plan: &Plan) -> bool {
    plan.values.iter().any(|value| matches!(value.instruction,
        Instruction::Unary(UnaryOp::IntAbs, _)
        | Instruction::Pair(PairOp::IntMin | PairOp::IntMax | PairOp::Shl | PairOp::Sar | PairOp::Shr, _, _)))
}

/// The public mono Legacy table route requires a context without rings.
pub(crate) fn require_mono_table_plan(plan: &Plan) -> Result<()> {
    if !plan.delays.is_empty() { return Err(RING_EMISSION_UNSUPPORTED.into()); }
    if plan.channels.is_some() { return Err(CHANNEL_EMISSION_UNSUPPORTED.into()); }
    Ok(())
}

/// The explicit internal scratch table route can also own ring storage.
pub(crate) fn require_scratch_table_plan(plan: &Plan) -> Result<()> {
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.tables.is_empty() { return Err("native table encoding requires declared resources".into()); }
    if plan.channels.is_some() { return Err(CHANNEL_EMISSION_UNSUPPORTED.into()); }
    Ok(())
}

pub(crate) fn require_stereo_table_plan(plan: &Plan) -> Result<()> {
    plan.verify()?;
    crate::completion::require_none(plan)?;
    let shape_error = "the Native planar table frame requires a planar Program with immutable tables";
    let channels = plan.channels.as_ref().ok_or(shape_error)?;
    if plan.tables.is_empty() { return Err(shape_error.into()); }
    if (plan.ring_start_word() + (channels.inputs as usize).max(channels.outputs.len())) * 4 >= 4096 {
        return Err("the Native stereo table frame scratch extent must be below 4096 bytes".into());
    }
    Ok(())
}

pub(crate) const TABLE_EMISSION_UNSUPPORTED: &str = "table-bearing machine emission is unsupported in C028; immutable storage and address qualification are pending; no fallback";

/// Resource admission/reference evaluation is separate from machine emission.
/// Check the complete vector, including unused or folded table declarations.
pub(crate) fn require_table_free(plan: &Plan) -> Result<()> {
    require_table_free_allowing_rings(plan)?;
    if !plan.delays.is_empty() { return Err(RING_EMISSION_UNSUPPORTED.into()); }
    if plan.channels.is_some() { return Err(CHANNEL_EMISSION_UNSUPPORTED.into()); }
    Ok(())
}

pub(crate) fn require_allocated_mono_plan(plan: &Plan) -> Result<()> {
    if plan.channels.is_some() { return require_table_free(plan); }
    require_table_free_allowing_rings(plan)
}

/// CL10: a multichannel Plan is built by the LLVM block kernel only. CL11: that kernel is also the body of the
/// public SSA wrapper, so the public ABI is named here beside the internal one.
// CL13: the llvm-lanes backend takes channels too.
pub(crate) const CHANNEL_EMISSION_UNSUPPORTED: &str = "multichannel emission is implemented only by the llvm and llvm-lanes backends (--abi internal, or --abi public with --public-storage ssa); no fallback";

/// CL13: what the llvm-lanes kernel takes: no completion observation and no tables. Ring delays and channels are
/// planned by `lanes::plan`.
pub(crate) fn require_lanes(plan: &Plan) -> Result<()> { require_table_free_allowing_rings(plan) }

/// CL11: admission for the public multichannel wrapper: a channel Plan without completion or tables. CL12: its
/// delays may be rings, which the wrapper keeps in the public state.
pub(crate) fn require_public_channels(plan: &Plan) -> Result<()> { require_public_channels_with(plan, false) }

/// CL19: `require_public_channels`, with tables admitted when the caller is a table factory.
pub(crate) fn require_public_channels_with(plan: &Plan, tables: bool) -> Result<()> {
    if tables { crate::completion::require_none(plan)?; } else { require_table_free_allowing_rings(plan)?; }
    if plan.channels.is_none() { return Err("public channel emission was asked for a one-channel Plan".into()); }
    Ok(())
}

// CL12 reworded this: a public multichannel module also keeps ring delays, in its own state. CL14: so does a
// one-channel module.
pub(crate) const RING_EMISSION_UNSUPPORTED: &str = "ring delay emission is implemented only by the llvm and llvm-lanes backends (--abi internal, or --abi public with --public-storage ssa); no fallback";

/// CL14: admission for the body of a one-channel public module: no completion, no tables, no channels, and ring
/// delays only on the SSA route, where the wrapper keeps them in the public state.
pub(crate) fn require_public_mono(plan: &Plan, ssa: bool) -> Result<()> { require_public_mono_with(plan, ssa, false) }

/// CL19: `require_public_mono`, with tables admitted on the SSA route when the caller is a table factory.
pub(crate) fn require_public_mono_with(plan: &Plan, ssa: bool, tables: bool) -> Result<()> {
    if tables && ssa && plan.channels.is_none() { return crate::completion::require_none(plan); }
    if ssa && plan.channels.is_none() { require_table_free_allowing_rings(plan) } else { require_table_free(plan) }
}

/// The historical `require_table_free`, for the one emitter that implements ring delays.
pub(crate) fn require_table_free_allowing_rings(plan: &Plan) -> Result<()> {
    crate::completion::require_none(plan)?;
    if !plan.tables.is_empty() { return Err(TABLE_EMISSION_UNSUPPORTED.into()); }
    Ok(())
}

pub struct Encoding {
    pub bytes: Vec<u8>,
    pub assembly: String,
}

impl Encoding {
    pub(crate) fn instruction(&mut self, bytes: &[u8], text: &str) {
        self.bytes.extend_from_slice(bytes);
        writeln!(self.assembly, "  {text}").unwrap();
    }

    fn memory(&mut self, prefix: &[u8], opcode: u8, reg: u8, base: u8, offset: u32, text: String) {
        let mut bytes = prefix.to_vec();
        if base >= 8 { bytes.push(0x41); }
        bytes.extend_from_slice(&[0x0f, opcode, 0x80 | (reg << 3) | (base & 7)]);
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &text);
    }

    fn load(&mut self, reg: u8, base: u8, offset: u32) {
        let name = register_name(base);
        self.memory(&[0xf3], 0x10, reg, base, offset,
            format!("movss xmm{reg}, dword ptr [{name} + {offset}]"));
    }

    fn store(&mut self, reg: u8, offset: u32) {
        self.store_to(reg, 1, offset);
    }

    fn store_to(&mut self, reg: u8, base: u8, offset: u32) {
        let name = register_name(base);
        self.memory(&[0xf3], 0x11, reg, base, offset,
            format!("movss dword ptr [{name} + {offset}], xmm{reg}"));
    }

    fn integer_load(&mut self, reg: u8, base: u8, offset: u32, wide: bool) {
        let mut bytes = vec![0x40 | (u8::from(wide) << 3) | ((reg >> 3) << 2) | (base >> 3), 0x8b,
            0x80 | ((reg & 7) << 3) | (base & 7)];
        if base & 7 == 4 { bytes.push(0x24); }
        bytes.extend_from_slice(&offset.to_le_bytes());
        let destination = if wide { register_name(reg).to_owned() } else { format!("r{reg}d") };
        let size = if wide { "qword" } else { "dword" };
        self.instruction(&bytes, &format!("mov {destination}, {size} ptr [{} + {offset}]", register_name(base)));
    }

    fn planar_index(&mut self) {
        self.instruction(&[0x44, 0x89, 0xc8], "mov eax, r9d");
    }

    fn planar_sample(&mut self, reg: u8, pointer: u32, store: bool) {
        self.integer_load(8, 4, pointer * 8, true);
        let (opcode, operands) = if store {
            (0x11, format!("dword ptr [r8 + rax*4], xmm{reg}"))
        } else {
            (0x10, format!("xmm{reg}, dword ptr [r8 + rax*4]"))
        };
        self.instruction(&[0xf3, 0x41, 0x0f, opcode, 0x04 | (reg << 3), 0x80], &format!("movss {operands}"));
    }

    fn branch(&mut self, equal: bool, label: &str) -> usize {
        self.relative_branch(&[0x0f, if equal { 0x84 } else { 0x85 }], if equal { "je" } else { "jne" }, label)
    }

    fn relative_branch(&mut self, opcode: &[u8], mnemonic: &str, label: &str) -> usize {
        let fixup = self.bytes.len() + opcode.len();
        let mut bytes = opcode.to_vec();
        bytes.extend_from_slice(&[0; 4]);
        self.instruction(&bytes, &format!("{{disp32}} {mnemonic} {label}"));
        fixup
    }

    fn resolve_branch(&mut self, fixup: usize, target: usize) -> Result<()> {
        let end = fixup.checked_add(4).ok_or("native branch fixup overflow")?;
        if end > self.bytes.len() || target > self.bytes.len() {
            return Err("native branch fixup outside code".into());
        }
        let displacement = i32::try_from(target as i64 - end as i64)
            .map_err(|_| "native branch exceeds rel32 bounds")?;
        self.bytes[fixup..end].copy_from_slice(&displacement.to_le_bytes());
        Ok(())
    }

    fn immediate(&mut self, bits: u32, offset: u32) {
        let mut bytes = vec![0xc7, 0x81];
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&bits.to_le_bytes());
        self.instruction(&bytes, &format!("mov dword ptr [rcx + {offset}], {bits}"));
    }

    fn mxcsr(&mut self, load: bool, offset: u32) {
        let mut bytes = vec![0x0f, 0xae, if load { 0x91 } else { 0x99 }];
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &format!("{} dword ptr [rcx + {offset}]", if load { "ldmxcsr" } else { "stmxcsr" }));
    }

    fn eax_load(&mut self, offset: u32) {
        let mut bytes = vec![0x8b, 0x81];
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &format!("mov eax, dword ptr [rcx + {offset}]"));
    }

    fn eax_store(&mut self, offset: u32) {
        let mut bytes = vec![0x89, 0x81];
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &format!("mov dword ptr [rcx + {offset}], eax"));
    }

    fn eax_memory(&mut self, opcode: u8, offset: u32, name: &str) {
        let mut bytes = vec![opcode, 0x81];
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &format!("{name} eax, dword ptr [rcx + {offset}]"));
    }

    fn eax_integer_memory(&mut self, operation: IntegerArithmetic, offset: u32) {
        let (mut bytes, name) = match operation {
            IntegerArithmetic::Add => (vec![0x03, 0x81], "add"),
            IntegerArithmetic::Sub => (vec![0x2b, 0x81], "sub"),
            IntegerArithmetic::Mul => (vec![0x0f, 0xaf, 0x81], "imul"),
        };
        bytes.extend_from_slice(&offset.to_le_bytes());
        self.instruction(&bytes, &format!("{name} eax, dword ptr [rcx + {offset}]"));
    }
}

fn comparison_operands(comparison: Comparison, a: usize, b: usize) -> (usize, usize, u8) {
    match comparison {
        Comparison::Eq => (a, b, 0), Comparison::Ne => (a, b, 4),
        Comparison::Lt => (a, b, 1), Comparison::Le => (a, b, 2),
        Comparison::Gt => (b, a, 1), Comparison::Ge => (b, a, 2),
    }
}

fn scalar_compare(e: &mut Encoding, destination: u8, source: u8, predicate: u8) {
    e.instruction(&[0xf3, 0x0f, 0xc2, 0xc0 | (destination << 3) | source, predicate],
        &format!("cmpss xmm{destination}, xmm{source}, {predicate}"));
}

fn signed_comparison_result(e: &mut Encoding, comparison: Comparison) {
    let (opcode, name) = match comparison {
        Comparison::Eq => (0x94, "sete"), Comparison::Ne => (0x95, "setne"),
        Comparison::Lt => (0x9c, "setl"), Comparison::Le => (0x9e, "setle"),
        Comparison::Gt => (0x9f, "setg"), Comparison::Ge => (0x9d, "setge"),
    };
    e.instruction(&[0x0f, opcode, 0xc0], &format!("{name} al"));
    e.instruction(&[0x0f, 0xb6, 0xc0], "movzx eax, al");
}

fn signed_to_f32(e: &mut Encoding, destination: u8) {
    e.instruction(&[0xf3, 0x0f, 0x2a, 0xc0 | (destination << 3)],
        &format!("cvtsi2ss xmm{destination}, eax"));
}

fn register_name(register: u8) -> &'static str {
    match register {
        1 => "rcx", 2 => "rdx", 4 => "rsp", 8 => "r8", 9 => "r9", 10 => "r10", 11 => "r11",
        _ => unreachable!("unsupported native memory register"),
    }
}

pub fn encode(plan: &Plan) -> Result<Encoding> {
    require_table_free(plan)?;
    plan.verify()?;
    encode_tick_with(plan, |e| emit_tick_body(plan, e))
}

fn encode_tick_with(plan: &Plan, body: impl FnOnce(&mut Encoding) -> Result<()>) -> Result<Encoding> {
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_tick_v1\nmq_tick_v1:\n".into() };
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    body(&mut e)?;
    e.mxcsr(true, plan.saved_mode_offset());
    e.instruction(&[0xc3], "ret");
    Ok(e)
}

pub(crate) fn emit_tick_body(plan: &Plan, e: &mut Encoding) -> Result<()> {
    crate::completion::require_none(plan)?;
    emit_tick_body_offsets(plan, e, |value| plan.scratch_offset(value), ChannelSamples::Mono)
}

pub(crate) fn emit_tick_body_compact(plan: &Plan, e: &mut Encoding, context: &crate::compact::Context) -> Result<()> {
    crate::completion::require_none(plan)?;
    emit_tick_body_offsets(plan, e, |value| context.offsets[value], ChannelSamples::Mono)
}

pub(crate) fn emit_planar_scratch_body(plan: &Plan, e: &mut Encoding, completion: Option<&crate::public::Layout>) -> Result<()> {
    let capture = completion.map(|layout| completion_capture(plan, layout, crate::completion_body::Profile::NativePlanar)).transpose()?;
    let layouts = if plan.delays.is_empty() { None } else { Some(rings::RingLayout::admit_public(plan)?) };
    let ring = layouts.as_ref().map(|(layouts, types)| (layouts.as_slice(), types.as_slice()));
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |_, _, _, _| {
        unreachable!("table-bearing native emission is guarded")
    }, capture, ChannelSamples::PublicScratch, ring)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChannelSamples { Mono, PublicScratch, CapturedInputs }

fn emit_tick_body_offsets(plan: &Plan, e: &mut Encoding, scratch_offset: impl Fn(usize) -> u32, samples: ChannelSamples) -> Result<()> {
    emit_tick_body_offsets_with_tables(plan, e, scratch_offset, |_, _, _, _| {
        unreachable!("table-bearing native emission is guarded")
    }, None, samples, None)
}

enum TableRead { Clamp, Wrap, Lerp { fraction_offset: u32 }, Cycle }

struct CompletionCapture {
    observation: crate::plan::CompletionObservation,
    report_offset: u32,
}

fn completion_capture(plan: &Plan, layout: &crate::public::Layout,
    profile: crate::completion_body::Profile) -> Result<CompletionCapture> {
    let spec = crate::completion_body::admit_profile(plan, layout, profile)?;
    let observation = plan.completion.ok_or("completion tick requires an observation")?;
    Ok(CompletionCapture { observation, report_offset: spec.report_offset })
}

fn emit_tick_body_offsets_with_tables(plan: &Plan, e: &mut Encoding, scratch_offset: impl Fn(usize) -> u32,
    mut table_read: impl FnMut(&mut Encoding, u32, u32, TableRead) -> Result<()>,
    completion_capture: Option<CompletionCapture>,
    samples: ChannelSamples, ring: Option<(&[rings::RingLayout], &[ScalarType])>) -> Result<()> {
    for (i, v) in plan.values.iter().enumerate() {
        let out = scratch_offset(i);
        match v.instruction {
            Instruction::Constant(bits) => { e.immediate(bits, out); continue; }
            Instruction::BoolConstant(value) => { e.immediate(u32::from(value), out); continue; }
            Instruction::IntConstant(value) => { e.immediate(value as u32, out); continue; }
            Instruction::Input => { e.store(2, out); continue; }
            Instruction::SampleRate => { e.store(3, out); continue; }
            Instruction::TableRead { resource, index } => table_read(e, resource, scratch_offset(index), TableRead::Clamp)?,
            Instruction::TableReadWrap { resource, index } => table_read(e, resource, scratch_offset(index), TableRead::Wrap)?,
            Instruction::TableLerpWrap { resource, index, fraction } => {
                table_read(e, resource, scratch_offset(index), TableRead::Lerp { fraction_offset: scratch_offset(fraction) })?;
            }
            Instruction::TableCycle { resource, phase } => table_read(e, resource, scratch_offset(phase), TableRead::Cycle)?,
            Instruction::Tap { delay, distance } => {
                let (layouts, types) = ring.expect("admitted Native ring Plan");
                let ring = layouts[delay as usize];
                match (types[distance], &plan.values[distance].instruction) {
                    (ScalarType::I32, Instruction::IntConstant(back)) => ring.read_literal(e, *back),
                    (ScalarType::I32, _) => ring.read_i32(e, scratch_offset(distance)),
                    (ScalarType::F32, _) => ring.read_f32(e, scratch_offset(distance)),
                    (ScalarType::Bool, _) => unreachable!("verified tap distances are numeric"),
                }
            }
            Instruction::InputChannel(channel) => {
                if samples == ChannelSamples::CapturedInputs { continue; }
                assert!(samples == ChannelSamples::PublicScratch && plan.channels.as_ref().is_some_and(|channels| channel < channels.inputs),
                    "multichannel Native frame was not admitted");
                e.load(0, 1, (plan.ring_start_word() as u32 + channel) * 4);
            }
            Instruction::Unary(UnaryOp::Sqrt, operand) => {
                e.load(0, 1, scratch_offset(operand));
                e.instruction(&[0xf3, 0x0f, 0x51, 0xc0], "sqrtss xmm0, xmm0");
            }
            Instruction::Unary(UnaryOp::Abs, operand) => {
                e.eax_load(scratch_offset(operand));
                e.instruction(&[0x25, 0xff, 0xff, 0xff, 0x7f], "and eax, 2147483647");
                e.eax_store(out);
                continue;
            }
            Instruction::Unary(UnaryOp::ToI32, operand) => {
                e.load(0, 1, scratch_offset(operand));
                e.instruction(&[0xf3, 0x0f, 0x2c, 0xc0], "cvttss2si eax, xmm0");
                e.eax_store(out);
                continue;
            }
            Instruction::Unary(UnaryOp::IntAbs, operand) => {
                e.eax_load(scratch_offset(operand));
                e.instruction(&[0x41, 0x89, 0xc0], "mov r8d, eax");
                e.instruction(&[0x41, 0xc1, 0xf8, 0x1f], "sar r8d, 31");
                e.instruction(&[0x44, 0x31, 0xc0], "xor eax, r8d");
                e.instruction(&[0x44, 0x29, 0xc0], "sub eax, r8d");
                e.eax_store(out);
                continue;
            }
            Instruction::Unary(UnaryOp::IntNot, operand) => {
                e.eax_load(scratch_offset(operand));
                e.instruction(&[0xf7, 0xd0], "not eax");
                e.eax_store(out);
                continue;
            }
            Instruction::Pair(op @ (PairOp::Min | PairOp::Max), left, right) => {
                e.load(0, 1, scratch_offset(left));
                e.load(1, 1, scratch_offset(right));
                let (opcode, assembly) = match op {
                    PairOp::Min => (0x5d, "minss xmm0, xmm1"),
                    PairOp::Max => (0x5f, "maxss xmm0, xmm1"),
                    _ => unreachable!(),
                };
                e.instruction(&[0xf3, 0x0f, opcode, 0xc1], assembly);
            }
            Instruction::Pair(op @ (PairOp::IntMin | PairOp::IntMax), left, right) => {
                e.eax_load(scratch_offset(left));
                e.integer_load(8, 1, scratch_offset(right), false);
                e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
                let (opcode, assembly) = if op == PairOp::IntMin {
                    (0x4f, "cmovg eax, r8d")
                } else {
                    (0x4c, "cmovl eax, r8d")
                };
                e.instruction(&[0x41, 0x0f, opcode, 0xc0], assembly);
                e.eax_store(out);
                continue;
            }
            Instruction::Pair(op @ (PairOp::And | PairOp::Or | PairOp::Xor), left, right) => {
                e.eax_load(scratch_offset(left));
                let (opcode, name) = match op {
                    PairOp::And => (0x23, "and"),
                    PairOp::Or => (0x0b, "or"),
                    PairOp::Xor => (0x33, "xor"),
                    _ => unreachable!(),
                };
                e.eax_memory(opcode, scratch_offset(right), name);
                e.eax_store(out);
                continue;
            }
            Instruction::Pair(op @ (PairOp::Shl | PairOp::Sar | PairOp::Shr), left, right) => {
                e.eax_load(scratch_offset(left));
                // These shifts use CL and mask the count to five bits in hardware.
                // Hold the full context pointer in scratch R8 while ECX contains the count.
                e.instruction(&[0x49, 0x89, 0xc8], "mov r8, rcx");
                let offset = scratch_offset(right);
                let mut load_count = vec![0x41, 0x8b, 0x88];
                load_count.extend_from_slice(&offset.to_le_bytes());
                e.instruction(&load_count, &format!("mov ecx, dword ptr [r8 + {offset}]"));
                let (opcode, assembly) = match op {
                    PairOp::Shl => (0xe0, "shl eax, cl"),
                    PairOp::Sar => (0xf8, "sar eax, cl"),
                    PairOp::Shr => (0xe8, "shr eax, cl"),
                    _ => unreachable!(),
                };
                e.instruction(&[0xd3, opcode], assembly);
                e.instruction(&[0x4c, 0x89, 0xc1], "mov rcx, r8");
                e.eax_store(out);
                continue;
            }
            Instruction::Parameter(s) => e.load(0, 2, (s * 4) as u32),
            Instruction::State(s) => e.load(0, 1, (s * 4) as u32),
            Instruction::Neg(a) => {
                let offset = scratch_offset(a);
                let mut bytes = vec![0x8b, 0x81];
                bytes.extend_from_slice(&offset.to_le_bytes());
                e.instruction(&bytes, &format!("mov eax, dword ptr [rcx + {offset}]"));
                e.instruction(&[0x35, 0, 0, 0, 0x80], "xor eax, 2147483648");
                let mut bytes = vec![0x89, 0x81];
                bytes.extend_from_slice(&out.to_le_bytes());
                e.instruction(&bytes, &format!("mov dword ptr [rcx + {out}], eax"));
                continue;
            }
            Instruction::Binary(op, a, b) => {
                e.load(0, 1, scratch_offset(a));
                e.load(1, 1, scratch_offset(b));
                let (opcode, name) = match op {
                    Arithmetic::Add => (0x58, "addss"), Arithmetic::Sub => (0x5c, "subss"),
                    Arithmetic::Mul => (0x59, "mulss"), Arithmetic::Div => (0x5e, "divss"),
                };
                e.instruction(&[0xf3, 0x0f, opcode, 0xc1], &format!("{name} xmm0, xmm1"));
            }
            Instruction::Compare(comparison, a, b) => {
                let (first, second, predicate) = comparison_operands(comparison, a, b);
                e.load(0, 1, scratch_offset(first));
                e.load(1, 1, scratch_offset(second));
                scalar_compare(e, 0, 1, predicate);
                e.instruction(&[0x66, 0x0f, 0x7e, 0xc0], "movd eax, xmm0");
                e.instruction(&[0x83, 0xe0, 0x01], "and eax, 1");
                e.eax_store(out);
                continue;
            }
            Instruction::Not(a) => {
                e.eax_load(scratch_offset(a));
                e.instruction(&[0x83, 0xf0, 0x01], "xor eax, 1");
                e.eax_store(out);
                continue;
            }
            Instruction::Boolean(op, a, b) => {
                e.eax_load(scratch_offset(a));
                let (opcode, name) = match op {
                    BooleanOp::And => (0x23, "and"), BooleanOp::Or => (0x0b, "or"),
                    BooleanOp::Eq | BooleanOp::Ne => (0x33, "xor"),
                };
                e.eax_memory(opcode, scratch_offset(b), name);
                if op == BooleanOp::Eq { e.instruction(&[0x83, 0xf0, 0x01], "xor eax, 1"); }
                e.eax_store(out);
                continue;
            }
            Instruction::Select(condition, when_true, when_false) => {
                e.eax_load(scratch_offset(condition));
                e.instruction(&[0x85, 0xc0], "test eax, eax");
                e.eax_load(scratch_offset(when_false));
                let offset = scratch_offset(when_true);
                let mut bytes = vec![0x0f, 0x45, 0x81];
                bytes.extend_from_slice(&offset.to_le_bytes());
                e.instruction(&bytes, &format!("cmovne eax, dword ptr [rcx + {offset}]"));
                e.eax_store(out);
                continue;
            }
            Instruction::IntNeg(a) => {
                e.eax_load(scratch_offset(a));
                e.instruction(&[0xf7, 0xd8], "neg eax");
                e.eax_store(out);
                continue;
            }
            Instruction::IntBinary(operation, a, b) => {
                e.eax_load(scratch_offset(a));
                e.eax_integer_memory(operation, scratch_offset(b));
                e.eax_store(out);
                continue;
            }
            Instruction::IntCompare(comparison, a, b) => {
                e.eax_load(scratch_offset(a));
                e.eax_memory(0x3b, scratch_offset(b), "cmp");
                signed_comparison_result(e, comparison);
                e.eax_store(out);
                continue;
            }
            Instruction::ToF32(a) => {
                e.eax_load(scratch_offset(a));
                signed_to_f32(e, 0);
            }
        }
        e.store(0, out);
    }
    if let Some(CompletionCapture { observation, report_offset }) = completion_capture {
        // Publish the evaluated DAG words before state updates. Integer moves
        // preserve raw token payloads, including signaling NaNs.
        e.eax_load(scratch_offset(observation.complete));
        e.instruction(&[0xd1, 0xe0], "shl eax, 1");
        e.instruction(&[0x83, 0xc8, 0x01], "or eax, 1");
        e.eax_store(report_offset);
        e.eax_load(scratch_offset(observation.on_token));
        e.eax_store(report_offset + 4);
        e.eax_load(scratch_offset(observation.off_token));
        e.eax_store(report_offset + 8);
        e.immediate(0, report_offset + 12);
    }
    if samples == ChannelSamples::PublicScratch {
        // The caller stages the inputs after the ordinary scratch extent.
        // Replace them with the evaluated outputs only after all input reads.
        let channels = plan.channels.as_ref().expect("admitted stereo Plan");
        for (channel, value) in channels.outputs.iter().enumerate() {
            e.load(0, 1, scratch_offset(*value));
            e.store(0, ((plan.ring_start_word() + channel) * 4) as u32);
        }
    }
    for (slot, value) in &plan.writes {
        e.load(0, 1, scratch_offset(*value));
        e.store(0, (*slot * 4) as u32);
    }
    if let Some((layouts, _)) = ring {
        for layout in layouts {
            layout.commit(e, &scratch_offset);
        }
    }
    if samples == ChannelSamples::Mono { e.load(0, 1, scratch_offset(plan.output)); }
    Ok(())
}

pub fn encode_block(plan: &Plan) -> Result<Encoding> {
    require_table_free(plan)?;
    plan.verify()?;
    encode_block_with(plan, |e| emit_tick_body(plan, e))
}

fn encode_block_with(plan: &Plan, body: impl FnOnce(&mut Encoding) -> Result<()>) -> Result<Encoding> {
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_process_v1\nmq_process_v1:\n".into() };
    e.integer_load(11, 8, 16, false);
    e.instruction(&[0x45, 0x85, 0xdb], "test r11d, r11d");
    let empty = e.branch(true, ".Lreturn");
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    if plan.has_input { e.integer_load(9, 8, 0, true); }
    e.integer_load(10, 8, 8, true);
    e.load(3, 8, 20);
    let loop_start = e.bytes.len();
    writeln!(e.assembly, ".Lloop:").unwrap();
    if plan.has_input { e.load(2, 9, 0); }
    body(&mut e)?;
    e.store_to(0, 10, 0);
    if plan.has_input { e.instruction(&[0x49, 0x83, 0xc1, 0x04], "add r9, 4"); }
    e.instruction(&[0x49, 0x83, 0xc2, 0x04], "add r10, 4");
    e.instruction(&[0x41, 0xff, 0xcb], "dec r11d");
    let repeat = e.branch(false, ".Lloop");
    e.resolve_branch(repeat, loop_start)?;
    e.mxcsr(true, plan.saved_mode_offset());
    let return_start = e.bytes.len();
    writeln!(e.assembly, ".Lreturn:").unwrap();
    e.instruction(&[0xc3], "ret");
    e.resolve_branch(empty, return_start)?;
    Ok(e)
}

pub(crate) fn require_planar_block(plan: &Plan) -> Result<()> {
    require_table_free_allowing_rings(plan)?;
    if plan.channels.is_none() { return Err("Native planar block requires channel geometry".into()); }
    plan.verify()
}

/// Snapshots both pointer arrays, then captures each frame's inputs in value
/// scratch before evaluating and storing its outputs.
pub(crate) fn encode_planar_block(plan: &Plan) -> Result<(Encoding, crate::native_public::Function)> {
    require_planar_block(plan)?;
    let (encoding, process, _) = encode_planar_block_body(plan, None)?;
    Ok((encoding, process))
}

pub(crate) fn encode_planar_allocated_block(plan: &Plan) -> Result<(Encoding, crate::native_public::Function, AllocationReport)> {
    require_planar_block(plan)?;
    let (body, report) = allocated::encode_planar_body(plan)?;
    let (encoding, process, _) = encode_planar_block_body(plan, Some(body))?;
    Ok((encoding, process, report))
}

/// Encode and independently audit the relocatable internal planar table object.
/// Linking and loading this object require separate admission.
pub fn encode_planar_table_object(plan: &Plan) -> Result<crate::native_public::PublicEncoding> {
    require_planar_tables(plan)?;
    let (encoded, _) = planar_table_object(plan, None)?;
    crate::table_audit::audit_internal_planar_table_object(plan, &encoded.object)?;
    Ok(encoded)
}

/// Encode an allocated planar table object with independently decoded table addresses.
pub fn encode_allocated_planar_table_object(plan: &Plan) -> Result<(crate::native_public::PublicEncoding, AllocationReport)> {
    let (encoded, _, report) = allocated_planar_table_object_parts(plan)?;
    Ok((encoded, report))
}

pub(crate) fn allocated_planar_table_object_parts(plan: &Plan)
    -> Result<(crate::native_public::PublicEncoding, crate::native_public::TableBody, AllocationReport)> {
    require_planar_tables(plan)?;
    let (body, report) = allocated::encode_planar_body(plan)?;
    let (encoded, body) = planar_table_object(plan, Some(body))?;
    crate::table_audit::audit_allocated_planar_table_object(plan, &encoded.object, &encoded, &body)?;
    Ok((encoded, body, report))
}

fn planar_table_object(plan: &Plan, allocated_body: Option<TableEncoding>)
    -> Result<(crate::native_public::PublicEncoding, crate::native_public::TableBody)> {
    let (mut encoding, process, body) = encode_planar_block_body(plan, allocated_body)?;
    let query = crate::module::append_native_query(&mut encoding.bytes, &crate::module::descriptor(plan)?)?;
    let stack_bytes = process.stack_bytes;
    let functions = vec![process, crate::native_public::Function {
        name: crate::module::PLANAR_EXPORTS[1], start: query, end: encoding.bytes.len() as u32,
        prolog_bytes: 0, stack_bytes: 0, epilog_start: None,
    }];
    let object = crate::native_public::coff_planar_tables(plan, &encoding.bytes, &functions, &body)?;
    Ok((crate::native_public::PublicEncoding {
        bytes: encoding.bytes, assembly: encoding.assembly, object, stack_bytes, functions,
    }, body))
}

pub(crate) fn require_planar_tables(plan: &Plan) -> Result<()> {
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.channels.is_none() || plan.tables.is_empty() {
        return Err("Native planar table encoding requires channels and declared tables".into());
    }
    Ok(())
}

fn encode_planar_block_body(plan: &Plan, allocated_body: Option<TableEncoding>) -> Result<(Encoding, crate::native_public::Function, crate::native_public::TableBody)> {
    let channels = plan.channels.as_ref().unwrap();
    let tables = !plan.tables.is_empty();
    let allocated = allocated_body.is_some();
    let gpr_index = tables || allocated;
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_process_channels_v1\nmq_process_channels_v1:\n".into() };
    let pointer_bytes = (channels.inputs as usize + channels.outputs.len()) * 8;
    let frame = ((pointer_bytes + 15) & !15) + 8;
    let adjust = |subtract| {
        let opcode = if subtract { 0xec } else { 0xc4 };
        if frame <= 127 { vec![0x48, 0x83, opcode, frame as u8] }
        else {
            let mut code = vec![0x48, 0x81, opcode];
            code.extend_from_slice(&(frame as u32).to_le_bytes());
            code
        }
    };
    e.instruction(&adjust(true), &format!("sub rsp, {frame}"));
    let prolog_bytes = e.bytes.len() as u8;
    e.integer_load(11, 8, 16, false);
    e.instruction(&[0x45, 0x85, 0xdb], "test r11d, r11d");
    let empty = e.branch(true, ".Lreturn");
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    if channels.inputs != 0 { e.integer_load(9, 8, 0, true); }
    e.integer_load(10, 8, 8, true);
    e.load(if allocated { 5 } else { 3 }, 8, 20);
    for (array, count, first) in [(9, channels.inputs, 0), (10, channels.outputs.len() as u32, channels.inputs)] {
        for channel in 0..count {
            e.integer_load(8, array, channel * 8, true);
            let offset = (first + channel) * 8;
            let mut store = vec![0x4c, 0x89, 0x84, 0x24];
            store.extend_from_slice(&offset.to_le_bytes());
            e.instruction(&store, &format!("mov qword ptr [rsp + {offset}], r8"));
        }
    }
    // R9 is free after pointer capture. Table operations use XMM4 to preserve RDX.
    if gpr_index { e.instruction(&[0x45, 0x31, 0xc9], "xor r9d, r9d"); }
    else { e.instruction(&[0x66, 0x0f, 0xef, 0xe4], "pxor xmm4, xmm4"); }
    let load_index = |e: &mut Encoding| {
        if gpr_index { e.planar_index(); }
        else { e.instruction(&[0x66, 0x0f, 0x7e, 0xe0], "movd eax, xmm4"); }
    };
    let loop_start = e.bytes.len();
    writeln!(e.assembly, ".Lloop:").unwrap();
    if !allocated && channels.inputs != 0 {
        load_index(&mut e);
        for (value, node) in plan.values.iter().enumerate() {
            if let Instruction::InputChannel(channel) = node.instruction {
                e.planar_sample(0, channel, false);
                e.store(0, plan.scratch_offset(value));
            }
        }
    }
    let start = e.bytes.len() as u32;
    let relocations = if let Some(body) = allocated_body {
        allocated::append_body(&mut e, &body, "planar")?
    } else {
        emit_table_body_samples(plan, &mut e, "planar", ChannelSamples::CapturedInputs, None)?
    };
    let end = e.bytes.len() as u32;
    if !allocated {
        load_index(&mut e);
        for (channel, &value) in channels.outputs.iter().enumerate() {
            e.integer_load(8, 4, (channels.inputs + channel as u32) * 8, true);
            e.load(0, 1, plan.scratch_offset(value));
            e.instruction(&[0xf3, 0x41, 0x0f, 0x11, 0x04, 0x80], "movss dword ptr [r8 + rax*4], xmm0");
        }
    }
    if gpr_index { e.instruction(&[0x41, 0xff, 0xc1], "inc r9d"); }
    else {
        e.instruction(&[0xff, 0xc0], "inc eax");
        e.instruction(&[0x66, 0x0f, 0x6e, 0xe0], "movd xmm4, eax");
    }
    e.instruction(&[0x41, 0xff, 0xcb], "dec r11d");
    let repeat = e.branch(false, ".Lloop");
    e.resolve_branch(repeat, loop_start)?;
    e.mxcsr(true, plan.saved_mode_offset());
    let return_start = e.bytes.len();
    writeln!(e.assembly, ".Lreturn:").unwrap();
    e.instruction(&adjust(false), &format!("add rsp, {frame}"));
    e.instruction(&[0xc3], "ret");
    e.resolve_branch(empty, return_start)?;
    let function = crate::native_public::Function {
        name: "mq_process_channels_v1", start: 0, end: e.bytes.len() as u32,
        prolog_bytes, stack_bytes: frame, epilog_start: Some(return_start as u32),
    };
    Ok((e, function, crate::native_public::TableBody { start, end, relocations }))
}

/// Mono internal emission for rings with literal i32 taps.
/// The returned tick and block entries use the existing context layout.
pub fn encode_literal_ring(plan: &Plan) -> Result<(Encoding, Encoding)> {
    encode_ring(plan, rings::TapPolicy::LiteralI32)
}

/// Mono internal emission for rings with i32 taps.
pub fn encode_i32_ring(plan: &Plan) -> Result<(Encoding, Encoding)> {
    encode_ring(plan, rings::TapPolicy::I32)
}

/// Mono internal emission for rings with f32 or i32 taps.
pub fn encode_f32_ring(plan: &Plan) -> Result<(Encoding, Encoding)> {
    encode_ring(plan, rings::TapPolicy::F32AndI32)
}

pub(crate) fn require_ring_plan(plan: &Plan) -> Result<()> {
    require_table_free_allowing_rings(plan)?;
    rings::RingLayout::admit_mono(plan, rings::TapPolicy::F32AndI32).map(|_| ())
}

fn encode_ring(plan: &Plan, policy: rings::TapPolicy) -> Result<(Encoding, Encoding)> {
    require_table_free_allowing_rings(plan)?;
    let (layouts, types) = rings::RingLayout::admit_mono(plan, policy)?;
    let body = |e: &mut Encoding| emit_tick_body_offsets_with_tables(
        plan, e, |value| plan.scratch_offset(value), |_, _, _, _| {
            unreachable!("admitted Native ring is table-free")
        }, None, ChannelSamples::Mono, Some((&layouts, &types)),
    );
    Ok((encode_tick_with(plan, body)?, encode_block_with(plan, body)?))
}

/// Emit one certified Legacy sample, capturing evaluated observations before commits.
/// Public wrappers retain ownership of their buffers, loop, FP scope and publication.
pub(crate) fn emit_completion_tick_body(plan: &Plan, layout: &crate::public::Layout,
    e: &mut Encoding) -> Result<()> {
    let capture = completion_capture(plan, layout, crate::completion_body::Profile::Mono)?;
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |_, _, _, _| {
        unreachable!("certified completion body is table-free")
    }, Some(capture), ChannelSamples::Mono, None)
}

/// Capture completion and commit the scalar and public ring state in sample order.
pub(crate) fn emit_ring_completion_tick_body(plan: &Plan, layout: &crate::public::Layout,
    e: &mut Encoding, profile: crate::completion_body::Profile) -> Result<()> {
    let capture = completion_capture(plan, layout, profile)?;
    let (rings, types) = rings::RingLayout::admit_public(plan)?;
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |_, _, _, _| {
        unreachable!("certified ring completion body is table-free")
    }, Some(capture), ChannelSamples::Mono, Some((&rings, &types)))
}

/// Explicit certified C035 private Legacy body; historical mq/public paths stay guarded.
/// The caller owns sufficient context, parameter, block and output buffers. This is
/// a trusted private ABI, with no public admission, publication or lifecycle claim.
pub(crate) fn encode_completion_body(plan: &Plan, layout: &crate::public::Layout) -> Result<Encoding> {
    let spec = crate::completion_body::admit(plan, layout)?;
    if Some(spec.report_offset) != plan.report_offset()
        || spec.report_offset.checked_add(16) != Some(spec.context_bytes) {
        return Err("completion body requires the exact private context report tail".into());
    }
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.def c035_completion_body; .scl 2; .type 32; .endef\n.globl c035_completion_body\nc035_completion_body:\n".into() };
    e.integer_load(11, 8, 16, false);
    e.instruction(&[0x45, 0x85, 0xdb], "test r11d, r11d");
    let empty = e.branch(true, ".Lc035_return");
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    e.integer_load(10, 8, 8, true);
    e.load(3, 8, 20);
    let loop_start = e.bytes.len();
    writeln!(e.assembly, ".Lc035_loop:").unwrap();
    emit_completion_tick_body(plan, layout, &mut e)?;
    e.store_to(0, 10, 0);
    e.instruction(&[0x49, 0x83, 0xc2, 0x04], "add r10, 4");
    e.instruction(&[0x41, 0xff, 0xcb], "dec r11d");
    let repeat = e.branch(false, ".Lc035_loop");
    e.resolve_branch(repeat, loop_start)?;
    e.mxcsr(true, plan.saved_mode_offset());
    let return_start = e.bytes.len();
    writeln!(e.assembly, ".Lc035_return:").unwrap();
    e.instruction(&[0xc3], "ret");
    e.resolve_branch(empty, return_start)?;
    Ok(e)
}

/// Explicit C029 internal scratch path; ordinary/public/allocated paths stay guarded.
pub fn encode_table_tick(plan: &Plan) -> Result<TableEncoding> {
    require_scratch_table_plan(plan)?;
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_tick_v1\nmq_tick_v1:\n".into() };
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    let relocations = emit_table_body(plan, &mut e, "tick")?;
    e.mxcsr(true, plan.saved_mode_offset());
    e.instruction(&[0xc3], "ret");
    Ok(TableEncoding { encoding: e, relocations })
}

/// R8 is descriptor-only in the prologue and table-base scratch after its last load.
pub fn encode_table_block(plan: &Plan) -> Result<TableEncoding> {
    require_scratch_table_plan(plan)?;
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_process_v1\nmq_process_v1:\n".into() };
    e.integer_load(11, 8, 16, false);
    e.instruction(&[0x45, 0x85, 0xdb], "test r11d, r11d");
    let empty = e.branch(true, ".Lreturn");
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    if plan.has_input { e.integer_load(9, 8, 0, true); }
    e.integer_load(10, 8, 8, true);
    e.load(3, 8, 20);
    let loop_start = e.bytes.len();
    writeln!(e.assembly, ".Lloop:").unwrap();
    if plan.has_input { e.load(2, 9, 0); }
    let relocations = emit_table_body(plan, &mut e, "block")?;
    e.store_to(0, 10, 0);
    if plan.has_input { e.instruction(&[0x49, 0x83, 0xc1, 0x04], "add r9, 4"); }
    e.instruction(&[0x49, 0x83, 0xc2, 0x04], "add r10, 4");
    e.instruction(&[0x41, 0xff, 0xcb], "dec r11d");
    let repeat = e.branch(false, ".Lloop");
    e.resolve_branch(repeat, loop_start)?;
    e.mxcsr(true, plan.saved_mode_offset());
    let return_start = e.bytes.len();
    writeln!(e.assembly, ".Lreturn:").unwrap();
    e.instruction(&[0xc3], "ret");
    e.resolve_branch(empty, return_start)?;
    Ok(TableEncoding { encoding: e, relocations })
}

pub(crate) fn emit_table_body(plan: &Plan, e: &mut Encoding, entry: &str) -> Result<Vec<TableRelocation>> {
    emit_table_body_mode(plan, e, entry, false)
}

pub(crate) fn emit_table_body_mode(plan: &Plan, e: &mut Encoding, entry: &str, stereo: bool) -> Result<Vec<TableRelocation>> {
    let samples = if stereo { ChannelSamples::PublicScratch } else { ChannelSamples::Mono };
    emit_table_body_samples(plan, e, entry, samples, None)
}

pub(crate) fn emit_completion_table_body(plan: &Plan, layout: &crate::public::Layout, e: &mut Encoding,
    entry: &str, profile: crate::completion_body::Profile) -> Result<Vec<TableRelocation>> {
    let capture = completion_capture(plan, layout, profile)?;
    emit_table_body_samples(plan, e, entry, ChannelSamples::Mono, Some(capture))
}

pub(crate) fn emit_planar_completion_table_body(plan: &Plan, layout: &crate::public::Layout, e: &mut Encoding,
    entry: &str, profile: crate::completion_body::Profile) -> Result<Vec<TableRelocation>> {
    let capture = completion_capture(plan, layout, profile)?;
    emit_table_body_samples(plan, e, entry, ChannelSamples::PublicScratch, Some(capture))
}

fn emit_table_body_samples(plan: &Plan, e: &mut Encoding, entry: &str, samples: ChannelSamples,
    capture: Option<CompletionCapture>) -> Result<Vec<TableRelocation>> {
    let layouts = if plan.delays.is_empty() { None }
        else { Some(match samples {
            ChannelSamples::PublicScratch => rings::RingLayout::admit_public(plan)?,
            ChannelSamples::Mono if capture.is_some() => rings::RingLayout::admit_public(plan)?,
            ChannelSamples::Mono => rings::RingLayout::admit_mono(plan, rings::TapPolicy::F32AndI32)?,
            ChannelSamples::CapturedInputs => rings::RingLayout::admit(plan, rings::TapPolicy::F32AndI32)?,
        }) };
    let ring = layouts.as_ref().map(|(layouts, types)| (layouts.as_slice(), types.as_slice()));
    let mut sites = Vec::new();
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |e, resource, operand, read| {
        let length = plan.tables[resource as usize].len() as u32;
        let offset = match read {
            TableRead::Clamp => tables::emit_read(e, resource, operand, length - 1),
            TableRead::Wrap => tables::emit_wrapped_read(e, resource, operand, length),
            TableRead::Lerp { fraction_offset } => tables::emit_lerp(e, resource, operand, fraction_offset, length, entry)?,
            TableRead::Cycle => tables::emit_cycle(e, resource, operand, length, entry)?,
        };
        sites.push((offset, resource));
        Ok(())
    }, capture, samples, ring)?;
    sites.into_iter().map(|(offset, resource)| {
        Ok(TableRelocation { offset: u32::try_from(offset).map_err(|_| "native table relocation offset exceeds COFF bounds")?, resource })
    }).collect()
}

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c227_native_stereo_frame.rs"]
mod stereo_frame;

fn u16le(out: &mut Vec<u8>, value: u16) { out.extend_from_slice(&value.to_le_bytes()); }
fn u32le(out: &mut Vec<u8>, value: u32) { out.extend_from_slice(&value.to_le_bytes()); }

pub fn coff(code: &[u8]) -> Result<Vec<u8>> {
    coff_with_symbols(code, &[("mq_tick_v1", 0)])
}

pub fn coff_with_symbols(code: &[u8], symbols: &[(&str, u32)]) -> Result<Vec<u8>> {
    let size = u32::try_from(code.len()).map_err(|_| "native code exceeds COFF bounds")?;
    let symbol_start = size.checked_add(60).ok_or("native COFF symbol offset overflow")?;
    let symbol_count = u32::try_from(symbols.len()).map_err(|_| "native COFF symbol count overflow")?;
    let mut strings = vec![0u8; 4];
    let mut names = Vec::with_capacity(symbols.len());
    let mut seen = std::collections::HashSet::new();
    for (name, offset) in symbols {
        if name.is_empty() || name.as_bytes().contains(&0) || *offset >= size || !seen.insert(*name) {
            return Err("invalid or duplicate native COFF symbol".into());
        }
        names.push(u32::try_from(strings.len()).map_err(|_| "native COFF string offset overflow")?);
        strings.extend_from_slice(name.as_bytes());
        strings.push(0);
    }
    let string_size = u32::try_from(strings.len()).map_err(|_| "native COFF string table overflow")?;
    symbol_count.checked_mul(18).and_then(|n| n.checked_add(symbol_start))
        .and_then(|n| n.checked_add(string_size)).ok_or("native COFF total size overflow")?;
    strings[..4].copy_from_slice(&string_size.to_le_bytes());
    let mut out = Vec::new();
    u16le(&mut out, 0x8664);
    u16le(&mut out, 1);
    u32le(&mut out, 0);
    u32le(&mut out, symbol_start);
    u32le(&mut out, symbol_count);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    out.extend_from_slice(b".text\0\0\0");
    u32le(&mut out, 0);
    u32le(&mut out, 0);
    u32le(&mut out, size);
    u32le(&mut out, 60);
    u32le(&mut out, 0);
    u32le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u32le(&mut out, 0x6050_0020);
    out.extend_from_slice(code);
    for ((_, offset), name) in symbols.iter().zip(names) {
        u32le(&mut out, 0);
        u32le(&mut out, name);
        u32le(&mut out, *offset);
        u16le(&mut out, 1);
        u16le(&mut out, 0x20);
        out.extend_from_slice(&[2, 0]);
    }
    out.extend_from_slice(&strings);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{artifact, compile, plan::{Located, ScalarType}};
    use musicalqlang::Span;
    use std::{fs, path::{Path, PathBuf}, process::Command};

    fn artifact_root() -> PathBuf {
        std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/conformance"))
    }

    fn text_section(coff: &[u8]) -> &[u8] {
        let sections = u16::from_le_bytes(coff[2..4].try_into().unwrap()) as usize;
        for i in 0..sections {
            let start = 20 + 40 * i;
            if &coff[start..start + 8] == b".text\0\0\0" {
                let size = u32::from_le_bytes(coff[start + 16..start + 20].try_into().unwrap()) as usize;
                let offset = u32::from_le_bytes(coff[start + 20..start + 24].try_into().unwrap()) as usize;
                return &coff[offset..offset + size];
            }
        }
        panic!("missing COFF text section");
    }

    pub(super) fn typed_plan(extra: usize) -> Plan {
        let mut instructions = vec![Instruction::Input, Instruction::State(0), Instruction::Parameter(0),
            Instruction::Constant(0x8000_0001), Instruction::Constant(0x7f80_0001),
            Instruction::BoolConstant(true), Instruction::BoolConstant(false), Instruction::Not(5),
            Instruction::Boolean(BooleanOp::And, 5, 6), Instruction::Boolean(BooleanOp::Or, 5, 6),
            Instruction::Boolean(BooleanOp::Eq, 5, 6), Instruction::Boolean(BooleanOp::Ne, 5, 6)];
        let mut writes = Vec::new();
        for comparison in [Comparison::Eq, Comparison::Ne, Comparison::Lt, Comparison::Le, Comparison::Gt, Comparison::Ge] {
            let condition = instructions.len(); instructions.push(Instruction::Compare(comparison, 0, 1));
            let selected = instructions.len(); instructions.push(Instruction::Select(condition, 3, 4));
            writes.push((writes.len(), selected));
        }
        let mut conditions = (7..12).collect::<Vec<_>>();
        for (condition, a, b) in [(5, 5, 6), (6, 5, 6), (5, 5, 5), (6, 6, 6)] {
            conditions.push(instructions.len()); instructions.push(Instruction::Select(condition, a, b));
        }
        for condition in conditions {
            let selected = instructions.len(); instructions.push(Instruction::Select(condition, 1, 3));
            writes.push((writes.len(), selected));
        }
        let condition = instructions.len(); instructions.push(Instruction::Compare(Comparison::Eq, 0, 0));
        let selected = instructions.len(); instructions.push(Instruction::Select(condition, 4, 4));
        writes.push((writes.len(), selected));
        for _ in 0..extra { instructions.push(Instruction::BoolConstant(true)); }
        Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "TypedEncoder".into(), has_input: true,
            values: instructions.into_iter().map(|instruction| Located { instruction, span: Span::default() }).collect(),
            state_initial: vec![0.5f32.to_bits(); writes.len()], state_types: Vec::new(), parameter_initial: vec![0.125f32.to_bits()], writes, output: 0 }
    }

    pub(super) fn integer_state_plan(extra: usize) -> Plan {
        let mut instructions = vec![Instruction::Input, Instruction::State(0), Instruction::State(1),
            Instruction::State(2), Instruction::State(3), Instruction::Parameter(0),
            Instruction::IntConstant(i32::MIN), Instruction::IntConstant(i32::MAX),
            Instruction::IntConstant(16_777_217), Instruction::IntConstant(-16_777_217), Instruction::IntConstant(2),
            Instruction::BoolConstant(true), Instruction::Constant(0x7f80_0001), Instruction::Constant(0x8000_0001),
            Instruction::IntNeg(3), Instruction::IntBinary(IntegerArithmetic::Add, 4, 10),
            Instruction::IntBinary(IntegerArithmetic::Sub, 3, 10), Instruction::IntBinary(IntegerArithmetic::Mul, 4, 4),
            Instruction::IntBinary(IntegerArithmetic::Add, 3, 3), Instruction::IntBinary(IntegerArithmetic::Sub, 4, 4),
            Instruction::IntBinary(IntegerArithmetic::Mul, 3, 3), Instruction::Select(2, 1, 13), Instruction::Not(2)];
        let mut state_initial = vec![0x8000_0001, 1, i32::MIN as u32, i32::MAX as u32, 0x7f80_0001, 1];
        let mut state_types = vec![ScalarType::F32, ScalarType::Bool, ScalarType::I32,
            ScalarType::I32, ScalarType::I32, ScalarType::I32];
        let mut writes = vec![(0, 21), (1, 22), (2, 14), (3, 15)];
        let mut commit = |kind, value| {
            let slot = state_initial.len();
            state_initial.push(0); state_types.push(kind); writes.push((slot, value));
        };
        for comparison in [Comparison::Eq, Comparison::Ne, Comparison::Lt, Comparison::Le, Comparison::Gt, Comparison::Ge] {
            let condition = instructions.len(); instructions.push(Instruction::IntCompare(comparison, 3, 4));
            for (kind, a, b) in [(ScalarType::I32, 14, 15), (ScalarType::F32, 12, 13), (ScalarType::Bool, 2, 11)] {
                let selected = instructions.len(); instructions.push(Instruction::Select(condition, a, b));
                commit(kind, selected);
            }
        }
        let condition = instructions.len(); instructions.push(Instruction::IntCompare(Comparison::Eq, 3, 3));
        for (kind, a) in [(ScalarType::I32, 3), (ScalarType::Bool, 2), (ScalarType::F32, 12)] {
            let selected = instructions.len(); instructions.push(Instruction::Select(condition, a, a));
            commit(kind, selected);
        }
        let selected = instructions.len(); instructions.push(Instruction::Select(2, 2, 2));
        commit(ScalarType::Bool, selected);
        for source in [3, 4, 6, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20] {
            let converted = instructions.len(); instructions.push(Instruction::ToF32(source));
            commit(ScalarType::F32, converted);
        }
        for slot in [4, 5] {
            let old = instructions.len(); instructions.push(Instruction::State(slot));
            let condition = instructions.len(); instructions.push(Instruction::IntCompare(Comparison::Ge, old, 6));
            let selected = instructions.len(); instructions.push(Instruction::Select(condition, old, 6));
            commit(ScalarType::I32, selected);
        }
        drop(commit);
        for _ in 0..extra { instructions.push(Instruction::IntConstant(i32::MIN)); }
        Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: "IntegerStateEncoder".into(), has_input: true,
            values: instructions.into_iter().map(|instruction| Located { instruction, span: Span::default() }).collect(),
            state_initial, state_types, parameter_initial: vec![0.125f32.to_bits()], writes, output: 1 }
    }

    #[test]
    fn integer_state_scratch_encoder_matches_clang_and_signed_conversion_forms() {
        for extra in [0, 256] {
            let plan = integer_state_plan(extra);
            for (kind, encoding, symbol) in [("tick", encode(&plan).unwrap(), "mq_tick_v1"), ("block", encode_block(&plan).unwrap(), "mq_process_v1")] {
                let assembly = encoding.assembly.lines().map(|line| {
                    if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                }).collect::<Vec<_>>().join("\n") + "\n";
                let directory = artifact_root().join(format!("integer-state-scratch-encoder-{kind}-{extra}"));
                fs::create_dir_all(&directory).unwrap(); fs::write(directory.join("reference.s"), assembly).unwrap();
                let command = Command::new(artifact::tool("clang")).args(["--target=x86_64-pc-windows-msvc", "-c"])
                    .arg(directory.join("reference.s")).arg("-o").arg(directory.join("reference.obj")).output().unwrap();
                assert!(command.status.success(), "{}", String::from_utf8_lossy(&command.stderr));
                assert_eq!(encoding.bytes, text_section(&fs::read(directory.join("reference.obj")).unwrap()));
                fs::write(directory.join("native.bin"), &encoding.bytes).unwrap();
                fs::write(directory.join("native.obj"), coff_with_symbols(&encoding.bytes, &[(symbol, 0)]).unwrap()).unwrap();
                let disassembly = Command::new(artifact::tool("llvm-objdump")).args(["-d", "--x86-asm-syntax=intel"])
                    .arg(directory.join("native.obj")).output().unwrap();
                assert!(disassembly.status.success()); fs::write(directory.join("disassembly.txt"), &disassembly.stdout).unwrap();
                let decoded = String::from_utf8(disassembly.stdout).unwrap();
                for required in ["neg", "add", "sub", "imul", "cmp", "sete", "setne", "setl", "setle", "setg", "setge", "movzx", "cvtsi2ss", "cmovne"] {
                    assert!(decoded.contains(required), "missing integer scratch form {required}");
                }
                for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15", "ymm", "zmm"] {
                    assert!(!decoded.contains(forbidden), "unexpected preserved register or helper: {forbidden}");
                }
                assert_eq!(decoded.matches("stmxcsr").count(), 1); assert_eq!(decoded.matches("ldmxcsr").count(), 2);
                assert!(encoding.assembly.lines().filter(|line| line.contains("cvtsi2ss")).all(|line| line.ends_with(", eax")));
                if kind == "block" {
                    assert_eq!(decoded.matches("\tje").count(), 1); assert_eq!(decoded.matches("\tjne").count(), 1);
                    assert!(!encoding.assembly.split(".Lloop:\n").nth(1).unwrap().contains("[r8 +"));
                }
            }
        }
    }

    #[test]
    fn typed_scratch_encoder_matches_clang_for_comparison_boolean_and_select_forms() {
        for has_input in [false, true] {
            for extra in [0, 32, 256] {
                let mut plan = typed_plan(extra);
                if !has_input { plan.has_input = false; plan.values[0].instruction = Instruction::State(0); }
                for (kind, encoding, symbol) in [("tick", encode(&plan).unwrap(), "mq_tick_v1"), ("block", encode_block(&plan).unwrap(), "mq_process_v1")] {
                    let assembly = encoding.assembly.lines().map(|line| {
                        if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                    }).collect::<Vec<_>>().join("\n") + "\n";
                    let directory = artifact_root().join(format!("typed-scratch-encoder-{has_input}-{kind}-{extra}"));
                    fs::create_dir_all(&directory).unwrap(); fs::write(directory.join("reference.s"), assembly).unwrap();
                    let command = Command::new(artifact::tool("clang")).args(["--target=x86_64-pc-windows-msvc", "-c"])
                        .arg(directory.join("reference.s")).arg("-o").arg(directory.join("reference.obj")).output().unwrap();
                    assert!(command.status.success(), "{}", String::from_utf8_lossy(&command.stderr));
                    assert_eq!(encoding.bytes, text_section(&fs::read(directory.join("reference.obj")).unwrap()));
                    fs::write(directory.join("native.bin"), &encoding.bytes).unwrap();
                    fs::write(directory.join("native.obj"), coff_with_symbols(&encoding.bytes, &[(symbol, 0)]).unwrap()).unwrap();
                    let disassembly = Command::new(artifact::tool("llvm-objdump")).args(["-d", "--x86-asm-syntax=intel"])
                        .arg(directory.join("native.obj")).output().unwrap();
                    assert!(disassembly.status.success()); fs::write(directory.join("disassembly.txt"), &disassembly.stdout).unwrap();
                    let decoded = String::from_utf8(disassembly.stdout).unwrap();
                    for required in ["cmpeqss", "cmpneqss", "cmpltss", "cmpless", "cmovne", "test", "movd", "and", "or", "xor"] {
                        assert!(decoded.contains(required), "missing typed scratch form {required}");
                    }
                    for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15", "ymm", "zmm"] {
                        assert!(!decoded.contains(forbidden), "unexpected preserved register or helper: {forbidden}");
                    }
                    assert_eq!(decoded.matches("stmxcsr").count(), 1); assert_eq!(decoded.matches("ldmxcsr").count(), 2);
                }
            }
        }
    }

    #[test]
    fn block_encoder_matches_clang_for_new_forms_and_fixups() {
        for has_input in [false, true] {
            let input = if has_input { "input x: f32;" } else { "" };
            let value = if has_input { "x" } else { "s" };
            let source = format!("processor Encode {{ {input} param p: f32 = 0.125; state s: f32 = 0.5; output y: f32; process {{ let a = -{value}; let b = (a + s) * p; y = b / sample_rate - {value}; s <- b; }} }}");
            for extra in [0, 32, 256] {
                let mut plan = compile(&source, None).unwrap();
                for _ in 0..extra {
                    plan.values.push(Located { instruction: Instruction::Constant(0x8000_0000), span: Span::default() });
                }
                let encoding = encode_block(&plan).unwrap();
                let assembly = encoding.assembly.lines().map(|line| {
                    if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                }).collect::<Vec<_>>().join("\n") + "\n";
                let dir = artifact_root().join(format!("block-encoder-{has_input}-{extra}"));
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("reference.s"), assembly).unwrap();
                let command = Command::new(artifact::tool("clang"))
                    .args(["--target=x86_64-pc-windows-msvc", "-c"])
                    .arg(dir.join("reference.s")).arg("-o").arg(dir.join("reference.obj")).output().unwrap();
                assert!(command.status.success(), "{}", String::from_utf8_lossy(&command.stderr));
                assert_eq!(encoding.bytes, text_section(&fs::read(dir.join("reference.obj")).unwrap()));
                fs::write(dir.join("native.bin"), &encoding.bytes).unwrap();
                fs::write(dir.join("native.obj"), coff_with_symbols(&encoding.bytes, &[("mq_process_v1", 0)]).unwrap()).unwrap();
                let disassembly = Command::new(artifact::tool("llvm-objdump"))
                    .args(["-d", "--x86-asm-syntax=intel"])
                    .arg(dir.join("native.obj")).output().unwrap();
                assert!(disassembly.status.success());
                fs::write(dir.join("disassembly.txt"), &disassembly.stdout).unwrap();
                let decoded = String::from_utf8(disassembly.stdout).unwrap();
                for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15"] {
                    assert!(!decoded.contains(forbidden), "unexpected preserved register or call: {forbidden}");
                }
                assert_eq!(decoded.matches("stmxcsr").count(), 1);
                assert_eq!(decoded.matches("ldmxcsr").count(), 2);
            }
        }
    }

    #[test]
    fn coff_preserves_baseline_and_multiple_function_symbols() {
        let code = [0xc3, 0xc3];
        let old = coff(&code).unwrap();
        assert_eq!(old, coff_with_symbols(&code, &[("mq_tick_v1", 0)]).unwrap());
        assert_eq!(&old[old.len() - 15..], b"\x0f\0\0\0mq_tick_v1\0");
        let object = coff_with_symbols(&code, &[("mq_tick_v1", 0), ("mq_process_v1", 1)]).unwrap();
        assert_eq!(text_section(&object), &code);
        let symbols = u32::from_le_bytes(object[8..12].try_into().unwrap()) as usize;
        assert_eq!(u32::from_le_bytes(object[12..16].try_into().unwrap()), 2);
        let strings = symbols + 2 * 18;
        for (i, (name, value)) in [("mq_tick_v1", 0u32), ("mq_process_v1", 1)].iter().enumerate() {
            let symbol = symbols + 18 * i;
            let offset = u32::from_le_bytes(object[symbol + 4..symbol + 8].try_into().unwrap()) as usize;
            assert_eq!(&object[strings + offset..strings + offset + name.len()], name.as_bytes());
            assert_eq!(object[strings + offset + name.len()], 0);
            assert_eq!(u32::from_le_bytes(object[symbol + 8..symbol + 12].try_into().unwrap()), *value);
            assert_eq!(&object[symbol + 12..symbol + 18], &[1, 0, 0x20, 0, 2, 0]);
        }
        assert!(coff_with_symbols(&code, &[("", 0)]).is_err());
        assert!(coff_with_symbols(&code, &[("bad\0name", 0)]).is_err());
        assert!(coff_with_symbols(&code, &[("past", 2)]).is_err());
        assert!(coff_with_symbols(&code, &[("same", 0), ("same", 1)]).is_err());
    }

    #[test]
    fn branch_fixups_are_checked_and_signed() {
        let mut encoding = Encoding { bytes: Vec::new(), assembly: String::new() };
        let forward = encoding.branch(true, "end");
        encoding.instruction(&[0x90], "nop");
        let backward = encoding.branch(false, "start");
        encoding.resolve_branch(forward, 13).unwrap();
        encoding.resolve_branch(backward, 0).unwrap();
        assert_eq!(&encoding.bytes[forward..forward + 4], &7i32.to_le_bytes());
        assert_eq!(&encoding.bytes[backward..backward + 4], &(-13i32).to_le_bytes());
        assert!(encoding.resolve_branch(encoding.bytes.len(), 0).is_err());
        assert!(encoding.resolve_branch(0, encoding.bytes.len() + 1).is_err());
    }

    fn check_assembled_text(directory: &Path, symbol: &str, encoding: &Encoding) {
        let assembly = encoding.assembly.lines().map(|line| {
            let short_table_address = line.contains("[r8 + rax*4]") || line.contains("[r8 + rdx*4]")
                || line.contains("lea eax, [rdx + r8]") || line.contains("lea edx, [rax + 1]");
            if line.contains(" [") && !short_table_address {
                line.replacen("  ", "  {disp32} ", 1)
            } else {
                line.to_owned()
            }
        }).collect::<Vec<_>>().join("\n") + "\n";
        fs::create_dir_all(directory).unwrap();
        fs::write(directory.join("reference.s"), assembly).unwrap();
        fs::write(directory.join("native.bin"), &encoding.bytes).unwrap();
        fs::write(directory.join("native.obj"), coff_with_symbols(&encoding.bytes, &[(symbol, 0)]).unwrap()).unwrap();
        let command = Command::new(artifact::tool("clang")).args(["--target=x86_64-pc-windows-msvc", "-c"])
            .arg(directory.join("reference.s")).arg("-o").arg(directory.join("reference.obj")).output().unwrap();
        assert!(command.status.success(), "{}", String::from_utf8_lossy(&command.stderr));
        let assembled = fs::read(directory.join("reference.obj")).unwrap();
        assert_eq!(encoding.bytes, text_section(&assembled));
    }

    #[test]
    fn c397_native_literal_ring_bytes_match_clang() {
        use crate::plan::{DelayPolicy, MAX_RING_CAPACITY};

        let source = include_str!("../docs/development/C397/literal-ring.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let original = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
        assert_eq!(original.delays.len(), 1);
        assert!(encode(&original).err().unwrap().contains(RING_EMISSION_UNSUPPORTED));
        let computed = source.replace("tap(history, 1)", "tap(history, count)");
        let program = musicalqlang::compile(&computed, None).unwrap();
        let dynamic = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
        assert!(encode_literal_ring(&dynamic).err().unwrap().contains("direct i32 literal distances"));
        let mut invalid = original.clone();
        invalid.delays[0].write = Some(invalid.values.len());
        assert!(encode_literal_ring(&invalid).err().unwrap().contains("invalid plan ring delay write"));

        for capacity in [1, 1025, MAX_RING_CAPACITY] {
            let mut plan = original.clone();
            plan.delays[0].capacity = capacity;
            let (tick, block) = encode_literal_ring(&plan).unwrap();
            for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c397-literal-ring-{capacity}-{entry}"));
                check_assembled_text(&directory, symbol, &encoding);
                let history = plan.ring_head_offset(0) + 4;
                let address = format!("dword ptr [rcx + rax*4 + {history}]");
                assert_eq!(encoding.assembly.matches(&format!("movss xmm0, {address}")).count(), 2);
                assert_eq!(encoding.assembly.matches(&format!("movss {address}, xmm0")).count(), 1);
            }
        }
    }

    #[test]
    fn c401_native_computed_ring_bytes_match_clang() {
        use crate::plan::{DelayPolicy, MAX_RING_CAPACITY};

        let source = include_str!("../docs/development/C401/computed-ring.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let original = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
        assert!(encode_literal_ring(&original).err().unwrap().contains("direct i32 literal distances"));
        let float = source.replace("tap(history, distance)", "tap(history, feedback)");
        let float = Plan::lower_with_delays(&musicalqlang::compile(&float, None).unwrap(), DelayPolicy::RingAlways).unwrap();
        assert!(encode_i32_ring(&float).err().unwrap().contains("requires i32 tap distances"));

        let literal = musicalqlang::compile(include_str!("../docs/development/C397/literal-ring.aud"), None).unwrap();
        let literal = Plan::lower_with_delays(&literal, DelayPolicy::RingAlways).unwrap();
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
        let predecessor = workspace.join("artifacts/development-C397/review-01/build-02-data");

        for capacity in [1, 1025, MAX_RING_CAPACITY] {
            let mut control = literal.clone();
            control.delays[0].capacity = capacity;
            let (tick, block) = encode_i32_ring(&control).unwrap();
            for (entry, encoding) in [("tick", tick), ("block", block)] {
                let expected = predecessor.join(format!("c397-literal-ring-{capacity}-{entry}/native.bin"));
                assert_eq!(encoding.bytes, fs::read(expected).unwrap());
            }

            let mut plan = original.clone();
            plan.delays[0].capacity = capacity;
            let (tick, block) = encode_i32_ring(&plan).unwrap();
            for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c401-computed-ring-{capacity}-{entry}"));
                check_assembled_text(&directory, symbol, &encoding);
                assert_eq!(encoding.assembly.matches("cmovl eax, r8d").count(), 1);
                assert_eq!(encoding.assembly.matches("cmovg eax, r8d").count(), 1);
                assert_eq!(encoding.assembly.matches("movd r8d, xmm1").count(), 1);
            }
        }
    }

    #[test]
    fn c407_native_float_ring_bytes_match_clang() {
        use crate::plan::{DelayPolicy, MAX_RING_CAPACITY};

        let source = include_str!("../docs/development/C407/float-ring.aud");
        let lower = |text| {
            Plan::lower_with_delays(&musicalqlang::compile(text, None).unwrap(), DelayPolicy::RingAlways).unwrap()
        };
        let original = lower(source);
        assert!(encode_i32_ring(&original).err().unwrap().contains("requires i32 tap distances"));
        let predecessor_controls = [
            (lower(include_str!("../docs/development/C397/literal-ring.aud")), "C397", "build-02-data", "c397-literal-ring"),
            (lower(include_str!("../docs/development/C401/computed-ring.aud")), "C401", "build-03-data", "c401-computed-ring"),
        ];
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
        for capacity in [1, 1025, MAX_RING_CAPACITY] {
            for (predecessor, milestone, directory, prefix) in &predecessor_controls {
                let mut plan = predecessor.clone();
                plan.delays[0].capacity = capacity;
                let (tick, block) = encode_f32_ring(&plan).unwrap();
                for (entry, encoding) in [("tick", tick), ("block", block)] {
                    let expected = workspace.join(format!("artifacts/development-{milestone}/review-01/{directory}/{prefix}-{capacity}-{entry}/native.bin"));
                    assert_eq!(encoding.bytes, fs::read(expected).unwrap());
                }
            }
            let mut plan = original.clone();
            plan.delays[0].capacity = capacity;
            let (tick, block) = encode_f32_ring(&plan).unwrap();
            for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c407-float-ring-{capacity}-{entry}"));
                check_assembled_text(&directory, symbol, &encoding);
                for instruction in ["maxss xmm0, xmm1", "minss xmm0, xmm1", "cvtss2si eax, xmm0"] {
                    assert_eq!(encoding.assembly.matches(instruction).count(), 1);
                }
            }
            let exceptional = [0.0, -0.0, f32::from_bits(1), f32::INFINITY, f32::NEG_INFINITY,
                f32::from_bits(0x7fc0_0011), f32::from_bits(0x7f80_0001), 1.5, 2.5, 3.5,
                capacity as f32 - 0.5, capacity as f32 + 0.5];
            for float in exceptional {
                let rounded = float.max(1.0).min(capacity as f32).round_ties_even() as u32;
                assert_eq!(rounded, musicalqlang::ir::tap_delay(musicalqlang::ir::Value::F32(float), capacity));
            }
        }
    }

    #[test]
    fn c503_allocated_ring_entries_match_clang() {
        use crate::plan::{DelayPolicy, MAX_RING_CAPACITY};

        let source = include_str!("../docs/development/C411/cross-fed-rings.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let original = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
        assert_eq!(original.delays.len(), 2);
        for (first, second, written) in [(1, 1025, true), (3, 1025, true),
                                          (MAX_RING_CAPACITY, 1025, true), (3, 1025, false)] {
            let mut plan = original.clone();
            plan.delays[0].capacity = first;
            plan.delays[1].capacity = second;
            if !written { plan.delays[1].write = None; }
            let (tick, block, report) = encode_allocated_entries(&plan).unwrap();
            assert_eq!(report.value_registers, 4);
            assert_eq!(report.reserved_registers, ["xmm4", "xmm5"]);
            assert!(report.spill_reloads > 0 && report.spill_stores > 0);
            let head = plan.ring_head_offset(0);
            let first_history = format!("dword ptr [rcx + rax*4 + {}]", head + 4);
            let second_history = format!("dword ptr [rcx + rax*4 + {}]", head + (u64::from(first) + 2) * 4);
            for (entry, export, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c503-cross-fed-{first}-{second}-{written}-{entry}"));
                check_assembled_text(&directory, export, &encoding);
                let indexed: Vec<_> = encoding.assembly.lines().map(str::trim)
                    .filter(|line| line.contains("[rcx + rax*4")).collect();
                assert_eq!(indexed.len(), if written { 4 } else { 3 });
                for (line, expected) in indexed[..2].iter().zip([&first_history, &second_history]) {
                    assert!(line.starts_with("movss xmm") && line.ends_with(expected));
                }
                assert!(indexed[2].starts_with(&format!("movss {first_history}, xmm")));
                if written {
                    assert!(indexed[3].starts_with(&format!("movss {second_history}, xmm")));
                }
                assert!(indexed.iter().all(|line| !line.contains("xmm4") && !line.contains("xmm5")));
                assert_eq!(encoding.assembly.matches("cvtss2si eax, xmm").count(), 1);
                assert_eq!(encoding.assembly.matches("cmovl eax, r8d").count(), 1);
                fs::write(directory.join("allocation.txt"), report.dump()).unwrap();
                fs::write(directory.join("ring.plan"), plan.dump()).unwrap();
            }
        }

        let mut invalid = original.clone();
        invalid.delays[1].write = Some(invalid.values.len());
        assert!(encode_allocated(&invalid).err().unwrap().contains("invalid plan ring delay write"));
        let mut crossed = original.clone();
        crossed.delays[1].capacity = 0;
        assert!(encode_block_allocated(&crossed).err().unwrap().contains("invalid plan ring delay capacity"));
        assert!(encode_allocated_tables(&original).err().unwrap().contains("requires declared resources"));
        println!("C503 verified eight allocated entries with mixed taps, spills, and ordered commits.");
    }

    #[test]
    fn c411_native_cross_fed_ring_bytes_match_clang() {
        use crate::plan::{DelayPolicy, MAX_RING_CAPACITY};

        let lower = |source| {
            let program = musicalqlang::compile(source, None).unwrap();
            Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap()
        };
        let original = lower(include_str!("../docs/development/C411/cross-fed-rings.aud"));
        assert_eq!(original.delays.len(), 2);
        let mut invalid = original.clone();
        invalid.delays[1].write = Some(invalid.values.len());
        assert!(encode_f32_ring(&invalid).err().unwrap().contains("invalid plan ring delay write"));
        let mut foreign = original.clone();
        let tap = foreign.values.iter_mut().find_map(|value| match &mut value.instruction {
            Instruction::Tap { delay, .. } => Some(delay),
            _ => None,
        }).unwrap();
        *tap = 2;
        assert!(encode_f32_ring(&foreign).is_err());
        let mut oversized = original.clone();
        oversized.delays.resize(4, oversized.delays[0].clone());
        for delay in &mut oversized.delays {
            delay.capacity = MAX_RING_CAPACITY;
        }
        assert!(encode_f32_ring(&oversized).err().unwrap().contains("ring delay capacity"));

        for (first, second) in [(1,1025),(1025,3),(MAX_RING_CAPACITY,1025)] {
            let mut plan = original.clone();
            plan.delays[0].capacity = first;
            plan.delays[1].capacity = second;
            let head = ((plan.state_initial.len() + plan.values.len() + 2) * 4) as u32;
            let first_history = head + 4;
            let second_history = first_history + first * 4 + 4;
            let expected = [
                format!("movss xmm0, dword ptr [rcx + rax*4 + {first_history}]"),
                format!("movss xmm0, dword ptr [rcx + rax*4 + {second_history}]"),
                format!("movss dword ptr [rcx + rax*4 + {first_history}], xmm0"),
                format!("movss dword ptr [rcx + rax*4 + {second_history}], xmm0"),
            ];
            let (tick, block) = encode_f32_ring(&plan).unwrap();
            for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c411-cross-fed-{first}-{second}-{entry}"));
                check_assembled_text(&directory, symbol, &encoding);
                let indexed = encoding.assembly.lines().filter(|line| line.contains("rcx + rax*4")).map(str::trim);
                assert!(indexed.eq(expected.iter().map(String::as_str)));
                assert_eq!(encoding.assembly.matches("cvtss2si eax, xmm0").count(), 1);
                assert_eq!(encoding.assembly.matches("cmovl eax, r8d").count(), 1);
            }
        }
        let predecessors = [
            (lower(include_str!("../docs/development/C397/literal-ring.aud")), "C397", "build-02-data", "c397-literal-ring"),
            (lower(include_str!("../docs/development/C401/computed-ring.aud")), "C401", "build-03-data", "c401-computed-ring"),
            (lower(include_str!("../docs/development/C407/float-ring.aud")), "C407", "build-01-data", "c407-float-ring"),
        ];
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (original, milestone, basis, prefix) in predecessors {
            for capacity in [1,1025,MAX_RING_CAPACITY] {
                let mut plan = original.clone();
                plan.delays[0].capacity = capacity;
                let (tick, block) = encode_f32_ring(&plan).unwrap();
                for (entry, encoding) in [("tick",tick),("block",block)] {
                    let expected = workspace.join(format!("artifacts/development-{milestone}/review-01/{basis}/{prefix}-{capacity}-{entry}/native.bin"));
                    assert_eq!(encoding.bytes, fs::read(expected).unwrap());
                }
            }
        }
    }

    #[test]
    fn c416_native_unwritten_ring_bytes_match_clang() {
        let refused = include_str!("../docs/development/C416/refused-frozen-ring.aud");
        let error = musicalqlang::compile(refused, None).err().unwrap();
        assert!(error.message.contains("must be written exactly once per tick"));
        let source = include_str!("../docs/development/C416/frozen-ring.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let mut mixed = Plan::lower_with_delays(&program, crate::plan::DelayPolicy::RingAlways).unwrap();
        assert_eq!(mixed.delays.len(), 2);
        assert!(mixed.delays.iter().all(|delay| delay.write.is_some()));
        mixed.delays[0].write = None;
        let mut frozen = mixed.clone();
        frozen.delays[1].write = None;
        for (label, plan) in [("mixed", mixed), ("all-frozen", frozen)] {
            let (tick, block) = encode_f32_ring(&plan).unwrap();
            for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
                let directory = artifact_root().join(format!("c416-{label}-{entry}"));
                check_assembled_text(&directory, symbol, &encoding);
            }
        }
    }

    #[test]
    fn c418_scalar_numeric_operators_match_clang() {
        let lower = |source| {
            let program = musicalqlang::compile(source, None).unwrap();
            Plan::lower(&program).unwrap()
        };
        let source = include_str!("../docs/development/C418/scalar-numeric.aud");
        let plan = lower(source);
        assert_eq!(crate::module::identity_version(&plan), 9);
        assert_eq!(plan.state_types, [ScalarType::F32, ScalarType::F32, ScalarType::F32, ScalarType::I32]);
        let (tick, block) = (encode(&plan).unwrap(), encode_block(&plan).unwrap());
        for (entry, symbol, encoding) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
            let directory = artifact_root().join(format!("c418-scalar-numeric-{entry}"));
            check_assembled_text(&directory, symbol, &encoding);
            fs::write(directory.join("numeric.plan"), plan.dump()).unwrap();
        }
    }

    #[test]
    fn c422_scalar_integer_operators_match_clang() {
        let lower = |source| {
            let program = musicalqlang::compile(source, None).unwrap();
            Plan::lower(&program).unwrap()
        };
        let plan = lower(include_str!("../docs/development/C422/scalar-integer.aud"));
        assert_eq!(crate::module::identity_version(&plan), 9);
        assert_eq!(plan.state_types, [ScalarType::I32; 10]);
        let old = lower(include_str!("../docs/development/C418/scalar-numeric.aud"));
        let previous = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C418/review-01/build-01-data");
        let entries = [
            ("tick", "mq_tick_v1", encode(&plan).unwrap(), encode(&old).unwrap()),
            ("block", "mq_process_v1", encode_block(&plan).unwrap(), encode_block(&old).unwrap()),
        ];
        for (entry, symbol, encoding, unchanged) in entries {
            let directory = artifact_root().join(format!("c422-scalar-integer-{entry}"));
            check_assembled_text(&directory, symbol, &encoding);
            fs::write(directory.join("integer.plan"), plan.dump()).unwrap();
            assert_eq!(unchanged.bytes, fs::read(previous.join(format!("c418-scalar-numeric-{entry}/native.bin"))).unwrap());
        }
    }

    #[test]
    fn c427_numeric_ring_images_bind_composed_entries() {
        let source = include_str!("../docs/development/C427/numeric-rings.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let base = Plan::lower_with_delays(&program, crate::plan::DelayPolicy::Ring).unwrap();
        assert_eq!(crate::module::identity_version(&base), 9);
        assert_eq!(base.delays.len(), 2);
        for (first, second) in [(1025, 3), (1, 1025)] {
            let mut plan = base.clone();
            plan.delays[0].capacity = first;
            plan.delays[1].capacity = second;
            let directory = artifact_root().join(format!("c427-{first}-{second}"));
            let (tick, block) = encode_f32_ring(&plan).unwrap();
            for (name, symbol, entry) in [("tick", "mq_tick_v1", &tick), ("block", "mq_process_v1", &block)] {
                check_assembled_text(&directory.join(name), symbol, entry);
            }
            let built = crate::artifact::build_native_ring(&plan, &directory.join("image")).unwrap();
            let object = fs::read(&built.object).unwrap();
            let image = fs::read(&built.dll).unwrap();
            let metadata = fs::read(built.dll.with_extension("metadata.json")).unwrap();
            crate::artifact::readmit_native_ring(&plan, &object, &image, &metadata).unwrap();
        }
    }

    #[test]
    fn c430_numeric_table_entries_and_relocations_are_admitted() {
        let source = include_str!("../docs/development/C430/numeric-tables.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = Plan::lower(&program).unwrap();
        assert_eq!(crate::module::identity_version(&plan), 9);
        assert_eq!(plan.tables.iter().map(Vec::len).collect::<Vec<_>>(), [3, 5]);
        assert!(encode(&plan).is_err());
        let root = artifact_root().join("c430-numeric-tables");
        let tick = encode_table_tick(&plan).unwrap();
        let block = encode_table_block(&plan).unwrap();
        for (method, symbol, result) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
            assert_eq!(result.relocations.len(), 4);
            check_assembled_text(&root.join(method), symbol, &result.encoding);
        }
        let built = crate::artifact::build_table_native(&plan, &root.join("image")).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
        let audit = crate::table_audit::audit_object(&plan, &object).unwrap();
        let linked = crate::table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
        assert_eq!(audit.sites.len(), 8);
        assert_eq!(linked.sites.len(), 8);
        assert_eq!(linked.resources.len(), 2);
        assert_eq!(linked.object, audit);
        let text = audit.text_file_offset as usize;
        let sqrt = object[text..text + audit.text_size as usize].windows(4)
            .position(|code| code == [0xf3,0x0f,0x51,0xc0]).unwrap();
        let mut approximate = object.clone();
        approximate[text+sqrt+2] = 0x52;
        let error = crate::table_audit::audit_object(&plan,&approximate).unwrap_err();
        assert!(error.contains("instruction mismatch"));
        fs::write(root.join("refused-approximate-root.obj"), approximate).unwrap();
        fs::write(root.join("refused-approximate-root.txt"), error).unwrap();
        let relocation = u32::from_le_bytes(object[44..48].try_into().unwrap()) as usize;
        let mut redirected = object;
        let symbol = relocation + 4;
        assert_eq!(&redirected[symbol..symbol+4], &3u32.to_le_bytes());
        redirected[symbol..symbol+4].copy_from_slice(&4u32.to_le_bytes());
        let error = crate::table_audit::audit_object(&plan,&redirected).unwrap_err();
        fs::write(root.join("refused-redirected-option.obj"), redirected).unwrap();
        fs::write(root.join("refused-redirected-option.txt"), &error).unwrap();
        assert!(error.contains("table REL32 field/resource/type mismatch"));

        let prior = include_str!("../docs/development/C204/wrap.aud");
        let prior = Plan::lower(&musicalqlang::compile(prior, None).unwrap()).unwrap();
        let control = crate::artifact::build_table_native(&prior, &root.join("prior-wrap")).unwrap();
        let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C204/review-01/wrapped-object-01/native-tables.dll");
        for suffix in ["obj", "dll", "bin", "descriptor.bin"] {
            assert_eq!(fs::read(control.dll.with_extension(suffix)).unwrap(),
                fs::read(reference.with_extension(suffix)).unwrap(), "{suffix}");
        }
    }

    #[test]
    fn c438_table_ring_entries_and_relocations_are_admitted() {
        let program = musicalqlang::compile(include_str!("../docs/development/C438/table-ring.aud"), None).unwrap();
        let plan = Plan::lower_with_delays(&program, crate::plan::DelayPolicy::Ring).unwrap();
        assert_eq!(crate::module::identity_version(&plan), 9);
        assert_eq!(plan.tables.iter().map(Vec::len).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(plan.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [17, 3]);
        assert!(encode_f32_ring(&plan).err().expect("mixed ring-only plan refused").contains(TABLE_EMISSION_UNSUPPORTED));
        assert!(require_mono_table_plan(&plan).unwrap_err().contains(RING_EMISSION_UNSUPPORTED));

        let root = artifact_root().join("c438-table-ring");
        for (method, symbol, entry) in [
            ("tick", "mq_tick_v1", encode_table_tick(&plan).unwrap()),
            ("block", "mq_process_v1", encode_table_block(&plan).unwrap()),
        ] {
            assert_eq!(entry.relocations.len(), 2);
            check_assembled_text(&root.join(method), symbol, &entry.encoding);
        }
        let built = crate::artifact::build_table_native(&plan, &root.join("image")).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
        let audit = crate::table_audit::audit_object(&plan, &object).unwrap();
        let linked = crate::table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
        assert_eq!(linked.object, audit);
        assert_eq!(linked.resources.len(), 2);
        assert_eq!(audit.sites.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 1, 0, 1]);

        let mut tap = vec![0xf3, 0x0f, 0x10, 0x84, 0x81];
        tap.extend_from_slice(&((plan.ring_head_offset(0) + 4) as u32).to_le_bytes());
        let text = audit.text_file_offset as usize;
        let found = object[text..text + audit.text_size as usize].windows(tap.len())
            .position(|code| code == tap).unwrap();
        let displacement = text + found + 5;
        let mut crossed = object;
        crossed[displacement..displacement + 4].copy_from_slice(&((plan.ring_head_offset(1) + 4) as u32).to_le_bytes());
        let error = crate::table_audit::audit_object(&plan, &crossed).unwrap_err();
        fs::write(root.join("refused-crossed-history.obj"), crossed).unwrap();
        fs::write(root.join("refused-crossed-history.txt"), &error).unwrap();
        assert!(error.contains("instruction mismatch"));
    }

    #[test]
    fn c505_allocated_tables_and_ring_pressure_match_independent_assembly() {
        let source = include_str!("../docs/development/C505/pressure.aud");
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = Plan::lower_with_delays(&program, crate::plan::DelayPolicy::Ring).unwrap();
        assert_eq!(plan.delays.iter().map(|ring| ring.capacity).collect::<Vec<_>>(), [17, 3]);
        let phase = plan.values.iter().find_map(|value| match value.instruction {
            Instruction::TableCycle { phase, .. } => Some(phase),
            _ => None,
        }).unwrap();
        assert!(plan.values.iter().any(|value| matches!(value.instruction,
            Instruction::Tap { delay: 0, distance } if distance == phase)));
        let (tick, block, report) = encode_allocated_tables(&plan).unwrap();
        assert!(report.spill_stores > 0 && report.spill_reloads > 0);
        assert_eq!(report.reserved_registers, ["xmm4", "xmm5"]);
        let entries = [("tick", "mq_tick_v1", &tick), ("block", "mq_process_v1", &block)];
        let root = artifact_root().join("c505-allocated-table-ring");
        for (name, symbol, entry) in entries {
            assert_eq!(entry.relocations.iter().map(|relocation| relocation.resource).collect::<Vec<_>>(), [0, 1, 1, 1]);
            check_assembled_text(&root.join(name), symbol, &entry.encoding);
        }
        let built = crate::artifact::build_allocated_table_native(&plan, &root.join("image")).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let code = fs::read(built.dll.with_extension("bin")).unwrap();
        let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
        let block_offset = ((tick.encoding.bytes.len() + 15) & !15) as u32;
        let query_offset = ((block_offset as usize + block.encoding.bytes.len() + 15) & !15) as u32;
        let canonical = crate::table_audit::AllocatedTableCode { text: &code, block_offset, query_offset };
        let linked = crate::table_audit::audit_allocated_linked(&plan, &object, &image, &map, canonical).unwrap();
        assert_eq!(linked.sites.len(), 8);
        assert_eq!(linked.resources.len(), 2);

        let first_history = ((plan.ring_head_offset(0) + 4) as u32).to_le_bytes();
        let crossed_history = ((plan.ring_head_offset(1) + 4) as u32).to_le_bytes();
        let tap = code.windows(9).position(|bytes| {
            bytes[..3] == [0xf3, 0x0f, 0x10] && bytes[3] & 0xc7 == 0x84
                && bytes[4] == 0x81 && bytes[5..] == first_history
        }).unwrap();
        let mut crossed = object.clone();
        let field = linked.object.text_file_offset as usize + tap + 5;
        crossed[field..field + 4].copy_from_slice(&crossed_history);
        let error = crate::table_audit::audit_allocated_object(&plan, &crossed, canonical).unwrap_err();
        assert!(error.contains("allocated code/descriptor differs"));
        fs::write(root.join("refused-crossed-history.obj"), crossed).unwrap();
        fs::write(root.join("refused-crossed-history.txt"), error).unwrap();
    }

    #[test]
    fn c441_allocated_float_table_entries_and_relocations_are_admitted() {
        let plan = crate::compile(include_str!("../docs/development/C441/float-tables.aud"), None).unwrap();
        assert_eq!(crate::module::identity_version(&plan), 9);
        let (tick, block, report) = encode_allocated_tables(&plan).unwrap();
        assert!(report.spill_stores > 0 && report.spill_reloads > 0);
        assert_eq!(report.reserved_registers, ["xmm4", "xmm5"]);
        let root = artifact_root().join("c441-float-tables");
        for (method, symbol, entry) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
            assert_eq!(entry.relocations.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 0, 1, 1]);
            check_assembled_text(&root.join(method), symbol, &entry.encoding);
        }
        let built = crate::artifact::build_allocated_table_native(&plan, &root.join("image")).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read(built.dll.with_extension("map")).unwrap();
        let proof = fs::read(built.dll.with_extension("table-audit.json")).unwrap();
        let metadata = fs::read(built.dll.with_extension("metadata.json")).unwrap();
        let reports = [fs::read(built.dll.with_extension("allocation.txt")).unwrap(),
            fs::read(built.dll.with_extension("allocation.json")).unwrap()];
        let reports = reports.each_ref().map(Vec::as_slice);
        crate::artifact::readmit_allocated_table(&plan, &object, &image, &map, &proof, &metadata, reports).unwrap();

        let text = u32::from_le_bytes(object[40..44].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(object[36..40].try_into().unwrap()) as usize;
        let min = object[text..text + size].windows(4)
            .position(|code| code[..3] == [0xf3, 0x0f, 0x5d] && code[3] >= 0xc0).unwrap();
        let mut wrong = object;
        wrong[text + min + 2] = 0x5f;
        let error = crate::artifact::readmit_allocated_table(&plan, &wrong, &image, &map, &proof, &metadata, reports).unwrap_err();
        fs::write(root.join("refused-min-as-max.obj"), wrong).unwrap();
        fs::write(root.join("refused-min-as-max.txt"), &error).unwrap();
        assert!(error.contains("exact Plan encoding"));

    }

    #[test]
    fn c443_allocated_integer_table_entries_and_context_restores_are_admitted() {
        let plan = crate::compile(include_str!("../docs/development/C443/integer-tables.aud"), None).unwrap();
        assert_eq!(plan.state_types, [ScalarType::I32; 10]);
        assert_eq!(crate::module::identity_version(&plan), 9);
        let (tick, block, report) = encode_allocated_tables(&plan).unwrap();
        assert!(report.spill_stores > 0 && report.spill_reloads > 0);
        let root = artifact_root().join("c443-integer-tables");
        for (method, symbol, entry) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
            assert_eq!(entry.relocations.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 0, 1, 1]);
            assert_eq!(entry.encoding.bytes.windows(3).filter(|code| *code == [0x4c, 0x89, 0xc1]).count(), 3);
            check_assembled_text(&root.join(method), symbol, &entry.encoding);
        }
        let built = crate::artifact::build_allocated_table_native(&plan, &root.join("image")).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read(built.dll.with_extension("map")).unwrap();
        let proof = fs::read(built.dll.with_extension("table-audit.json")).unwrap();
        let metadata = fs::read(built.dll.with_extension("metadata.json")).unwrap();
        let reports = [fs::read(built.dll.with_extension("allocation.txt")).unwrap(),
            fs::read(built.dll.with_extension("allocation.json")).unwrap()];
        let reports = reports.each_ref().map(Vec::as_slice);
        crate::artifact::readmit_allocated_table(&plan, &object, &image, &map, &proof, &metadata, reports).unwrap();
        let text = u32::from_le_bytes(object[40..44].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(object[36..40].try_into().unwrap()) as usize;
        let restore = object[text..text + size].windows(3).position(|code| code == [0x4c, 0x89, 0xc1]).unwrap();
        let mut wrong = object;
        wrong[text + restore] = 0x44;
        let error = crate::artifact::readmit_allocated_table(&plan, &wrong, &image, &map, &proof, &metadata, reports).unwrap_err();
        fs::write(root.join("refused-truncated-context.obj"), wrong).unwrap();
        fs::write(root.join("refused-truncated-context.txt"), &error).unwrap();
        assert!(error.contains("exact Plan encoding"));
    }

    #[test]
    fn c447_scalar_allocated_numeric_images_and_reports_are_admitted() {
        for (name, source) in [
            ("float", include_str!("../docs/development/C418/scalar-numeric.aud")),
            ("integer", include_str!("../docs/development/C422/scalar-integer.aud")),
        ] {
            let plan = crate::compile(source, None).unwrap();
            let root = artifact_root().join(format!("c447-{name}"));
            let (tick, block, report) = encode_allocated_entries(&plan).unwrap();
            assert!(report.spill_stores > 0 && report.spill_reloads > 0);
            for (method, symbol, entry) in [("tick", "mq_tick_v1", &tick), ("block", "mq_process_v1", &block)] {
                check_assembled_text(&root.join(method), symbol, entry);
            }
            let built = crate::artifact::build(&plan, crate::artifact::Backend::NativeAllocated, &root.join("image"), 3).unwrap();
            let object = fs::read(&built.object).unwrap();
            let image = fs::read(&built.dll).unwrap();
            let text = fs::read(built.dll.with_extension("bin")).unwrap();
            let metadata = fs::read(built.dll.with_extension("metadata.json")).unwrap();
            let allocation = fs::read(built.dll.with_extension("allocation.txt")).unwrap();
            let json = fs::read(built.dll.with_extension("allocation.json")).unwrap();
            let readmit = |object: &[u8], image: &[u8], allocation: &[u8]| {
                crate::artifact::readmit_allocated_numeric(&plan, 3, object, image, &metadata, [allocation, &json])
            };
            readmit(&object, &image, &allocation).unwrap();
            assert!(text.starts_with(&tick.bytes));
            assert_eq!(&text[tick.bytes.len()..tick.bytes.len() + block.bytes.len()], &block.bytes);

            let word_at = |file: &[u8], pos: usize| u32::from_le_bytes(file[pos..pos + 4].try_into().unwrap()) as usize;
            let convert = text.windows(4).position(|code| code[..3] == [0xf3, 0x0f, 0x2c] && code[3] >= 0xc0).unwrap();
            let mut altered_object = object.clone();
            altered_object[word_at(&object, 40) + convert + 2] = 0x2d;
            let error = readmit(&altered_object, &image, &allocation).unwrap_err();
            fs::write(root.join("refused-rounded.obj"), altered_object).unwrap();
            fs::write(root.join("refused-rounded-object.txt"), &error).unwrap();
            assert!(error.contains("object differs from the requested Plan encoding"));

            let pe = word_at(&image, 0x3c);
            let header = pe + 24 + u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
            assert_eq!(&image[header..header + 8], b".text\0\0\0");
            let mut altered_image = image.clone();
            altered_image[word_at(&image, header + 20) + convert + 2] = 0x2d;
            let error = readmit(&object, &altered_image, &allocation).unwrap_err();
            fs::write(root.join("refused-rounded.dll"), altered_image).unwrap();
            fs::write(root.join("refused-rounded-image.txt"), &error).unwrap();
            assert!(error.contains("text differs from the object"));

            let mut changed_report = allocation;
            changed_report.push(b'\n');
            let error = readmit(&object, &image, &changed_report).unwrap_err();
            fs::write(root.join("refused-allocation.report"), changed_report).unwrap();
            fs::write(root.join("refused-allocation.txt"), &error).unwrap();
            assert!(error.contains("reports differ from the admitted Plan"));
        }
    }
}
