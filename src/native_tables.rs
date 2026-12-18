//! C029 dedicated internal scratch table storage. No ordinary emitter admission.
use super::{u16le, u32le, Encoding};
use crate::{plan::Plan, Result};
use std::collections::HashSet;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRelocation {
    /// Offset of the four-byte RIP-relative LEA displacement in the code section.
    pub offset: u32,
    pub resource: u32,
}

pub struct TableEncoding {
    pub encoding: Encoding,
    pub relocations: Vec<TableRelocation>,
}

impl std::fmt::Debug for TableEncoding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableEncoding").field("code_bytes", &self.encoding.bytes.len())
            .field("relocations", &self.relocations).finish()
    }
}

/// EAX stays a signed 32-bit index until both clamps finish. The only indexed
/// address is the following [R8 + RAX*4] load. All other ABI registers stay intact.
pub(super) fn emit_read(e: &mut Encoding, resource: u32, index: u32, maximum: u32) -> usize {
    e.eax_load(index);
    emit_clamped_index(e, maximum);
    emit_table_load(e, resource, 0)
}

fn emit_clamped_index(e: &mut Encoding, maximum: u32) {
    e.instruction(&[0x45, 0x31, 0xc0], "xor r8d, r8d");
    e.instruction(&[0x85, 0xc0], "test eax, eax");
    e.instruction(&[0x41, 0x0f, 0x48, 0xc0], "cmovs eax, r8d");
    let mut bound = vec![0x41, 0xb8];
    bound.extend_from_slice(&maximum.to_le_bytes());
    e.instruction(&bound, &format!("mov r8d, {maximum}"));
    e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
    e.instruction(&[0x41, 0x0f, 0x4f, 0xc0], "cmovg eax, r8d");
}

/// The verified table length is strictly positive and at most 65,536. Signed
/// i32 division by that length cannot trap. Correct the signed remainder
/// before forming the address, and restore the full parameter pointer in RDX.
pub(super) fn emit_wrapped_read(e: &mut Encoding, resource: u32, index: u32, length: u32) -> usize {
    emit_wrapped_index(e, index, length);
    restore_parameter_pointer(e, 4);
    emit_table_load(e, resource, 0)
}

fn emit_wrapped_index(e: &mut Encoding, index: u32, length: u32) {
    e.eax_load(index);
    save_parameter_pointer(e, 4);
    emit_wrapped_remainder(e, length);
}

fn emit_wrapped_remainder(e: &mut Encoding, length: u32) {
    e.instruction(&[0x99], "cdq");
    load_table_length(e, length);
    e.instruction(&[0x41, 0xf7, 0xf8], "idiv r8d");
    e.instruction(&[0x42, 0x8d, 0x04, 0x02], "lea eax, [rdx + r8]");
    e.instruction(&[0x85, 0xd2], "test edx, edx");
    e.instruction(&[0x0f, 0x49, 0xc2], "cmovns eax, edx");
}

fn load_table_length(e: &mut Encoding, length: u32) {
    let mut bytes = vec![0x41, 0xb8];
    bytes.extend_from_slice(&length.to_le_bytes());
    e.instruction(&bytes, &format!("mov r8d, {length}"));
}

fn save_parameter_pointer(e: &mut Encoding, register: u8) {
    e.instruction(&[0x66, 0x48, 0x0f, 0x6e, 0xc2 | (register << 3)], &format!("movq xmm{register}, rdx"));
}

fn restore_parameter_pointer(e: &mut Encoding, register: u8) {
    e.instruction(&[0x66, 0x48, 0x0f, 0x7e, 0xc2 | (register << 3)], &format!("movq rdx, xmm{register}"));
}

fn emit_table_base(e: &mut Encoding, resource: u32) -> usize {
    let relocation = e.bytes.len() + 3;
    e.instruction(&[0x4c, 0x8d, 0x05, 0, 0, 0, 0], &format!("lea r8, [rip + mq_table_{resource}]"));
    relocation
}

fn emit_table_load(e: &mut Encoding, resource: u32, register: u8) -> usize {
    let relocation = emit_table_base(e, resource);
    e.instruction(&[0xf3, 0x41, 0x0f, 0x10, 0x04 | (register << 3), 0x80],
        &format!("movss xmm{register}, dword ptr [r8 + rax*4]"));
    relocation
}

/// EAX holds the source index. The allocator has released the result register
/// before entry, so it can carry the full parameter pointer across IDIV.
pub(super) fn emit_allocated_read(e: &mut Encoding, resource: u32, length: u32, register: u8, wrap: bool) -> usize {
    if wrap {
        save_parameter_pointer(e, register);
        emit_wrapped_remainder(e, length);
        restore_parameter_pointer(e, register);
    } else {
        emit_clamped_index(e, length - 1);
    }
    emit_table_load(e, resource, register)
}

fn compare_eax_word(e: &mut Encoding, bound: u32) {
    let mut bytes = vec![0x3d];
    bytes.extend_from_slice(&bound.to_le_bytes());
    e.instruction(&bytes, &format!("cmp eax, {bound:#x}"));
}

pub(super) fn emit_lerp(
    e: &mut Encoding, resource: u32, index: u32, fraction: u32, length: u32, entry: &str,
) -> Result<usize> {
    let label = format!(".Llerp_{entry}_{}", e.bytes.len());
    emit_wrapped_index(e, index, length);
    let relocation = emit_lerp_cells(e, resource);
    e.eax_load(fraction);
    emit_lerp_result(e, &label, 0, 1, None)?;
    Ok(relocation)
}

/// EAX holds an admitted first cell and R8D holds the positive resource length.
fn emit_lerp_cells(e: &mut Encoding, resource: u32) -> usize {
    emit_next_index(e);
    let relocation = emit_table_load(e, resource, 0);
    e.instruction(&[0xf3, 0x41, 0x0f, 0x10, 0x0c, 0x90], "movss xmm1, dword ptr [r8 + rdx*4]");
    restore_parameter_pointer(e, 4);
    relocation
}

fn emit_next_index(e: &mut Encoding) {
    // The successor is at most length. Keep it only when the comparison borrows.
    e.instruction(&[0x8d, 0x50, 0x01], "lea edx, [rax + 1]");
    e.instruction(&[0x44, 0x39, 0xc2], "cmp edx, r8d");
    e.instruction(&[0x45, 0x19, 0xc0], "sbb r8d, r8d");
    e.instruction(&[0x44, 0x21, 0xc2], "and edx, r8d");
}

/// EAX holds the index; the fraction and both result registers are distinct.
pub(super) fn emit_allocated_lerp(
    e: &mut Encoding, resource: u32, length: u32, left: u8, right: u8, fraction: u8,
) -> Result<usize> {
    let label = format!(".Llerp_allocated_{}", e.bytes.len());
    // Keep the full pointer in the right register until both addresses have
    // been resolved. Loading the successor into R8D consumes the table base.
    save_parameter_pointer(e, right);
    emit_wrapped_remainder(e, length);
    emit_allocated_cells_and_lerp(e, resource, &label, left, right, fraction)
}

fn emit_allocated_cells_and_lerp(
    e: &mut Encoding, resource: u32, label: &str, left: u8, right: u8, fraction: u8,
) -> Result<usize> {
    emit_next_index(e);
    let relocation = emit_table_load(e, resource, left);
    e.instruction(&[0x45, 0x8b, 0x04, 0x90], "mov r8d, dword ptr [r8 + rdx*4]");
    restore_parameter_pointer(e, right);
    e.instruction(&[0x66, 0x41, 0x0f, 0x6e, 0xc0 | (right << 3)], &format!("movd xmm{right}, r8d"));
    e.instruction(&[0x66, 0x0f, 0x7e, 0xc0 | (fraction << 3)], &format!("movd eax, xmm{fraction}"));
    emit_lerp_result(e, label, left, right, Some(fraction))?;
    Ok(relocation)
}

/// EAX contains the fraction bits. The two SIMD registers hold the raw cells.
fn emit_lerp_result(e: &mut Encoding, label: &str, left: u8, right: u8, fraction: Option<u8>) -> Result<()> {
    let blend = format!("{label}_blend");
    let done = format!("{label}_done");
    // The unsigned word interval contains exactly positive normal fractions.
    compare_eax_word(e, 0x0080_0000);
    let underflow = e.relative_branch(&[0x0f, 0x82], "jb", &done);
    compare_eax_word(e, 0x7f80_0000);
    let invalid = e.relative_branch(&[0x0f, 0x83], "jae", &done);
    compare_eax_word(e, 0x3f80_0000);
    let interior = e.relative_branch(&[0x0f, 0x82], "jb", &blend);
    e.instruction(&[0x0f, 0x28, 0xc0 | (left << 3) | right], &format!("movaps xmm{left}, xmm{right}"));
    let second = e.relative_branch(&[0xe9], "jmp", &done);

    e.resolve_branch(interior, e.bytes.len())?;
    writeln!(e.assembly, "{blend}:").unwrap();
    if fraction.is_none() {
        e.instruction(&[0x66, 0x0f, 0x6e, 0xe0], "movd xmm4, eax");
    }
    let fraction = fraction.unwrap_or(4);
    e.instruction(&[0x66, 0x0f, 0x7e, 0xc0 | (left << 3)], &format!("movd eax, xmm{left}"));
    e.instruction(&[0x66, 0x41, 0x0f, 0x7e, 0xc0 | (right << 3)], &format!("movd r8d, xmm{right}"));
    e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
    let equal = e.branch(true, &done);
    for (opcode, name, destination, source) in [
        (0x5c, "subss", right, left),
        (0x59, "mulss", right, fraction),
        (0x58, "addss", left, right),
    ] {
        e.instruction(&[0xf3, 0x0f, opcode, 0xc0 | (destination << 3) | source],
            &format!("{name} xmm{destination}, xmm{source}"));
    }
    for fixup in [underflow, invalid, second, equal] {
        e.resolve_branch(fixup, e.bytes.len())?;
    }
    writeln!(e.assembly, "{done}:").unwrap();
    Ok(())
}

pub(super) fn emit_cycle(
    e: &mut Encoding, resource: u32, phase: u32, length: u32, entry: &str,
) -> Result<usize> {
    let label = format!(".Lcycle_{entry}_{}", e.bytes.len());
    e.eax_load(phase);
    emit_cycle_position(e, &label, length, CycleRegisters { left: 0, right: 1, fraction: 5, pointer: Some(4) })?;
    let relocation = emit_lerp_cells(e, resource);
    e.instruction(&[0x66, 0x0f, 0x7e, 0xe8], "movd eax, xmm5");
    emit_lerp_result(e, &label, 0, 1, None)?;
    Ok(relocation)
}

pub(super) fn emit_allocated_cycle(
    e: &mut Encoding, resource: u32, length: u32, left: u8, right: u8, fraction: u8,
) -> Result<usize> {
    let label = format!(".Lcycle_allocated_{}", e.bytes.len());
    emit_cycle_position(e, &label, length, CycleRegisters { left, right, fraction, pointer: None })?;
    save_parameter_pointer(e, right);
    emit_allocated_cells_and_lerp(e, resource, &label, left, right, fraction)
}

struct CycleRegisters { left: u8, right: u8, fraction: u8, pointer: Option<u8> }

fn xmm_modrm(destination: u8, source: u8) -> u8 {
    0xc0 | (destination << 3) | source
}

/// EAX enters with raw phase bits. Return an in-range first index in EAX,
/// length in R8D and the fraction in its assigned register.
fn emit_cycle_position(
    e: &mut Encoding, label: &str, length: u32, registers: CycleRegisters,
) -> Result<()> {
    let CycleRegisters { left, right, fraction, pointer } = registers;
    let floor = format!("{label}_floor");
    let wrapped = format!("{label}_wrapped");
    let positioned = format!("{label}_positioned");

    if let Some(pointer) = pointer {
        save_parameter_pointer(e, pointer);
        e.instruction(&[0x31, 0xd2], "xor edx, edx");
    }
    e.instruction(&[0x41, 0x89, 0xc0], "mov r8d, eax");
    e.instruction(&[0x41, 0x81, 0xe0, 0xff, 0xff, 0xff, 0x7f], "and r8d, 0x7fffffff");
    e.instruction(&[0x41, 0x81, 0xe8, 0, 0, 0x80, 0], "sub r8d, 0x00800000");
    e.instruction(&[0x41, 0x81, 0xf8, 0, 0, 0x80, 0x4a], "cmp r8d, 0x4a800000");
    // Subtracting MIN_NORMAL makes a single unsigned comparison establish
    // the admitted magnitude interval [MIN_NORMAL, 2^23).
    if pointer.is_some() {
        e.instruction(&[0x0f, 0x43, 0xc2], "cmovae eax, edx");
    } else {
        // SBB makes the compare's carry flag an all-ones mask for valid phases.
        // This path keeps the parameter pointer in RDX until the table loads.
        e.instruction(&[0x45, 0x19, 0xc0], "sbb r8d, r8d");
        e.instruction(&[0x44, 0x21, 0xc0], "and eax, r8d");
    }
    e.instruction(&[0x66, 0x0f, 0x6e, xmm_modrm(left, 0)], &format!("movd xmm{left}, eax"));
    e.instruction(&[0x25, 0, 0, 0, 0x80], "and eax, 0x80000000");
    e.instruction(&[0x0d, 0, 0, 0, 0x4b], "or eax, 0x4b000000");
    e.instruction(&[0x66, 0x0f, 0x6e, xmm_modrm(right, 0)], &format!("movd xmm{right}, eax"));
    e.instruction(&[0x0f, 0x28, xmm_modrm(fraction, left)], &format!("movaps xmm{fraction}, xmm{left}"));
    e.instruction(&[0xf3, 0x0f, 0x58, xmm_modrm(fraction, right)], &format!("addss xmm{fraction}, xmm{right}"));
    e.instruction(&[0xf3, 0x0f, 0x5c, xmm_modrm(fraction, right)], &format!("subss xmm{fraction}, xmm{right}"));
    e.instruction(&[0xb8, 0, 0, 0x80, 0x3f], "mov eax, 0x3f800000");
    e.instruction(&[0x66, 0x0f, 0x6e, xmm_modrm(right, 0)], &format!("movd xmm{right}, eax"));
    e.instruction(&[0x0f, 0x2e, xmm_modrm(fraction, left)], &format!("ucomiss xmm{fraction}, xmm{left}"));
    let already_floor = e.relative_branch(&[0x0f, 0x86], "jbe", &floor);
    e.instruction(&[0xf3, 0x0f, 0x5c, xmm_modrm(fraction, right)], &format!("subss xmm{fraction}, xmm{right}"));
    e.resolve_branch(already_floor, e.bytes.len())?;
    writeln!(e.assembly, "{floor}:").unwrap();
    e.instruction(&[0xf3, 0x0f, 0x5c, xmm_modrm(left, fraction)], &format!("subss xmm{left}, xmm{fraction}"));
    e.instruction(&[0x0f, 0x2e, xmm_modrm(left, right)], &format!("ucomiss xmm{left}, xmm{right}"));
    let below_one = e.relative_branch(&[0x0f, 0x82], "jb", &wrapped);
    e.instruction(&[0x0f, 0x57, xmm_modrm(left, left)], &format!("xorps xmm{left}, xmm{left}"));
    e.resolve_branch(below_one, e.bytes.len())?;
    writeln!(e.assembly, "{wrapped}:").unwrap();

    load_table_length(e, length);
    e.instruction(&[0xf3, 0x41, 0x0f, 0x2a, xmm_modrm(right, 0)], &format!("cvtsi2ss xmm{right}, r8d"));
    e.instruction(&[0xf3, 0x0f, 0x59, xmm_modrm(left, right)], &format!("mulss xmm{left}, xmm{right}"));
    e.instruction(&[0x66, 0x0f, 0x7e, xmm_modrm(left, 0)], &format!("movd eax, xmm{left}"));
    // The unsigned f32 word check admits [0, length) before truncation.
    compare_eax_word(e, (length as f32).to_bits());
    let in_range = e.relative_branch(&[0x0f, 0x82], "jb", &positioned);
    e.instruction(&[0x0f, 0x57, xmm_modrm(left, left)], &format!("xorps xmm{left}, xmm{left}"));
    e.resolve_branch(in_range, e.bytes.len())?;
    writeln!(e.assembly, "{positioned}:").unwrap();
    e.instruction(&[0xf3, 0x0f, 0x2c, xmm_modrm(0, left)], &format!("cvttss2si eax, xmm{left}"));
    e.instruction(&[0xf3, 0x0f, 0x2a, xmm_modrm(right, 0)], &format!("cvtsi2ss xmm{right}, eax"));
    e.instruction(&[0xf3, 0x0f, 0x5c, xmm_modrm(left, right)], &format!("subss xmm{left}, xmm{right}"));
    e.instruction(&[0x0f, 0x28, xmm_modrm(fraction, left)], &format!("movaps xmm{fraction}, xmm{left}"));
    Ok(())
}

fn align_four(value: u32) -> Result<u32> {
    value.checked_add(3).map(|n| n & !3).ok_or_else(|| "native table COFF alignment overflow".into())
}

fn section(out: &mut Vec<u8>, name: &[u8; 8], size: u32, raw: u32, relocations: u32, count: u16, flags: u32) {
    out.extend_from_slice(name);
    u32le(out, 0); u32le(out, 0);
    u32le(out, size); u32le(out, raw); u32le(out, relocations); u32le(out, 0);
    u16le(out, count); u16le(out, 0); u32le(out, flags);
}

/// Emit every admitted resource in declaration order as a distinct readonly/NX
/// extent, including unreferenced resources. Resource symbols are external data
/// symbols; only the caller's three function symbols are exported by the linker.
pub fn coff_with_tables(plan: &Plan, code: &[u8], symbols: &[(&str, u32)], relocations: &[TableRelocation]) -> Result<Vec<u8>> {
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.tables.is_empty() { return Err("native table COFF requires declared resources".into()); }
    let code_size = u32::try_from(code.len()).map_err(|_| "native table code exceeds COFF bounds")?;
    let count = u16::try_from(relocations.len()).map_err(|_| "native table COFF relocation count exceeds ordinary bounds")?;
    let function_count = u32::try_from(symbols.len()).map_err(|_| "native table COFF function count overflow")?;
    let symbol_count = symbols.len().checked_add(plan.tables.len()).and_then(|n| u32::try_from(n).ok())
        .ok_or("native table COFF symbol count overflow")?;
    let mut seen = HashSet::new();
    let mut records = Vec::with_capacity(symbol_count as usize);
    for (name, offset) in symbols {
        if name.is_empty() || name.as_bytes().contains(&0) || *offset >= code_size || !seen.insert((*name).to_owned()) {
            return Err("invalid or duplicate native table COFF function symbol".into());
        }
        records.push(((*name).to_owned(), *offset, 1u16, 0x20u16));
    }
    if symbols.is_empty() { return Err("native table COFF requires function symbols".into()); }
    let mut data = Vec::new();
    for (id, table) in plan.tables.iter().enumerate() {
        let offset = u32::try_from(data.len()).map_err(|_| "native table COFF resource offset overflow")?;
        let name = format!("mq_table_{id}");
        if !seen.insert(name.clone()) { return Err("native table COFF resource/function symbol collision".into()); }
        records.push((name, offset, 2u16, 0u16));
        for word in table { u32le(&mut data, *word); }
    }
    let mut previous_end = 0u32;
    for relocation in relocations {
        let end = relocation.offset.checked_add(4).ok_or("native table COFF relocation extent overflow")?;
        if relocation.resource as usize >= plan.tables.len() || relocation.offset < 3 || end > code_size
            || relocation.offset < previous_end || !code[relocation.offset as usize - 3..relocation.offset as usize].starts_with(&[0x4c, 0x8d, 0x05])
            || code[relocation.offset as usize..end as usize].iter().any(|byte| *byte != 0) {
            return Err("invalid, overlapping or out-of-order native table COFF relocation".into());
        }
        previous_end = end;
    }
    let data_size = u32::try_from(data.len()).map_err(|_| "native table COFF resource extent overflow")?;
    let data_start = align_four(100u32.checked_add(code_size).ok_or("native table COFF code extent overflow")?)?;
    let relocation_start = data_start.checked_add(data_size).ok_or("native table COFF data extent overflow")?;
    let symbol_start = relocation_start.checked_add(u32::from(count).checked_mul(10).ok_or("native table COFF relocation bytes overflow")?)
        .ok_or("native table COFF symbol offset overflow")?;
    let mut strings = vec![0u8; 4];
    let mut names = Vec::with_capacity(records.len());
    for (name, _, _, _) in &records {
        names.push(u32::try_from(strings.len()).map_err(|_| "native table COFF string offset overflow")?);
        strings.extend_from_slice(name.as_bytes()); strings.push(0);
    }
    let string_size = u32::try_from(strings.len()).map_err(|_| "native table COFF string table overflow")?;
    strings[..4].copy_from_slice(&string_size.to_le_bytes());
    let total = symbol_count.checked_mul(18).and_then(|n| symbol_start.checked_add(n)).and_then(|n| n.checked_add(string_size))
        .ok_or("native table COFF total extent overflow")?;
    let mut out = Vec::with_capacity(total as usize);
    u16le(&mut out, 0x8664); u16le(&mut out, 2); u32le(&mut out, 0);
    u32le(&mut out, symbol_start); u32le(&mut out, symbol_count); u16le(&mut out, 0); u16le(&mut out, 0);
    section(&mut out, b".text\0\0\0", code_size, 100, if count == 0 { 0 } else { relocation_start }, count, 0x6050_0020);
    section(&mut out, b".rdata\0\0", data_size, data_start, 0, 0, 0x4030_0040);
    out.extend_from_slice(code); out.resize(data_start as usize, 0); out.extend_from_slice(&data);
    for relocation in relocations {
        u32le(&mut out, relocation.offset);
        u32le(&mut out, function_count.checked_add(relocation.resource).ok_or("native table COFF relocation symbol overflow")?);
        u16le(&mut out, 0x0004);
    }
    for ((_, value, owner, kind), name) in records.iter().zip(names) {
        u32le(&mut out, 0); u32le(&mut out, name); u32le(&mut out, *value);
        u16le(&mut out, *owner); u16le(&mut out, *kind); out.extend_from_slice(&[2, 0]);
    }
    out.extend_from_slice(&strings);
    if out.len() != total as usize { return Err("native table COFF final extent differs".into()); }
    Ok(out)
}
