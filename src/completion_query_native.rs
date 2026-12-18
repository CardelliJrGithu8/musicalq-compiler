//! Original integer-only Win64 completion query leaves.
//!
//! This encoder owns only the two query instruction streams. It writes no COFF,
//! shares no audio wrapper, and never changes a prepared instance or MXCSR.
use super::completion_queries::Spec;
use crate::Result;
use std::fmt::Write;

const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
const R8: u8 = 8;
const R9: u8 = 9;
const R10: u8 = 10;
const R11: u8 = 11;
const ADDRESS_LIMIT: u64 = 1 << 47;
const MAGIC: u32 = 1_096_107_009;
const RATE_LOW_BITS: u32 = 0x45fa_0000;
const RATE_HIGH_BITS: u32 = 0x483b_8000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: &'static str,
    pub start: usize,
    pub end: usize,
}

pub struct NativeQueries {
    pub bytes: Vec<u8>,
    pub assembly: String,
    pub functions: Vec<Function>,
}

// Every register this private writer can name is volatile in the Win64 ABI.
fn register(index: u8, wide: bool) -> &'static str {
    match (index, wide) {
        (RAX, true) => "rax", (RAX, false) => "eax",
        (RCX, true) => "rcx", (RCX, false) => "ecx",
        (RDX, true) => "rdx", (RDX, false) => "edx",
        (R8, true) => "r8", (R8, false) => "r8d",
        (R9, true) => "r9", (R9, false) => "r9d",
        (R10, true) => "r10", (R10, false) => "r10d",
        (R11, true) => "r11", (R11, false) => "r11d",
        _ => unreachable!("completion query writer uses volatile integer registers only"),
    }
}

#[derive(Clone, Copy)]
enum Condition { Below, AboveEqual, NotEqual, BelowEqual, Above }

impl Condition {
    fn encoding(self) -> (u8, &'static str) {
        match self {
            Self::Below => (2, "jb"), Self::AboveEqual => (3, "jae"),
            Self::NotEqual => (5, "jne"), Self::BelowEqual => (6, "jbe"),
            Self::Above => (7, "ja"),
        }
    }
}

struct Writer {
    output: NativeQueries,
    current: &'static str,
    labels: Vec<(String, usize)>,
    branches: Vec<(usize, String)>,
}

impl Writer {
    fn new() -> Self {
        Self {
            output: NativeQueries {
                bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n".into(),
                functions: Vec::new(),
            },
            current: "", labels: Vec::new(), branches: Vec::new(),
        }
    }

    fn instruction(&mut self, bytes: &[u8], text: &str) {
        self.output.bytes.extend_from_slice(bytes);
        writeln!(self.output.assembly, "  {text}").unwrap();
    }

    fn begin(&mut self, name: &'static str) {
        self.current = name;
        writeln!(self.output.assembly, ".def {name}; .scl 2; .type 32; .endef\n.globl {name}\n{name}:").unwrap();
        self.output.functions.push(Function { name, start: self.output.bytes.len(), end: 0 });
    }

    fn end(&mut self) -> Result<()> {
        let function = self.output.functions.last_mut().ok_or("missing query function")?;
        function.end = self.output.bytes.len();
        Ok(())
    }

    fn label_name(&self, name: &str) -> String { format!(".L{}_{}", self.current, name) }

    fn label(&mut self, name: &str) {
        let name = self.label_name(name);
        self.labels.push((name.clone(), self.output.bytes.len()));
        writeln!(self.output.assembly, "{name}:").unwrap();
    }

    fn branch(&mut self, condition: Condition, name: &str) {
        let name = self.label_name(name);
        let (code, mnemonic) = condition.encoding();
        let displacement = self.output.bytes.len() + 2;
        self.instruction(&[0x0f, 0x80 | code, 0, 0, 0, 0],
            &format!("{{disp32}} {mnemonic} {name}"));
        self.branches.push((displacement, name));
    }

    fn resolve(mut self) -> Result<NativeQueries> {
        for (offset, name) in &self.branches {
            let target = self.labels.iter().find(|(label, _)| label == name)
                .ok_or_else(|| format!("missing query branch label {name}"))?.1;
            let end = offset.checked_add(4).ok_or("query branch offset overflow")?;
            let target = i64::try_from(target).map_err(|_| "query branch target overflow")?;
            let end_address = i64::try_from(end).map_err(|_| "query branch end overflow")?;
            let displacement = i32::try_from(target - end_address)
                .map_err(|_| "query branch outside rel32 bounds")?;
            self.output.bytes.get_mut(*offset..end).ok_or("query branch outside owned code")?
                .copy_from_slice(&displacement.to_le_bytes());
        }
        Ok(self.output)
    }

    fn prefix(bytes: &mut Vec<u8>, wide: bool, reg: u8, base: u8) {
        let rex = 0x40 | (u8::from(wide) << 3) | ((reg >> 3) << 2) | (base >> 3);
        if rex != 0x40 { bytes.push(rex); }
    }

    fn memory(bytes: &mut Vec<u8>, reg: u8, base: u8, offset: u32) {
        bytes.push(0x80 | ((reg & 7) << 3) | (base & 7));
        bytes.extend_from_slice(&offset.to_le_bytes());
    }

    fn compare_immediate(&mut self, reg: u8, value: u32, wide: bool) {
        let mut bytes = Vec::new();
        Self::prefix(&mut bytes, wide, 0, reg);
        if value <= i8::MAX as u32 {
            bytes.extend_from_slice(&[0x83, 0xf8 | (reg & 7), value as u8]);
        } else if reg == RAX {
            bytes.push(0x3d);
            bytes.extend_from_slice(&value.to_le_bytes());
        } else {
            bytes.extend_from_slice(&[0x81, 0xf8 | (reg & 7)]);
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.instruction(&bytes, &format!("cmp {}, 0x{value:x}", register(reg, wide)));
    }

    fn compare_register(&mut self, left: u8, right: u8) {
        let mut bytes = Vec::new();
        Self::prefix(&mut bytes, true, right, left);
        bytes.extend_from_slice(&[0x39, 0xc0 | ((right & 7) << 3) | (left & 7)]);
        self.instruction(&bytes, &format!("cmp {}, {}", register(left, true), register(right, true)));
    }

    fn compare_memory(&mut self, offset: u32, value: u32) {
        let small = i8::try_from(value as i32).is_ok();
        let mut bytes = vec![if small { 0x83 } else { 0x81 }];
        Self::memory(&mut bytes, 7, RCX, offset);
        if small { bytes.push(value as u8); } else { bytes.extend_from_slice(&value.to_le_bytes()); }
        self.instruction(&bytes, &format!("{{disp32}} cmp dword ptr [rcx + {offset}], 0x{value:08x}"));
    }

    fn limit(&mut self) {
        let mut bytes = vec![0x49, 0xbb];
        bytes.extend_from_slice(&ADDRESS_LIMIT.to_le_bytes());
        self.instruction(&bytes, &format!("mov r11, 0x{ADDRESS_LIMIT:x}"));
    }

    fn alignment(&mut self, reg: u8) {
        let mut bytes = Vec::new();
        Self::prefix(&mut bytes, false, 0, reg);
        bytes.extend_from_slice(&[0xf7, 0xc0 | (reg & 7), 3, 0, 0, 0]);
        self.instruction(&bytes, &format!("test {}, 3", register(reg, false)));
    }

    fn end_address(&mut self, destination: u8, base: u8, extent: u32) {
        let mut bytes = Vec::new();
        Self::prefix(&mut bytes, true, destination, base);
        bytes.push(0x8d);
        Self::memory(&mut bytes, destination, base, extent);
        self.instruction(&bytes, &format!("{{disp32}} lea {}, [ {} + {extent}]",
            register(destination, true), register(base, true)));
    }

    fn placement(&mut self, pointer: u8, extent: u32, end: u8) {
        self.compare_immediate(pointer, 65_536, true);
        self.branch(Condition::Below, "placement");
        self.alignment(pointer);
        self.branch(Condition::NotEqual, "placement");
        self.limit();
        self.compare_register(pointer, R11);
        self.branch(Condition::AboveEqual, "placement");
        self.end_address(end, pointer, extent);
        // Keep an explicit nonwrapping check even though bounded starts and the
        // independently admitted small extent already imply it.
        self.compare_register(end, pointer);
        self.branch(Condition::Below, "placement");
        self.compare_register(end, R11);
        self.branch(Condition::Above, "placement");
    }

    fn load_word(&mut self, offset: u32) {
        let mut bytes = vec![0x8b];
        Self::memory(&mut bytes, RAX, RCX, offset);
        self.instruction(&bytes, &format!("{{disp32}} mov eax, dword ptr [rcx + {offset}]"));
    }

    fn store_word(&mut self, offset: u32) {
        let mut bytes = vec![0x89];
        Self::memory(&mut bytes, RAX, RDX, offset);
        self.instruction(&bytes, &format!("{{disp32}} mov dword ptr [rdx + {offset}], eax"));
    }

    fn info_word(&mut self, offset: u32, value: u32) {
        let mut bytes = vec![0xc7];
        Self::memory(&mut bytes, 0, RCX, offset);
        bytes.extend_from_slice(&value.to_le_bytes());
        self.instruction(&bytes, &format!("{{disp32}} mov dword ptr [rcx + {offset}], 0x{value:08x}"));
    }

    fn return_status(&mut self, status: u32) {
        let mut bytes = vec![0xb8];
        bytes.extend_from_slice(&status.to_le_bytes());
        self.instruction(&bytes, &format!("mov eax, {status}"));
        self.instruction(&[0xc3], "ret");
    }
}

pub(crate) fn encode(spec: &Spec) -> Result<NativeQueries> {
    // These structural checks defend the leaf boundary. Program-backed
    // admission separately proves the exact parameter count and eligible roots.
    let header = if spec.exact_size { 20 } else { 16 };
    let old_bytes = spec.report_offset.checked_sub(header).ok_or("completion report precedes header")?;
    let (size_bound, size_tag) = if spec.exact_size {
        (crate::public::MAX_RING_STATE_BYTES as u32, crate::public::EXACT_SIZE_TAG)
    } else {
        (16_380, spec.state_bytes / 4)
    };
    if spec.state_bytes < 40 || spec.state_bytes > size_bound || spec.state_bytes % 4 != 0
        || spec.report_offset < 24 || spec.report_offset % 4 != 0
        || spec.report_offset.checked_add(16) != Some(spec.state_bytes)
        || spec.fingerprint >> 20 != size_tag
        || spec.on_parameter == spec.off_parameter
        || spec.on_parameter >= old_bytes / 4 || spec.off_parameter >= old_bytes / 4 {
        return Err("invalid completion query leaf specification".into());
    }
    let mut writer = Writer::new();
    writer.begin("aud_completion_info_v1");
    writer.compare_immediate(RDX, 24, false);
    writer.branch(Condition::NotEqual, "invalid");
    writer.placement(RCX, 24, R9);
    for (word, value) in [1, 16, 1, spec.on_parameter, spec.off_parameter, 0].into_iter().enumerate() {
        writer.info_word((word * 4) as u32, value);
    }
    writer.return_status(0);
    writer.label("invalid");
    writer.return_status(1);
    writer.label("placement");
    writer.return_status(3);
    writer.end()?;

    writer.begin("aud_completion_read_v1");
    writer.compare_immediate(R8, 16, false);
    writer.branch(Condition::NotEqual, "invalid");
    writer.placement(RCX, spec.state_bytes, R9);
    writer.compare_memory(0, MAGIC);
    writer.branch(Condition::NotEqual, "invalid");
    writer.compare_memory(12, spec.fingerprint);
    writer.branch(Condition::NotEqual, "invalid");
    if spec.exact_size {
        writer.compare_memory(16, spec.state_bytes);
        writer.branch(Condition::NotEqual, "invalid");
    }
    writer.load_word(4);
    writer.compare_immediate(RAX, 1, false);
    writer.branch(Condition::Below, "invalid");
    writer.compare_immediate(RAX, 4096, false);
    writer.branch(Condition::Above, "invalid");
    writer.load_word(8);
    writer.compare_immediate(RAX, RATE_LOW_BITS, false);
    writer.branch(Condition::Below, "invalid");
    writer.compare_immediate(RAX, RATE_HIGH_BITS, false);
    writer.branch(Condition::Above, "invalid");
    writer.placement(RDX, 16, R10);
    writer.compare_register(R10, RCX);
    writer.branch(Condition::BelowEqual, "copy");
    writer.compare_register(RDX, R9);
    writer.branch(Condition::Below, "placement");
    writer.label("copy");
    for word in 0..4 {
        writer.load_word(spec.report_offset + word * 4);
        writer.store_word(word * 4);
    }
    writer.return_status(0);
    writer.label("invalid");
    writer.return_status(1);
    writer.label("placement");
    writer.return_status(3);
    writer.end()?;
    writer.resolve()
}
