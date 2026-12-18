use crate::plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, Plan, FP_MODE};
use crate::Result;
use std::fmt::Write;

#[path = "native_alloc.rs"]
mod allocated;
pub use allocated::{allocation_report, encode_allocated, encode_block_allocated, AllocationReport};

#[path = "native_tables.rs"]
mod tables;
pub use tables::{coff_with_tables, TableEncoding, TableRelocation};

pub(crate) const TABLE_EMISSION_UNSUPPORTED: &str = "table-bearing machine emission is unsupported in C028; immutable storage and address qualification are pending; no fallback";

/// Resource admission/reference evaluation is separate from machine emission.
/// Check the complete vector, including unused or folded table declarations.
pub(crate) fn require_table_free(plan: &Plan) -> Result<()> {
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
        bytes.extend_from_slice(&offset.to_le_bytes());
        let destination = if wide { register_name(reg).to_owned() } else { format!("r{reg}d") };
        let size = if wide { "qword" } else { "dword" };
        self.instruction(&bytes, &format!("mov {destination}, {size} ptr [{} + {offset}]", register_name(base)));
    }

    fn branch(&mut self, equal: bool, label: &str) -> usize {
        let fixup = self.bytes.len() + 2;
        self.instruction(&[0x0f, if equal { 0x84 } else { 0x85 }, 0, 0, 0, 0],
            &format!("{{disp32}} {} {label}", if equal { "je" } else { "jne" }));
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
        1 => "rcx", 2 => "rdx", 8 => "r8", 9 => "r9", 10 => "r10", 11 => "r11",
        _ => unreachable!("unsupported native memory register"),
    }
}

pub fn encode(plan: &Plan) -> Result<Encoding> {
    require_table_free(plan)?;
    plan.verify()?;
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_tick_v1\nmq_tick_v1:\n".into() };
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    emit_tick_body(plan, &mut e)?;
    e.mxcsr(true, plan.saved_mode_offset());
    e.instruction(&[0xc3], "ret");
    Ok(e)
}

pub(crate) fn emit_tick_body(plan: &Plan, e: &mut Encoding) -> Result<()> {
    crate::completion::require_none(plan)?;
    emit_tick_body_offsets(plan, e, |value| plan.scratch_offset(value));
    Ok(())
}

pub(crate) fn emit_tick_body_compact(plan: &Plan, e: &mut Encoding, context: &crate::compact::Context) -> Result<()> {
    crate::completion::require_none(plan)?;
    emit_tick_body_offsets(plan, e, |value| context.offsets[value]);
    Ok(())
}

fn emit_tick_body_offsets(plan: &Plan, e: &mut Encoding, scratch_offset: impl Fn(usize) -> u32) {
    emit_tick_body_offsets_with_tables(plan, e, scratch_offset, |_, _, _| {
        unreachable!("table-bearing native emission is guarded")
    }, None);
}

fn emit_tick_body_offsets_with_tables(plan: &Plan, e: &mut Encoding, scratch_offset: impl Fn(usize) -> u32,
    mut table_read: impl FnMut(&mut Encoding, u32, u32),
    before_commits: Option<&mut dyn FnMut(&mut Encoding, &dyn Fn(usize) -> u32)>) {
    for (i, v) in plan.values.iter().enumerate() {
        let out = scratch_offset(i);
        match v.instruction {
            Instruction::Constant(bits) => { e.immediate(bits, out); continue; }
            Instruction::BoolConstant(value) => { e.immediate(u32::from(value), out); continue; }
            Instruction::IntConstant(value) => { e.immediate(value as u32, out); continue; }
            Instruction::Input => { e.store(2, out); continue; }
            Instruction::SampleRate => { e.store(3, out); continue; }
            Instruction::TableRead { resource, index } => table_read(e, resource, scratch_offset(index)),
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
    if let Some(capture) = before_commits { capture(e, &scratch_offset); }
    for (slot, value) in &plan.writes {
        e.load(0, 1, scratch_offset(*value));
        e.store(0, (*slot * 4) as u32);
    }
    e.load(0, 1, scratch_offset(plan.output));
}

pub fn encode_block(plan: &Plan) -> Result<Encoding> {
    require_table_free(plan)?;
    plan.verify()?;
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
    emit_tick_body(plan, &mut e)?;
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

/// Emit one certified Legacy sample, capturing evaluated observations before commits.
/// Public wrappers retain ownership of their buffers, loop, FP scope and publication.
pub(crate) fn emit_completion_tick_body(plan: &Plan, layout: &crate::public::Layout,
    e: &mut Encoding) -> Result<()> {
    let spec = crate::completion_body::admit(plan, layout)?;
    let completion = plan.completion.ok_or("completion tick requires an observation")?;
    let mut capture = |e: &mut Encoding, scratch: &dyn Fn(usize) -> u32| {
        // These are already evaluated DAG words, captured before any state commit.
        // Integer moves preserve raw token payloads, including signaling NaNs.
        e.eax_load(scratch(completion.complete));
        e.instruction(&[0xd1, 0xe0], "shl eax, 1");
        e.instruction(&[0x83, 0xc8, 0x01], "or eax, 1");
        e.eax_store(spec.report_offset);
        e.eax_load(scratch(completion.on_token));
        e.eax_store(spec.report_offset + 4);
        e.eax_load(scratch(completion.off_token));
        e.eax_store(spec.report_offset + 8);
        e.immediate(0, spec.report_offset + 12);
    };
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |_, _, _| {
        unreachable!("certified completion body is table-free")
    }, Some(&mut capture));
    Ok(())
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
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.tables.is_empty() { return Err("native table encoding requires declared resources".into()); }
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_tick_v1\nmq_tick_v1:\n".into() };
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    let relocations = emit_table_body(plan, &mut e)?;
    e.mxcsr(true, plan.saved_mode_offset());
    e.instruction(&[0xc3], "ret");
    Ok(TableEncoding { encoding: e, relocations })
}

/// R8 is descriptor-only in the prologue and table-base scratch after its last load.
pub fn encode_table_block(plan: &Plan) -> Result<TableEncoding> {
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.tables.is_empty() { return Err("native table encoding requires declared resources".into()); }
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
    let relocations = emit_table_body(plan, &mut e)?;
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

fn emit_table_body(plan: &Plan, e: &mut Encoding) -> Result<Vec<TableRelocation>> {
    let mut sites = Vec::new();
    emit_tick_body_offsets_with_tables(plan, e, |value| plan.scratch_offset(value), |e, resource, index| {
        let maximum = (plan.tables[resource as usize].len() - 1) as u32;
        let offset = tables::emit_read(e, resource, index, maximum);
        sites.push((offset, resource));
    }, None);
    sites.into_iter().map(|(offset, resource)| {
        Ok(TableRelocation { offset: u32::try_from(offset).map_err(|_| "native table relocation offset exceeds COFF bounds")?, resource })
    }).collect()
}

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
        Plan { completion: None, tables: vec![], name: "TypedEncoder".into(), has_input: true,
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
        Plan { completion: None, tables: vec![], name: "IntegerStateEncoder".into(), has_input: true,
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
}
