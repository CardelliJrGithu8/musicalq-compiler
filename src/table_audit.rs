//! Independent, bounded admission of C029's explicit native-table object/image.
//! Scratch bodies are decoded independently. The allocated route binds the
//! complete emitted body and independently decodes its table-address sites.
//! COFF/PE fields follow the Microsoft PE/COFF specification; map rows follow
//! LLVM 22.1.8 lld/COFF/MapFile.cpp. This module never links or loads bytes.
use crate::{module, plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, PairOp, Plan, ScalarType, UnaryOp, FP_MODE}, Result};
use std::collections::{BTreeMap, BTreeSet};

#[path = "table_audit_public_events.rs"]
mod public_events;
#[path = "table_audit_stereo.rs"]
mod stereo;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c229_native_stereo_image.rs"]
mod stereo_image;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c235_native_stereo_event_image.rs"]
mod stereo_event_image;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c238_native_stereo_mixed_tables.rs"]
mod stereo_mixed_tables;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c379_allocated_table_image.rs"]
mod allocated_table_image;

const TEXT_FLAGS: u32 = 0x6050_0020;
const DATA_FLAGS: u32 = 0x4030_0040;
const MAX_FILE: usize = 32 * 1024 * 1024;
const EXPORTS: [&str; 3] = ["mq_tick_v1", "mq_process_v1", "mq_query_v1"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceFacts { pub id: u32, pub word_count: u32, pub section_offset: u32, pub symbol_index: u32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadSite {
    pub resource: u32, pub value: usize, pub entry: &'static str,
    /// Start of the bounded index sequence. The field name predates wrapping.
    pub clamp_offset: u32, pub relocation_offset: u32,
    /// Plan scratch offsets. The allocated route carries both values in registers.
    pub index_offset: u32, pub output_offset: u32, pub upper_bound: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectFacts {
    pub resources: Vec<ResourceFacts>, pub sites: Vec<ReadSite>,
    pub tick_offset: u32, pub block_offset: u32, pub query_offset: u32,
    pub text_file_offset: u32, pub text_size: u32,
    pub rdata_file_offset: u32, pub rdata_size: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedResource { pub id: u32, pub rva: u32, pub file_offset: u32, pub bytes: u32, pub characteristics: u32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedSite { pub resource: u32, pub value: usize, pub entry: &'static str, pub field_rva: u32, pub target_rva: u32 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedFacts {
    pub object: ObjectFacts, pub resources: Vec<LinkedResource>, pub sites: Vec<LinkedSite>,
    pub image_base: u64, pub text_rva: u32, pub exports: Vec<(String, u32)>,
}

/// Table and publication facts for one ordinary public Native object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicTableFacts {
    pub process_offset: u32,
    pub body_start: u32,
    pub body_end: u32,
    pub state_reload_offset: u32,
    pub text_file_offset: u32,
    pub text_size: u32,
    pub rdata_file_offset: u32,
    pub resources: Vec<ResourceFacts>,
    pub sites: Vec<ReadSite>,
    pub events: Option<PublicEventTableFacts>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicEventTableFacts {
    pub query_offset: u32,
    pub process_offset: u32,
    pub body_start: u32,
    pub body_end: u32,
    pub state_reload_offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicLinkedTableFacts {
    pub object: PublicTableFacts,
    pub image_base: u64,
    pub text_rva: u32,
    pub exports: Vec<(String, u32)>,
    pub resources: Vec<LinkedResource>,
    pub sites: Vec<LinkedSite>,
    pub unwind_rva: u32,
    pub process_range: (u32, u32),
    pub event_unwind: Option<PublicLinkedEventUnwind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicLinkedEventUnwind {
    pub unwind_rva: u32,
    pub process_range: (u32, u32),
}

fn bad(detail: impl std::fmt::Display) -> String { format!("native table audit: {detail}") }
fn require(ok: bool, detail: &str) -> Result<()> { if ok { Ok(()) } else { Err(bad(detail)) } }
fn extent(bytes: &[u8], offset: usize, size: usize) -> Result<&[u8]> {
    bytes.get(offset..offset.checked_add(size).ok_or_else(|| bad("extent overflow"))?)
        .ok_or_else(|| bad("truncated byte extent"))
}
fn u16le(bytes: &[u8], offset: usize) -> Result<u16> { Ok(u16::from_le_bytes(extent(bytes, offset, 2)?.try_into().unwrap())) }
fn u32le(bytes: &[u8], offset: usize) -> Result<u32> { Ok(u32::from_le_bytes(extent(bytes, offset, 4)?.try_into().unwrap())) }
fn u64le(bytes: &[u8], offset: usize) -> Result<u64> { Ok(u64::from_le_bytes(extent(bytes, offset, 8)?.try_into().unwrap())) }
fn add(a: u32, b: u32) -> Result<u32> { a.checked_add(b).ok_or_else(|| bad("u32 extent overflow")) }

/// Compare the raw code report after a caller admits one of our canonical Native objects.
pub(crate) fn verify_native_text_sidecar(object: &[u8], text: &[u8]) -> Result<()> {
    require(extent(object,20,8)? == b".text\0\0\0", "Native object text section name")?;
    let size = u32le(object,36)? as usize;
    let offset = u32le(object,40)? as usize;
    if extent(object,offset,size)? != text {
        return Err("the stored Native text sidecar differs from the admitted object".into());
    }
    Ok(())
}

fn align16(value: usize) -> Result<usize> { value.checked_add(15).map(|n| n & !15).ok_or_else(|| bad("code alignment overflow")) }
fn c_string(bytes: &[u8], offset: usize, limit: usize) -> Result<&str> {
    let tail = extent(bytes, offset, limit)?;
    let size = tail.iter().position(|b| *b == 0).ok_or_else(|| bad("unterminated name"))?;
    std::str::from_utf8(&tail[..size]).map_err(|_| bad("non-UTF8 name"))
}

// Sequential consumption prevents an immediate word or descriptor payload
// from masquerading as an instruction.
#[derive(Clone, Copy)]
enum ReadKind { Clamp, Wrap, Lerp(usize), Cycle }

struct Code<'a> { bytes: &'a [u8], at: usize, sites: Vec<ReadSite> }

#[derive(Clone, Copy)]
struct RingAddress { base: u8, head: u32, history: u32 }

#[derive(Clone, Copy, PartialEq, Eq)]
enum TableSamples { Mono, MonoPublicRings, PublicScratch, CapturedInputs }

impl<'a> Code<'a> {
    fn take(&mut self, expected: &[u8]) -> Result<()> {
        require(extent(self.bytes, self.at, expected.len())? == expected,
            &format!("instruction mismatch at text+{}", self.at))?;
        self.at += expected.len(); Ok(())
    }
    fn mem(&mut self, prefix: &[u8], offset: u32) -> Result<()> { self.take(prefix)?; self.take(&offset.to_le_bytes()) }
    fn immediate(&mut self, offset: u32, value: u32) -> Result<()> { self.mem(&[0xc7, 0x81], offset)?; self.take(&value.to_le_bytes()) }
    fn load(&mut self, reg: u8, base: u8, offset: u32) -> Result<()> {
        if base >= 8 { self.mem(&[0xf3, 0x41, 0x0f, 0x10, 0x80 | (reg << 3) | (base & 7)], offset) }
        else { self.mem(&[0xf3, 0x0f, 0x10, 0x80 | (reg << 3) | base], offset) }
    }
    fn store(&mut self, reg: u8, base: u8, offset: u32) -> Result<()> {
        if base >= 8 { self.mem(&[0xf3, 0x41, 0x0f, 0x11, 0x80 | (reg << 3) | (base & 7)], offset) }
        else { self.mem(&[0xf3, 0x0f, 0x11, 0x80 | (reg << 3) | base], offset) }
    }
    fn mode(&mut self, plan: &Plan) -> Result<()> {
        self.mem(&[0x0f, 0xae, 0x99], plan.saved_mode_offset())?;
        self.immediate(plan.mode_offset(), FP_MODE)?;
        self.mem(&[0x0f, 0xae, 0x91], plan.mode_offset())
    }
    fn branch(&mut self, opcode: u8) -> Result<(usize, i32)> {
        self.relative_branch(&[0x0f, opcode])
    }
    fn relative_branch(&mut self, opcode: &[u8]) -> Result<(usize, i32)> {
        self.take(opcode)?;
        let displacement = u32le(self.bytes, self.at)? as i32;
        self.at += 4; Ok((self.at, displacement))
    }
    fn clamp_index(&mut self, upper: u32) -> Result<()> {
        self.take(&[0x45, 0x31, 0xc0, 0x85, 0xc0, 0x41, 0x0f, 0x48, 0xc0, 0x41, 0xb8])?;
        self.take(&upper.to_le_bytes())?;
        self.take(&[0x44, 0x39, 0xc0, 0x41, 0x0f, 0x4f, 0xc0])
    }
    fn wrap_index(&mut self, length: u32, saved: u8) -> Result<()> {
        self.take(&[0x66, 0x48, 0x0f, 0x6e, 0xc2 | (saved << 3), 0x99, 0x41, 0xb8])?;
        self.take(&length.to_le_bytes())?;
        self.take(&[0x41, 0xf7, 0xf8, 0x42, 0x8d, 0x04, 0x02, 0x85, 0xd2, 0x0f, 0x49, 0xc2])
    }
    fn next_index(&mut self) -> Result<()> {
        self.take(&[0x8d, 0x50, 1, 0x44, 0x39, 0xc2, 0x45, 0x19, 0xc0, 0x44, 0x21, 0xc2])
    }
    fn table(&mut self, plan: &Plan, value: usize, resource: u32, index: usize, entry: &'static str, kind: ReadKind) -> Result<()> {
        let start = self.at;
        let length = u32::try_from(plan.tables[resource as usize].len()).map_err(|_| bad("table bound"))?;
        require((1..=crate::plan::MAX_TABLE_ELEMENTS as u32).contains(&length), "positive table length")?;
        let upper = length - 1;
        self.mem(&[0x8b, 0x81], plan.scratch_offset(index))?;
        match kind {
            ReadKind::Clamp => self.clamp_index(upper)?,
            ReadKind::Wrap | ReadKind::Lerp(_) => {
                // Signed IDIV uses the exact positive resource length. The
                // corrected remainder lies in 0..length.
                self.wrap_index(length, 4)?;
            }
            ReadKind::Cycle => self.cycle_position(length)?,
        }
        let interpolated = matches!(kind, ReadKind::Lerp(_) | ReadKind::Cycle);
        if interpolated {
            // EDX = next if next < length, otherwise zero. The first bounded
            // index stays in EAX and both high halves are zero.
            self.next_index()?;
        } else if matches!(kind, ReadKind::Wrap) {
            self.take(&[0x66, 0x48, 0x0f, 0x7e, 0xe2])?;
        }
        self.take(&[0x4c, 0x8d, 0x05])?;
        let relocation = self.at;
        self.take(&[0, 0, 0, 0])?;
        self.take(&[0xf3, 0x41, 0x0f, 0x10, 0x04, 0x80])?;
        if interpolated {
            self.take(&[0xf3, 0x41, 0x0f, 0x10, 0x0c, 0x90, 0x66, 0x48, 0x0f, 0x7e, 0xe2])?;
            match kind {
                ReadKind::Lerp(fraction) => self.mem(&[0x8b, 0x81], plan.scratch_offset(fraction))?,
                ReadKind::Cycle => self.take(&[0x66, 0x0f, 0x7e, 0xe8])?,
                _ => unreachable!("only interpolation paths need a fraction"),
            }
            self.lerp_result()?;
        }
        self.store(0, 1, plan.scratch_offset(value))?;
        self.sites.push(ReadSite { resource, value, entry, clamp_offset: start as u32,
            relocation_offset: relocation as u32, index_offset: plan.scratch_offset(index),
            output_offset: plan.scratch_offset(value), upper_bound: upper }); Ok(())
    }
    fn skip(&mut self, opcode: u8, skipped: &[u8], description: &str) -> Result<()> {
        let (end, displacement) = self.branch(opcode)?;
        self.take(skipped)?;
        require(end as i64 + displacement as i64 == self.at as i64, description)
    }
    fn cycle_position(&mut self, length: u32) -> Result<()> {
        self.cycle_position_with(length, 0, 1, 5, Some(4))
    }
    fn cycle_position_with(&mut self, length: u32, left: u8, right: u8, fraction: u8, pointer: Option<u8>) -> Result<()> {
        let modrm = |reg: u8, rm: u8| 0xc0 | (reg << 3) | rm;
        if let Some(pointer) = pointer {
            self.take(&[0x66, 0x48, 0x0f, 0x6e, modrm(pointer, 2), 0x31, 0xd2])?;
        }
        self.take(&[0x41, 0x89, 0xc0])?;
        // The mask and unsigned range check make the phase normal and below
        // 2^23 in magnitude, or replace it with +0 before float operations.
        self.take(&[0x41, 0x81, 0xe0, 0xff, 0xff, 0xff, 0x7f])?;
        self.take(&[0x41, 0x81, 0xe8, 0, 0, 0x80, 0])?;
        self.take(&[0x41, 0x81, 0xf8, 0, 0, 0x80, 0x4a])?;
        if pointer.is_some() {
            self.take(&[0x0f, 0x43, 0xc2])?;
        } else {
            self.take(&[0x45, 0x19, 0xc0, 0x44, 0x21, 0xc0])?;
        }
        self.take(&[0x66, 0x0f, 0x6e, modrm(left, 0), 0x25, 0, 0, 0, 0x80, 0x0d, 0, 0, 0, 0x4b])?;
        self.take(&[0x66, 0x0f, 0x6e, modrm(right, 0), 0x0f, 0x28, modrm(fraction, left)])?;
        self.take(&[0xf3, 0x0f, 0x58, modrm(fraction, right), 0xf3, 0x0f, 0x5c, modrm(fraction, right)])?;
        self.take(&[0xb8, 0, 0, 0x80, 0x3f, 0x66, 0x0f, 0x6e, modrm(right, 0), 0x0f, 0x2e, modrm(fraction, left)])?;
        self.skip(0x86, &[0xf3, 0x0f, 0x5c, modrm(fraction, right)], "cycle floor correction target")?;
        self.take(&[0xf3, 0x0f, 0x5c, modrm(left, fraction), 0x0f, 0x2e, modrm(left, right)])?;
        self.skip(0x82, &[0x0f, 0x57, modrm(left, left)], "cycle wrap target")?;
        self.take(&[0x41, 0xb8])?;
        self.take(&length.to_le_bytes())?;
        self.take(&[0xf3, 0x41, 0x0f, 0x2a, modrm(right, 0), 0xf3, 0x0f, 0x59, modrm(left, right)])?;
        // The guarded position is in [0,length). Only then can it be
        // converted to an exact in-range integer and an f32 remainder.
        self.take(&[0x66, 0x0f, 0x7e, modrm(left, 0), 0x3d])?;
        self.take(&(length as f32).to_bits().to_le_bytes())?;
        self.skip(0x82, &[0x0f, 0x57, modrm(left, left)], "cycle position target")?;
        self.take(&[0xf3, 0x0f, 0x2c, modrm(0, left), 0xf3, 0x0f, 0x2a, modrm(right, 0),
            0xf3, 0x0f, 0x5c, modrm(left, right), 0x0f, 0x28, modrm(fraction, left)])
    }
    fn lerp_result(&mut self) -> Result<()> {
        self.lerp_result_with(0, 1, None)
    }
    fn lerp_result_with(&mut self, left: u8, right: u8, fraction: Option<u8>) -> Result<()> {
        // Compare the raw word before floating arithmetic. Invalid fractions
        // jump to the first cell. Positive fractions at least one select the second.
        self.take(&[0x3d, 0, 0, 0x80, 0])?;
        let tiny = self.branch(0x82)?;
        self.take(&[0x3d, 0, 0, 0x80, 0x7f])?;
        let invalid = self.branch(0x83)?;
        self.take(&[0x3d, 0, 0, 0x80, 0x3f])?;
        let interior = self.branch(0x82)?;
        self.take(&[0x0f, 0x28, 0xc0 | (left << 3) | right])?;
        let second = self.relative_branch(&[0xe9])?;
        require(interior.0 as i64 + interior.1 as i64 == self.at as i64, "lerp interior target")?;
        if fraction.is_none() { self.take(&[0x66, 0x0f, 0x6e, 0xe0])?; }
        self.take(&[0x66, 0x0f, 0x7e, 0xc0 | (left << 3), 0x66, 0x41, 0x0f, 0x7e, 0xc0 | (right << 3)])?;
        self.take(&[0x44, 0x39, 0xc0])?;
        let equal = self.branch(0x84)?;
        // Equal cells preserve their exact word. The interior path rounds each
        // of the subtract, multiply and add under the established DSP mode.
        self.take(&[
            0xf3, 0x0f, 0x5c, 0xc0 | (right << 3) | left,
            0xf3, 0x0f, 0x59, 0xc0 | (right << 3) | fraction.unwrap_or(4),
            0xf3, 0x0f, 0x58, 0xc0 | (left << 3) | right,
        ])?;
        require([tiny, invalid, second, equal].iter().all(|(end, disp)| *end as i64 + *disp as i64 == self.at as i64), "lerp endpoint target")
    }
    // The ordinary vocabulary is checked directly against Plan operands and
    // context offsets. Every local table branch has a checked destination.
    // No encoder helper is invoked here.
    fn body(&mut self, plan: &Plan, entry: &'static str) -> Result<()> {
        self.body_mode(plan, entry, false)
    }

    fn normalize_ring_head(&mut self, capacity: u32) -> Result<()> {
        self.mem(&[0x41, 0xb8], capacity)?;
        self.take(&[0x44, 0x39, 0xc0, 0x45, 0x19, 0xc0, 0x44, 0x21, 0xc0])
    }

    fn ring_tap(&mut self, plan: &Plan, types: &[ScalarType], address: RingAddress, capacity: u32, distance: usize) -> Result<()> {
        let scratch = plan.scratch_offset(distance);
        if let Instruction::IntConstant(value) = plan.values[distance].instruction {
            self.mem(&[0x8b, 0x80 | address.base], address.head)?;
            self.normalize_ring_head(capacity)?;
            self.mem(&[0x41, 0xb8], value.clamp(1, capacity as i32) as u32)?;
        } else {
            match types[distance] {
                ScalarType::I32 => {
                    self.mem(&[0x8b, 0x81], scratch)?;
                    for (bound, condition) in [(1, 0x4c), (capacity, 0x4f)] {
                        self.mem(&[0x41, 0xb8], bound)?;
                        self.take(&[0x44, 0x39, 0xc0, 0x41, 0x0f, condition, 0xc0])?;
                    }
                }
                ScalarType::F32 => {
                    self.load(0, 1, scratch)?;
                    for (bound, opcode) in [(1.0f32, 0x5f), (capacity as f32, 0x5d)] {
                        self.mem(&[0xb8], bound.to_bits())?;
                        self.take(&[0x66, 0x0f, 0x6e, 0xc8, 0xf3, 0x0f, opcode, 0xc1])?;
                    }
                    self.take(&[0xf3, 0x0f, 0x2d, 0xc0])?;
                }
                ScalarType::Bool => return Err(bad("boolean ring tap distance")),
            }
            self.take(&[0x66, 0x0f, 0x6e, 0xc8])?;
            self.mem(&[0x8b, 0x80 | address.base], address.head)?;
            self.normalize_ring_head(capacity)?;
            self.take(&[0x66, 0x41, 0x0f, 0x7e, 0xc8])?;
        }
        self.take(&[0x44, 0x29, 0xc0])?;
        self.mem(&[0x44, 0x8d, 0x80], capacity)?;
        self.take(&[0x41, 0x0f, 0x42, 0xc0])?;
        self.mem(&[0xf3, 0x0f, 0x10, 0x84, 0x80 | address.base], address.history)
    }

    fn ring_commit(&mut self, address: RingAddress, capacity: u32, scratch: u32) -> Result<()> {
        self.mem(&[0x8b, 0x80 | address.base], address.head)?;
        self.normalize_ring_head(capacity)?;
        self.load(0, 1, scratch)?;
        self.mem(&[0xf3, 0x0f, 0x11, 0x84, 0x80 | address.base], address.history)?;
        self.take(&[0xff, 0xc0])?;
        self.normalize_ring_head(capacity)?;
        self.mem(&[0x89, 0x80 | address.base], address.head)
    }

    fn body_mode(&mut self, plan: &Plan, entry: &'static str, stereo: bool) -> Result<()> {
        self.body_samples(plan, entry, if stereo { TableSamples::PublicScratch } else { TableSamples::Mono })
    }

    fn body_public_mono(&mut self, plan: &Plan, entry: &'static str, layout: &crate::public::Layout) -> Result<()> {
        let samples = if layout.exact_size() { TableSamples::MonoPublicRings } else { TableSamples::Mono };
        self.body_samples(plan, entry, samples)
    }

    fn body_samples(&mut self, plan: &Plan, entry: &'static str, samples: TableSamples) -> Result<()> {
        let stereo = samples == TableSamples::PublicScratch;
        let mut rings = Vec::with_capacity(plan.delays.len());
        let types = if plan.delays.is_empty() { Vec::new() } else {
            if stereo || samples == TableSamples::MonoPublicRings {
                let mut cursor = u32::try_from(plan.parameter_initial.len() * 4).map_err(|_| bad("public ring cursor offset"))?;
                let mut history = add(cursor, plan.delays.len() as u32 * 4)?;
                for delay in &plan.delays {
                    rings.push(RingAddress { base: 2, head: cursor, history });
                    cursor = add(cursor, 4)?;
                    history = add(history, delay.capacity * 4)?;
                }
            } else {
                let mut head = u32::try_from(plan.ring_head_offset(0)).map_err(|_| bad("ring context offset"))?;
                for delay in &plan.delays {
                    let history = add(head, 4)?;
                    rings.push(RingAddress { base: 1, head, history });
                    head = add(history, delay.capacity * 4)?;
                }
            }
            plan.value_types()?
        };
        for (i, located) in plan.values.iter().enumerate() {
            let out = plan.scratch_offset(i);
            let scratch = |value| plan.scratch_offset(value);
            match located.instruction {
                Instruction::Constant(word) => self.immediate(out, word)?,
                Instruction::BoolConstant(value) => self.immediate(out, u32::from(value))?,
                Instruction::IntConstant(value) => self.immediate(out, value as u32)?,
                Instruction::Input => self.store(2, 1, out)?,
                Instruction::SampleRate => self.store(3, 1, out)?,
                Instruction::TableRead { resource, index } => self.table(plan, i, resource, index, entry, ReadKind::Clamp)?,
                Instruction::TableReadWrap { resource, index } => self.table(plan, i, resource, index, entry, ReadKind::Wrap)?,
                Instruction::TableLerpWrap { resource, index, fraction } => self.table(plan, i, resource, index, entry, ReadKind::Lerp(fraction))?,
                Instruction::TableCycle { resource, phase } => self.table(plan, i, resource, phase, entry, ReadKind::Cycle)?,
                Instruction::Tap { delay, distance } => {
                    let delay = delay as usize;
                    self.ring_tap(plan, &types, rings[delay], plan.delays[delay].capacity, distance)?;
                    self.store(0, 1, out)?;
                }
                Instruction::InputChannel(channel) => {
                    if samples == TableSamples::CapturedInputs { continue; }
                    if !stereo || !plan.channels.as_ref().is_some_and(|channels| channel < channels.inputs) {
                        return Err(crate::native::CHANNEL_EMISSION_UNSUPPORTED.into());
                    }
                    self.load(0, 1, (plan.ring_start_word() as u32 + channel) * 4)?;
                    self.store(0, 1, out)?;
                }
                Instruction::Unary(UnaryOp::Sqrt, a) => {
                    self.load(0, 1, scratch(a))?;
                    self.take(&[0xf3, 0x0f, 0x51, 0xc0])?;
                    self.store(0, 1, out)?;
                }
                Instruction::Unary(op @ (UnaryOp::Abs | UnaryOp::IntAbs | UnaryOp::IntNot), a) => {
                    self.mem(&[0x8b, 0x81], scratch(a))?;
                    self.take(match op {
                        UnaryOp::Abs => &[0x25, 0xff, 0xff, 0xff, 0x7f],
                        UnaryOp::IntAbs => &[0x41, 0x89, 0xc0, 0x41, 0xc1, 0xf8, 0x1f, 0x44, 0x31, 0xc0, 0x44, 0x29, 0xc0],
                        UnaryOp::IntNot => &[0xf7, 0xd0],
                        _ => unreachable!(),
                    })?;
                    self.mem(&[0x89, 0x81], out)?;
                }
                Instruction::Unary(UnaryOp::ToI32, a) => {
                    self.load(0, 1, scratch(a))?;
                    self.take(&[0xf3, 0x0f, 0x2c, 0xc0])?;
                    self.mem(&[0x89, 0x81], out)?;
                }
                Instruction::Pair(op @ (PairOp::Min | PairOp::Max), a, b) => {
                    self.load(0, 1, scratch(a))?;
                    self.load(1, 1, scratch(b))?;
                    let opcode = if op == PairOp::Min { 0x5d } else { 0x5f };
                    self.take(&[0xf3, 0x0f, opcode, 0xc1])?;
                    self.store(0, 1, out)?;
                }
                Instruction::Pair(op @ (PairOp::IntMin | PairOp::IntMax), a, b) => {
                    self.mem(&[0x8b, 0x81], scratch(a))?;
                    self.mem(&[0x44, 0x8b, 0x81], scratch(b))?;
                    let condition = if op == PairOp::IntMin { 0x4f } else { 0x4c };
                    self.take(&[0x44, 0x39, 0xc0, 0x41, 0x0f, condition, 0xc0])?;
                    self.mem(&[0x89, 0x81], out)?;
                }
                Instruction::Pair(op @ (PairOp::And | PairOp::Or | PairOp::Xor), a, b) => {
                    self.mem(&[0x8b, 0x81], scratch(a))?;
                    let opcode = match op { PairOp::And => 0x23, PairOp::Or => 0x0b, PairOp::Xor => 0x33, _ => unreachable!() };
                    self.mem(&[opcode, 0x81], scratch(b))?;
                    self.mem(&[0x89, 0x81], out)?;
                }
                Instruction::Pair(op @ (PairOp::Shl | PairOp::Sar | PairOp::Shr), a, b) => {
                    self.mem(&[0x8b, 0x81], scratch(a))?;
                    self.take(&[0x49, 0x89, 0xc8])?;
                    self.mem(&[0x41, 0x8b, 0x88], scratch(b))?;
                    let mode = match op { PairOp::Shl => 0xe0, PairOp::Sar => 0xf8, PairOp::Shr => 0xe8, _ => unreachable!() };
                    self.take(&[0xd3, mode, 0x4c, 0x89, 0xc1])?;
                    self.mem(&[0x89, 0x81], out)?;
                }
                Instruction::Parameter(slot) | Instruction::State(slot) => {
                    let base = if matches!(located.instruction, Instruction::Parameter(_)) { 2 } else { 1 };
                    self.load(0, base, (slot * 4) as u32)?; self.store(0, 1, out)?;
                }
                Instruction::Neg(a) => { self.mem(&[0x8b, 0x81], scratch(a))?;
                    self.take(&[0x35, 0, 0, 0, 0x80])?; self.mem(&[0x89, 0x81], out)?; }
                Instruction::Binary(op, a, b) => {
                    self.load(0, 1, scratch(a))?; self.load(1, 1, scratch(b))?;
                    self.take(&[0xf3, 0x0f, match op { Arithmetic::Add => 0x58, Arithmetic::Sub => 0x5c,
                        Arithmetic::Mul => 0x59, Arithmetic::Div => 0x5e }, 0xc1])?; self.store(0, 1, out)?;
                }
                Instruction::Compare(op, a, b) => {
                    let (a, b, predicate) = match op { Comparison::Eq => (a,b,0), Comparison::Ne => (a,b,4),
                        Comparison::Lt => (a,b,1), Comparison::Le => (a,b,2), Comparison::Gt => (b,a,1), Comparison::Ge => (b,a,2) };
                    self.load(0, 1, scratch(a))?; self.load(1, 1, scratch(b))?;
                    self.take(&[0xf3,0x0f,0xc2,0xc1,predicate,0x66,0x0f,0x7e,0xc0,0x83,0xe0,1])?;
                    self.mem(&[0x89,0x81],out)?;
                }
                Instruction::Not(a) => { self.mem(&[0x8b,0x81],scratch(a))?;
                    self.take(&[0x83,0xf0,1])?; self.mem(&[0x89,0x81],out)?; }
                Instruction::Boolean(op,a,b) => {
                    self.mem(&[0x8b,0x81],scratch(a))?;
                    self.mem(&[match op { BooleanOp::And => 0x23, BooleanOp::Or => 0x0b, BooleanOp::Eq | BooleanOp::Ne => 0x33 },0x81],scratch(b))?;
                    if op == BooleanOp::Eq { self.take(&[0x83,0xf0,1])?; } self.mem(&[0x89,0x81],out)?;
                }
                Instruction::Select(c,a,b) => {
                    self.mem(&[0x8b,0x81],scratch(c))?; self.take(&[0x85,0xc0])?;
                    self.mem(&[0x8b,0x81],scratch(b))?; self.mem(&[0x0f,0x45,0x81],scratch(a))?; self.mem(&[0x89,0x81],out)?;
                }
                Instruction::IntNeg(a) => { self.mem(&[0x8b,0x81],scratch(a))?; self.take(&[0xf7,0xd8])?; self.mem(&[0x89,0x81],out)?; }
                Instruction::IntBinary(op,a,b) => {
                    self.mem(&[0x8b,0x81],scratch(a))?;
                    match op { IntegerArithmetic::Add => self.mem(&[3,0x81],scratch(b))?,
                        IntegerArithmetic::Sub => self.mem(&[0x2b,0x81],scratch(b))?, IntegerArithmetic::Mul => self.mem(&[0x0f,0xaf,0x81],scratch(b))? }
                    self.mem(&[0x89,0x81],out)?;
                }
                Instruction::IntCompare(op,a,b) => {
                    self.mem(&[0x8b,0x81],scratch(a))?; self.mem(&[0x3b,0x81],scratch(b))?;
                    self.take(&[0x0f,match op { Comparison::Eq => 0x94, Comparison::Ne => 0x95, Comparison::Lt => 0x9c,
                        Comparison::Le => 0x9e, Comparison::Gt => 0x9f, Comparison::Ge => 0x9d },0xc0,0x0f,0xb6,0xc0])?;
                    self.mem(&[0x89,0x81],out)?;
                }
                Instruction::ToF32(a) => { self.mem(&[0x8b,0x81],scratch(a))?;
                    self.take(&[0xf3,0x0f,0x2a,0xc0])?; self.store(0,1,out)?; }
            }
        }
        if let Some(observation) = plan.completion {
            let report = plan.report_offset().ok_or_else(|| bad("missing private completion report"))?;
            self.mem(&[0x8b, 0x81], plan.scratch_offset(observation.complete))?;
            self.take(&[0xd1, 0xe0, 0x83, 0xc8, 1])?;
            self.mem(&[0x89, 0x81], report)?;
            for (word, value) in [(1, observation.on_token), (2, observation.off_token)] {
                self.mem(&[0x8b, 0x81], plan.scratch_offset(value))?;
                self.mem(&[0x89, 0x81], report + word * 4)?;
            }
            self.immediate(report + 12, 0)?;
        }
        if stereo {
            let channels = plan.channels.as_ref().ok_or_else(|| bad("stereo Plan absent"))?;
            for (channel, &value) in channels.outputs.iter().enumerate() {
                self.load(0, 1, plan.scratch_offset(value))?;
                self.store(0, 1, (plan.ring_start_word() + channel) as u32 * 4)?;
            }
        }
        for (slot, value) in &plan.writes { self.load(0,1,plan.scratch_offset(*value))?; self.store(0,1,(*slot*4) as u32)?; }
        for (delay, address) in plan.delays.iter().zip(rings) {
            if let Some(write) = delay.write {
                self.ring_commit(address, delay.capacity, plan.scratch_offset(write))?;
            }
        }
        if matches!(samples, TableSamples::Mono | TableSamples::MonoPublicRings) {
            self.load(0,1,plan.scratch_offset(plan.output))?;
        }
        Ok(())
    }
    fn padding(&mut self, end: usize) -> Result<()> {
        require(end >= self.at && end - self.at < 16, "code padding extent")?;
        while self.at < end { self.take(&[0x90])?; } Ok(())
    }
}

pub(crate) fn audit_stereo_table_frame(plan: &Plan, text: &[u8], relocations: &[crate::native::TableRelocation]) -> Result<Vec<ReadSite>> {
    plan.verify()?;
    let mut code = Code { bytes: text, at: 0, sites: Vec::new() };
    code.body_mode(plan, "stereo_frame", true)?;
    require(code.at == text.len(), "extra stereo frame body bytes")?;
    require(relocations.len() == code.sites.len(), "stereo frame table relocation count")?;
    for (row, site) in relocations.iter().zip(&code.sites) {
        require(row.offset == site.relocation_offset && row.resource == site.resource, "stereo frame table relocation binding")?;
    }
    Ok(code.sites)
}

fn decode(plan: &Plan, text: &[u8], block: u32, query: u32) -> Result<Vec<ReadSite>> {
    let mut c = Code { bytes: text, at: 0, sites: Vec::new() };
    c.mode(plan)?; c.body(plan,"tick")?; c.mem(&[0x0f,0xae,0x91],plan.saved_mode_offset())?; c.take(&[0xc3])?;
    require(align16(c.at)? == block as usize,"block alignment/order")?; c.padding(block as usize)?;
    c.mem(&[0x45,0x8b,0x98],16)?; c.take(&[0x45,0x85,0xdb])?; let empty = c.branch(0x84)?;
    c.mode(plan)?;
    if plan.has_input { c.mem(&[0x4d,0x8b,0x88],0)?; }
    c.mem(&[0x4d,0x8b,0x90],8)?; c.load(3,8,20)?;
    let loop_start = c.at;
    if plan.has_input { c.load(2,9,0)?; }
    c.body(plan,"block")?; c.store(0,10,0)?;
    if plan.has_input { c.take(&[0x49,0x83,0xc1,4])?; }
    c.take(&[0x49,0x83,0xc2,4,0x41,0xff,0xcb])?; let repeat = c.branch(0x85)?;
    require(repeat.0 as i64 + repeat.1 as i64 == loop_start as i64,"block repeat target")?;
    c.mem(&[0x0f,0xae,0x91],plan.saved_mode_offset())?;
    require(empty.0 as i64 + empty.1 as i64 == c.at as i64,"block empty target")?; c.take(&[0xc3])?;
    require(align16(c.at)? == query as usize,"query alignment/order")?; c.padding(query as usize)?;
    c.take(&[0x48,0x8d,5,1,0,0,0,0xc3])?;
    c.take(&module::descriptor(plan)?)?;
    require(c.at == text.len(),"extra code/descriptor bytes")?; Ok(c.sites)
}

/// Audit the table body, COFF placement, frame and state-publication tail of
/// an ordinary public Native table object. It confers no linked-image authority.
pub fn audit_public_object(plan: &Plan, layout: &crate::public::Layout, object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::Mono)
}

/// Audit the ordinary and event entries, including complete event preflight
/// and the event-before-sample loop. It confers no linked-image authority.
pub fn audit_public_event_object(plan: &Plan, layout: &crate::public::Layout, object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::Events)
}

/// Admit a Native mono effect's exact table and completion instructions and COFF records.
pub fn audit_public_completion_table_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::completion_table(events))
}

/// Admit the COFF for an input-free Native completion with immutable tables.
pub fn audit_public_generator_table_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::generator_tables(events))
}

/// Decode an exact Native mono completion object with both tables and rings.
pub fn audit_public_completion_table_ring_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::completion_table_rings(events))
}

/// Decode an exact Native input-free completion object with tables and rings.
pub fn audit_public_generator_table_ring_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::generator_table_rings(events))
}

/// Decode the public Native planar completion table object from its certified Plan and layout.
pub fn audit_public_planar_completion_table_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::planar_completion_table(events, false))
}

/// Decode the Native planar completion object with immutable tables and ring histories.
pub fn audit_public_planar_completion_table_ring_object(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::planar_completion_table(events, true))
}

/// Admit an ordinary stereo table COFF against its exact source layout
/// and Plan. This reads every lifecycle and processing instruction.
pub fn audit_public_stereo_object(program: &musicalqlang::ir::Program, plan: &Plan, layout: &crate::public::Layout,
    object: &[u8]) -> Result<PublicTableFacts> {
    layout.verify_program(program, plan)?;
    audit_prepared_stereo_object(plan, layout, object)
}

pub(crate) fn audit_prepared_stereo_object(plan: &Plan, layout: &crate::public::Layout, object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::Stereo)
}

pub(crate) fn audit_prepared_stereo_event_object(plan: &Plan, layout: &crate::public::Layout, object: &[u8]) -> Result<PublicTableFacts> {
    audit_public_object_mode(plan, layout, object, PublicProfile::StereoEvents)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PublicProfile {
    Mono, Events, CompletionMono, CompletionEvents, GeneratorTables, GeneratorTableEvents, Stereo, StereoEvents,
    CompletionMonoRings, CompletionRingEvents, GeneratorTableRings, GeneratorTableRingEvents, PlanarCompletion, PlanarCompletionEvents,
    PlanarCompletionRings, PlanarCompletionRingEvents, InternalPlanar,
}

impl PublicProfile {
    fn stereo(self) -> bool {
        matches!(self, Self::Stereo | Self::StereoEvents | Self::PlanarCompletion | Self::PlanarCompletionEvents
            | Self::PlanarCompletionRings | Self::PlanarCompletionRingEvents)
    }
    fn events(self) -> bool {
        matches!(self, Self::Events | Self::StereoEvents | Self::CompletionEvents | Self::PlanarCompletionEvents
            | Self::PlanarCompletionRingEvents | Self::CompletionRingEvents | Self::GeneratorTableRingEvents | Self::GeneratorTableEvents)
    }
    fn completion(self) -> bool {
        matches!(self, Self::CompletionMono | Self::CompletionEvents | Self::PlanarCompletion | Self::PlanarCompletionEvents
            | Self::PlanarCompletionRings | Self::PlanarCompletionRingEvents | Self::CompletionMonoRings | Self::CompletionRingEvents
            | Self::GeneratorTableRings | Self::GeneratorTableRingEvents | Self::GeneratorTables | Self::GeneratorTableEvents)
    }
    fn completion_table(events: bool) -> Self {
        if events { Self::CompletionEvents } else { Self::CompletionMono }
    }

    fn generator_tables(events: bool) -> Self {
        if events { Self::GeneratorTableEvents } else { Self::GeneratorTables }
    }

    fn completion_table_rings(events: bool) -> Self {
        if events { Self::CompletionRingEvents } else { Self::CompletionMonoRings }
    }

    fn generator_table_rings(events: bool) -> Self {
        if events { Self::GeneratorTableRingEvents } else { Self::GeneratorTableRings }
    }

    fn planar_completion_table(events: bool, rings: bool) -> Self {
        match (events, rings) {
            (false, false) => Self::PlanarCompletion,
            (true, false) => Self::PlanarCompletionEvents,
            (false, true) => Self::PlanarCompletionRings,
            (true, true) => Self::PlanarCompletionRingEvents,
        }
    }

    fn exports(self) -> &'static [&'static str] {
        match self {
            Self::Mono => &crate::public::EXPORTS,
            Self::Events => &crate::public::EVENT_EXPORTS,
            Self::CompletionMono | Self::CompletionMonoRings | Self::GeneratorTables | Self::GeneratorTableRings => &crate::native_public::COMPLETION_EXPORTS,
            Self::CompletionEvents | Self::CompletionRingEvents | Self::GeneratorTableEvents | Self::GeneratorTableRingEvents => &crate::native_public::COMPLETION_EVENT_EXPORTS,
            Self::Stereo => &crate::public::CHANNEL_EXPORTS,
            Self::StereoEvents => &crate::public::CHANNEL_EVENT_EXPORTS,
            Self::PlanarCompletion | Self::PlanarCompletionRings => &crate::native_public::PLANAR_COMPLETION_EXPORTS,
            Self::PlanarCompletionEvents | Self::PlanarCompletionRingEvents => &crate::native_public::PLANAR_COMPLETION_EVENT_EXPORTS,
            Self::InternalPlanar => &module::PLANAR_EXPORTS,
        }
    }

    fn process_symbols(self) -> [&'static str; 4] {
        if self == Self::InternalPlanar {
            ["mq_planar_table_body_start", "mq_planar_table_body_end", "mq_process_channels_v1$end", ".xdata$mq_process_channels_v1"]
        } else if self.stereo() {
            ["mq_stereo_table_body_start", "mq_stereo_table_body_end", "aud_process_channels$end", ".xdata$aud_process_channels"]
        } else {
            ["mq_table_body_start", "mq_table_body_end", "aud_process$end", ".xdata$aud_process"]
        }
    }

    fn event_symbols(self) -> [&'static str; 4] {
        if self.stereo() {
            ["mq_stereo_event_body_start", "mq_stereo_event_body_end", "aud_process_channels_events$end", ".xdata$aud_process_channels_events"]
        } else {
            ["mq_event_body_start", "mq_event_body_end", "aud_process_events$end", ".xdata$aud_process_events"]
        }
    }
}

fn audit_public_object_mode(plan: &Plan, layout: &crate::public::Layout, object: &[u8], profile: PublicProfile) -> Result<PublicTableFacts> {
    if profile.completion() {
        use crate::completion_body::Profile;
        let body = match profile {
            PublicProfile::GeneratorTables | PublicProfile::GeneratorTableEvents => Profile::GeneratorTables,
            PublicProfile::CompletionMonoRings | PublicProfile::CompletionRingEvents => Profile::NativeMonoTableRings,
            PublicProfile::GeneratorTableRings | PublicProfile::GeneratorTableRingEvents => Profile::NativeGeneratorTableRings,
            PublicProfile::PlanarCompletionRings | PublicProfile::PlanarCompletionRingEvents => Profile::NativePlanarTableRings,
            PublicProfile::PlanarCompletion | PublicProfile::PlanarCompletionEvents => Profile::NativePlanarTables,
            _ => Profile::MonoTables,
        };
        crate::completion_body::admit_profile(plan, layout, body)?;
        crate::native::require_original_operators(plan)?;
    } else {
        layout.verify(plan)?;
        crate::completion::require_none(plan)?;
    }
    if profile.stereo() && !profile.completion() {
        crate::native::require_stereo_table_plan(plan)?;
    } else if !profile.stereo() && !profile.completion() {
        crate::native::require_mono_table_plan(plan)?;
    }
    require(layout.storage == crate::public::Storage::Legacy && !plan.tables.is_empty(), "public Legacy table object required")?;
    audit_framed_table_object(plan, Some(layout), object, profile, None)
}

pub(crate) fn audit_internal_planar_table_object(plan: &Plan, object: &[u8]) -> Result<PublicTableFacts> {
    crate::native::require_planar_tables(plan)?;
    audit_framed_table_object(plan, None, object, PublicProfile::InternalPlanar, None)
}

pub(crate) fn audit_allocated_planar_table_object(plan: &Plan, object: &[u8],
    expected: &crate::native_public::PublicEncoding, body: &crate::native_public::TableBody,
) -> Result<PublicTableFacts> {
    crate::native::require_planar_tables(plan)?;
    audit_framed_table_object(plan, None, object, PublicProfile::InternalPlanar, Some((expected, body)))
}

fn audit_framed_table_object(plan: &Plan, layout: Option<&crate::public::Layout>, object: &[u8],
    profile: PublicProfile, allocated: Option<(&crate::native_public::PublicEncoding, &crate::native_public::TableBody)>,
) -> Result<PublicTableFacts> {
    let events = profile.events();
    let internal = profile == PublicProfile::InternalPlanar;
    require(object.len() <= MAX_FILE, "public table object size bound")?;
    require(u32le(object, 4)? == 0 && u16le(object, 18)? == 0, "public COFF timestamp and file flags")?;
    let parsed = crate::public_object::Object::read(object)?;
    let [text, pdata, xdata, data] = parsed.sections() else { return Err(bad("public table section count")); };
    for (header, name) in [(20, b".text\0\0\0"), (60, b".pdata\0\0"), (100, b".xdata\0\0"), (140, b".rdata\0\0")] {
        require(extent(object, header, 8)? == name && u32le(object, header + 8)? == 0
            && u32le(object, header + 12)? == 0 && u32le(object, header + 28)? == 0
            && u16le(object, header + 34)? == 0, "public COFF section header")?;
    }
    require(text.flags == TEXT_FLAGS && [pdata.flags, xdata.flags, data.flags] == [DATA_FLAGS; 3]
        && xdata.relocations.is_empty() && data.relocations.is_empty()
        && u32le(object, 124)? == 0 && u32le(object, 164)? == 0, "public table section identity and permissions")?;
    let pdata_reloc = u32le(object, 84)? as usize;
    let text_reloc = u32le(object, 44)? as usize;
    let symbols_at = u32le(object, 8)? as usize;
    let process_count = if events { 2 } else { 1 };
    let exports = profile.exports();
    let unwind_base = exports.len();
    let body_base = unwind_base + 2 * process_count;
    let resource_base = body_base + 2 * process_count;
    require(text.raw == 180 && pdata.raw == ((text.raw + text.size + 3) & !3)
        && pdata.size == 12 * process_count && xdata.raw == pdata.raw + pdata.size && xdata.size == 8 * process_count
        && pdata_reloc == xdata.raw + xdata.size && data.raw == ((pdata_reloc + 30 * process_count + 3) & !3),
        "public table section and unwind extents")?;
    let relocations_start = data.raw + data.size;
    require(text_reloc == if text.relocations.is_empty() { 0 } else { relocations_start }, "public text relocation extent")?;
    require(symbols_at == ((relocations_start + text.relocations.len() * 10 + 3) & !3), "public table symbol extent")?;
    let symbols = parsed.symbols();
    require(symbols.len() == resource_base + plan.tables.len(), "public table symbol population")?;
    let strings = symbols_at + symbols.len() * 18;
    require(strings.checked_add(u32le(object, strings)? as usize) == Some(object.len()), "public table object final extent")?;
    let symbol = |index: usize, name: &str, section: i16, storage: u8| -> Result<usize> {
        let entry = symbols.get(index).and_then(Option::as_ref).ok_or_else(|| bad("public table symbol missing"))?;
        let file_offset = symbols_at + index * 18;
        let kind = if index < exports.len() { 0x20 } else { 0 };
        require(entry.name == name && entry.section == section && entry.storage == storage
            && u16le(object, file_offset + 14)? == kind && object[file_offset + 17] == 0, "public table symbol identity")?;
        Ok(entry.value)
    };
    let mut starts = Vec::with_capacity(exports.len());
    for (index, name) in exports.iter().enumerate() {
        let at = symbol(index, name, 1, 2)?;
        require(starts.last().map_or(at == 0, |&previous| previous < at) && at < text.size, "public function symbol order")?;
        starts.push(at);
    }
    let process_index = if internal { 0 } else { 5 };
    let process = starts[process_index];
    let [body_start_name, body_end_name, end_name, unwind_name] = profile.process_symbols();
    let process_end = symbol(unwind_base, end_name, 1, 3)?;
    let end_matches = if internal { align16(process_end)? == starts[1] && process_end <= starts[1] }
        else { process_end == starts.get(6).copied().unwrap_or(text.size) };
    require(end_matches
        && symbol(unwind_base + 1, unwind_name, 3, 3)? == 0, "public process and unwind symbols")?;
    let body_start = symbol(body_base, body_start_name, 1, 3)?;
    let body_end = symbol(body_base + 1, body_end_name, 1, 3)?;
    let body_extent = body_start < body_end || (internal && body_start == body_end);
    require(process < body_start && body_extent && body_end < process_end, "public table body range")?;
    require(parsed.raw_section(1)?.iter().all(|&byte| byte == 0)
        && pdata.relocations.len() == 3 * process_count, "public table process unwind row")?;
    for (ordinal, rows) in pdata.relocations.chunks_exact(3).enumerate() {
        let index = unwind_base + ordinal * 2;
        let expected = [process_index + 2 * ordinal, index, index + 1];
        for (slot, (entry, expected_symbol)) in rows.iter().zip(expected).enumerate() {
            require(entry.offset == (ordinal * 3 + slot) * 4 && entry.symbol == expected_symbol
                && entry.kind == 3, "public process unwind relocation")?;
        }
    }

    let resource_data = parsed.raw_section(3)?;
    let mut resources = Vec::with_capacity(plan.tables.len());
    let mut at = 0;
    for (id, words) in plan.tables.iter().enumerate() {
        require(symbol(resource_base + id, &format!("mq_table_{id}"), 4, 2)? == at, "public table resource offset")?;
        resources.push(ResourceFacts { id: id as u32, word_count: words.len() as u32,
            section_offset: at as u32, symbol_index: (resource_base + id) as u32 });
        for &word in words {
            require(u32le(resource_data, at)? == word, "public resource word mismatch")?;
            at += 4;
        }
    }
    require(at == data.size, "public resource extent")?;
    let code = parsed.raw_section(0)?;
    let unwind = parsed.raw_section(2)?;
    if let Some(layout) = layout {
        if profile.stereo() || profile.completion() {
            stereo::audit_lifecycle(plan, layout, code, &starts[..6])?;
        }
        if profile.completion() {
            let index = exports.len() - 2;
            let (info, read) = (starts[index], starts[index + 1]);
            let completion = plan.completion.ok_or_else(|| bad("missing public completion roots"))?;
            let report_offset = layout.completion_offset(plan).ok_or_else(|| bad("missing public completion report"))?;
            crate::completion_query_audit::verify_layout(&code[info..], &[
                ("aud_completion_info_v1", 0, read - info),
                ("aud_completion_read_v1", read - info, text.size - info),
            ], crate::completion_query_audit::Expected {
                state_bytes: layout.state_bytes, fingerprint: layout.fingerprint, report_offset,
                on_parameter: completion.on_parameter as u32, off_parameter: completion.off_parameter as u32,
            }, layout.exact_size())?;
        }
    }
    let (mut sites, reload) = if let Some((expected, body)) = allocated {
        let ports = plan.channels.as_ref().ok_or_else(|| bad("allocated planar channels missing"))?;
        let frame = (((ports.inputs + ports.outputs.len() as u32) * 8 + 15) & !15) + 8;
        audit_frame(code, unwind, process, frame)?;
        let fields: Vec<_> = text.relocations.iter().map(|entry| entry.offset as u32).collect();
        let sites = decode_allocated_reads(plan, code, &[("planar", body_start, body_end)], &fields)?;
        require([process_end, starts[1], body_start, body_end] == [expected.functions[0].end as usize,
            expected.functions[1].start as usize, body.start as usize, body.end as usize], "allocated planar entry offsets")?;
        require(code == expected.bytes, "allocated planar code/descriptor differs from the canonical Plan emission")?;
        (sites, 0)
    } else if internal {
        (decode_internal_planar_table(plan, code, unwind, process_end, starts[1], body_start, body_end)?, 0)
    } else if profile.stereo() {
        let layout = layout.ok_or_else(|| bad("public table layout missing"))?;
        stereo::audit_process(plan, layout, &code[..process_end], &unwind[..8], process, body_start, body_end, false)?
    } else {
        let layout = layout.ok_or_else(|| bad("public table layout missing"))?;
        decode_public_table(plan, layout, &code[..process_end], &unwind[..8], process, body_start, body_end)?
    };
    let events = if events {
        let layout = layout.ok_or_else(|| bad("public table layout missing"))?;
        let query = starts[6];
        let process = starts[7];
        let [event_begin, event_end, event_return, event_unwind] = profile.event_symbols();
        let process_end = starts.get(8).copied().unwrap_or(text.size);
        require(symbol(unwind_base + 2, event_return, 1, 3)? == process_end
            && symbol(unwind_base + 3, event_unwind, 3, 3)? == 8, "public event process and unwind symbols")?;
        let begin = symbol(body_base + 2, event_begin, 1, 3)?;
        let end = symbol(body_base + 3, event_end, 1, 3)?;
        require(process < begin && begin < end && end < process_end, "public event table body range")?;
        public_events::audit_query(code, query, process)?;
        let (event_sites, reload) = if profile.stereo() {
            stereo::audit_process(plan, layout, &code[..process_end], &unwind[8..], process, begin, end, true)?
        } else { public_events::audit_process(plan, layout, &code[..process_end], &unwind[8..], process, begin, end)? };
        sites.extend(event_sites);
        Some(PublicEventTableFacts { query_offset: query as u32, process_offset: process as u32,
            body_start: begin as u32, body_end: end as u32, state_reload_offset: reload as u32 })
    } else { None };
    require(text.relocations.len() == sites.len(), "public table relocation population")?;
    for (relocation, site) in text.relocations.iter().zip(&sites) {
        require(relocation.kind == 4 && relocation.offset == site.relocation_offset as usize
            && relocation.symbol == resources[site.resource as usize].symbol_index as usize,
            "public table relocation site or resource")?;
    }
    Ok(PublicTableFacts { process_offset: process as u32, body_start: body_start as u32, body_end: body_end as u32,
        state_reload_offset: reload as u32, text_file_offset: text.raw as u32, text_size: text.size as u32,
        rdata_file_offset: data.raw as u32, resources, sites, events })
}

fn adjust_stack(frame: u32, opcode: u8) -> Vec<u8> {
    if frame <= 127 { vec![0x48, 0x83, opcode, frame as u8] }
    else {
        let mut bytes = vec![0x48, 0x81, opcode];
        bytes.extend_from_slice(&frame.to_le_bytes());
        bytes
    }
}

fn audit_frame(text: &[u8], xdata: &[u8], process: usize, frame: u32) -> Result<usize> {
    let prolog = adjust_stack(frame, 0xec);
    require(extent(text, process, prolog.len())? == prolog, "public table prolog")?;
    let prolog_size = prolog.len() as u8;
    if frame <= 127 {
        require(xdata == [1, prolog_size, 1, 0, prolog_size, (((frame - 8) / 8) as u8) << 4 | 2, 0, 0], "public table small unwind")?;
    } else {
        require(xdata[..6] == [1, prolog_size, 2, 0, prolog_size, 1] && u16le(xdata, 6)? == (frame / 8) as u16, "public table large unwind")?;
    }
    Ok(process + prolog.len())
}

fn decode_internal_planar_table(plan: &Plan, text: &[u8], unwind: &[u8], process_end: usize, query: usize,
    body_start: usize, body_end: usize) -> Result<Vec<ReadSite>> {
    let ports = plan.channels.as_ref().ok_or_else(|| bad("internal planar channels missing"))?;
    let output_count = ports.outputs.len() as u32;
    let pointer_bytes = (ports.inputs + output_count) * 8;
    let frame = ((pointer_bytes + 15) & !15) + 8;
    let prolog = audit_frame(text, unwind, 0, frame)?;
    let mut c = Code { bytes: text, at: prolog, sites: Vec::new() };
    c.mem(&[0x45,0x8b,0x98],16)?;
    c.take(&[0x45,0x85,0xdb])?;
    let empty = c.branch(0x84)?;
    c.mode(plan)?;
    if ports.inputs != 0 { c.mem(&[0x4d,0x8b,0x88],0)?; }
    c.mem(&[0x4d,0x8b,0x90],8)?;
    c.load(3,8,20)?;
    for (prefix, count, first) in [(0x81, ports.inputs, 0), (0x82, output_count, ports.inputs)] {
        for channel in 0..count {
            c.mem(&[0x4d,0x8b,prefix],channel * 8)?;
            c.mem(&[0x4c,0x89,0x84,0x24],(first + channel) * 8)?;
        }
    }
    c.take(&[0x45,0x31,0xc9])?;
    let loop_start = c.at;
    if ports.inputs != 0 {
        c.take(&[0x44,0x89,0xc8])?;
        for (index, value) in plan.values.iter().enumerate() {
            if let Instruction::InputChannel(channel) = value.instruction {
                c.mem(&[0x4c,0x8b,0x84,0x24],channel * 8)?;
                c.take(&[0xf3,0x41,0x0f,0x10,0x04,0x80])?;
                c.store(0,1,plan.scratch_offset(index))?;
            }
        }
    }
    require(c.at == body_start, "internal planar table body start")?;
    c.body_samples(plan, "planar", TableSamples::CapturedInputs)?;
    require(c.at == body_end, "internal planar table body end")?;
    c.take(&[0x44,0x89,0xc8])?;
    for (channel, &index) in ports.outputs.iter().enumerate() {
        c.mem(&[0x4c,0x8b,0x84,0x24],(ports.inputs + channel as u32) * 8)?;
        c.load(0,1,plan.scratch_offset(index))?;
        c.take(&[0xf3,0x41,0x0f,0x11,0x04,0x80])?;
    }
    c.take(&[0x41,0xff,0xc1,0x41,0xff,0xcb])?;
    let repeat = c.branch(0x85)?;
    require(repeat.0 as i64 + repeat.1 as i64 == loop_start as i64, "internal planar loop target")?;
    c.mem(&[0x0f,0xae,0x91],plan.saved_mode_offset())?;
    require(empty.0 as i64 + empty.1 as i64 == c.at as i64, "internal planar zero-frame target")?;
    c.take(&adjust_stack(frame, 0xc4))?;
    c.take(&[0xc3])?;
    require(c.at == process_end, "internal planar process extent")?;
    c.padding(query)?;
    c.take(&[0x48,0x8d,5,1,0,0,0,0xc3])?;
    c.take(&module::descriptor(plan)?)?;
    require(c.at == text.len(), "internal planar query extent")?;
    Ok(c.sites)
}

#[cfg(test)]
#[path = "../tests/support/c500_planar_tables.rs"]
mod planar_tables;

fn decode_public_table(plan: &Plan, layout: &crate::public::Layout, text: &[u8], xdata: &[u8],
    process: usize, start: usize, end: usize) -> Result<(Vec<ReadSite>, usize)> {
    let frame = layout.frame_bytes as u32;
    let prolog_end = audit_frame(text, xdata, process, frame)?;
    // Bind the live table-body ABI to the existing public wrapper's exact
    // parameter/context setup, DSP mode and per-frame input reload.
    let setup = start.checked_sub(80 + if plan.has_input { 9 } else { 0 }).ok_or_else(|| bad("public table setup extent"))?;
    require(setup >= prolog_end, "public table setup inside process")?;
    let mut c = Code { bytes: text, at: setup, sites: Vec::new() };
    c.mem(&[0x4c, 0x8b, 0x84, 0x24], 0)?;
    c.mem(&[0x49, 0x8d, 0x90], layout.parameter_offset)?;
    c.mem(&[0x48, 0x8d, 0x8c, 0x24], 64)?;
    c.mem(&[0x4c, 0x8b, 0x8c, 0x24], 8)?;
    c.mem(&[0x4c, 0x8b, 0x94, 0x24], 16)?;
    c.mem(&[0x44, 0x8b, 0x9c, 0x24], 24)?;
    c.load(3, 8, 8)?;
    c.mode(plan)?;
    let loop_start = c.at;
    if plan.has_input { c.load(2, 9, 0)?; }
    require(c.at == start, "public table body entry")?;
    c.body_public_mono(plan, "aud_process", layout)?;
    require(c.at == end, "public table body exit")?;
    c.store(0, 10, 0)?;
    if plan.has_input { c.take(&[0x49, 0x83, 0xc1, 4])?; }
    c.take(&[0x49, 0x83, 0xc2, 4, 0x41, 0xff, 0xcb])?;
    let (repeat_end, repeat_delta) = c.branch(0x85)?;
    require(repeat_end as i64 + repeat_delta as i64 == loop_start as i64, "public table repeat target")?;
    let reload = decode_public_publication(&mut c, plan, layout)?;
    let mut returns = Vec::new();
    let mut statuses = [0; 4];
    for status in 0..4u32 {
        statuses[status as usize] = c.at;
        c.mem(&[0xb8], status)?;
        if status < 3 { returns.push(c.relative_branch(&[0xe9])?); }
    }
    require(returns.iter().all(|(end, disp)| *end as i64 + *disp as i64 == c.at as i64), "public table return target")?;
    c.take(&adjust_stack(frame, 0xc4))?;
    c.take(&[0xc3])?;
    require(c.at == text.len(), "public table process tail extent")?;
    if plan.completion.is_some() {
        public_events::audit_ordinary_preflight(plan, layout, text, prolog_end, setup, statuses)?;
    }
    Ok((c.sites, reload))
}

fn decode_public_publication(c: &mut Code<'_>, plan: &Plan, layout: &crate::public::Layout) -> Result<usize> {
    c.mem(&[0x0f, 0xae, 0x91], plan.saved_mode_offset())?;
    let reload = c.at;
    require(extent(c.bytes, reload, 8)? == [0x4c, 0x8b, 0x84, 0x24, 0, 0, 0, 0], "public table state pointer reload")?;
    c.at += 8;
    for slot in 0..plan.state_initial.len() as u32 {
        c.mem(&[0x8b, 0x81], slot * 4)?;
        c.mem(&[0x41, 0x89, 0x80], (layout.header_words() as u32 + slot) * 4)?;
    }
    if let Some(destination) = layout.completion_offset(plan) {
        let source = layout.report_offset(plan).ok_or_else(|| bad("missing private completion report"))?;
        for word in 0..4 {
            c.mem(&[0x8b, 0x81], source + word * 4)?;
            c.mem(&[0x41, 0x89, 0x80], destination + word * 4)?;
        }
    }
    Ok(reload)
}

/// Reject mutated or unrelated objects before any linker/loader invocation.
pub fn audit_object(plan: &Plan, object: &[u8]) -> Result<ObjectFacts> {
    audit_internal_object(plan, object, None)
}

#[derive(Clone, Copy)]
pub(crate) struct AllocatedTableCode<'a> {
    pub(crate) text: &'a [u8],
    pub(crate) block_offset: u32,
    pub(crate) query_offset: u32,
}

pub(crate) fn audit_allocated_object(plan: &Plan, object: &[u8], canonical: AllocatedTableCode<'_>) -> Result<ObjectFacts> {
    audit_internal_object(plan, object, Some(canonical))
}

fn audit_internal_object(plan: &Plan, object: &[u8], canonical_allocated: Option<AllocatedTableCode<'_>>) -> Result<ObjectFacts> {
    plan.verify()?; require(!plan.tables.is_empty(),"dedicated audit requires resources")?;
    require(object.len() <= MAX_FILE,"object size bound")?;
    require(u16le(object,0)? == 0x8664 && u16le(object,2)? == 2 && u32le(object,4)? == 0
        && u16le(object,16)? == 0 && u16le(object,18)? == 0,"COFF header/target/timestamp")?;
    require(extent(object,20,8)? == b".text\0\0\0" && extent(object,60,8)? == b".rdata\0\0","COFF section names")?;
    for section in [20,60] {
        require(u32le(object,section+8)? == 0 && u32le(object,section+12)? == 0
            && u32le(object,section+28)? == 0 && u16le(object,section+34)? == 0,"COFF section auxiliary fields")?;
    }
    require(u32le(object,56)? == TEXT_FLAGS && u32le(object,96)? == DATA_FLAGS,"COFF readonly section flags/alignment")?;
    let text_size = u32le(object,36)?; let text_offset = u32le(object,40)?;
    let data_size = u32le(object,76)?; let data_offset = u32le(object,80)?;
    let text_end = add(text_offset,text_size)?;
    let aligned_data = add(text_end,3)? & !3;
    require(text_offset == 100 && data_offset == aligned_data,"COFF raw section layout")?;
    require(extent(object,text_end as usize,(data_offset-text_end) as usize)?.iter().all(|b| *b == 0),"COFF data padding")?;
    require(u32le(object,84)? == 0 && u16le(object,92)? == 0,"resource section stray relocation")?;
    let text = extent(object,text_offset as usize,text_size as usize)?;
    let data = extent(object,data_offset as usize,data_size as usize)?;
    let mut resources = Vec::with_capacity(plan.tables.len()); let mut resource_end = 0u32;
    for (id, table) in plan.tables.iter().enumerate() {
        let words = table.len() as u32; let bytes = words.checked_mul(4).ok_or_else(|| bad("table size"))?;
        for (i, word) in table.iter().enumerate() { require(u32le(data,resource_end as usize+i*4)? == *word,"resource raw word/identity mismatch")?; }
        resources.push(ResourceFacts { id:id as u32,word_count:words,section_offset:resource_end,symbol_index:(3+id) as u32 });
        resource_end = add(resource_end,bytes)?;
    }
    require(resource_end == data_size,"omitted or extra resource extent")?;
    let relocations = u16le(object,52)? as usize; let relocation_offset = u32le(object,44)?;
    let relocation_start = add(data_offset,data_size)?;
    require(relocation_offset == if relocations == 0 { 0 } else { relocation_start },"COFF relocation layout")?;
    let symbol_offset = u32le(object,8)? as usize; let symbol_count = u32le(object,12)? as usize;
    require(symbol_count == 3+resources.len() && symbol_offset == relocation_start as usize+relocations*10,"COFF symbol/relocation population")?;
    let strings_offset = symbol_offset.checked_add(symbol_count*18).ok_or_else(|| bad("symbol extent"))?;
    let strings_size = u32le(object,strings_offset)? as usize;
    require(strings_size >= 4 && strings_offset.checked_add(strings_size) == Some(object.len()),"COFF string/final extent")?;
    let strings = extent(object,strings_offset,strings_size)?;
    let mut names_end = 4usize; let mut function_offsets = Vec::new();
    for i in 0..symbol_count {
        let offset = symbol_offset+i*18; let name = if i < 3 { EXPORTS[i].to_string() } else { format!("mq_table_{}",i-3) };
        require(u32le(object,offset)? == 0 && u32le(object,offset+4)? as usize == names_end,"COFF canonical symbol name")?;
        require(names_end < strings.len(),"COFF symbol string extent")?;
        require(c_string(strings,names_end,strings.len()-names_end)? == name.as_str(),"COFF symbol/resource ID")?;
        names_end += name.len()+1;
        require(extent(object,offset+16,2)? == [2,0],"COFF symbol class/auxiliary")?;
        let value = u32le(object,offset+8)?;
        if i < 3 {
            require(u16le(object,offset+12)? == 1 && u16le(object,offset+14)? == 0x20 && value < text_size,"COFF function symbol")?;
            function_offsets.push(value);
        } else {
            require(u16le(object,offset+12)? == 2 && u16le(object,offset+14)? == 0 && value == resources[i-3].section_offset,"COFF resource symbol offset/type")?;
        }
    }
    require(names_end == strings.len() && function_offsets[0] == 0,"COFF extra strings/tick offset")?;
    let sites = if let Some(canonical) = canonical_allocated {
        // Decode the address forms before checking identity, so a changed
        // divisor, scaled load or parameter restore fails at the relevant site.
        let fields = (0..relocations).map(|i| u32le(object, relocation_start as usize + i * 10))
            .collect::<Result<Vec<_>>>()?;
        let block = function_offsets[1] as usize;
        let query = function_offsets[2] as usize;
        require(0 < block && block < query && query < text.len(), "allocated entry extents")?;
        let sites = decode_allocated_reads(plan, text, &[("tick", 0, block), ("block", block, query)], &fields)?;
        require(function_offsets[1..] == [canonical.block_offset, canonical.query_offset],
            "allocated entry offsets differ from the canonical Plan emission")?;
        require(text == canonical.text, "allocated code/descriptor differs from the canonical Plan emission")?;
        sites
    } else {
        decode(plan,text,function_offsets[1],function_offsets[2])?
    };
    require(relocations == sites.len(),"missing/stray table address relocation")?;
    for (i, site) in sites.iter().enumerate() {
        let offset = relocation_offset as usize+i*10;
        require(u32le(object,offset)? == site.relocation_offset && u32le(object,offset+4)? == resources[site.resource as usize].symbol_index
            && u16le(object,offset+8)? == 4,"table REL32 field/resource/type mismatch")?;
    }
    Ok(ObjectFacts { resources,sites,tick_offset:0,block_offset:function_offsets[1],query_offset:function_offsets[2],
        text_file_offset:text_offset,text_size,rdata_file_offset:data_offset,rdata_size:data_size })
}

fn decode_allocated_reads(plan: &Plan, text: &[u8], entries: &[(&'static str, usize, usize)], fields: &[u32]) -> Result<Vec<ReadSite>> {
    let mut reads = Vec::new();
    for (value, located) in plan.values.iter().enumerate() {
        let (index, resource, kind) = match located.instruction {
            Instruction::TableRead { index, resource } => (index, resource, ReadKind::Clamp),
            Instruction::TableReadWrap { index, resource } => (index, resource, ReadKind::Wrap),
            Instruction::TableLerpWrap { index, resource, fraction } => (index, resource, ReadKind::Lerp(fraction)),
            Instruction::TableCycle { resource, phase } => (phase, resource, ReadKind::Cycle),
            _ => continue,
        };
        reads.push((value, index, resource, kind));
    }
    require(fields.len() == entries.len() * reads.len(), "allocated relocation count")?;
    let mut sites = Vec::with_capacity(fields.len());
    let mut fields = fields.iter().copied();
    let mut code = Code { bytes: text, at: 0, sites: Vec::new() };
    for &(entry, mut previous_end, end) in entries {
        for &(value, index, resource, kind) in &reads {
            let field = fields.next().ok_or_else(|| bad("missing allocated relocation field"))? as usize;
            // MOVD, the selected index routine and the prefix of the RIP LEA.
            let prefix = match kind {
                ReadKind::Clamp => 29,
                ReadKind::Wrap => 36,
                ReadKind::Lerp(_) => 43,
                // The allocated phase guard uses R8D as its validity mask.
                ReadKind::Cycle => 169,
            };
            let start = field.checked_sub(prefix).ok_or_else(|| bad("allocated index prefix"))?;
            require(start >= previous_end && field <= end.saturating_sub(10), "allocated read outside its entry or overlapping")?;
            let source = extent(text, start + 3, 1)?[0];
            let destination = extent(text, field + 8, 1)?[0];
            require(source & !0x18 == 0xc0, "allocated index register")?;
            require(destination & !0x18 == 0x04, "allocated result register and memory form")?;
            let register = (destination >> 3) & 3;
            let cells = if matches!(kind, ReadKind::Lerp(_) | ReadKind::Cycle) {
                require(field <= end.saturating_sub(28), "allocated interpolation operands exceed entry")?;
                let saved = extent(text, field + 18, 1)?[0];
                let fractional = extent(text, field + 27, 1)?[0];
                require(saved & !0x18 == 0xc2 && fractional & !0x18 == 0xc0, "allocated interpolation registers")?;
                let right = (saved >> 3) & 3;
                let fraction = (fractional >> 3) & 3;
                let index_register = (source >> 3) & 3;
                require(right != register && fraction != register && fraction != right
                    && index_register != right && index_register != fraction, "interpolation registers alias a live operand")?;
                Some((right, fraction))
            } else {
                None
            };
            let length = plan.tables[resource as usize].len() as u32;
            require((1..=crate::plan::MAX_TABLE_ELEMENTS as u32).contains(&length), "allocated positive table length")?;
            code.at = start;
            code.take(&[0x66, 0x0f, 0x7e, source])?;
            match kind {
                ReadKind::Clamp => code.clamp_index(length - 1)?,
                ReadKind::Wrap => {
                    code.wrap_index(length, register)?;
                    code.take(&[0x66, 0x48, 0x0f, 0x7e, 0xc2 | (register << 3)])?;
                }
                ReadKind::Lerp(_) => {
                    let (right, _) = cells.ok_or_else(|| bad("missing allocated interpolation registers"))?;
                    code.wrap_index(length, right)?;
                    code.next_index()?;
                }
                ReadKind::Cycle => {
                    let (right, fraction) = cells.ok_or_else(|| bad("missing allocated cycle registers"))?;
                    code.cycle_position_with(length, register, right, fraction, None)?;
                    code.take(&[0x66, 0x48, 0x0f, 0x6e, 0xc2 | (right << 3)])?;
                    code.next_index()?;
                }
            }
            code.take(&[0x4c, 0x8d, 0x05])?;
            require(code.at == field, "allocated RIP displacement field")?;
            code.take(&[0, 0, 0, 0, 0xf3, 0x41, 0x0f, 0x10, destination, 0x80])?;
            if let Some((right, fraction)) = cells {
                code.take(&[0x45, 0x8b, 0x04, 0x90, 0x66, 0x48, 0x0f, 0x7e, 0xc2 | (right << 3)])?;
                code.take(&[0x66, 0x41, 0x0f, 0x6e, 0xc0 | (right << 3), 0x66, 0x0f, 0x7e, 0xc0 | (fraction << 3)])?;
                code.lerp_result_with(register, right, Some(fraction))?;
            }
            require(code.at <= end, "allocated operation exceeds its entry")?;
            previous_end = code.at;
            sites.push(ReadSite { resource, value, entry, clamp_offset: start as u32,
                relocation_offset: field as u32, index_offset: plan.scratch_offset(index),
                output_offset: plan.scratch_offset(value), upper_bound: length - 1 });
        }
    }
    Ok(sites)
}

struct Section { name:String, rva:u32, virtual_size:u32, raw:u32, size:u32, flags:u32 }
struct Pe<'a> { bytes:&'a [u8], sections:Vec<Section>, image_base:u64, directories:Vec<(u32,u32)> }
impl<'a> Pe<'a> {
    fn parse(bytes:&'a [u8], public_unwind_count: u32) -> Result<Self> {
        require(bytes.len() <= MAX_FILE && extent(bytes,0,2)? == b"MZ","PE size/DOS header")?;
        let head = u32le(bytes,0x3c)? as usize;
        require(head >= 64 && extent(bytes,head,4)? == b"PE\0\0","PE signature")?;
        require(u16le(bytes,head+4)? == 0x8664 && u32le(bytes,head+8)? == 0,"PE target/timestamp")?;
        require(u32le(bytes,head+12)? == 0 && u32le(bytes,head+16)? == 0,"PE COFF symbol table")?;
        let count = u16le(bytes,head+6)? as usize; let optional = head+24;
        let optional_size = u16le(bytes,head+20)? as usize;
        require(count > 0 && count <= 16 && optional_size == 240 && u16le(bytes,optional)? == 0x20b,"PE32+/section/optional extent")?;
        extent(bytes,optional,optional_size)?;
        require(u16le(bytes,head+22)? & 0x2022 == 0x2022 && u32le(bytes,optional+16)? == 0
            && u16le(bytes,optional+70)? & 0x140 == 0x140,"PE DLL/entry/NX/ASLR")?;
        require(u32le(bytes,optional+108)? == 16,"PE data directory extent")?;
        let image_base = u64le(bytes,optional+24)?;
        let section_align = u32le(bytes,optional+32)?; let file_align = u32le(bytes,optional+36)?;
        require(section_align == 4096 && file_align == 512 && image_base & 0xffff == 0,"PE image/file alignment")?;
        let mut directories = Vec::with_capacity(16);
        for i in 0..16 { directories.push((u32le(bytes,optional+112+i*8)?,u32le(bytes,optional+116+i*8)?)); }
        require(directories[1] == (0,0) && directories[12] == (0,0) && directories[13] == (0,0),"PE runtime import/IAT/delay-import")?;
        // Public objects need exactly one exception record; internal table
        // kernels have no unwind table. Neither shape needs loader fixups.
        if public_unwind_count != 0 {
            for (i, &directory) in directories.iter().enumerate().skip(1) {
                if i == 3 {
                    require(directory.0 != 0 && directory.1 == 12 * public_unwind_count, "PE public exception directory")?;
                } else {
                    require(directory == (0,0), "PE unexpected loader/runtime directory")?;
                }
            }
        } else {
            for i in [3,4,5,9,10,14] { require(directories[i] == (0,0),"PE unexpected loader/runtime directory")?; }
        }
        let headers = u32le(bytes,optional+60)?;
        require(headers as usize >= optional+optional_size+count*40 && headers as usize <= bytes.len()
            && headers % file_align == 0,"PE header extent")?;
        let mut sections:Vec<Section> = Vec::new(); let mut names = BTreeSet::new();
        for i in 0..count {
            let offset = optional+optional_size+i*40; let name_bytes = extent(bytes,offset,8)?;
            let length = name_bytes.iter().position(|b| *b == 0).unwrap_or(8);
            let name = std::str::from_utf8(&name_bytes[..length]).map_err(|_| bad("PE section name"))?.to_string();
            require(!name.is_empty() && names.insert(name.clone()),"PE section duplicate/name")?;
            let section = Section { name,rva:u32le(bytes,offset+12)?,virtual_size:u32le(bytes,offset+8)?,
                raw:u32le(bytes,offset+20)?,size:u32le(bytes,offset+16)?,flags:u32le(bytes,offset+36)? };
            require(section.rva >= 4096 && section.rva % section_align == 0 && section.raw >= headers
                && section.raw % file_align == 0 && section.size % file_align == 0 && section.virtual_size > 0
                && section.virtual_size <= section.size,"PE section raw/virtual extent/alignment")?;
            extent(bytes,section.raw as usize,section.size as usize)?;
            require(u32le(bytes,offset+24)? == 0 && u32le(bytes,offset+28)? == 0
                && u16le(bytes,offset+32)? == 0 && u16le(bytes,offset+34)? == 0,"PE section relocation/line fields")?;
            let rva_end = add(section.rva,section.virtual_size)?; let raw_end = add(section.raw,section.size)?;
            for other in &sections {
                require(rva_end <= other.rva || add(other.rva,other.virtual_size)? <= section.rva,"PE virtual sections overlap")?;
                require(raw_end <= other.raw || add(other.raw,other.size)? <= section.raw,"PE raw sections overlap")?;
            }
            require(section.flags & 0xa000_0000 != 0xa000_0000,"PE writable executable section")?;
            sections.push(section);
        }
        let sections_match = if public_unwind_count != 0 {
            sections.iter().map(|s| s.name.as_str()).eq([".text", ".rdata", ".pdata"])
        } else {
            names == [".rdata".to_string(), ".text".to_string()].into_iter().collect()
        };
        require(sections_match, "PE unexpected/omitted sections")?;
        let largest = sections.iter().map(|s| add(s.rva,s.virtual_size)).collect::<Result<Vec<_>>>()?.into_iter().max().unwrap();
        let image_end = add(largest,4095)? & !4095;
        require(u32le(bytes,optional+56)? == image_end,"PE size of image")?;
        let last_raw = sections.iter().map(|s| add(s.raw,s.size)).collect::<Result<Vec<_>>>()?.into_iter().max().unwrap();
        require(last_raw as usize == bytes.len(),"PE extra trailing bytes")?;
        Ok(Self { bytes,sections,image_base,directories })
    }
    fn locate(&self, rva:u32, size:u32) -> Result<(usize,u32)> {
        let end = add(rva,size)?; let mut found = None;
        for (i,section) in self.sections.iter().enumerate() {
            if rva >= section.rva && end <= add(section.rva,section.virtual_size)? {
                require(found.is_none(),"ambiguous RVA")?;
                let delta = rva-section.rva; require(add(delta,size)? <= section.size,"RVA without file bytes")?;
                found = Some((i,add(section.raw,delta)?));
            }
        }
        found.ok_or_else(|| bad("RVA outside resident section"))
    }
    fn bytes_at(&self, rva:u32, size:u32) -> Result<&'a [u8]> {
        let (_,raw) = self.locate(rva,size)?; extent(self.bytes,raw as usize,size as usize)
    }
    fn name_at(&self,rva:u32) -> Result<&'a str> {
        let (i,raw) = self.locate(rva,1)?; let section = &self.sections[i];
        c_string(self.bytes,raw as usize,(add(section.rva,section.virtual_size)?-rva).min(256) as usize)
    }
    fn exports(&self, expected: &[&str], exact_directory: bool) -> Result<Vec<(String,u32)>> {
        let (rva,size) = self.directories[0]; require(size >= 40,"PE missing export directory")?;
        let end = add(rva,size)?;
        if exact_directory {
            let (section, _) = self.locate(rva,size)?;
            require(self.sections[section].name == ".rdata", "PE export directory placement")?;
        }
        let header = self.bytes_at(rva,40)?;
        let count = expected.len() as u32;
        require(u32le(header,4)? == 0 && (!exact_directory || u32le(header,16)? == 1)
            && u32le(header,20)? == count && u32le(header,24)? == count, "PE export timestamp/population")?;
        let eat = u32le(header,28)?; let names = u32le(header,32)?; let ordinals = u32le(header,36)?;
        let inside = |start, length| -> Result<()> {
            require(!exact_directory || (start >= rva && add(start,length)? <= end), "PE export table outside its directory")
        };
        inside(eat,count * 4)?; inside(names,count * 4)?; inside(ordinals,count * 2)?;
        let mut result = Vec::new(); let mut seen = BTreeSet::new(); let mut used_ordinals = BTreeSet::new();
        for i in 0..count {
            let name_rva = u32le(self.bytes_at(add(names,i*4)?,4)?,0)?;
            let name = self.name_at(name_rva)?.to_string();
            inside(name_rva, name.len() as u32 + 1)?;
            let ordinal = u16le(self.bytes_at(add(ordinals,i*2)?,2)?,0)? as u32;
            require(ordinal < count && seen.insert(name.clone()) && used_ordinals.insert(ordinal),"PE export name/ordinal duplicate")?;
            let target = u32le(self.bytes_at(add(eat,ordinal*4)?,4)?,0)?;
            require(!(target >= rva && target < end),"PE export forwarder")?;
            let (section,_) = self.locate(target,1)?; require(self.sections[section].flags & 0x6000_0000 == 0x6000_0000,"PE export nonexecutable address")?;
            result.push((name,target));
        }
        let expected:BTreeSet<_> = expected.iter().map(|s| s.to_string()).collect();
        require(seen == expected,"PE exact ABI export names")?; result.sort(); Ok(result)
    }
}

#[derive(Clone)]
struct MapSymbol { section:usize, offset:u32, rva:u32 }
fn hex(value:&str) -> Result<u64> { u64::from_str_radix(value,16).map_err(|_| bad("map hexadecimal field")) }
fn map_symbols(map:&str, pe:&Pe, resources:usize, fixed:&[&str], object_name:&str) -> Result<BTreeMap<String,MapSymbol>> {
    require(map.len() <= 1024*1024 && !map.as_bytes().contains(&0),"map text bound")?;
    let mut result = BTreeMap::new(); let mut preferred = 0; let mut timestamp = 0;
    let mut wanted:BTreeSet<String> = fixed.iter().map(|s| s.to_string()).collect();
    for id in 0..resources { wanted.insert(format!("mq_table_{id}")); }
    for line in map.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Preferred load address is ") {
            require(hex(value)? == pe.image_base,"map preferred image base")?; preferred += 1;
        }
        if let Some(value) = line.strip_prefix("Timestamp is ") {
            require(value.split_whitespace().next() == Some("00000000"),"map timestamp")?; timestamp += 1;
        }
        let fields:Vec<_> = line.split_whitespace().collect();
        if fields.len() >= 2 && (wanted.contains(fields[1]) || fields[1].starts_with("mq_table_")) {
            require(fields.len() == 4 && wanted.contains(fields[1]) && fields[3] == object_name,"map exact object/symbol anchor")?;
            let (section,offset) = fields[0].split_once(':').ok_or_else(|| bad("map section address"))?;
            require(section.len() == 4 && offset.len() == 8 && fields[2].len() == 16,"map address widths")?;
            let section = usize::try_from(hex(section)?).map_err(|_| bad("map section"))?;
            require(section > 0 && section <= pe.sections.len(),"map section index")?;
            let offset = u32::try_from(hex(offset)?).map_err(|_| bad("map section offset"))?;
            let va = hex(fields[2])?; let rva = u32::try_from(va.checked_sub(pe.image_base).ok_or_else(|| bad("map VA below base"))?).map_err(|_| bad("map RVA extent"))?;
            require(add(pe.sections[section-1].rva,offset)? == rva,"map segment/RVA disagreement")?;
            require(result.insert(fields[1].to_string(),MapSymbol{section:section-1,offset,rva}).is_none(),"map duplicate anchor")?;
        }
    }
    require(preferred == 1 && timestamp == 1 && result.keys().cloned().collect::<BTreeSet<_>>() == wanted,"map missing resource/export anchors")?;
    Ok(result)
}

/// Independently prove actual linked readonly bytes and each REL32 target. The
/// sole tolerated object-to-image text edits are the previously decoded fields.
pub fn audit_linked(plan:&Plan, object:&[u8], image:&[u8], map:&str) -> Result<LinkedFacts> {
    audit_internal_linked(object, image, map, audit_object(plan, object)?, "native-tables.obj")
}

pub(crate) fn audit_allocated_linked(
    plan: &Plan, object: &[u8], image: &[u8], map: &str, canonical: AllocatedTableCode<'_>,
) -> Result<LinkedFacts> {
    audit_internal_linked(object, image, map, audit_allocated_object(plan, object, canonical)?, "native-allocated-tables.obj")
}

/// Check a relocation-free internal Native object after linking.
pub(crate) fn verify_internal_native_text(
    image: &[u8], code: &[u8], block_offset: u32, query_offset: u32,
) -> Result<()> {
    let pe = Pe::parse(image, 0)?;
    require(pe.directories.iter().skip(1).all(|directory| *directory == (0, 0)),
        "internal Native image has an unexpected loader directory")?;
    let sections = pe.sections.iter().map(|section| (section.name.as_str(), section.flags));
    require(sections.eq([(".text", 0x6000_0020), (".rdata", 0x4000_0040)]),
        "internal Native image section flags/order")?;
    let text = &pe.sections[0];
    let length = u32::try_from(code.len()).map_err(|_| bad("internal Native text size overflow"))?;
    require(block_offset > 0 && query_offset > block_offset && length > query_offset,
        "internal Native code entry offsets")?;
    require(text.virtual_size == length && pe.bytes_at(text.rva, length)? == code,
        "linked internal Native text differs from the object")?;
    let exports = pe.exports(&EXPORTS, true)?;
    for (name, offset) in EXPORTS.iter().zip([0, block_offset, query_offset]) {
        let rva = add(text.rva, offset)?;
        require(exports.iter().any(|(actual, address)| actual == *name && *address == rva),
            "linked internal Native export differs from the object entry")?;
    }
    Ok(())
}

fn audit_internal_linked(object: &[u8], image: &[u8], map: &str, facts: ObjectFacts, object_name: &str) -> Result<LinkedFacts> {
    let pe = Pe::parse(image,0)?;
    let anchors = map_symbols(map,&pe,facts.resources.len(),&EXPORTS,object_name)?;
    let exports = pe.exports(&EXPORTS,false)?;
    let tick = &anchors["mq_tick_v1"]; let text_section = &pe.sections[tick.section];
    require(text_section.name == ".text" && text_section.flags == 0x6000_0020 && tick.offset == 0,"linked text section/base/permissions")?;
    let text_rva = tick.rva;
    require(text_section.virtual_size == facts.text_size,"linked extra/omitted code")?;
    for (name,offset) in EXPORTS.iter().zip([facts.tick_offset,facts.block_offset,facts.query_offset]) {
        let anchor = &anchors[*name]; let rva = add(text_rva,offset)?;
        require(anchor.section == tick.section && anchor.rva == rva && exports.iter().any(|(n,v)| n.as_str() == *name && *v == rva),"linked export/map/object offset mismatch")?;
    }
    let resources = linked_resources(&pe, object, facts.rdata_file_offset, &facts.resources, &anchors)?;
    let original_text = extent(object,facts.text_file_offset as usize,facts.text_size as usize)?;
    let sites = linked_sites(&pe, text_rva, original_text, &facts.sites, &resources)?;
    Ok(LinkedFacts { object:facts,resources,sites,image_base:pe.image_base,text_rva,exports })
}

fn linked_resources(pe: &Pe, object: &[u8], rdata_offset: u32, resource_facts: &[ResourceFacts],
    anchors: &BTreeMap<String, MapSymbol>) -> Result<Vec<LinkedResource>> {
    let mut resources = Vec::new(); let mut data_base = None;
    for resource in resource_facts {
        let anchor = &anchors[&format!("mq_table_{}",resource.id)]; let bytes = resource.word_count*4;
        let (section,raw) = pe.locate(anchor.rva,bytes)?; let data = &pe.sections[section];
        require(section == anchor.section && data.name == ".rdata" && data.flags == 0x4000_0040 && anchor.rva % 4 == 0,"linked resource readonly/NX/alignment")?;
        let base = anchor.rva.checked_sub(resource.section_offset).ok_or_else(|| bad("resource base"))?;
        if let Some(previous) = data_base { require(previous == base,"linked resource declaration order/extent")?; } else { data_base = Some(base); }
        let original = extent(object,add(rdata_offset,resource.section_offset)? as usize,bytes as usize)?;
        require(pe.bytes_at(anchor.rva,bytes)? == original,"linked resource raw words")?;
        resources.push(LinkedResource { id:resource.id,rva:anchor.rva,file_offset:raw,bytes,characteristics:data.flags });
    }
    Ok(resources)
}

fn linked_sites(pe: &Pe, text_rva: u32, original_text: &[u8], read_sites: &[ReadSite],
    resources: &[LinkedResource]) -> Result<Vec<LinkedSite>> {
    let linked_text = pe.bytes_at(text_rva, original_text.len() as u32)?;
    let mut sites = Vec::new(); let mut masked = BTreeSet::new();
    for site in read_sites {
        let field_rva = add(text_rva,site.relocation_offset)?;
        let displacement = u32le(linked_text,site.relocation_offset as usize)? as i32;
        let target = field_rva as i64+4+displacement as i64;
        let expected = resources[site.resource as usize].rva;
        require(target == expected as i64,"linked REL32 target/resource ID mismatch")?;
        for offset in site.relocation_offset..add(site.relocation_offset,4)? { require(masked.insert(offset as usize),"overlapping address fields")?; }
        sites.push(LinkedSite { resource:site.resource,value:site.value,entry:site.entry,field_rva,target_rva:expected });
    }
    for (offset,(a,b)) in original_text.iter().zip(linked_text).enumerate() {
        require(masked.contains(&offset) || a == b,"linked instruction/descriptor changed outside REL32 fields")?;
    }
    Ok(sites)
}

/// Match one public image to the admitted, named COFF contribution. All text
/// changes must be the four-byte REL32 fields recognized by the object decoder.
pub fn audit_public_linked(plan: &Plan, layout: &crate::public::Layout, object: &[u8], image: &[u8],
    map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_object(plan, layout, object)?;
    join_public_image(object, image, map, facts, PublicProfile::Mono, "public-native.obj")
}

/// Match the eight-entry table image and both process unwind rows to its object.
pub fn audit_public_event_linked(plan: &Plan, layout: &crate::public::Layout, object: &[u8], image: &[u8],
    map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_event_object(plan, layout, object)?;
    join_public_image(object, image, map, facts, PublicProfile::Events, "public-native.obj")
}

/// Admit an exact completion-table DLL and its linker map after decoding its COFF.
/// The linker input must be named public-completion-tables.obj.
pub fn audit_public_completion_table_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_completion_table_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::completion_table(events), "public-completion-tables.obj")
}

/// Join the input-free Native completion object to its exact table image and linker map.
pub fn audit_public_generator_table_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_generator_table_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::generator_tables(events), "public-completion-tables.obj")
}

/// Join an exact Native mono completion object with both tables and rings to its linked image.
/// The linker input must be public-completion-table-rings.obj.
pub fn audit_public_completion_table_ring_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_completion_table_ring_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::completion_table_rings(events), "public-completion-table-rings.obj")
}

/// Join an exact input-free Native table and ring completion image to its object and map.
pub fn audit_public_generator_table_ring_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_generator_table_ring_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::generator_table_rings(events), "public-completion-table-rings.obj")
}

/// Admit a Native planar completion table image against its exact object and
/// map. The caller links the verified object as public-planar-completion-tables.obj.
pub fn audit_public_planar_completion_table_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_planar_completion_table_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::planar_completion_table(events, false),
        "public-planar-completion-tables.obj")
}

/// Join an exact Native planar completion image with tables and ring histories.
/// The linker input must be public-planar-completion-table-rings.obj.
pub fn audit_public_planar_completion_table_ring_linked(plan: &Plan, layout: &crate::public::Layout, events: bool,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_public_planar_completion_table_ring_object(plan, layout, events, object)?;
    join_public_image(object, image, map, facts, PublicProfile::planar_completion_table(events, true),
        "public-planar-completion-table-rings.obj")
}

/// Join a planar stereo image to the fully decoded COFF and the matching linker map.
pub fn audit_public_stereo_linked(program: &musicalqlang::ir::Program, plan: &Plan, layout: &crate::public::Layout,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    layout.verify_program(program, plan)?;
    audit_prepared_stereo_linked(plan, layout, object, image, map)
}

pub(crate) fn audit_prepared_stereo_linked(plan: &Plan, layout: &crate::public::Layout, object: &[u8], image: &[u8],
    map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_prepared_stereo_object(plan, layout, object)?;
    join_public_image(object, image, map, facts, PublicProfile::Stereo, "stereo-public.obj")
}

/// Verify both process entries against the exact stereo Program, object and map.
pub fn audit_public_stereo_event_linked(program: &musicalqlang::ir::Program, plan: &Plan, layout: &crate::public::Layout,
    object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    layout.verify_program(program, plan)?;
    audit_prepared_stereo_event_linked(plan, layout, object, image, map)
}

pub(crate) fn audit_prepared_stereo_event_linked(plan: &Plan, layout: &crate::public::Layout, object: &[u8], image: &[u8],
    map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_prepared_stereo_event_object(plan, layout, object)?;
    join_public_image(object, image, map, facts, PublicProfile::StereoEvents, "stereo-public.obj")
}

/// Admit the internal planar exports, unwind row, and relocated table cells
/// against the exact Plan and object contribution.
pub fn audit_internal_planar_table_linked(plan: &Plan, object: &[u8], image: &[u8], map: &str) -> Result<PublicLinkedTableFacts> {
    let facts = audit_internal_planar_table_object(plan, object)?;
    join_public_image(object, image, map, facts, PublicProfile::InternalPlanar, "native-tables.obj")
}

pub(crate) fn audit_allocated_planar_table_linked(plan: &Plan, object: &[u8], image: &[u8], map: &str,
    expected: &crate::native_public::PublicEncoding, body: &crate::native_public::TableBody,
) -> Result<PublicLinkedTableFacts> {
    let facts = audit_allocated_planar_table_object(plan, object, expected, body)?;
    join_public_image(object, image, map, facts, PublicProfile::InternalPlanar, "native-allocated-tables.obj")
}

fn join_public_image(object: &[u8], image: &[u8], map: &str, facts: PublicTableFacts, profile: PublicProfile,
    object_name: &str) -> Result<PublicLinkedTableFacts> {
    let events = profile.events();
    let coff = crate::public_object::Object::read(object)?;
    let count = if events { 2 } else { 1 };
    let pe = Pe::parse(image, count)?;
    let pdata_bytes = count * 12;
    let unwind_bytes = count * 8;
    let [text, rdata, pdata] = pe.sections.as_slice() else { return Err(bad("public image section count")); };
    require(text.flags == 0x6000_0020 && rdata.flags == 0x4000_0040 && pdata.flags == 0x4000_0040
        && text.virtual_size == facts.text_size && pdata.virtual_size == pdata_bytes, "public image section permissions and extents")?;
    let text_rva = text.rva;
    let expected_exports = profile.exports();
    let exports = pe.exports(expected_exports, true)?;
    let mut symbols = expected_exports.to_vec();
    let [body_start_name, body_end_name, end_name, unwind_name] = profile.process_symbols();
    symbols.extend([body_start_name, body_end_name, end_name, unwind_name]);
    let [event_begin_name, event_end_name, event_return_name, event_unwind_name] = profile.event_symbols();
    if events {
        symbols.extend([event_begin_name, event_end_name, event_return_name, event_unwind_name]);
    }
    let anchors = map_symbols(map, &pe, facts.resources.len(), &symbols, object_name)?;
    for (index, name) in expected_exports.iter().enumerate() {
        let offset = coff.symbols()[index].as_ref().ok_or_else(|| bad("public object export missing"))?.value as u32;
        let rva = add(text_rva, offset)?;
        require(anchors[*name].section == 0 && anchors[*name].rva == rva
            && exports.iter().any(|(export, target)| export.as_str() == *name && *target == rva), "public linked export object offset")?;
    }
    let process_start = add(text_rva, facts.process_offset)?;
    let process_end_symbol = |ordinal: usize| -> Result<u32> {
        let end = coff.symbols().get(expected_exports.len() + 2 * ordinal).and_then(Option::as_ref)
            .ok_or_else(|| bad("process end symbol missing"))?;
        u32::try_from(end.value).map_err(|_| bad("process end symbol overflow"))
    };
    let ordinary_end = process_end_symbol(0)?;
    let process_end = add(text_rva, ordinary_end)?;
    let check_markers = |markers: [(&str, u32); 3]| -> Result<()> {
        for (name, offset) in markers {
            require(anchors[name].section == 0 && anchors[name].rva == add(text_rva, offset)?, "public linked process marker")?;
        }
        Ok(())
    };
    check_markers([(body_start_name, facts.body_start), (body_end_name, facts.body_end), (end_name, ordinary_end)])?;
    if let Some(event) = &facts.events {
        check_markers([(event_begin_name, event.body_start), (event_end_name, event.body_end),
            (event_return_name, process_end_symbol(1)?)])?;
    }
    let resources = linked_resources(&pe, object, facts.rdata_file_offset, &facts.resources, &anchors)?;
    require(resources.first().is_some_and(|resource| resource.rva == rdata.rva), "public linked first resource extent")?;
    let (export_rva, export_size) = pe.directories[0];
    let resource = resources.last().ok_or_else(|| bad("public linked resources absent"))?;
    require(add(resource.rva, resource.bytes)? == export_rva, "public linked resource and export boundary")?;
    let unwind = &anchors[unwind_name];
    let unwind_rva = unwind.rva;
    let export_end = add(export_rva, export_size)?;
    require(unwind.section == 1 && (add(export_end, 3)? & !3) == unwind_rva
        && add(unwind_rva, unwind_bytes)? == add(rdata.rva, rdata.virtual_size)?, "public linked unwind placement")?;
    let aligned_padding = unwind_rva - export_end;
    require(pe.bytes_at(export_end, aligned_padding)?.iter().all(|&byte| byte == 0), "public linked unwind alignment filler")?;
    require(pe.bytes_at(unwind_rva, unwind_bytes)? == coff.raw_section(2)?, "public linked unwind bytes")?;
    require(pe.directories[3] == (pdata.rva, pdata_bytes), "public linked runtime function placement")?;
    let rows = pe.bytes_at(pdata.rva, pdata_bytes)?;
    check_runtime_function(&rows[..12], process_start, process_end, unwind_rva)?;
    let event_unwind = if let Some(event) = &facts.events {
        let event_xdata = &anchors[event_unwind_name];
        let unwind_rva = add(unwind_rva, 8)?;
        require(event_xdata.section == 1 && event_xdata.rva == unwind_rva, "public linked event unwind placement")?;
        let start = add(text_rva, event.process_offset)?;
        let end = add(text_rva, process_end_symbol(1)?)?;
        check_runtime_function(&rows[12..], start, end, unwind_rva)?;
        Some(PublicLinkedEventUnwind { unwind_rva, process_range: (start, end) })
    } else { None };
    let original_text = extent(object, facts.text_file_offset as usize, facts.text_size as usize)?;
    let sites = linked_sites(&pe, text_rva, original_text, &facts.sites, &resources)?;
    Ok(PublicLinkedTableFacts { object: facts, image_base: pe.image_base, text_rva, exports, resources, sites,
        unwind_rva, process_range: (process_start, process_end), event_unwind })
}

impl PublicLinkedTableFacts {
    pub(crate) fn internal_planar_json(&self, allocated: bool) -> String {
        let status = if allocated { "ALLOCATED_NATIVE_PLANAR_TABLE_ADDRESS_ADMITTED" }
            else { "NATIVE_PLANAR_TABLE_ADDRESS_ADMITTED" };
        let resources = self.resources.iter().map(|resource| {
            format!("{{\"id\":{},\"rva\":{},\"bytes\":{}}}", resource.id, resource.rva, resource.bytes)
        }).collect::<Vec<_>>().join(",");
        let sites = self.sites.iter().map(|site| {
            format!("{{\"value\":{},\"resource\":{},\"field_rva\":{},\"target_rva\":{}}}",
                site.value, site.resource, site.field_rva, site.target_rva)
        }).collect::<Vec<_>>().join(",");
        format!("{{\n  \"schema\": 1,\n  \"status\": \"{status}\",\n  \"image_base\": {},\n  \"text_rva\": {},\n  \"process_rva\": {},\n  \"process_end_rva\": {},\n  \"unwind_rva\": {},\n  \"resources\": [{resources}],\n  \"sites\": [{sites}]\n}}\n",
            self.image_base, self.text_rva, self.process_range.0, self.process_range.1, self.unwind_rva)
    }
}

fn check_runtime_function(row: &[u8], start: u32, end: u32, unwind: u32) -> Result<()> {
    require([u32le(row, 0)?, u32le(row, 4)?, u32le(row, 8)?] == [start, end, unwind],
        "public linked runtime function range")
}

impl LinkedFacts {
    /// Stable factual sidecar, subordinate to raw object/image/map admission.
    pub fn json(&self) -> String {
        self.json_with_status("C029_NATIVE_TABLE_ADDRESS_ADMITTED")
    }

    pub(crate) fn allocated_json(&self) -> String {
        self.json_with_status("C379_ALLOCATED_NATIVE_TABLE_ADDRESS_ADMITTED")
    }

    fn json_with_status(&self, status: &str) -> String {
        let object = &self.object;
        let resources = self.resources.iter().zip(&object.resources).map(|(r,o)| format!("{{\"id\":{},\"word_count\":{},\"section_offset\":{},\"symbol_index\":{},\"rva\":{},\"file_offset\":{},\"bytes\":{},\"characteristics\":{}}}",r.id,o.word_count,o.section_offset,o.symbol_index,r.rva,r.file_offset,r.bytes,r.characteristics)).collect::<Vec<_>>().join(",");
        let sites = self.sites.iter().zip(&object.sites).map(|(s,o)| format!("{{\"resource\":{},\"value\":{},\"entry\":\"{}\",\"clamp_offset\":{},\"relocation_offset\":{},\"index_offset\":{},\"output_offset\":{},\"upper_bound\":{},\"field_rva\":{},\"target_rva\":{}}}",s.resource,s.value,s.entry,o.clamp_offset,o.relocation_offset,o.index_offset,o.output_offset,o.upper_bound,s.field_rva,s.target_rva)).collect::<Vec<_>>().join(",");
        let exports = self.exports.iter().map(|(name,rva)| format!("{{\"name\":\"{name}\",\"rva\":{rva}}}")).collect::<Vec<_>>().join(",");
        format!("{{\n  \"schema\": 1,\n  \"status\": \"{status}\",\n  \"image_base\": {},\n  \"text_rva\": {},\n  \"object\": {{\"tick_offset\":{},\"block_offset\":{},\"query_offset\":{},\"text_file_offset\":{},\"text_size\":{},\"rdata_file_offset\":{},\"rdata_size\":{}}},\n  \"resources\": [{}],\n  \"sites\": [{}],\n  \"exports\": [{}]\n}}\n",self.image_base,self.text_rva,object.tick_offset,object.block_offset,object.query_offset,object.text_file_offset,object.text_size,object.rdata_file_offset,object.rdata_size,resources,sites,exports)
    }
}
