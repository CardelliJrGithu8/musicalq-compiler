use super::{comparison_operands, scalar_compare, signed_comparison_result, signed_to_f32, Encoding};
use super::rings::{RingLayout, TapPolicy};
use super::tables::{emit_allocated_cycle, emit_allocated_lerp, emit_allocated_read, TableEncoding, TableRelocation};
use crate::plan::{Arithmetic, BooleanOp, Instruction, IntegerArithmetic, PairOp, Plan, ScalarType, UnaryOp, FP_MODE};
use crate::Result;
use std::fmt::Write;

const VALUE_REGISTERS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllocationReport {
    pub scratch_reads: usize,
    pub scratch_writes: usize,
    pub spill_reloads: usize,
    pub spill_stores: usize,
    pub spill_values: Vec<usize>,
    pub peak_live_values: usize,
    pub value_registers: usize,
    pub reserved_registers: [&'static str; 2],
    pub register_copies: usize,
    pub destructive_operand_copies: usize,
    pub bit_transfers: usize,
    pub values: usize,
    pub use_occurrences: usize,
    pub register_requests: usize,
    pub register_candidates_examined: usize,
    pub eviction_decisions: usize,
    pub static_body_instructions: usize,
    pub compile_work_bound: String,
    pub processing_work_bound: String,
    pub remarks: Vec<String>,
}

impl AllocationReport {
    pub fn dump(&self) -> String {
        let mut text = format!("native-allocated-v1 values={} use_occurrences={} value_registers={} reserved={:?}\nscratch_reads={} scratch_writes={} spill_reloads={} spill_stores={} spill_values={:?}\npeak_live_values={} register_copies={} destructive_operand_copies={} bit_transfers={} register_requests={} register_candidates_examined={} eviction_decisions={} static_body_instructions={}\ncompile_work_bound={}\nprocessing_work_bound={}\n",
            self.values, self.use_occurrences, self.value_registers, self.reserved_registers,
            self.scratch_reads, self.scratch_writes, self.spill_reloads, self.spill_stores,
            self.spill_values, self.peak_live_values, self.register_copies,
            self.destructive_operand_copies, self.bit_transfers, self.register_requests,
            self.register_candidates_examined, self.eviction_decisions,
            self.static_body_instructions, self.compile_work_bound, self.processing_work_bound);
        for remark in &self.remarks { writeln!(text, "remark: {remark}").unwrap(); }
        text
    }
}

fn copy(e: &mut Encoding, destination: u8, source: u8) {
    e.instruction(&[0xf3, 0x0f, 0x10, 0xc0 | (destination << 3) | source],
        &format!("movss xmm{destination}, xmm{source}"));
}

fn from_eax(e: &mut Encoding, destination: u8) {
    e.instruction(&[0x66, 0x0f, 0x6e, 0xc0 | (destination << 3)],
        &format!("movd xmm{destination}, eax"));
}

fn to_eax(e: &mut Encoding, source: u8) {
    e.instruction(&[0x66, 0x0f, 0x7e, 0xc0 | (source << 3)],
        &format!("movd eax, xmm{source}"));
}

fn to_r8d(e: &mut Encoding, source: u8) {
    e.instruction(&[0x66, 0x41, 0x0f, 0x7e, 0xc0 | (source << 3)],
        &format!("movd r8d, xmm{source}"));
}

fn literal(e: &mut Encoding, destination: u8, bits: u32) {
    let mut bytes = vec![0xb8];
    bytes.extend_from_slice(&bits.to_le_bytes());
    e.instruction(&bytes, &format!("mov eax, {bits}"));
    from_eax(e, destination);
}

struct Allocator<'a> {
    plan: &'a Plan,
    rings: Vec<RingLayout>,
    types: Vec<ScalarType>,
    encoding: Encoding,
    relocations: Vec<TableRelocation>,
    uses: Vec<Vec<usize>>,
    cursors: Vec<usize>,
    locations: Vec<Option<u8>>,
    materialized: Vec<bool>,
    registers: [Option<usize>; VALUE_REGISTERS],
    live_values: usize,
    report: AllocationReport,
}

impl<'a> Allocator<'a> {
    fn new(plan: &'a Plan, table_reads: bool) -> Result<Self> {
        if table_reads {
            crate::completion::require_none(plan)?;
            if plan.channels.is_some() { return Err(super::CHANNEL_EMISSION_UNSUPPORTED.into()); }
            if plan.tables.is_empty() { return Err("allocated Native table encoding requires declared resources".into()); }
        } else {
            super::require_allocated_mono_plan(plan)?;
        }
        Self::for_shape(plan)
    }

    fn for_shape(plan: &'a Plan) -> Result<Self> {
        let (rings, types) = if plan.delays.is_empty() {
            plan.verify()?;
            (Vec::new(), Vec::new())
        } else {
            RingLayout::admit(plan, TapPolicy::F32AndI32)?
        };
        let mut uses = vec![Vec::new(); plan.values.len()];
        for (position, value) in plan.values.iter().enumerate() {
            match value.instruction {
                Instruction::Neg(a) | Instruction::Not(a) | Instruction::IntNeg(a) | Instruction::ToF32(a) | Instruction::Unary(_, a)
                    | Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } | Instruction::Tap { distance: a, .. } => uses[a].push(position),
                Instruction::Binary(_, a, b) | Instruction::Compare(_, a, b) | Instruction::Boolean(_, a, b) | Instruction::Pair(_, a, b)
                    | Instruction::IntBinary(_, a, b) | Instruction::IntCompare(_, a, b)
                    | Instruction::TableLerpWrap { index: a, fraction: b, .. } => {
                    uses[a].push(position);
                    uses[b].push(position);
                }
                Instruction::Select(condition, when_true, when_false) => {
                    uses[condition].push(position);
                    uses[when_true].push(position);
                    uses[when_false].push(position);
                }
                _ => {}
            }
        }
        for (i, (_, value)) in plan.writes.iter().enumerate() {
            uses[*value].push(plan.values.len() + i);
        }
        let ring_start = plan.values.len() + plan.writes.len();
        for (i, delay) in plan.delays.iter().enumerate() {
            if let Some(value) = delay.write { uses[value].push(ring_start + i); }
        }
        let output_start = ring_start + plan.delays.len();
        for (index, &value) in outputs(plan).iter().enumerate() {
            uses[value].push(output_start + index);
        }
        let occurrences = uses.iter().map(Vec::len).sum();
        Ok(Self {
            plan,
            rings,
            types,
            encoding: Encoding { bytes: Vec::new(), assembly: String::new() },
            relocations: Vec::new(),
            uses,
            cursors: vec![0; plan.values.len()],
            locations: vec![None; plan.values.len()],
            materialized: vec![false; plan.values.len()],
            registers: [None; VALUE_REGISTERS],
            live_values: 0,
            report: AllocationReport {
                scratch_reads: 0, scratch_writes: 0, spill_reloads: 0, spill_stores: 0,
                spill_values: Vec::new(), peak_live_values: 0,
                value_registers: VALUE_REGISTERS, reserved_registers: ["xmm4", "xmm5"],
                register_copies: 0, destructive_operand_copies: 0, bit_transfers: 0,
                values: plan.values.len(), use_occurrences: occurrences,
                register_requests: 0, register_candidates_examined: 0,
                eviction_decisions: 0, static_body_instructions: 0,
                compile_work_bound: "Allocator O(V+U+W) work and storage; every use cursor advances once; at most V+U register requests each examine at most four registers; V<=65536, W<=1024, U<=3V+W+1; preceding Plan verification uses standard HashSet duplicate checks with expected O(W), conservatively bounded O(W^2), work".into(),
                processing_work_bound: "Fixed emitted scalar body per frame; no dynamic allocation, allocator, stack frame, helper call, search, or data-dependent branch; scratch capacity remains V existing prepared words; each immutable value is spilled at most once and reloaded at most once per use occurrence".into(),
                remarks: vec![
                    "Static counts cover one scalar body through ordered state commits and the output register copy; wrapper setup, MXCSR, input transport and loop control are excluded; these counts are not measured timing or cache traffic".into(),
                    "XMM0..3 hold values; XMM4 retains input and XMM5 retains sample rate; tick copies incoming XMM2/XMM3 before definitions, while block uses its existing input/rate loads with those reserved destinations".into(),
                    "Farthest remaining next use is evicted; equal next uses choose the lowest register index; a free lowest-index register is preferred; only live values lacking a scratch materialization are spilled".into(),
                    "All Plan definitions execute in source order, including unused definitions; no constant/read rematerialization, reassociation, contraction, rate hoisting, scheduling or unrolling is performed".into(),
                    "register_copies counts body MOVSS register copies and all body MOVD transfers; bit_transfers is the MOVD subset; destructive_operand_copies is the MOVSS subset preserving a future first-operand use; scratch_reads/spill_reloads and scratch_writes/spill_stores are matching static counts".into(),
                    "peak_live_values counts values with remaining uses after each definition and each terminal use; temporary destructive copies are separately counted; output and every deferred state commit are terminal uses".into(),
                    "Bool values and persistent state use canonical low words 0/1; F32, I32 and Bool state/scratch loads, spills and commits transport raw words; select pins all three dependencies and transports chosen bits without arithmetic".into(),
                    "I32 negation/addition/subtraction/multiplication wrap at 32 bits; signed comparisons normalize their SETcc result to 0/1; CVTSI2SS reads a signed 32-bit EAX source under the installed nearest-even MXCSR mode".into(),
                    "Allocated select and integer binary/comparison forms use volatile R8D after the block descriptor pointer's final setup use, with no R8 dependency inside the loop".into(),
                ],
            },
        })
    }

    fn next_use(&self, value: usize) -> Option<usize> {
        self.uses[value].get(self.cursors[value]).copied()
    }

    fn live_after(&self, value: usize, position: usize) -> bool {
        let mut cursor = self.cursors[value];
        while self.uses[value].get(cursor) == Some(&position) { cursor += 1; }
        self.uses[value].get(cursor).is_some()
    }

    fn detach(&mut self, register: u8) {
        if let Some(value) = self.registers[register as usize].take() {
            self.locations[value] = None;
        }
    }

    fn vacant(&mut self, position: usize, pinned: u8) -> Result<u8> {
        self.report.register_requests += 1;
        let mut selected = None;
        let mut farthest = 0;
        for register in 0..VALUE_REGISTERS {
            self.report.register_candidates_examined += 1;
            if pinned & (1 << register) != 0 { continue; }
            let Some(value) = self.registers[register] else { return Ok(register as u8); };
            let next = self.next_use(value).unwrap_or(usize::MAX);
            if next < position { return Err("native allocation unconsumed-use invariant".into()); }
            if selected.is_none() || next > farthest {
                selected = Some(register as u8);
                farthest = next;
            }
        }
        let register = selected.ok_or("native allocation exhausted four unpinned value registers")?;
        let value = self.registers[register as usize].ok_or("native allocation victim invariant")?;
        self.report.eviction_decisions += 1;
        if self.next_use(value).is_some() && !self.materialized[value] {
            self.encoding.store(register, self.plan.scratch_offset(value));
            self.materialized[value] = true;
            self.report.scratch_writes += 1;
            self.report.spill_stores += 1;
            self.report.spill_values.push(value);
        }
        self.detach(register);
        Ok(register)
    }

    fn assign(&mut self, register: u8, value: usize) -> Result<()> {
        if self.registers[register as usize].is_some() || self.locations[value].is_some() {
            return Err("native allocation assignment invariant".into());
        }
        self.registers[register as usize] = Some(value);
        self.locations[value] = Some(register);
        Ok(())
    }

    fn ensure(&mut self, value: usize, position: usize, pinned: u8) -> Result<u8> {
        if let Some(register) = self.locations[value] { return Ok(register); }
        if !self.materialized[value] || self.next_use(value) != Some(position) {
            return Err(format!("native allocation lost live value {value} at use {position}"));
        }
        let register = self.vacant(position, pinned)?;
        self.encoding.load(register, 1, self.plan.scratch_offset(value));
        self.report.scratch_reads += 1;
        self.report.spill_reloads += 1;
        self.assign(register, value)?;
        Ok(register)
    }

    fn consume(&mut self, position: usize, values: &[usize]) {
        for value in values {
            let was_live = self.next_use(*value).is_some();
            while self.next_use(*value) == Some(position) { self.cursors[*value] += 1; }
            if was_live && self.next_use(*value).is_none() {
                self.live_values -= 1;
                if let Some(register) = self.locations[*value] { self.detach(register); }
            }
        }
    }

    fn define(&mut self, value: usize, register: u8, position: usize, operands: &[usize]) -> Result<()> {
        self.assign(register, value)?;
        if self.next_use(value).is_some() { self.live_values += 1; }
        self.consume(position, operands);
        if self.next_use(value).is_none() { self.detach(register); }
        self.report.peak_live_values = self.report.peak_live_values.max(self.live_values);
        Ok(())
    }

    fn destination(&mut self, first: usize, first_register: u8, position: usize, pinned: u8) -> Result<u8> {
        if self.live_after(first, position) { self.vacant(position, pinned) }
        else {
            self.detach(first_register);
            Ok(first_register)
        }
    }

    fn run(mut self) -> Result<(TableEncoding, AllocationReport)> {
        let plan = self.plan;
        let mut interpolation = false;
        for (position, value) in plan.values.iter().enumerate() {
            match value.instruction {
                Instruction::TableRead { resource, index } | Instruction::TableReadWrap { resource, index } => {
                    let source = self.ensure(index, position, 0)?;
                    let destination = self.destination(index, source, position, 1 << source)?;
                    to_eax(&mut self.encoding, source);
                    let wrap = matches!(value.instruction, Instruction::TableReadWrap { .. });
                    let length = plan.tables[resource as usize].len() as u32;
                    let offset = emit_allocated_read(&mut self.encoding, resource, length, destination, wrap);
                    self.relocations.push(TableRelocation {
                        offset: u32::try_from(offset).map_err(|_| "allocated table relocation offset exceeds COFF bounds")?,
                        resource,
                    });
                    self.report.bit_transfers += if wrap { 3 } else { 1 };
                    self.report.register_copies += if wrap { 3 } else { 1 };
                    self.define(position, destination, position, &[index])?;
                }
                Instruction::TableLerpWrap { resource, index, fraction } => {
                    let source = self.ensure(index, position, 0)?;
                    let fractional = self.ensure(fraction, position, 1 << source)?;
                    let pinned = (1 << source) | (1 << fractional);
                    let destination = self.destination(index, source, position, pinned)?;
                    let right = self.vacant(position, pinned | (1 << destination))?;
                    to_eax(&mut self.encoding, source);
                    let length = plan.tables[resource as usize].len() as u32;
                    let offset = emit_allocated_lerp(&mut self.encoding, resource, length, destination, right, fractional)?;
                    self.relocations.push(TableRelocation {
                        offset: u32::try_from(offset).map_err(|_| "allocated table relocation offset exceeds COFF bounds")?,
                        resource,
                    });
                    self.report.bit_transfers += 7;
                    self.report.register_copies += 8;
                    self.define(position, destination, position, &[index, fraction])?;
                    interpolation = true;
                }
                Instruction::TableCycle { resource, phase } => {
                    let source = self.ensure(phase, position, 0)?;
                    let destination = self.destination(phase, source, position, 1 << source)?;
                    let pinned = (1 << source) | (1 << destination);
                    let right = self.vacant(position, pinned)?;
                    let fraction = self.vacant(position, pinned | (1 << right))?;
                    to_eax(&mut self.encoding, source);
                    let length = plan.tables[resource as usize].len() as u32;
                    let offset = emit_allocated_cycle(&mut self.encoding, resource, length, destination, right, fraction)?;
                    self.relocations.push(TableRelocation {
                        offset: u32::try_from(offset).map_err(|_| "allocated table relocation offset exceeds COFF bounds")?,
                        resource,
                    });
                    self.report.bit_transfers += 13;
                    self.report.register_copies += 16;
                    self.define(position, destination, position, &[phase])?;
                    interpolation = true;
                }
                Instruction::Tap { delay, distance } => {
                    let ring = self.rings[delay as usize];
                    let source = self.ensure(distance, position, 0)?;
                    let destination = self.destination(distance, source, position, 1 << source)?;
                    let transfers = match self.types[distance] {
                        ScalarType::I32 => {
                            to_eax(&mut self.encoding, source);
                            ring.read_eax_i32(&mut self.encoding, destination, destination);
                            3
                        }
                        ScalarType::F32 => {
                            let shadow = self.vacant(position, (1 << source) | (1 << destination))?;
                            if destination != source {
                                copy(&mut self.encoding, destination, source);
                                self.report.register_copies += 1;
                                self.report.destructive_operand_copies += 1;
                            }
                            ring.read_xmm_f32(&mut self.encoding, destination, shadow);
                            4
                        }
                        ScalarType::Bool => return Err("native allocation ring distance type invariant".into()),
                    };
                    self.report.register_copies += transfers;
                    self.report.bit_transfers += transfers;
                    self.define(position, destination, position, &[distance])?;
                }
                Instruction::InputChannel(channel) => {
                    let register = self.vacant(position, 0)?;
                    self.encoding.planar_index();
                    self.encoding.planar_sample(register, channel, false);
                    self.define(position, register, position, &[])?;
                }
                Instruction::Neg(a) | Instruction::Not(a)
                | Instruction::Unary(UnaryOp::Abs | UnaryOp::IntAbs | UnaryOp::IntNot, a) => {
                    let source = self.ensure(a, position, 0)?;
                    let destination = self.destination(a, source, position, 1 << source)?;
                    to_eax(&mut self.encoding, source);
                    match value.instruction {
                        Instruction::Neg(_) => self.encoding.instruction(&[0x35, 0, 0, 0, 0x80], "xor eax, 2147483648"),
                        Instruction::Not(_) => self.encoding.instruction(&[0x83, 0xf0, 0x01], "xor eax, 1"),
                        Instruction::Unary(UnaryOp::Abs, _) => {
                            self.encoding.instruction(&[0x25, 0xff, 0xff, 0xff, 0x7f], "and eax, 2147483647");
                        }
                        Instruction::Unary(UnaryOp::IntAbs, _) => {
                            self.encoding.instruction(&[0x41, 0x89, 0xc0], "mov r8d, eax");
                            self.encoding.instruction(&[0x41, 0xc1, 0xf8, 0x1f], "sar r8d, 31");
                            self.encoding.instruction(&[0x44, 0x31, 0xc0], "xor eax, r8d");
                            self.encoding.instruction(&[0x44, 0x29, 0xc0], "sub eax, r8d");
                        }
                        Instruction::Unary(UnaryOp::IntNot, _) => self.encoding.instruction(&[0xf7, 0xd0], "not eax"),
                        _ => unreachable!("bitwise unary operation"),
                    }
                    from_eax(&mut self.encoding, destination);
                    self.report.register_copies += 2;
                    self.report.bit_transfers += 2;
                    self.define(position, destination, position, &[a])?;
                }
                Instruction::Unary(UnaryOp::Sqrt | UnaryOp::ToI32, a) => {
                    let source = self.ensure(a, position, 0)?;
                    let destination = self.destination(a, source, position, 1 << source)?;
                    if matches!(value.instruction, Instruction::Unary(UnaryOp::Sqrt, _)) {
                        self.encoding.instruction(&[0xf3, 0x0f, 0x51, 0xc0 | (destination << 3) | source],
                            &format!("sqrtss xmm{destination}, xmm{source}"));
                    } else {
                        self.encoding.instruction(&[0xf3, 0x0f, 0x2c, 0xc0 | source], &format!("cvttss2si eax, xmm{source}"));
                        from_eax(&mut self.encoding, destination);
                        self.report.register_copies += 1;
                        self.report.bit_transfers += 1;
                    }
                    self.define(position, destination, position, &[a])?;
                }
                Instruction::Binary(_, a, b) | Instruction::Pair(PairOp::Min | PairOp::Max, a, b) => {
                    let first = self.ensure(a, position, 0)?;
                    let second = self.ensure(b, position, 1 << first)?;
                    let destination = self.destination(a, first, position, (1 << first) | (1 << second))?;
                    if destination != first {
                        copy(&mut self.encoding, destination, first);
                        self.report.register_copies += 1;
                        self.report.destructive_operand_copies += 1;
                    }
                    let (opcode, name) = match value.instruction {
                        Instruction::Binary(Arithmetic::Add, ..) => (0x58, "addss"),
                        Instruction::Binary(Arithmetic::Sub, ..) => (0x5c, "subss"),
                        Instruction::Binary(Arithmetic::Mul, ..) => (0x59, "mulss"),
                        Instruction::Binary(Arithmetic::Div, ..) => (0x5e, "divss"),
                        Instruction::Pair(PairOp::Min, ..) => (0x5d, "minss"),
                        Instruction::Pair(PairOp::Max, ..) => (0x5f, "maxss"),
                        _ => unreachable!("admitted scalar f32 operation"),
                    };
                    self.encoding.instruction(&[0xf3, 0x0f, opcode, 0xc0 | (destination << 3) | second],
                        &format!("{name} xmm{destination}, xmm{second}"));
                    self.define(position, destination, position, &[a, b])?;
                }
                Instruction::Pair(op, a, b) => {
                    let first = self.ensure(a, position, 0)?;
                    let second = self.ensure(b, position, 1 << first)?;
                    let destination = self.destination(a, first, position, (1 << first) | (1 << second))?;
                    to_eax(&mut self.encoding, first);
                    match op {
                        PairOp::Shl | PairOp::Sar | PairOp::Shr => {
                            // CL supplies the low five count bits. Retain the full
                            // RCX context pointer across the register-only operation.
                            self.encoding.instruction(&[0x49, 0x89, 0xc8], "mov r8, rcx");
                            self.encoding.instruction(&[0x66, 0x0f, 0x7e, 0xc1 | (second << 3)], &format!("movd ecx, xmm{second}"));
                            let (mode, name) = match op {
                                PairOp::Shl => (0xe0, "shl"), PairOp::Sar => (0xf8, "sar"), PairOp::Shr => (0xe8, "shr"),
                                _ => unreachable!(),
                            };
                            self.encoding.instruction(&[0xd3, mode], &format!("{name} eax, cl"));
                            self.encoding.instruction(&[0x4c, 0x89, 0xc1], "mov rcx, r8");
                        }
                        PairOp::IntMin | PairOp::IntMax => {
                            to_r8d(&mut self.encoding, second);
                            self.encoding.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
                            let (condition, name) = if op == PairOp::IntMin { (0x4f, "cmovg") } else { (0x4c, "cmovl") };
                            self.encoding.instruction(&[0x41, 0x0f, condition, 0xc0], &format!("{name} eax, r8d"));
                        }
                        PairOp::And | PairOp::Or | PairOp::Xor => {
                            to_r8d(&mut self.encoding, second);
                            let (opcode, name) = match op {
                                PairOp::And => (0x21, "and"), PairOp::Or => (0x09, "or"), PairOp::Xor => (0x31, "xor"),
                                _ => unreachable!(),
                            };
                            self.encoding.instruction(&[0x44, opcode, 0xc0], &format!("{name} eax, r8d"));
                        }
                        PairOp::Min | PairOp::Max => unreachable!("floating-point pair already handled"),
                    }
                    from_eax(&mut self.encoding, destination);
                    self.report.register_copies += 3;
                    self.report.bit_transfers += 3;
                    self.define(position, destination, position, &[a, b])?;
                }
                Instruction::Compare(comparison, a, b) => {
                    let (left, right, predicate) = comparison_operands(comparison, a, b);
                    let first = self.ensure(left, position, 0)?;
                    let second = self.ensure(right, position, 1 << first)?;
                    let destination = self.destination(left, first, position, (1 << first) | (1 << second))?;
                    if destination != first {
                        copy(&mut self.encoding, destination, first);
                        self.report.register_copies += 1;
                        self.report.destructive_operand_copies += 1;
                    }
                    scalar_compare(&mut self.encoding, destination, second, predicate);
                    to_eax(&mut self.encoding, destination);
                    self.encoding.instruction(&[0x83, 0xe0, 0x01], "and eax, 1");
                    from_eax(&mut self.encoding, destination);
                    self.report.register_copies += 2;
                    self.report.bit_transfers += 2;
                    self.define(position, destination, position, &[a, b])?;
                }
                Instruction::Boolean(op, a, b) => {
                    let first = self.ensure(a, position, 0)?;
                    let second = self.ensure(b, position, 1 << first)?;
                    let destination = self.destination(a, first, position, (1 << first) | (1 << second))?;
                    if destination != first {
                        copy(&mut self.encoding, destination, first);
                        self.report.register_copies += 1;
                        self.report.destructive_operand_copies += 1;
                    }
                    let (opcode, name) = match op {
                        BooleanOp::And => (0xdb, "pand"), BooleanOp::Or => (0xeb, "por"),
                        BooleanOp::Eq | BooleanOp::Ne => (0xef, "pxor"),
                    };
                    self.encoding.instruction(&[0x66, 0x0f, opcode, 0xc0 | (destination << 3) | second],
                        &format!("{name} xmm{destination}, xmm{second}"));
                    if op == BooleanOp::Eq {
                        to_eax(&mut self.encoding, destination);
                        self.encoding.instruction(&[0x83, 0xf0, 0x01], "xor eax, 1");
                        from_eax(&mut self.encoding, destination);
                        self.report.register_copies += 2;
                        self.report.bit_transfers += 2;
                    }
                    self.define(position, destination, position, &[a, b])?;
                }
                Instruction::Select(condition, when_true, when_false) => {
                    let condition_register = self.ensure(condition, position, 0)?;
                    let true_register = self.ensure(when_true, position, 1 << condition_register)?;
                    let pinned = (1 << condition_register) | (1 << true_register);
                    let false_register = self.ensure(when_false, position, pinned)?;
                    let destination = self.destination(condition, condition_register, position, pinned | (1 << false_register))?;
                    to_eax(&mut self.encoding, condition_register);
                    self.encoding.instruction(&[0x85, 0xc0], "test eax, eax");
                    to_eax(&mut self.encoding, false_register);
                    to_r8d(&mut self.encoding, true_register);
                    self.encoding.instruction(&[0x41, 0x0f, 0x45, 0xc0], "cmovne eax, r8d");
                    from_eax(&mut self.encoding, destination);
                    self.report.register_copies += 4;
                    self.report.bit_transfers += 4;
                    self.define(position, destination, position, &[condition, when_true, when_false])?;
                }
                Instruction::IntNeg(a) | Instruction::ToF32(a) => {
                    let source = self.ensure(a, position, 0)?;
                    let destination = self.destination(a, source, position, 1 << source)?;
                    to_eax(&mut self.encoding, source);
                    self.report.register_copies += 1;
                    self.report.bit_transfers += 1;
                    if matches!(value.instruction, Instruction::IntNeg(_)) {
                        self.encoding.instruction(&[0xf7, 0xd8], "neg eax");
                        from_eax(&mut self.encoding, destination);
                        self.report.register_copies += 1;
                        self.report.bit_transfers += 1;
                    } else {
                        signed_to_f32(&mut self.encoding, destination);
                    }
                    self.define(position, destination, position, &[a])?;
                }
                Instruction::IntBinary(_, a, b) | Instruction::IntCompare(_, a, b) => {
                    let first = self.ensure(a, position, 0)?;
                    let second = self.ensure(b, position, 1 << first)?;
                    let destination = self.destination(a, first, position, (1 << first) | (1 << second))?;
                    to_eax(&mut self.encoding, first);
                    to_r8d(&mut self.encoding, second);
                    match value.instruction {
                        Instruction::IntBinary(operation, _, _) => {
                            let (bytes, name): (&[u8], _) = match operation {
                                IntegerArithmetic::Add => (&[0x44, 0x01, 0xc0], "add"),
                                IntegerArithmetic::Sub => (&[0x44, 0x29, 0xc0], "sub"),
                                IntegerArithmetic::Mul => (&[0x41, 0x0f, 0xaf, 0xc0], "imul"),
                            };
                            self.encoding.instruction(bytes, &format!("{name} eax, r8d"));
                        }
                        Instruction::IntCompare(comparison, _, _) => {
                            self.encoding.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
                            signed_comparison_result(&mut self.encoding, comparison);
                        }
                        _ => unreachable!(),
                    }
                    from_eax(&mut self.encoding, destination);
                    self.report.register_copies += 3;
                    self.report.bit_transfers += 3;
                    self.define(position, destination, position, &[a, b])?;
                }
                _ => {
                    let register = self.vacant(position, 0)?;
                    match value.instruction {
                        Instruction::Constant(bits) => {
                            literal(&mut self.encoding, register, bits);
                            self.report.register_copies += 1;
                            self.report.bit_transfers += 1;
                        }
                        Instruction::BoolConstant(value) => {
                            literal(&mut self.encoding, register, u32::from(value));
                            self.report.register_copies += 1;
                            self.report.bit_transfers += 1;
                        }
                        Instruction::IntConstant(value) => {
                            literal(&mut self.encoding, register, value as u32);
                            self.report.register_copies += 1;
                            self.report.bit_transfers += 1;
                        }
                        Instruction::Input | Instruction::SampleRate => {
                            copy(&mut self.encoding, register, if matches!(value.instruction, Instruction::Input) { 4 } else { 5 });
                            self.report.register_copies += 1;
                        }
                        Instruction::Parameter(slot) => self.encoding.load(register, 2, (slot * 4) as u32),
                        Instruction::State(slot) => self.encoding.load(register, 1, (slot * 4) as u32),
                        _ => return Err("native allocation definition classification invariant".into()),
                    }
                    self.define(position, register, position, &[])?;
                }
            }
        }
        for (i, (slot, value)) in plan.writes.iter().enumerate() {
            let position = self.plan.values.len() + i;
            let register = self.ensure(*value, position, 0)?;
            self.encoding.store(register, (*slot * 4) as u32);
            self.consume(position, &[*value]);
        }
        let ring_start = plan.values.len() + plan.writes.len();
        for (index, delay) in plan.delays.iter().enumerate() {
            if let Some(value) = delay.write {
                let position = ring_start + index;
                let register = self.ensure(value, position, 0)?;
                self.rings[index].commit_register(&mut self.encoding, register);
                self.consume(position, &[value]);
            }
        }
        let output_start = ring_start + plan.delays.len();
        if let Some(channels) = &plan.channels {
            self.encoding.planar_index();
            for (index, &value) in channels.outputs.iter().enumerate() {
                let position = output_start + index;
                let register = self.ensure(value, position, 0)?;
                self.encoding.planar_sample(register, channels.inputs + index as u32, true);
                self.consume(position, &[value]);
            }
        } else {
            let output = self.ensure(plan.output, output_start, 0)?;
            if output != 0 {
                copy(&mut self.encoding, 0, output);
                self.report.register_copies += 1;
            }
            self.consume(output_start, &[plan.output]);
        }
        if self.live_values != 0 || self.registers.iter().any(Option::is_some) {
            return Err("native allocation terminal-use invariant".into());
        }
        self.report.static_body_instructions = self.encoding.assembly.lines().filter(|line| line.starts_with("  ")).count();
        if !self.rings.is_empty() {
            let per_definition = if plan.tables.is_empty() { "two" } else { "three" };
            self.report.compile_work_bound = format!("Allocator O(V+U+W+D); V<=65536, W<=2048 state and ring writes, D<=1024 ring declarations, U<=3V+W+1; at most one register request for each use and {per_definition} for each definition; each request examines at most four registers; preceding Plan verification retains its existing bound");
            self.report.remarks.push("Taps use verified typed distances, reserve a temporary register only for F32 clamping, and read prior history. Each written ring consumes its assigned register after all definitions and state commits.".into());
        }
        if plan.channels.is_some() {
            self.report.compile_work_bound = "Allocator O(V+U+W+D+O); V<=65536, W<=2048 state and ring writes, D<=1024 ring declarations, O<=8 output uses, U<=3V+W+O; each register request examines at most four registers; preceding Plan verification retains its existing bound".into();
            self.report.remarks[0] = "Static counts cover the scalar body, including input reads, ordered state and ring commits, and output stores. Pointer capture, MXCSR and loop control are excluded.".into();
            self.report.remarks[1] = "XMM0..3 hold values, XMM5 retains sample rate, and R9D retains the frame index. Each channel input reads its snapshotted pointer before any output store.".into();
            self.report.remarks[5] = "Peak live values count remaining uses after each definition and terminal use. Every output occurrence and deferred state or ring commit has its own terminal use.".into();
        }
        if interpolation {
            self.report.processing_work_bound = self.report.processing_work_bound.replace(
                "search, or data-dependent branch",
                "or search; interpolation has only bounded local forward branches",
            );
        }
        Ok((TableEncoding { encoding: self.encoding, relocations: self.relocations }, self.report))
    }
}

fn outputs(plan: &Plan) -> &[usize] {
    plan.channels.as_ref().map_or(std::slice::from_ref(&plan.output), |channels| &channels.outputs)
}

pub(super) fn encode_planar_body(plan: &Plan) -> Result<(TableEncoding, AllocationReport)> {
    if plan.tables.is_empty() { super::require_planar_block(plan)?; }
    else { super::require_planar_tables(plan)?; }
    let (body, mut report) = Allocator::for_shape(plan)?.run()?;
    if !plan.tables.is_empty() {
        report.remarks.push("Allocated table reads use RIP-relative storage and preserve the full RDX parameter pointer across signed division. R9D remains the frame index.".into());
    }
    Ok((body, report))
}

pub fn allocation_report(plan: &Plan) -> Result<AllocationReport> {
    Ok(Allocator::new(plan, false)?.run()?.1)
}

pub fn encode_allocated(plan: &Plan) -> Result<Encoding> {
    let (body, _) = Allocator::new(plan, false)?.run()?;
    Ok(wrap_tick(plan, &body)?.encoding)
}

pub(crate) fn encode_allocated_entries(plan: &Plan) -> Result<(Encoding, Encoding, AllocationReport)> {
    let (body, report) = Allocator::new(plan, false)?.run()?;
    Ok((wrap_tick(plan, &body)?.encoding, wrap_block(plan, &body)?.encoding, report))
}

/// Explicit allocated table emission on the internal mono ABI. Artifact
/// publication requires a separate verifier for the allocated instruction forms.
pub fn encode_allocated_tables(plan: &Plan) -> Result<(TableEncoding, TableEncoding, AllocationReport)> {
    let (body, mut report) = Allocator::new(plan, true)?.run()?;
    report.remarks.push("Table reads use verified positive table lengths and RIP-relative data; the result register carries the full RDX parameter pointer across signed IDIV for wrapping".into());
    report.remarks.push("Table reporting counts mandatory MOVQ saves and restores as bit transfers and register copies".into());
    Ok((wrap_tick(plan, &body)?, wrap_block(plan, &body)?, report))
}

pub(super) fn append_body(e: &mut Encoding, body: &TableEncoding, entry: &str) -> Result<Vec<TableRelocation>> {
    let start = u32::try_from(e.bytes.len()).map_err(|_| "allocated table body offset exceeds COFF bounds")?;
    e.bytes.extend_from_slice(&body.encoding.bytes);
    let code = &body.encoding.assembly;
    if code.contains(".Llerp_allocated_") || code.contains(".Lcycle_allocated_") {
        e.assembly.push_str(&code.replace(".Llerp_allocated_", &format!(".Llerp_allocated_{entry}_"))
            .replace(".Lcycle_allocated_", &format!(".Lcycle_allocated_{entry}_")));
    } else {
        e.assembly.push_str(code);
    }
    body.relocations.iter().map(|relocation| Ok(TableRelocation {
        offset: start.checked_add(relocation.offset).ok_or("allocated table relocation offset exceeds COFF bounds")?,
        resource: relocation.resource,
    })).collect()
}

fn wrap_tick(plan: &Plan, body: &TableEncoding) -> Result<TableEncoding> {
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_tick_v1\nmq_tick_v1:\n".into() };
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    copy(&mut e, 4, 2);
    copy(&mut e, 5, 3);
    let relocations = append_body(&mut e, body, "tick")?;
    e.mxcsr(true, plan.saved_mode_offset());
    e.instruction(&[0xc3], "ret");
    Ok(TableEncoding { encoding: e, relocations })
}

pub fn encode_block_allocated(plan: &Plan) -> Result<Encoding> {
    let (body, _) = Allocator::new(plan, false)?.run()?;
    Ok(wrap_block(plan, &body)?.encoding)
}

fn wrap_block(plan: &Plan, body: &TableEncoding) -> Result<TableEncoding> {
    let mut e = Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n.globl mq_process_v1\nmq_process_v1:\n".into() };
    e.integer_load(11, 8, 16, false);
    e.instruction(&[0x45, 0x85, 0xdb], "test r11d, r11d");
    let empty = e.branch(true, ".Lreturn");
    e.mxcsr(false, plan.saved_mode_offset());
    e.immediate(FP_MODE, plan.mode_offset());
    e.mxcsr(true, plan.mode_offset());
    if plan.has_input { e.integer_load(9, 8, 0, true); }
    e.integer_load(10, 8, 8, true);
    e.load(5, 8, 20);
    let loop_start = e.bytes.len();
    writeln!(e.assembly, ".Lloop:").unwrap();
    if plan.has_input { e.load(4, 9, 0); }
    let relocations = append_body(&mut e, body, "block")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{artifact, native::coff_with_symbols, plan::{Located, MAX_VALUES}};
    use musicalqlang::Span;
    use std::{collections::HashSet, fs, path::{Path, PathBuf}, process::Command};

    fn artifact_root() -> PathBuf {
        std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/conformance"))
    }

    fn located(instruction: Instruction) -> Located {
        Located { instruction, span: Span::default() }
    }

    fn plan(instructions: Vec<Instruction>, states: usize, writes: Vec<(usize, usize)>, output: usize) -> Plan {
        Plan {
            delays: vec![], channels: None, completion: None, tables: vec![], name: "AllocationStructure".into(), has_input: true,
            values: instructions.into_iter().map(located).collect(),
            state_initial: vec![0.5f32.to_bits(); states], state_types: Vec::new(), parameter_initial: vec![0.125f32.to_bits()],
            writes, output,
        }
    }

    fn forms_plan(extra: usize) -> Plan {
        let mut instructions = vec![
            Instruction::Input, Instruction::SampleRate, Instruction::Parameter(0), Instruction::State(0),
            Instruction::Constant(0x8000_0000), Instruction::Binary(Arithmetic::Mul, 0, 0),
            Instruction::Neg(3), Instruction::Binary(Arithmetic::Add, 6, 4),
            Instruction::Binary(Arithmetic::Sub, 5, 3), Instruction::Binary(Arithmetic::Div, 8, 1),
            Instruction::Binary(Arithmetic::Mul, 9, 2), Instruction::Binary(Arithmetic::Add, 10, 7),
        ];
        for bits in [1, 0x8000_0001, 0x7fc0_0001, 0xffc1_2345, 0x7f80_0001, 0xff80_0000] {
            instructions.push(Instruction::Constant(bits));
        }
        for _ in 0..extra { instructions.push(Instruction::Constant(0x8000_0000)); }
        plan(instructions, 1, vec![(0, 11)], 3)
    }

    fn pressure_plan() -> Plan {
        let mut instructions = (0..8).map(Instruction::State).collect::<Vec<_>>();
        instructions.extend([Instruction::Input, Instruction::Parameter(0)]);
        let mut writes = Vec::new();
        for old in 0..8 {
            let product = instructions.len();
            instructions.push(Instruction::Binary(Arithmetic::Mul, old, 9));
            let next = instructions.len();
            instructions.push(Instruction::Binary(Arithmetic::Add, product, 8));
            writes.push((old, next));
        }
        let mut sum = writes[0].1;
        for (_, next) in &writes[1..] {
            let result = instructions.len();
            instructions.push(Instruction::Binary(Arithmetic::Add, sum, *next));
            sum = result;
        }
        plan(instructions, 8, writes, 0)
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

    #[test]
    fn allocated_table_reads_reassemble_with_live_inputs_parameters_and_spills() {
        let mut plan = plan(vec![
            Instruction::Input,
            Instruction::SampleRate,
            Instruction::State(0),
            Instruction::Parameter(0),
            Instruction::TableRead { resource: 0, index: 2 },
            Instruction::TableReadWrap { resource: 1, index: 2 },
            Instruction::IntConstant(i32::MIN),
            Instruction::TableRead { resource: 2, index: 6 },
            Instruction::TableReadWrap { resource: 0, index: 6 },
            Instruction::Parameter(0),
            Instruction::Input,
            Instruction::SampleRate,
            Instruction::Binary(Arithmetic::Add, 4, 5),
            Instruction::Binary(Arithmetic::Add, 7, 8),
            Instruction::Binary(Arithmetic::Add, 12, 13),
            Instruction::Binary(Arithmetic::Add, 0, 10),
            Instruction::Binary(Arithmetic::Add, 1, 11),
            Instruction::Binary(Arithmetic::Add, 3, 9),
            Instruction::Binary(Arithmetic::Add, 15, 16),
            Instruction::Binary(Arithmetic::Add, 18, 17),
            Instruction::Binary(Arithmetic::Add, 14, 19),
            Instruction::IntConstant(1),
            Instruction::IntBinary(IntegerArithmetic::Add, 2, 21),
        ], 1, vec![(0, 22)], 20);
        plan.state_types = vec![crate::plan::ScalarType::I32];
        plan.state_initial[0] = i32::MIN as u32;
        plan.tables = vec![vec![0x8000_0000, 0x3f80_0000, 0xc000_0000], vec![0x3e80_0000; 65536], vec![0x3f00_0000]];
        let (tick, block, report) = encode_allocated_tables(&plan).unwrap();
        assert!(report.spill_reloads > 0 && report.spill_stores > 0);
        assert!(report.spill_values.contains(&0) && report.spill_values.contains(&2));
        assert_eq!(encode_allocated_tables(&plan).unwrap().2, report);
        assert!(encode_allocated(&plan).is_err());
        assert!(encode_block_allocated(&plan).is_err());
        assert!(encode_allocated_tables(&pressure_plan()).is_err());
        let mut invalid = plan.clone();
        invalid.values[7].instruction = Instruction::TableCycle { resource: 3, phase: 0 };
        assert!(encode_allocated_tables(&invalid).is_err());

        for (name, symbol, emitted) in [("tick", "mq_tick_v1", tick), ("block", "mq_process_v1", block)] {
            let directory = artifact_root().join("allocated-table-reads").join(name);
            fs::create_dir_all(&directory).unwrap();
            let assembly = emitted.encoding.assembly.lines().map(|line| {
                if line.contains("ptr [") && !line.contains("*4") {
                    line.replacen("  ", "  {disp32} ", 1)
                } else {
                    line.to_owned()
                }
            }).collect::<Vec<_>>().join("\n") + "\n";
            let source = directory.join("reference.s");
            let reference = directory.join("reference.obj");
            fs::write(&source, assembly).unwrap();
            let run = Command::new(artifact::tool("clang")).args(["--target=x86_64-pc-windows-msvc", "-c"])
                .arg(&source).arg("-o").arg(&reference).output().unwrap();
            fs::write(directory.join("clang.stderr"), &run.stderr).unwrap();
            assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
            let reference = fs::read(&reference).unwrap();
            assert_eq!(emitted.encoding.bytes, text_section(&reference));
            let assembled = crate::public_object::Object::read(&reference).unwrap();
            let text = assembled.sections().iter().find(|section| section.name == ".text").unwrap();
            assert_eq!(emitted.relocations.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 1, 2, 0]);
            assert_eq!(text.relocations.len(), emitted.relocations.len());
            for (actual, expected) in text.relocations.iter().zip(&emitted.relocations) {
                assert_eq!((actual.offset, actual.kind), (expected.offset as usize, 4));
                let target = assembled.symbols()[actual.symbol].as_ref().unwrap();
                assert_eq!(target.name, format!("mq_table_{}", expected.resource));
            }
            let object = crate::native::coff_with_tables(&plan, &emitted.encoding.bytes, &[(symbol, 0)], &emitted.relocations).unwrap();
            fs::write(directory.join("native.obj"), object).unwrap();
            fs::write(directory.join("native.bin"), &emitted.encoding.bytes).unwrap();
            fs::write(directory.join("native.s"), &emitted.encoding.assembly).unwrap();
        }
        fs::write(artifact_root().join("allocated-table-reads/allocation.txt"), report.dump()).unwrap();
    }

    #[test]
    fn integer_state_allocated_encoder_matches_clang_with_typed_spills_and_pinned_operands() {
        for extra in [0, 256] {
            let plan = crate::native::tests::integer_state_plan(extra);
            let report = allocation_report(&plan).unwrap();
            let kinds = plan.value_types().unwrap();
            assert!(report.spill_stores > 0 && report.spill_reloads > 0);
            for kind in [crate::plan::ScalarType::F32, crate::plan::ScalarType::Bool, crate::plan::ScalarType::I32] {
                assert!(report.spill_values.iter().any(|value| kinds[*value] == kind), "missing typed spill {kind:?}");
            }
            assert!(report.spill_values.contains(&plan.output), "old raw F32 output must survive ordered typed commits");
            assert!(report.register_requests <= report.values + report.use_occurrences);
            assert!(report.register_candidates_examined <= 4 * report.register_requests);
            assert!(report.use_occurrences <= 3 * report.values + plan.writes.len() + 1);
            assert_eq!(encode_allocated(&plan).unwrap().bytes, encode_allocated(&plan).unwrap().bytes);
            assert_eq!(allocation_report(&plan).unwrap(), report);
            for (kind, encoding, symbol) in [("tick", encode_allocated(&plan).unwrap(), "mq_tick_v1"), ("block", encode_block_allocated(&plan).unwrap(), "mq_process_v1")] {
                let assembly = encoding.assembly.lines().map(|line| {
                    if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                }).collect::<Vec<_>>().join("\n") + "\n";
                let directory = artifact_root().join(format!("integer-state-allocated-encoder-{kind}-{extra}"));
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
                for required in ["neg", "add", "sub", "imul", "cmp", "sete", "setne", "setl", "setle", "setg", "setge", "movzx", "cvtsi2ss", "cmovne", "movd", "r8d"] {
                    assert!(decoded.contains(required), "missing integer allocated form {required}");
                }
                for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15", "ymm", "zmm"] {
                    assert!(!decoded.contains(forbidden), "unexpected preserved register or helper: {forbidden}");
                }
                assert_eq!(decoded.matches("stmxcsr").count(), 1); assert_eq!(decoded.matches("ldmxcsr").count(), 2);
                assert!(encoding.assembly.lines().filter(|line| line.contains("cvtsi2ss")).all(|line| line.ends_with(", eax")));
                if kind == "block" {
                    let loop_body = encoding.assembly.split(".Lloop:\n").nth(1).unwrap();
                    assert!(!loop_body.contains("[r8 +"), "descriptor pointer must be dead before integer/Select uses R8D");
                    assert!(loop_body.contains("movd r8d,"));
                    assert_eq!(decoded.matches("\tje").count(), 1); assert_eq!(decoded.matches("\tjne").count(), 1);
                }
            }
        }
    }

    #[test]
    fn typed_allocated_encoder_matches_clang_and_pins_three_select_dependencies() {
        for has_input in [false, true] {
            for extra in [0, 32, 256] {
                let mut plan = crate::native::tests::typed_plan(extra);
                if !has_input { plan.has_input = false; plan.values[0].instruction = Instruction::State(0); }
                let report = allocation_report(&plan).unwrap();
                assert!(report.spill_stores > 0 && report.spill_reloads > 0);
                assert!(report.register_requests <= report.values + report.use_occurrences);
                assert!(report.register_candidates_examined <= 4 * report.register_requests);
                assert!(report.use_occurrences <= 3 * report.values + plan.writes.len() + 1);
                for (kind, encoding, symbol) in [("tick", encode_allocated(&plan).unwrap(), "mq_tick_v1"), ("block", encode_block_allocated(&plan).unwrap(), "mq_process_v1")] {
                    let assembly = encoding.assembly.lines().map(|line| {
                        if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                    }).collect::<Vec<_>>().join("\n") + "\n";
                    let directory = artifact_root().join(format!("typed-allocated-encoder-{has_input}-{kind}-{extra}"));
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
                    for required in ["cmpeqss", "cmpneqss", "cmpltss", "cmpless", "cmovne", "test", "movd", "r8d", "pand", "por", "pxor"] {
                        assert!(decoded.contains(required), "missing typed allocated form {required}");
                    }
                    for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15", "ymm", "zmm"] {
                        assert!(!decoded.contains(forbidden), "unexpected preserved register or helper: {forbidden}");
                    }
                    assert_eq!(decoded.matches("stmxcsr").count(), 1); assert_eq!(decoded.matches("ldmxcsr").count(), 2);
                    if kind == "block" {
                        let loop_body = encoding.assembly.split(".Lloop:\n").nth(1).unwrap();
                        assert!(!loop_body.contains("[r8 +"), "descriptor pointer must be dead before select uses R8D");
                        assert!(loop_body.contains("movd r8d,"));
                    }
                }
            }
        }
    }

    #[test]
    fn allocated_encoder_matches_clang_and_volatile_register_contract() {
        for has_input in [false, true] {
        for extra in [0, 32, 256] {
            let mut plan = forms_plan(extra);
            if !has_input {
                plan.has_input = false;
                plan.values[0].instruction = Instruction::State(0);
            }
            for (kind, encoding, symbol) in [
                ("tick", encode_allocated(&plan).unwrap(), "mq_tick_v1"),
                ("block", encode_block_allocated(&plan).unwrap(), "mq_process_v1"),
            ] {
                let assembly = encoding.assembly.lines().map(|line| {
                    if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
                }).collect::<Vec<_>>().join("\n") + "\n";
                let directory = artifact_root().join(format!("allocated-encoder-{has_input}-{kind}-{extra}"));
                fs::create_dir_all(&directory).unwrap();
                fs::write(directory.join("reference.s"), assembly).unwrap();
                let command = Command::new(artifact::tool("clang"))
                    .args(["--target=x86_64-pc-windows-msvc", "-c"])
                    .arg(directory.join("reference.s")).arg("-o").arg(directory.join("reference.obj")).output().unwrap();
                assert!(command.status.success(), "{}", String::from_utf8_lossy(&command.stderr));
                assert_eq!(encoding.bytes, text_section(&fs::read(directory.join("reference.obj")).unwrap()));
                fs::write(directory.join("native.bin"), &encoding.bytes).unwrap();
                fs::write(directory.join("native.obj"), coff_with_symbols(&encoding.bytes, &[(symbol, 0)]).unwrap()).unwrap();
                let disassembly = Command::new(artifact::tool("llvm-objdump"))
                    .args(["-d", "--x86-asm-syntax=intel"])
                    .arg(directory.join("native.obj")).output().unwrap();
                assert!(disassembly.status.success());
                fs::write(directory.join("disassembly.txt"), &disassembly.stdout).unwrap();
                let decoded = String::from_utf8(disassembly.stdout).unwrap();
                for forbidden in ["\tcall", "\tpush", "\tpop", "rbx", "rbp", "rsi", "rdi", "rsp", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15"] {
                    assert!(!decoded.contains(forbidden), "unexpected preserved register or call: {forbidden}");
                }
                assert_eq!(decoded.matches("stmxcsr").count(), 1);
                assert_eq!(decoded.matches("ldmxcsr").count(), 2);
                for required in ["movd", "xor", "addss", "subss", "mulss", "divss", "xmm5"] {
                    assert!(decoded.contains(required), "missing allocated instruction form: {required}");
                }
                if kind == "tick" || has_input { assert!(decoded.contains("xmm4")); }
                if kind == "block" {
                    assert_eq!(decoded.matches("\tje").count(), 1);
                    assert_eq!(decoded.matches("\tjne").count(), 1);
                }
            }
        }
        }
    }

    #[test]
    fn allocation_preserves_old_output_repeated_operands_and_pressure_terminal_uses() {
        let decay = plan(vec![Instruction::State(0), Instruction::Parameter(0),
            Instruction::Binary(Arithmetic::Mul, 0, 1)], 1, vec![(0, 2)], 0);
        let report = allocation_report(&decay).unwrap();
        assert_eq!((report.scratch_reads, report.scratch_writes), (0, 0));
        assert_eq!(report.destructive_operand_copies, 1);
        let repeated = plan(vec![Instruction::Input, Instruction::Binary(Arithmetic::Mul, 0, 0)],
            1, vec![(0, 1)], 0);
        let report = allocation_report(&repeated).unwrap();
        assert_eq!((report.scratch_reads, report.scratch_writes), (0, 0));
        assert_eq!(report.destructive_operand_copies, 1);
        assert_eq!(report.use_occurrences, 4);
        let pressure = pressure_plan();
        let report = allocation_report(&pressure).unwrap();
        assert!(report.peak_live_values >= 9);
        assert!(report.spill_stores > 0 && report.spill_reloads > 0);
        assert_eq!(report.scratch_reads, report.spill_reloads);
        assert_eq!(report.scratch_writes, report.spill_stores);
        assert_eq!(report.spill_values.len(), report.spill_values.iter().copied().collect::<HashSet<_>>().len());
        assert!(report.spill_values.contains(&0), "old output survives every commit through scratch under pressure");
        assert!(report.spill_values.iter().all(|value| *value < pressure.values.len()));
        assert!(report.register_requests <= report.values + report.use_occurrences);
        assert!(report.register_candidates_examined <= 4 * report.register_requests);
        assert_eq!(encode_allocated(&pressure).unwrap().bytes, encode_allocated(&pressure).unwrap().bytes);
        assert_eq!(allocation_report(&pressure).unwrap(), report);
    }

    #[test]
    fn allocator_accepts_maximum_plan_with_linear_request_bounds_and_rejects_invalid_plans() {
        let mut instructions = vec![Instruction::Input];
        for i in 1..MAX_VALUES { instructions.push(Instruction::Binary(Arithmetic::Add, i - 1, i - 1)); }
        let mut maximum = plan(instructions, 0, Vec::new(), MAX_VALUES - 1);
        let report = allocation_report(&maximum).unwrap();
        assert_eq!(report.values, MAX_VALUES);
        assert_eq!(report.use_occurrences, 2 * (MAX_VALUES - 1) + 1);
        assert_eq!((report.spill_stores, report.spill_reloads), (0, 0));
        assert!(report.register_requests <= report.values + report.use_occurrences);
        assert!(report.register_candidates_examined <= 4 * report.register_requests);
        assert!(encode_allocated(&maximum).is_ok());
        assert!(encode_block_allocated(&maximum).is_ok());
        maximum.values.push(located(Instruction::Constant(0)));
        assert!(allocation_report(&maximum).is_err());
        assert!(encode_allocated(&maximum).is_err());
        let mut invalid = forms_plan(0);
        invalid.values[5].instruction = Instruction::Binary(Arithmetic::Add, 5, 0);
        assert!(encode_block_allocated(&invalid).is_err());
    }
}
