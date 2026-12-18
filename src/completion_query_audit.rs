//! Independent admission of C034 Native completion query leaf bytes.
//!
//! This module consumes neither an emitter listing nor encoder-produced semantic
//! facts. It decodes every owned instruction, checks a closed integer-only ISA
//! and acyclic control flow, then interprets an independent contract matrix in
//! virtual memory. No supplied pointer is ever dereferenced and no code is run.
//! This bounded audit does not qualify a complete generator DLL or a loader.
use crate::Result;
use std::collections::{BTreeMap, BTreeSet};

const INFO: &str = "aud_completion_info_v1";
const READ: &str = "aud_completion_read_v1";
const LOW: u64 = 65_536;
const LIMIT: u64 = 0x0000_8000_0000_0000;
const MAGIC: u32 = 1_096_107_009;
const RATE_LOW: u32 = 0x45fa_0000;
const RATE_HIGH: u32 = 0x483b_8000;
const RATE_DEFAULT: u32 = 0x473b_8000;

/// Supply these facts from a separately admitted Program/layout or literal
/// oracle. They are never inferred from native bytes or an emitter sidecar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expected {
    pub state_bytes: u32,
    pub fingerprint: u32,
    pub report_offset: u32,
    pub on_parameter: u32,
    pub off_parameter: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Audit {
    pub functions: usize,
    pub instructions: usize,
    pub branches: usize,
    pub interpreted_cases: usize,
    pub instruction_offsets: Vec<usize>,
    pub immediate_offsets: Vec<usize>,
    pub memory_displacement_offsets: Vec<usize>,
    pub branch_condition_offsets: Vec<usize>,
}
impl Audit {
    pub fn json(&self) -> String {
        format!("{{\"schema\":1,\"kind\":\"C034-native-query-leaf-audit\",\"functions\":{},\"instructions\":{},\"branches\":{},\"interpreted_cases\":{},\"integer_only\":true,\"virtual_memory_only\":true}}",
            self.functions, self.instructions, self.branches, self.interpreted_cases)
    }
}

fn bad(detail: impl std::fmt::Display) -> String { format!("completion query audit: {detail}") }
fn require(ok: bool, detail: &str) -> Result<()> { if ok { Ok(()) } else { Err(bad(detail)) } }
fn register(value: u8) -> Result<u8> {
    if matches!(value, 0 | 1 | 2 | 8 | 9 | 10 | 11) { Ok(value) }
    else { Err(bad("RSP, nonvolatile or unowned register")) }
}

#[derive(Clone, Copy, Debug)]
struct Memory { base: u8, displacement: i32 }
#[derive(Clone, Copy, Debug)]
enum Operand { Register(u8), Memory(Memory) }
#[derive(Clone, Copy, Debug)]
enum Operation {
    Immediate { destination: u8, value: u64, wide: bool },
    Move { destination: u8, source: u8, wide: bool },
    Load { destination: u8, memory: Memory },
    Store { source: u8, memory: Memory },
    StoreImmediate { memory: Memory, value: u32 },
    Address { destination: u8, memory: Memory },
    CompareImmediate { left: Operand, right: u64, wide: bool },
    CompareRegister { left: u8, right: u8, wide: bool },
    Test { register: u8, mask: u32 },
    Branch { condition: u8, target: usize },
    Jump { target: usize },
    Return,
}
#[derive(Clone, Debug)]
struct Instruction { start: usize, end: usize, operation: Operation }
struct Decoder<'a> {
    bytes: &'a [u8], at: usize, end: usize,
    immediates: Vec<usize>, displacements: Vec<usize>, conditions: Vec<usize>,
}
impl Decoder<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.at.checked_add(N).ok_or_else(|| bad("decode extent overflow"))?;
        require(end <= self.end, "truncated instruction")?;
        let data = self.bytes.get(self.at..end).ok_or_else(|| bad("truncated bytes"))?;
        self.at = end;
        Ok(data.try_into().unwrap())
    }
    fn byte(&mut self) -> Result<u8> { Ok(self.take::<1>()?[0]) }
    fn immediate32(&mut self) -> Result<u32> {
        self.immediates.push(self.at); Ok(u32::from_le_bytes(self.take::<4>()?))
    }
    fn memory(&mut self, modrm: u8, rex: u8) -> Result<Memory> {
        require(modrm >> 6 == 2 && modrm & 7 != 4, "memory must be owned base plus disp32; no SIB/RIP")?;
        let base = register((modrm & 7) | ((rex & 1) << 3))?;
        self.displacements.push(self.at);
        let displacement = i32::from_le_bytes(self.take::<4>()?);
        Ok(Memory { base, displacement })
    }
    fn operand(&mut self, modrm: u8, rex: u8) -> Result<Operand> {
        if modrm >> 6 == 3 { Ok(Operand::Register(register((modrm & 7) | ((rex & 1) << 3))?)) }
        else { Ok(Operand::Memory(self.memory(modrm, rex)?)) }
    }
    fn relative(&mut self) -> Result<usize> {
        let displacement = i32::from_le_bytes(self.take::<4>()?);
        let target = (self.at as i64).checked_add(i64::from(displacement)).ok_or_else(|| bad("branch extent overflow"))?;
        usize::try_from(target).map_err(|_| bad("negative branch target"))
    }
    fn instruction(&mut self) -> Result<Instruction> {
        let start = self.at;
        let first = self.byte()?;
        let (rex, opcode) = if first & 0xf0 == 0x40 { (first, self.byte()?) } else { (0, first) };
        require(rex & 2 == 0, "REX.X or indexed addressing is not allowed")?;
        let wide = rex & 8 != 0;
        let operation = match opcode {
            0xb8..=0xbf => {
                require(rex & 4 == 0, "unexpected immediate-register REX.R")?;
                let destination = register((opcode & 7) | ((rex & 1) << 3))?;
                self.immediates.push(self.at);
                let value = if wide { u64::from_le_bytes(self.take::<8>()?) }
                    else { u64::from(u32::from_le_bytes(self.take::<4>()?)) };
                Operation::Immediate { destination, value, wide }
            }
            0x8b | 0x89 | 0x8d => {
                let modrm = self.byte()?;
                let selected = register(((modrm >> 3) & 7) | ((rex & 4) << 1))?;
                if opcode == 0x8d {
                    require(wide, "LEA must be 64-bit")?;
                    Operation::Address { destination: selected, memory: self.memory(modrm, rex)? }
                } else if modrm >> 6 == 3 {
                    let other = register((modrm & 7) | ((rex & 1) << 3))?;
                    if opcode == 0x8b { Operation::Move { destination: selected, source: other, wide } }
                    else { Operation::Move { destination: other, source: selected, wide } }
                } else {
                    require(!wide, "query loads/stores must be individual u32 words")?;
                    let memory = self.memory(modrm, rex)?;
                    if opcode == 0x8b { Operation::Load { destination: selected, memory } }
                    else { Operation::Store { source: selected, memory } }
                }
            }
            0x81 | 0x83 => {
                let modrm = self.byte()?;
                require(rex & 4 == 0 && (modrm >> 3) & 7 == 7, "only CMP immediate is allowed in group1")?;
                let left = self.operand(modrm, rex)?;
                require(!wide || matches!(left, Operand::Register(_)), "wide memory comparison is not allowed")?;
                let right = if opcode == 0x83 {
                    self.immediates.push(self.at);
                    let value = self.byte()? as i8;
                    if wide { value as i64 as u64 } else { u64::from(value as i32 as u32) }
                } else {
                    let value = self.immediate32()?;
                    if wide { value as i32 as i64 as u64 } else { u64::from(value) }
                };
                Operation::CompareImmediate { left, right, wide }
            }
            0x3d => {
                require(rex & 5 == 0, "unexpected accumulator comparison REX bits")?;
                let value = self.immediate32()?;
                let right = if wide { value as i32 as i64 as u64 } else { u64::from(value) };
                Operation::CompareImmediate { left: Operand::Register(0), right, wide }
            }
            0x39 => {
                let modrm = self.byte()?;
                require(modrm >> 6 == 3, "CMP register must not access memory")?;
                let left = register((modrm & 7) | ((rex & 1) << 3))?;
                let right = register(((modrm >> 3) & 7) | ((rex & 4) << 1))?;
                Operation::CompareRegister { left, right, wide }
            }
            0xf7 => {
                let modrm = self.byte()?;
                require(!wide && rex & 4 == 0 && modrm >> 6 == 3 && (modrm >> 3) & 7 == 0,
                    "only register32 TEST immediate is allowed in group3")?;
                let selected = register((modrm & 7) | ((rex & 1) << 3))?;
                Operation::Test { register: selected, mask: self.immediate32()? }
            }
            0xc7 => {
                let modrm = self.byte()?;
                require(!wide && rex & 4 == 0 && (modrm >> 3) & 7 == 0, "only memory32 immediate MOV is allowed")?;
                let memory = self.memory(modrm, rex)?;
                Operation::StoreImmediate { memory, value: self.immediate32()? }
            }
            0x0f => {
                require(rex == 0, "REX on a branch is not allowed")?;
                self.conditions.push(self.at);
                let code = self.byte()?;
                require((0x82..=0x87).contains(&code), "unknown, signed, floating or system two-byte opcode")?;
                Operation::Branch { condition: code & 15, target: self.relative()? }
            }
            0xe9 => {
                require(rex == 0, "REX on a jump is not allowed")?;
                Operation::Jump { target: self.relative()? }
            }
            0xc3 => { require(rex == 0, "prefixed RET is not allowed")?; Operation::Return }
            _ => return Err(bad(format!("unowned instruction opcode {opcode:#x} at {start}"))),
        };
        Ok(Instruction { start, end: self.at, operation })
    }
}

fn check_literals(code: &[Instruction], info: bool, expected: Expected, exact_size: bool) -> Result<()> {
    let info_words = [1, 16, 1, expected.on_parameter, expected.off_parameter, 0];
    for instruction in code {
        let ok = match instruction.operation {
            Operation::Immediate { destination, value, wide: true } => destination == 11 && value == LIMIT,
            Operation::Immediate { destination, value, wide: false } => destination == 0 && matches!(value, 0 | 1 | 3),
            Operation::CompareImmediate { left: Operand::Register(_), right, wide: true } => right == LOW,
            Operation::CompareImmediate { left: Operand::Register(_), right, wide: false } =>
                [if info { 24 } else { 16 }, 1, 4096, u64::from(RATE_LOW), u64::from(RATE_HIGH)].contains(&right),
            Operation::CompareImmediate { left: Operand::Memory(memory), right, wide: false } =>
                !info && memory.base == 1 && ((memory.displacement == 0 && right == u64::from(MAGIC))
                    || (memory.displacement == 12 && right == u64::from(expected.fingerprint))
                    || (exact_size && memory.displacement == 16 && right == u64::from(expected.state_bytes))),
            Operation::CompareImmediate { left: Operand::Memory(_), wide: true, .. } => false,
            Operation::Test { mask, .. } => mask == 3,
            Operation::Address { memory, .. } =>
                if info { memory.base == 1 && memory.displacement == 24 }
                else { (memory.base == 1 && memory.displacement == expected.state_bytes as i32)
                    || (memory.base == 2 && memory.displacement == 16) },
            Operation::StoreImmediate { memory, value } => info && memory.base == 1 && memory.displacement >= 0
                && memory.displacement % 4 == 0 && info_words.get((memory.displacement / 4) as usize) == Some(&value),
            _ => true,
        };
        require(ok, &format!("contract literal/extent mismatch at {}", instruction.start))?;
    }
    Ok(())
}

fn flow(code: &[Instruction], start: usize, end: usize) -> Result<BTreeMap<usize, usize>> {
    require(!code.is_empty() && code.len() <= 512, "empty or excessive leaf")?;
    let indices: BTreeMap<_, _> = code.iter().enumerate().map(|(i, op)| (op.start, i)).collect();
    let mut visited = BTreeSet::new();
    let mut pending = vec![start];
    while let Some(at) = pending.pop() {
        if !visited.insert(at) { continue; }
        let index = *indices.get(&at).ok_or_else(|| bad("control flow enters the middle of an instruction"))?;
        let instruction = &code[index];
        let target = match instruction.operation {
            Operation::Branch { target, .. } | Operation::Jump { target } => Some(target), _ => None,
        };
        if let Some(target) = target {
            require(target >= instruction.end && target < end && indices.contains_key(&target),
                "backward, escaping or non-boundary branch")?;
            pending.push(target);
        }
        if !matches!(instruction.operation, Operation::Return | Operation::Jump { .. }) {
            require(instruction.end < end, "leaf falls outside its owned extent")?;
            pending.push(instruction.end);
        }
    }
    require(visited.len() == code.len(), "unreachable or unowned instruction bytes")?;
    Ok(indices)
}

#[derive(Clone, Debug)]
struct Case { state: u64, out: u64, size: u32, header: [u32; 5], report: [u32; 4] }
fn placement(start: u64, extent: u32) -> bool {
    start >= LOW && start < LIMIT && start & 3 == 0
        && start.checked_add(u64::from(extent)).is_some_and(|end| end <= LIMIT)
}
fn prepared(header: [u32; 5], expected: Expected, exact_size: bool) -> bool {
    header[0] == MAGIC && header[3] == expected.fingerprint
        && (!exact_size || header[4] == expected.state_bytes)
        && (1..=4096).contains(&header[1]) && (RATE_LOW..=RATE_HIGH).contains(&header[2])
}
fn outcome(case: &Case, info: bool, expected: Expected, exact_size: bool) -> u32 {
    if case.size != if info { 24 } else { 16 } { return 1; }
    if info { return if placement(case.out, 24) { 0 } else { 3 }; }
    if !placement(case.state, expected.state_bytes) { return 3; }
    if !prepared(case.header, expected, exact_size) { return 1; }
    if !placement(case.out, 16) { return 3; }
    if case.out < case.state + u64::from(expected.state_bytes) && case.state < case.out + 16 { return 3; }
    0
}
fn address(memory: Memory, registers: &[u64; 16]) -> u64 {
    registers[memory.base as usize].wrapping_add(memory.displacement as i64 as u64)
}
fn register_value(registers: &[u64; 16], selected: u8, wide: bool) -> u64 {
    if wide { registers[selected as usize] } else { u64::from(registers[selected as usize] as u32) }
}

struct Machine<'a> {
    registers: [u64; 16], flags: Option<(bool, bool)>, case: &'a Case,
    expected: Expected, status: u32, info: bool, exact_size: bool,
    reads: Vec<u64>, stores: Vec<(u64, u32)>, report_reads: Vec<u64>,
}
impl Machine<'_> {
    fn read(&mut self, memory: Memory) -> Result<u32> {
        require(!self.info && self.case.size == 16 && placement(self.case.state, self.expected.state_bytes),
            "pointer dereference before size/state placement admission")?;
        let at = address(memory, &self.registers);
        let offset = at.checked_sub(self.case.state).ok_or_else(|| bad("read before owned state"))?;
        require(offset & 3 == 0, "unaligned read")?;
        let header_bytes = if self.exact_size { 20 } else { 16 };
        let value = if offset < header_bytes { self.case.header[(offset / 4) as usize] }
            else if self.status == 0 && offset >= u64::from(self.expected.report_offset)
                && offset < u64::from(self.expected.report_offset) + 16 {
                self.report_reads.push(at);
                self.case.report[((offset - u64::from(self.expected.report_offset)) / 4) as usize]
            } else { return Err(bad("unowned source/report read before complete guard admission")); };
        self.reads.push(at); Ok(value)
    }
    fn store(&mut self, memory: Memory, value: u32) -> Result<()> {
        require(self.status == 0, "write on a rejected path")?;
        let words: Vec<u32> = if self.info { vec![1, 16, 1, self.expected.on_parameter, self.expected.off_parameter, 0] }
            else { self.case.report.to_vec() };
        let index = self.stores.len();
        require(index < words.len(), "extra output store or canary mutation")?;
        let at = address(memory, &self.registers);
        require(at == self.case.out + index as u64 * 4 && value == words[index],
            "omitted, swapped, wrong-offset or wrong-value output store")?;
        self.stores.push((at, value)); Ok(())
    }
    fn compare(&mut self, left: u64, right: u64) { self.flags = Some((left < right, left == right)); }
    fn finish(&self) -> Result<()> {
        require(self.registers[0] as u32 == self.status, "wrong returned status or guard precedence")?;
        let count = if self.status == 0 { if self.info { 6 } else { 4 } } else { 0 };
        require(self.stores.len() == count, "partial output formation")?;
        if !self.info && self.status == 0 {
            let expected: Vec<_> = (0..4).map(|i| self.case.state + u64::from(self.expected.report_offset) + i * 4).collect();
            require(self.report_reads == expected, "partial, reordered or repeated report loads")?;
            let header_bytes = if self.exact_size { 20 } else { 16 };
            for offset in (0..header_bytes).step_by(4) {
                require(self.reads.contains(&(self.case.state + offset)), "prepared header field was never read")?;
            }
        }
        Ok(())
    }
}

fn interpret(code: &[Instruction], indices: &BTreeMap<usize, usize>, case: &Case,
    info: bool, expected: Expected, exact_size: bool, seed: u64) -> Result<()> {
    let mut registers = [seed; 16];
    if info { registers[1] = case.out; registers[2] = seed & !0xffff_ffff | u64::from(case.size); }
    else { registers[1] = case.state; registers[2] = case.out; registers[8] = seed & !0xffff_ffff | u64::from(case.size); }
    let mut machine = Machine { registers, flags: None, case, expected, status: outcome(case, info, expected, exact_size),
        info, exact_size, reads: Vec::new(), stores: Vec::new(), report_reads: Vec::new() };
    let mut pc = code[0].start;
    for _ in 0..=code.len() {
        let instruction = &code[*indices.get(&pc).ok_or_else(|| bad("execution enters unowned instruction"))?];
        let mut next = instruction.end;
        match instruction.operation {
            Operation::Immediate { destination, value, wide } => {
                machine.registers[destination as usize] = if wide { value } else { u64::from(value as u32) };
            }
            Operation::Move { destination, source, wide } => {
                machine.registers[destination as usize] = register_value(&machine.registers, source, wide);
            }
            Operation::Load { destination, memory } => { machine.registers[destination as usize] = u64::from(machine.read(memory)?); }
            Operation::Store { source, memory } => { machine.store(memory, machine.registers[source as usize] as u32)?; }
            Operation::StoreImmediate { memory, value } => machine.store(memory, value)?,
            Operation::Address { destination, memory } => machine.registers[destination as usize] = address(memory, &machine.registers),
            Operation::CompareImmediate { left, right, wide } => {
                let value = match left { Operand::Register(selected) => register_value(&machine.registers, selected, wide),
                    Operand::Memory(memory) => u64::from(machine.read(memory)?) };
                machine.compare(value, right);
            }
            Operation::CompareRegister { left, right, wide } => {
                machine.compare(register_value(&machine.registers, left, wide), register_value(&machine.registers, right, wide));
            }
            Operation::Test { register, mask } => machine.flags = Some((false, machine.registers[register as usize] as u32 & mask == 0)),
            Operation::Branch { condition, target } => {
                let (carry, zero) = machine.flags.ok_or_else(|| bad("branch reads unspecified entry flags"))?;
                let take = match condition { 2 => carry, 3 => !carry, 4 => zero, 5 => !zero,
                    6 => carry || zero, 7 => !carry && !zero, _ => return Err(bad("unowned branch condition")) };
                if take { next = target; }
            }
            Operation::Jump { target } => next = target,
            Operation::Return => return machine.finish(),
        }
        pc = next;
    }
    Err(bad("leaf did not terminate within its acyclic instruction bound"))
}

fn pointers(extent: u32) -> Vec<u64> {
    vec![0, 1, LOW - 4, LOW - 1, LOW, LOW + 1, LOW + 4, 0x0020_0000, 0x0020_0001,
        LIMIT - u64::from(extent) - 4, LIMIT - u64::from(extent), LIMIT - u64::from(extent) + 4,
        LIMIT - 4, LIMIT, LIMIT + 4, u64::MAX - 3]
}
fn cases(info: bool, expected: Expected, exact_size: bool) -> Vec<Case> {
    let base = Case { state: 0x0010_0000, out: 0x0020_0000, size: if info { 24 } else { 16 },
        header: [MAGIC, 64, RATE_DEFAULT, expected.fingerprint, expected.state_bytes],
        report: [3, 0x7fa5_4321, 0xffc5_4321, 0] };
    let mut result = Vec::new();
    if info {
        for size in [0, 1, 16, 23, 24, 25, u32::MAX] {
            for out in pointers(24) { let mut case = base.clone(); case.size = size; case.out = out; result.push(case); }
        }
        return result;
    }
    for size in [0, 15, 16, 17, 24, u32::MAX] {
        for state in pointers(expected.state_bytes) {
            for out in pointers(16) { let mut case = base.clone(); case.size = size; case.state = state; case.out = out; result.push(case); }
        }
    }
    let mut headers = vec![base.header];
    for bit in 0..32 {
        let mut header = base.header; header[0] ^= 1 << bit; headers.push(header);
        let mut header = base.header; header[3] ^= 1 << bit; headers.push(header);
    }
    for capacity in [0, 1, 4096, 4097, u32::MAX] { let mut header = base.header; header[1] = capacity; headers.push(header); }
    for rate in [0, RATE_LOW - 1, RATE_LOW, RATE_LOW + 1, RATE_HIGH - 1, RATE_HIGH,
        RATE_HIGH + 1, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x8000_0000] {
        let mut header = base.header; header[2] = rate; headers.push(header);
    }
    if exact_size {
        for size in [0, expected.state_bytes - 4, expected.state_bytes + 4, u32::MAX] {
            let mut header = base.header; header[4] = size; headers.push(header);
        }
    }
    for header in headers {
        for out in [0, base.out, base.state, base.out + 1, LIMIT] {
            let mut case = base.clone(); case.header = header; case.out = out; result.push(case);
        }
    }
    // Preserve the complete small-state overlap matrix and check both edges
    // and interior addresses for the independently bounded larger extents.
    let end = i64::from(expected.state_bytes);
    let offsets = if end < 16_384 { (-16..=end).step_by(4).collect() }
        else { vec![-16,-12,-4,0,4,16,end/8*4,end-16,end-4,end,end+4] };
    for delta in offsets {
        let mut case = base.clone(); case.out = (base.state as i64 + delta) as u64; result.push(case);
    }
    let reports = [[0, 0, 0, 0], [1, 0x3f80_0000, 0x4000_0000, 0], [3, 0x3f80_0000, 0x4000_0000, 0],
        [1, 0x8000_0000, 0x7fc1_2345, 0], [3, 0x7fa5_4321, 0xffc5_4321, 0]];
    for report in reports {
        for out in [base.out, base.state - 16, base.state + u64::from(expected.state_bytes)] {
            let mut case = base.clone(); case.report = report; case.out = out; result.push(case);
        }
    }
    result
}

/// Admit exactly the two named Native query leaves, with complete byte ownership.
/// Ranges are half-open offsets in `bytes`, not listing or COFF authority. The
/// caller independently binds these raw bytes to any subsequently assembled
/// object. This function performs only decode and synthetic interpretation.
pub fn verify(bytes: &[u8], ranges: &[(&str, usize, usize)], expected: Expected) -> Result<Audit> {
    verify_layout(bytes, ranges, expected, false)
}

pub(crate) fn verify_layout(bytes: &[u8], ranges: &[(&str, usize, usize)], expected: Expected, exact_size: bool) -> Result<Audit> {
    let (upper, tag, header) = if exact_size {
        (crate::public::MAX_RING_STATE_BYTES as u32, crate::public::EXACT_SIZE_TAG, 20)
    } else { (16_380, expected.state_bytes / 4, 16) };
    require(expected.state_bytes >= 40 && expected.state_bytes <= upper && expected.state_bytes % 4 == 0,
        "invalid expected public extent")?;
    require(expected.report_offset >= 24 && expected.report_offset % 4 == 0
        && expected.report_offset.checked_add(16) == Some(expected.state_bytes), "invalid expected report extent")?;
    require(expected.fingerprint >> 20 == tag, "expected fingerprint word count differs")?;
    require(expected.on_parameter != expected.off_parameter
        && expected.on_parameter < (expected.report_offset - header) / 4
        && expected.off_parameter < (expected.report_offset - header) / 4, "invalid expected token control indices")?;
    require(!bytes.is_empty() && bytes.len() <= 8192 && ranges.len() == 2, "wrong owned leaf count/byte bound")?;
    let mut ordered = ranges.to_vec(); ordered.sort_by_key(|row| row.1);
    require(ordered[0].1 == 0 && ordered[0].2 == ordered[1].1 && ordered[1].2 == bytes.len()
        && ordered.iter().all(|row| row.1 < row.2), "gapped, overlapping or unowned bytes")?;
    let names: BTreeSet<_> = ranges.iter().map(|row| row.0).collect();
    require(names == BTreeSet::from([INFO, READ]), "wrong query name set")?;
    let mut audit = Audit { functions: 2, instructions: 0, branches: 0, interpreted_cases: 0,
        instruction_offsets: Vec::new(), immediate_offsets: Vec::new(), memory_displacement_offsets: Vec::new(), branch_condition_offsets: Vec::new() };
    for (name, start, end) in ordered {
        let info = name == INFO;
        let mut decoder = Decoder { bytes, at: start, end, immediates: Vec::new(), displacements: Vec::new(), conditions: Vec::new() };
        let mut code = Vec::new();
        while decoder.at < end { code.push(decoder.instruction()?); }
        check_literals(&code, info, expected, exact_size)?;
        let indices = flow(&code, start, end)?;
        audit.instructions += code.len();
        audit.branches += code.iter().filter(|row| matches!(row.operation, Operation::Branch { .. } | Operation::Jump { .. })).count();
        audit.instruction_offsets.extend(code.iter().map(|row| row.start));
        audit.immediate_offsets.extend(decoder.immediates);
        audit.memory_displacement_offsets.extend(decoder.displacements);
        audit.branch_condition_offsets.extend(decoder.conditions);
        for case in cases(info, expected, exact_size) {
            for seed in [0, u64::MAX, 0x0123_4567_89ab_cdef, 0xa5a5_a5a5_5a5a_5a5a] {
                interpret(&code, &indices, &case, info, expected, exact_size, seed)
                    .map_err(|detail| bad(format!("{name} case {case:?}: {detail}")))?;
                audit.interpreted_cases += 1;
            }
        }
    }
    Ok(audit)
}
