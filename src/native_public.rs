//! Original Win64 public-ABI wrappers around the reviewed scalar instruction encoder.
//!
//! This writer emits its own instructions and COFF unwind records. LLVM tools may
//! independently assemble the returned listing or link the object; they do not
//! select instructions for this backend. No generated function calls another.
use crate::{native::{self, Encoding}, plan::{Plan, FP_MODE}, public::Layout, Result};
use std::{collections::HashMap, fmt::Write};

#[path = "native_stereo_public.rs"]
mod stereo;

const MAGIC: u32 = 1_096_107_009;
const ADDRESS_LIMIT: u64 = 0x0000_8000_0000_0000;
const CONTEXT_OFFSET: u32 = 64;
const EVENT_CONTEXT_OFFSET: u32 = 96;
const RCX: u8 = 1;
const RDX: u8 = 2;
const RSP: u8 = 4;
const R8: u8 = 8;
const R9: u8 = 9;
const R10: u8 = 10;
const R11: u8 = 11;

#[derive(Clone, Debug)]
pub struct Function {
    pub name: &'static str,
    pub start: u32,
    pub end: u32,
    pub prolog_bytes: u8,
    pub stack_bytes: usize,
    /// The single framed epilog. Leaf functions have direct returns instead.
    pub epilog_start: Option<u32>,
}

pub struct PublicEncoding {
    pub bytes: Vec<u8>,
    pub object: Vec<u8>,
    pub assembly: String,
    pub stack_bytes: usize,
    pub functions: Vec<Function>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    Plain, Completion, Tables, CompletionTables, GeneratorTables, CompletionRings, GeneratorRings, CompletionTableRings, GeneratorTableRings,
    PlanarCompletion, PlanarCompletionTables, PlanarCompletionTableRings,
}

impl Body {
    fn completion_profile(self) -> Option<crate::completion_body::Profile> {
        use crate::completion_body::Profile;
        match self {
            Self::Completion => Some(Profile::Mono),
            Self::CompletionTables => Some(Profile::MonoTables),
            Self::GeneratorTables => Some(Profile::GeneratorTables),
            Self::CompletionRings => Some(Profile::NativeMonoRings),
            Self::GeneratorRings => Some(Profile::NativeGeneratorRings),
            Self::CompletionTableRings => Some(Profile::NativeMonoTableRings),
            Self::GeneratorTableRings => Some(Profile::NativeGeneratorTableRings),
            Self::PlanarCompletion => Some(Profile::NativePlanar),
            Self::PlanarCompletionTables => Some(Profile::NativePlanarTables),
            Self::PlanarCompletionTableRings => Some(Profile::NativePlanarTableRings),
            Self::Plain | Self::Tables => None,
        }
    }

    fn uses_tables(self) -> bool {
        matches!(self, Self::Tables | Self::CompletionTables | Self::GeneratorTables | Self::CompletionTableRings | Self::GeneratorTableRings
            | Self::PlanarCompletionTables | Self::PlanarCompletionTableRings)
    }

    fn uses_mono_completion_rings(self) -> bool {
        matches!(self, Self::CompletionRings | Self::GeneratorRings)
    }
}

pub(crate) const COMPLETION_EXPORTS: [&str; 8] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process",
    "aud_completion_info_v1", "aud_completion_read_v1",
];
pub(crate) const COMPLETION_EVENT_EXPORTS: [&str; 10] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process",
    "aud_query_events", "aud_process_events", "aud_completion_info_v1", "aud_completion_read_v1",
];

pub(crate) const PLANAR_COMPLETION_EXPORTS: [&str; 8] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process_channels",
    "aud_completion_info_v1", "aud_completion_read_v1",
];
pub(crate) const PLANAR_COMPLETION_EVENT_EXPORTS: [&str; 10] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process_channels",
    "aud_query_events", "aud_process_channels_events", "aud_completion_info_v1", "aud_completion_read_v1",
];

pub(crate) struct TableBody {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) relocations: Vec<native::TableRelocation>,
}

fn table_markers(entry: &str) -> (&'static str, &'static str) {
    match entry {
        "aud_process" => ("mq_table_body_start", "mq_table_body_end"),
        "aud_process_channels" => ("mq_stereo_table_body_start", "mq_stereo_table_body_end"),
        "aud_process_channels_events" => ("mq_stereo_event_body_start", "mq_stereo_event_body_end"),
        "mq_process_channels_v1" => ("mq_planar_table_body_start", "mq_planar_table_body_end"),
        _ => ("mq_event_body_start", "mq_event_body_end"),
    }
}

fn reg(register: u8, wide: bool) -> &'static str {
    match (register, wide) {
        (0, true) => "rax", (0, false) => "eax",
        (1, true) => "rcx", (1, false) => "ecx",
        (2, true) => "rdx", (2, false) => "edx",
        (4, true) => "rsp", (4, false) => "esp",
        (8, true) => "r8", (8, false) => "r8d",
        (9, true) => "r9", (9, false) => "r9d",
        (10, true) => "r10", (10, false) => "r10d",
        (11, true) => "r11", (11, false) => "r11d",
        _ => unreachable!("public encoder uses only volatile GPRs and RSP"),
    }
}

struct Writer {
    encoding: Encoding,
    labels: HashMap<String, usize>,
    fixups: Vec<(usize, String)>,
    functions: Vec<Function>,
    prefix: &'static str,
}

impl Writer {
    fn new() -> Self {
        Self { encoding: Encoding { bytes: Vec::new(), assembly: ".intel_syntax noprefix\n.text\n".into() },
            labels: HashMap::new(), fixups: Vec::new(), functions: Vec::new(), prefix: "" }
    }

    fn emit(&mut self, bytes: &[u8], text: &str) { self.encoding.instruction(bytes, text); }

    fn start(&mut self, name: &'static str, frame: usize) {
        self.prefix = name;
        writeln!(self.encoding.assembly, ".globl {name}\n{name}:").unwrap();
        let start = self.encoding.bytes.len() as u32;
        let mut prolog_bytes = 0;
        if frame != 0 {
            writeln!(self.encoding.assembly, ".seh_proc {name}").unwrap();
            self.imm(5, RSP, frame as u32, true, "sub");
            prolog_bytes = (self.encoding.bytes.len() as u32 - start) as u8;
            writeln!(self.encoding.assembly, ".seh_stackalloc {frame}\n.seh_endprologue").unwrap();
        }
        self.functions.push(Function { name, start, end: 0, prolog_bytes, stack_bytes: frame, epilog_start: None });
    }

    fn finish(&mut self) {
        let function = self.functions.last_mut().unwrap();
        function.end = self.encoding.bytes.len() as u32;
        if function.stack_bytes != 0 { self.encoding.assembly.push_str(".seh_endproc\n"); }
    }

    fn label(&mut self, name: &str) {
        let name = format!(".L{}_{}", self.prefix, name);
        self.labels.insert(name.clone(), self.encoding.bytes.len());
        writeln!(self.encoding.assembly, "{name}:").unwrap();
    }

    fn branch(&mut self, condition: Option<u8>, name: &str) {
        let name = format!(".L{}_{}", self.prefix, name);
        let displacement = self.encoding.bytes.len() + if condition.is_some() { 2 } else { 1 };
        if let Some(code) = condition {
            let mnemonic = match code { 2 => "jb", 3 => "jae", 4 => "je", 5 => "jne", 6 => "jbe", 7 => "ja", _ => unreachable!() };
            self.emit(&[0x0f, 0x80 | code, 0, 0, 0, 0], &format!("{{disp32}} {mnemonic} {name}"));
        } else { self.emit(&[0xe9, 0, 0, 0, 0], &format!("{{disp32}} jmp {name}")); }
        self.fixups.push((displacement, name));
    }

    fn resolve(&mut self) -> Result<()> {
        for (offset, name) in &self.fixups {
            let target = self.labels.get(name).ok_or_else(|| format!("unresolved public native label {name}"))?;
            let displacement = i32::try_from(*target as i64 - (*offset + 4) as i64)
                .map_err(|_| "public native branch exceeds rel32")?;
            self.encoding.bytes[*offset..*offset + 4].copy_from_slice(&displacement.to_le_bytes());
        }
        Ok(())
    }

    fn rex(out: &mut Vec<u8>, wide: bool, register: u8, base: u8) {
        let rex = 0x40 | (u8::from(wide) << 3) | ((register >> 3) << 2) | (base >> 3);
        if rex != 0x40 { out.push(rex); }
    }

    fn modrm_memory(out: &mut Vec<u8>, register: u8, base: u8, offset: u32) {
        out.push(0x80 | ((register & 7) << 3) | (base & 7));
        if base & 7 == 4 { out.push(0x24); }
        out.extend_from_slice(&offset.to_le_bytes());
    }

    fn memory(&mut self, opcode: u8, register: u8, base: u8, offset: u32, wide: bool, store: bool) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, register, base);
        bytes.push(opcode);
        Self::modrm_memory(&mut bytes, register, base, offset);
        let memory = format!("{} ptr [{} + {offset}]", if wide { "qword" } else { "dword" }, reg(base, true));
        self.emit(&bytes, &if store { format!("mov {memory}, {}", reg(register, wide)) }
            else { format!("mov {}, {memory}", reg(register, wide)) });
    }

    fn load(&mut self, destination: u8, base: u8, offset: u32, wide: bool) { self.memory(0x8b, destination, base, offset, wide, false); }
    fn store(&mut self, source: u8, base: u8, offset: u32, wide: bool) { self.memory(0x89, source, base, offset, wide, true); }

    // Import only after positive-call preflight. Some Bool payloads use the
    // same nonzero truth rule as LLVM; raw F32 tokens and None paths keep bits.
    fn import_public_state(&mut self, plan: &Plan, layout: &Layout, completion: bool, context: u32) -> Result<()> {
        let kinds = if completion { plan.persistent_types()? } else { Vec::new() };
        for slot in 0..plan.state_initial.len() {
            self.load(0, RCX, (layout.header_words() + slot) as u32 * 4, false);
            if completion && kinds[slot] == crate::plan::ScalarType::Bool {
                self.emit(&[0x85, 0xc0], "test eax, eax");
                self.emit(&[0x0f, 0x95, 0xc0], "setne al");
                self.emit(&[0x0f, 0xb6, 0xc0], "movzx eax, al");
            }
            self.store(0, RSP, context + slot as u32 * 4, false);
        }
        Ok(())
    }

    fn move_register(&mut self, destination: u8, source: u8, wide: bool) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, source, destination);
        bytes.extend_from_slice(&[0x89, 0xc0 | ((source & 7) << 3) | (destination & 7)]);
        self.emit(&bytes, &format!("mov {}, {}", reg(destination, wide), reg(source, wide)));
    }

    fn immediate(&mut self, register: u8, value: u64, wide: bool) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, 0, register);
        bytes.push(0xb8 | (register & 7));
        if wide { bytes.extend_from_slice(&value.to_le_bytes()); }
        else { bytes.extend_from_slice(&(value as u32).to_le_bytes()); }
        self.emit(&bytes, &format!("mov {}, {value}", reg(register, wide)));
    }

    fn imm(&mut self, operation: u8, register: u8, value: u32, wide: bool, mnemonic: &str) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, 0, register);
        if i8::try_from(value as i32).is_ok() {
            bytes.extend_from_slice(&[0x83, 0xc0 | (operation << 3) | (register & 7), value as u8]);
        } else if register == 0 {
            bytes.push(match operation { 0 => 0x05, 5 => 0x2d, 7 => 0x3d, _ => unreachable!() });
            bytes.extend_from_slice(&value.to_le_bytes());
        } else {
            bytes.extend_from_slice(&[0x81, 0xc0 | (operation << 3) | (register & 7)]);
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.emit(&bytes, &format!("{mnemonic} {}, {value}", reg(register, wide)));
    }

    fn cmp_immediate(&mut self, register: u8, value: u32, wide: bool) { self.imm(7, register, value, wide, "cmp"); }

    fn cmp_register(&mut self, left: u8, right: u8, wide: bool) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, right, left);
        bytes.extend_from_slice(&[0x39, 0xc0 | ((right & 7) << 3) | (left & 7)]);
        self.emit(&bytes, &format!("cmp {}, {}", reg(left, wide), reg(right, wide)));
    }

    fn cmp_memory(&mut self, register: u8, base: u8, offset: u32, wide: bool) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, wide, register, base);
        bytes.push(0x3b);
        Self::modrm_memory(&mut bytes, register, base, offset);
        self.emit(&bytes, &format!("cmp {}, {} ptr [{} + {offset}]", reg(register, wide), if wide { "qword" } else { "dword" }, reg(base, true)));
    }

    fn cmp_memory_immediate(&mut self, base: u8, offset: u32, value: u32) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, false, 0, base);
        let small = i8::try_from(value as i32).is_ok();
        bytes.push(if small { 0x83 } else { 0x81 });
        Self::modrm_memory(&mut bytes, 7, base, offset);
        if small { bytes.push(value as u8); } else { bytes.extend_from_slice(&value.to_le_bytes()); }
        self.emit(&bytes, &format!("cmp dword ptr [{} + {offset}], {value}", reg(base, true)));
    }

    fn store_immediate(&mut self, base: u8, offset: u32, value: u32) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, false, 0, base);
        bytes.push(0xc7);
        Self::modrm_memory(&mut bytes, 0, base, offset);
        bytes.extend_from_slice(&value.to_le_bytes());
        self.emit(&bytes, &format!("mov dword ptr [{} + {offset}], {value}", reg(base, true)));
    }

    fn test_alignment(&mut self, register: u8, mask: u8) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, false, 0, register);
        bytes.extend_from_slice(&[0xf7, 0xc0 | (register & 7), mask, 0, 0, 0]);
        self.emit(&bytes, &format!("test {}, {mask}", reg(register, false)));
    }

    fn lea(&mut self, destination: u8, base: u8, offset: u32) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, true, destination, base);
        bytes.push(0x8d);
        Self::modrm_memory(&mut bytes, destination, base, offset);
        self.emit(&bytes, &format!("lea {}, qword ptr [{} + {offset}]", reg(destination, true), reg(base, true)));
    }

    fn add_register(&mut self, destination: u8, source: u8) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, true, source, destination);
        bytes.extend_from_slice(&[0x01, 0xc0 | ((source & 7) << 3) | (destination & 7)]);
        self.emit(&bytes, &format!("add {}, {}", reg(destination, true), reg(source, true)));
    }

    fn multiply_small(&mut self, destination: u8, source: u8, factor: u8) {
        let mut bytes = Vec::new();
        Self::rex(&mut bytes, true, destination, source);
        bytes.extend_from_slice(&[0x6b, 0xc0 | ((destination & 7) << 3) | (source & 7), factor]);
        self.emit(&bytes, &format!("imul {}, {}, {factor}", reg(destination, true), reg(source, true)));
    }

    fn scalar_memory(&mut self, load: bool, xmm: u8, base: u8, offset: u32) {
        let mut bytes = vec![0xf3];
        Self::rex(&mut bytes, false, xmm, base);
        bytes.extend_from_slice(&[0x0f, if load { 0x10 } else { 0x11 }]);
        Self::modrm_memory(&mut bytes, xmm, base, offset);
        let memory = format!("dword ptr [{} + {offset}]", reg(base, true));
        self.emit(&bytes, &if load { format!("movss xmm{xmm}, {memory}") } else { format!("movss {memory}, xmm{xmm}") });
    }

    fn mxcsr(&mut self, load: bool, offset: u32) {
        let mut bytes = vec![0x0f, 0xae];
        Self::modrm_memory(&mut bytes, if load { 2 } else { 3 }, RCX, offset);
        self.emit(&bytes, &format!("{} dword ptr [rcx + {offset}]", if load { "ldmxcsr" } else { "stmxcsr" }));
    }

    // The caller must still provide mapped, readable/writable storage. These
    // checks reject malformed placement, including an extent crossing user space.
    fn pointer(&mut self, pointer: u8, error: &str) {
        self.cmp_immediate(pointer, 0x1_0000, true);
        self.branch(Some(2), error);
        self.test_alignment(pointer, 3);
        self.branch(Some(5), error);
        self.immediate(R11, ADDRESS_LIMIT, true);
        self.cmp_register(pointer, R11, true);
        self.branch(Some(3), error);
    }

    fn extent(&mut self, pointer: u8, bytes: u32, error: &str) {
        self.pointer(pointer, error);
        self.lea(0, pointer, bytes);
        self.cmp_register(0, R11, true);
        self.branch(Some(7), error);
    }

    fn state(&mut self, layout: &Layout) {
        self.extent(RCX, layout.state_bytes, "badstate");
        self.cmp_memory_immediate(RCX, 0, MAGIC);
        self.branch(Some(5), "badstate");
        self.cmp_memory_immediate(RCX, 12, layout.fingerprint);
        self.branch(Some(5), "badstate");
        if layout.exact_size() {
            self.cmp_memory_immediate(RCX, 16, layout.state_bytes);
            self.branch(Some(5), "badstate");
        }
        self.load(R10, RCX, 4, false);
        self.cmp_immediate(R10, 1, false);
        self.branch(Some(2), "badstate");
        self.cmp_immediate(R10, 4096, false);
        self.branch(Some(7), "badstate");
        self.load(R10, RCX, 8, false);
        self.rate(R10, "badstate");
    }

    fn clear_rings(&mut self, plan: &Plan, layout: &Layout) {
        if plan.delays.is_empty() { return; }
        self.lea(0, RCX, layout.parameter_offset + plan.parameter_initial.len() as u32 * 4);
        self.immediate(R10, plan.ring_words() as u64, false);
        self.label("zero_rings");
        self.store_immediate(0, 0, 0);
        self.imm(0, 0, 4, true, "add");
        self.imm(5, R10, 1, false, "sub");
        self.branch(Some(5), "zero_rings");
    }

    fn rate(&mut self, register: u8, error: &str) {
        self.cmp_immediate(register, 8000f32.to_bits(), false);
        self.branch(Some(2), error);
        self.cmp_immediate(register, 192000f32.to_bits(), false);
        self.branch(Some(7), error);
    }

    fn status(&mut self, value: u32) { self.immediate(0, u64::from(value), false); }
    fn ret(&mut self) { self.emit(&[0xc3], "ret"); }

    fn done_leaf(&mut self) {
        self.status(0); self.ret();
        self.label("badstate"); self.status(1); self.ret();
        self.finish();
    }

    fn buffer(&mut self, pointer: u8, end_slot: u32) {
        self.pointer(pointer, "badbuffers");
        self.move_register(0, R9, false);
        self.emit(&[0x48, 0xc1, 0xe0, 2], "shl rax, 2");
        self.add_register(0, pointer);
        self.cmp_register(0, R11, true);
        self.branch(Some(7), "badbuffers");
        self.store(0, RSP, end_slot, true);
        self.cmp_register(0, RCX, true);
        let separate = if pointer == R8 { "output_separate" } else { "input_separate" };
        self.branch(Some(6), separate);
        self.load(R10, RSP, 32, true);
        self.cmp_register(pointer, R10, true);
        self.branch(Some(3), separate);
        self.branch(None, "badbuffers");
        self.label(separate);
    }
}

pub fn encode(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    encode_mode(plan, layout, false)
}

/// Append the optional event exports to the unchanged six-export instruction
/// stream. Caller-owned event records must remain immutable for the whole call.
pub fn encode_with_events(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    encode_mode(plan, layout, true)
}

/// Private C055 composition only. General factories and event paths remain closed.
pub(crate) fn encode_completion_legacy(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    crate::completion_body::admit(plan, layout)?;
    encode_mode_impl(plan, layout, false, Body::Completion)
}

/// Private C057 Legacy event composition. Public factories remain closed.
pub(crate) fn encode_completion_legacy_events(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    crate::completion_body::admit(plan, layout)?;
    encode_mode_impl(plan, layout, true, Body::Completion)
}

pub(crate) fn encode_completion_legacy_effect(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    if !plan.has_input || plan.channels.is_some() {
        return Err("public Native completion effect requires a mono input and output".into());
    }
    encode_mode_impl(plan, layout, events, Body::Completion)
}

pub(crate) fn encode_completion_table_effect(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::CompletionTables)
}

pub(crate) fn encode_completion_table_generator(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::GeneratorTables)
}

pub(crate) fn encode_completion_ring_effect(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::CompletionRings)
}

pub(crate) fn encode_completion_ring_generator(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::GeneratorRings)
}

pub(crate) fn encode_completion_table_ring_effect(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::CompletionTableRings)
}

pub(crate) fn encode_generator_table_ring_completion(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, events, Body::GeneratorTableRings)
}

pub(crate) fn encode_planar_completion(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_body(plan, layout, events, Body::PlanarCompletion, true)
}

pub(crate) fn encode_planar_table_completion(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_body(plan, layout, events, Body::PlanarCompletionTables, true)
}

pub(crate) fn encode_planar_table_ring_completion(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_body(plan, layout, events, Body::PlanarCompletionTableRings, true)
}

fn encode_mode(plan: &Plan, layout: &Layout, events: bool) -> Result<PublicEncoding> {
    encode_body(plan, layout, events, Body::Plain, plan.channels.is_some())
}

/// Explicit ordinary mono public table object. The linked image needs its own
/// address and public ABI admission before any execution.
pub fn encode_tables(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, false, Body::Tables)
}

/// Explicit mono public table object with the direct parameter-event pair.
pub fn encode_tables_with_events(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    encode_mode_impl(plan, layout, true, Body::Tables)
}

pub(crate) fn stereo_frame_bytes(plan: &Plan, events: bool) -> usize {
    stereo::frame_bytes(plan) + if events { 32 } else { 0 }
}

pub(crate) fn encode_stereo_tables(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    let encoded = encode_body(plan, layout, false, Body::Tables, true)?;
    crate::table_audit::audit_prepared_stereo_object(plan, layout, &encoded.object)?;
    Ok(encoded)
}

pub(crate) fn encode_stereo_tables_with_events(plan: &Plan, layout: &Layout) -> Result<PublicEncoding> {
    encode_body(plan, layout, true, Body::Tables, true)
}

fn encode_mode_impl(plan: &Plan, layout: &Layout, events: bool, body: Body) -> Result<PublicEncoding> {
    encode_body(plan, layout, events, body, false)
}

fn encode_body(plan: &Plan, layout: &Layout, events: bool, body: Body, stereo: bool) -> Result<PublicEncoding> {
    let completion_profile = body.completion_profile();
    let completion = completion_profile.is_some();
    if let Some(profile) = completion_profile {
        crate::completion_body::admit_profile(plan, layout, profile)?;
    } else if body.uses_tables() {
        crate::completion::require_none(plan)?;
        if stereo { native::require_stereo_table_plan(plan)?; }
        else { native::require_mono_table_plan(plan)?; }
        if plan.tables.is_empty() || layout.storage != crate::public::Storage::Legacy {
            return Err("public Native table objects require declared resources and Legacy scratch layout".into());
        }
    } else if stereo {
        native::require_table_free_allowing_rings(plan)?;
        if layout.storage != crate::public::Storage::Legacy {
            return Err("public Native planar scratch requires Legacy storage".into());
        }
    } else { native::require_table_free(plan)?; }
    // Public Legacy scratch bodies share the checked CL18 lowering.
    if completion || layout.storage != crate::public::Storage::Legacy {
        native::require_original_operators(plan)?;
    }
    layout.verify(plan)?;
    if layout.storage == crate::public::Storage::Ssa { return Err("SSA public storage requires llvm; native scratch emission is unsupported".into()); }
    let state_offset = layout.header_words() * 4;
    let parameter_offset = state_offset.checked_add(plan.state_initial.len() * 4).ok_or("public native storage overflow")?;
    let state_bytes = parameter_offset.checked_add(plan.parameter_initial.len() * 4)
        .and_then(|bytes| bytes.checked_add(plan.ring_words() * 4))
        .and_then(|bytes| bytes.checked_add(if completion { 16 } else { 0 }))
        .ok_or("public native storage overflow")?;
    let public_report = if completion {
        Some(layout.completion_offset(plan).ok_or("public Native completion tail absent")?)
    } else { None };
    let declared_frame = layout.context_words(plan).checked_mul(4).and_then(|v| v.checked_add(15))
        .map(|v| v & !15).and_then(|v| v.checked_add(72)).ok_or("public native stack overflow")?;
    let frame = if stereo { stereo::frame_bytes(plan) } else { declared_frame };
    let size_tag = if plan.delays.is_empty() { (state_bytes / 4) as u32 } else { crate::public::EXACT_SIZE_TAG };
    if layout.parameter_offset as usize != parameter_offset || layout.state_bytes as usize != state_bytes
        || layout.frame_bytes != declared_frame + if stereo { crate::public::channel_array_bytes(plan) } else { 0 }
        || frame >= 4096 || frame % 16 != 8
        || layout.fingerprint >> 20 != size_tag {
        return Err("invalid or unsupported public native layout/stack bound".into());
    }
    let maximum_frame = if events {
        let event_frame = frame.checked_add(32).ok_or("public native event stack overflow")?;
        if event_frame >= 4096 { return Err("public native event stack must be below 4096 bytes".into()); }
        event_frame
    } else { frame };
    let mut w = Writer::new();

    w.start("aud_query", 0);
    w.extent(RCX, 48, "badstate");
    w.cmp_immediate(RDX, 48, false); w.branch(Some(2), "badstate");
    for (index, word) in [1, 48, layout.state_bytes, 4, plan.parameter_initial.len() as u32,
        plan.channels.as_ref().map_or(u32::from(plan.has_input), |channels| channels.inputs),
        plan.channels.as_ref().map_or(1, |channels| channels.outputs.len() as u32), 4096, 0, 0, 8000, 192000].into_iter().enumerate() {
        w.store_immediate(RCX, index as u32 * 4, word);
    }
    w.done_leaf();

    w.start("aud_prepare", 0);
    w.extent(RCX, layout.state_bytes, "badstate");
    w.cmp_immediate(RDX, layout.state_bytes, false); w.branch(Some(2), "badstate");
    w.emit(&[0x66, 0x41, 0x0f, 0x7e, 0xd2], "movd r10d, xmm2");
    w.rate(R10, "badstate");
    w.cmp_immediate(R9, 1, false); w.branch(Some(2), "badstate");
    w.cmp_immediate(R9, 4096, false); w.branch(Some(7), "badstate");
    w.store_immediate(RCX, 0, MAGIC);
    w.store(R9, RCX, 4, false);
    w.store(R10, RCX, 8, false);
    w.store_immediate(RCX, 12, layout.fingerprint);
    if layout.exact_size() { w.store_immediate(RCX, 16, layout.state_bytes); }
    for (slot, value) in plan.state_initial.iter().chain(&plan.parameter_initial).enumerate() {
        w.store_immediate(RCX, (state_offset + slot * 4) as u32, *value);
    }
    w.clear_rings(plan, layout);
    if let Some(offset) = public_report {
        for word in 0..4 { w.store_immediate(RCX, offset + word * 4, 0); }
    }
    w.done_leaf();

    w.start("aud_reset", 0);
    w.state(layout);
    for (slot, value) in plan.state_initial.iter().enumerate() {
        w.store_immediate(RCX, (state_offset + slot * 4) as u32, *value);
    }
    w.clear_rings(plan, layout);
    if let Some(offset) = public_report {
        for word in 0..4 { w.store_immediate(RCX, offset + word * 4, 0); }
    }
    w.done_leaf();

    w.start("aud_release", 0);
    w.state(layout); w.store_immediate(RCX, 0, 0); w.done_leaf();

    w.start("aud_set_param", 0);
    w.state(layout);
    w.cmp_immediate(RDX, plan.parameter_initial.len() as u32, false); w.branch(Some(3), "badindex");
    w.move_register(0, RDX, false);
    // A validated u32 index is scaled only after the bounds check.
    w.emit(&[0x48, 0xc1, 0xe0, 2], "shl rax, 2");
    w.add_register(0, RCX);
    w.scalar_memory(false, 2, 0, layout.parameter_offset);
    w.status(0); w.ret();
    w.label("badindex"); w.status(2); w.ret();
    w.label("badstate"); w.status(1); w.ret();
    w.finish();

    let table_body = if stereo { stereo::emit_process(plan, layout, frame, false, body, &mut w)? }
        else { emit_mono_process(plan, layout, frame, body, completion, public_report, &mut w)? };
    let event_table_body = if stereo && events {
        emit_event_query(&mut w);
        stereo::emit_process(plan, layout, maximum_frame, true, body, &mut w)?
    } else if events { emit_events(plan, layout, maximum_frame, body, &mut w)? } else { None };
    w.resolve()?;
    if let Some(profile) = completion_profile {
        let queries = crate::completion_queries::native_for_public(plan, layout, profile)?;
        let base = u32::try_from(w.encoding.bytes.len()).map_err(|_| "Native query base overflow")?;
        for function in queries.functions {
            let start = base.checked_add(u32::try_from(function.start).map_err(|_| "Native query start width")?)
                .ok_or("Native query start overflow")?;
            let end = base.checked_add(u32::try_from(function.end).map_err(|_| "Native query end width")?)
                .ok_or("Native query end overflow")?;
            w.functions.push(Function { name: function.name, start, end, prolog_bytes: 0,
                stack_bytes: 0, epilog_start: None });
        }
        w.encoding.bytes.extend_from_slice(&queries.bytes);
        w.encoding.assembly.push_str(queries.assembly.strip_prefix(".intel_syntax noprefix\n.text\n")
            .ok_or("Native completion query assembly prefix differs")?);
    }
    let table_bodies: Vec<_> = table_body.into_iter().chain(event_table_body).collect();
    let object = coff_mode(&w.encoding.bytes, &w.functions, completion, (!table_bodies.is_empty()).then_some((plan, table_bodies.as_slice())))?;
    if body.uses_tables() {
        if body == Body::PlanarCompletionTableRings {
            crate::table_audit::audit_public_planar_completion_table_ring_object(plan, layout, events, &object)?;
        }
        else if body == Body::CompletionTableRings {
            crate::table_audit::audit_public_completion_table_ring_object(plan, layout, events, &object)?;
        }
        else if body == Body::GeneratorTableRings {
            crate::table_audit::audit_public_generator_table_ring_object(plan, layout, events, &object)?;
        }
        else if body == Body::GeneratorTables {
            crate::table_audit::audit_public_generator_table_object(plan, layout, events, &object)?;
        }
        else if stereo && completion { crate::table_audit::audit_public_planar_completion_table_object(plan, layout, events, &object)?; }
        else if completion { crate::table_audit::audit_public_completion_table_object(plan, layout, events, &object)?; }
        else if stereo && events { crate::table_audit::audit_prepared_stereo_event_object(plan, layout, &object)?; }
        else if stereo { stereo::audit_frame_body(plan, &w.encoding.bytes, &table_bodies[0])?; }
        else if events { crate::table_audit::audit_public_event_object(plan, layout, &object)?; }
        else { crate::table_audit::audit_public_object(plan, layout, &object)?; }
        writeln!(w.encoding.assembly, ".section .rdata,\"dr\"\n.p2align 2").unwrap();
        for (id, words) in plan.tables.iter().enumerate() {
            writeln!(w.encoding.assembly, ".globl mq_table_{id}\nmq_table_{id}:").unwrap();
            for word in words { writeln!(w.encoding.assembly, "  .long {word}").unwrap(); }
        }
    }
    // Force the displacement width of the listing's memory operands so the
    // independent assembler checks the exact forms selected by this encoder.
    let assembly = w.encoding.assembly.lines().map(|line| {
        let table_index = body.uses_tables() && (line.contains("[r8 + rax*4]") || line.contains("[r8 + rdx*4]"));
        let ring_address = !plan.delays.is_empty() && line.starts_with("  lea r8d, [rax + ");
        if (line.contains("ptr [") || ring_address) && !line.contains("{disp32}") && !table_index { line.replacen("  ", "  {disp32} ", 1) }
        else { line.to_owned() }
    }).collect::<Vec<_>>().join("\n") + "\n";
    Ok(PublicEncoding { bytes: w.encoding.bytes, object, assembly, stack_bytes: maximum_frame, functions: w.functions })
}

fn emit_mono_process(plan: &Plan, layout: &Layout, frame: usize, body: Body, completion: bool,
    public_report: Option<u32>, w: &mut Writer) -> Result<Option<TableBody>> {
    w.start("aud_process", frame);
    for (register, slot, wide) in [(RCX, 0, true), (RDX, 8, true), (R8, 16, true), (R9, 24, false)] {
        w.store(register, RSP, slot, wide);
    }
    w.state(layout);
    // RAX still holds the checked state extent after the header-only guards.
    w.store(0, RSP, 32, true);
    w.cmp_immediate(R9, 4096, false); w.branch(Some(7), "badframes");
    w.cmp_memory(R9, RCX, 4, false); w.branch(Some(7), "badframes");
    w.cmp_immediate(R9, 0, false); w.branch(Some(4), "success");
    w.buffer(R8, 48);
    if plan.has_input {
        w.buffer(RDX, 40);
        w.cmp_register(RDX, R8, true); w.branch(Some(4), "buffers_valid");
        w.cmp_register(0, R8, true); w.branch(Some(6), "buffers_valid");
        w.load(R10, RSP, 48, true);
        w.cmp_register(R10, RDX, true); w.branch(Some(6), "buffers_valid");
        w.branch(None, "badbuffers");
    }
    w.label("buffers_valid");
    w.import_public_state(plan, layout, completion, CONTEXT_OFFSET)?;
    w.load(R8, RSP, 0, true);
    w.lea(RDX, R8, layout.parameter_offset);
    w.lea(RCX, RSP, CONTEXT_OFFSET);
    w.load(R9, RSP, 8, true);
    w.load(R10, RSP, 16, true);
    w.load(R11, RSP, 24, false);
    w.scalar_memory(true, 3, R8, 8);
    w.mxcsr(false, layout.saved_mode_offset(plan));
    w.store_immediate(RCX, layout.mode_offset(plan), FP_MODE);
    w.mxcsr(true, layout.mode_offset(plan));
    w.label("loop");
    if plan.has_input { w.scalar_memory(true, 2, R9, 0); }
    let table_body = emit_body(plan, layout, body, "aud_process", w)?;
    w.scalar_memory(false, 0, R10, 0);
    if plan.has_input { w.imm(0, R9, 4, true, "add"); }
    w.imm(0, R10, 4, true, "add");
    w.emit(&[0x41, 0xff, 0xcb], "dec r11d");
    w.branch(Some(5), "loop");
    w.mxcsr(true, layout.saved_mode_offset(plan));
    if table_body.is_some() || body.uses_mono_completion_rings() || native::scalar_body_clobbers_r8(plan) {
        // Table and ring addressing and integer scratch operations can reuse R8.
        // Recover the checked public state pointer before committing.
        w.load(R8, RSP, 0, true);
    }
    for slot in 0..plan.state_initial.len() {
        w.load(0, RCX, slot as u32 * 4, false);
        w.store(0, R8, ((layout.header_words() + slot) * 4) as u32, false);
    }
    if let Some(destination) = public_report {
        let source = layout.report_offset(plan).ok_or("private Native completion tail absent")?;
        for word in 0..4 {
            w.load(0, RCX, source + word * 4, false);
            w.store(0, R8, destination + word * 4, false);
        }
    }
    w.label("success"); w.status(0); w.branch(None, "return");
    w.label("badstate"); w.status(1); w.branch(None, "return");
    w.label("badframes"); w.status(2); w.branch(None, "return");
    w.label("badbuffers"); w.status(3);
    w.label("return");
    w.functions.last_mut().unwrap().epilog_start = Some(w.encoding.bytes.len() as u32);
    w.imm(0, RSP, frame as u32, true, "add"); w.ret();
    w.finish();
    Ok(table_body)
}

fn emit_body(plan: &Plan, layout: &Layout, body: Body, entry: &str, w: &mut Writer) -> Result<Option<TableBody>> {
    if body.uses_tables() {
        let (begin, finish) = table_markers(entry);
        let start = u32::try_from(w.encoding.bytes.len()).map_err(|_| "public table body start overflow")?;
        writeln!(w.encoding.assembly, "{begin}:").unwrap();
        let (label, stereo) = match entry {
            "aud_process" => ("public", false),
            "aud_process_channels" => ("stereo_frame", true),
            "aud_process_channels_events" => ("stereo_event_frame", true),
            _ => ("public_events", false),
        };
        let relocations = match body {
            Body::CompletionTables | Body::GeneratorTables | Body::CompletionTableRings | Body::GeneratorTableRings => {
                let profile = body.completion_profile().ok_or("missing Native mono table completion profile")?;
                native::emit_completion_table_body(plan, layout, &mut w.encoding, label, profile)?
            }
            Body::PlanarCompletionTables | Body::PlanarCompletionTableRings => {
                let profile = body.completion_profile().ok_or("missing Native planar table completion profile")?;
                native::emit_planar_completion_table_body(plan, layout, &mut w.encoding, label, profile)?
            }
            _ => native::emit_table_body_mode(plan, &mut w.encoding, label, stereo)?,
        };
        let end = u32::try_from(w.encoding.bytes.len()).map_err(|_| "public table body end overflow")?;
        writeln!(w.encoding.assembly, "{finish}:").unwrap();
        return Ok(Some(TableBody { start, end, relocations }));
    }
    if body == Body::Completion { native::emit_completion_tick_body(plan, layout, &mut w.encoding)?; }
    else if body.uses_mono_completion_rings() {
        let profile = body.completion_profile().ok_or("missing Native mono ring completion profile")?;
        native::emit_ring_completion_tick_body(plan, layout, &mut w.encoding, profile)?;
    }
    else if let Some(context) = &layout.compact { native::emit_tick_body_compact(plan, &mut w.encoding, context)?; }
    else { native::emit_tick_body(plan, &mut w.encoding)?; }
    Ok(None)
}

#[derive(Clone, Copy)]
struct EventSlots {
    list: u32,
    count: u32,
    cursor: u32,
    frame: u32,
}

const MONO_EVENTS: EventSlots = EventSlots { list: 56, count: 64, cursor: 72, frame: 80 };

fn emit_event_query(w: &mut Writer) {
    w.start("aud_query_events", 0);
    w.extent(RCX, 20, "badstate");
    w.cmp_immediate(RDX, 20, false); w.branch(Some(2), "badstate");
    for (index, word) in [1, 20, 12, 4, 4096].into_iter().enumerate() {
        w.store_immediate(RCX, index as u32 * 4, word);
    }
    w.done_leaf();
}

fn emit_event_record_scan(plan: &Plan, slots: EventSlots, w: &mut Writer) {
    // R10 holds the checked list start. Advance its private scan cursor.
    w.store_immediate(RSP, slots.frame, 0);
    w.load(R11, RSP, slots.count, false);
    w.label("validate_events");
    w.load(0, R10, 0, false);
    w.cmp_register(0, R9, false); w.branch(Some(3), "badevents");
    w.cmp_memory(0, RSP, slots.frame, false); w.branch(Some(2), "badevents");
    w.store(0, RSP, slots.frame, false);
    w.load(0, R10, 4, false);
    w.cmp_immediate(0, plan.parameter_initial.len() as u32, false); w.branch(Some(3), "badevents");
    w.imm(0, R10, 12, true, "add");
    w.emit(&[0x41, 0xff, 0xcb], "dec r11d"); w.branch(Some(5), "validate_events");
}

fn emit_apply_events(plan: &Plan, slots: EventSlots, w: &mut Writer) {
    w.label("apply_events");
    w.load(R10, RSP, slots.cursor, false);
    w.cmp_memory(R10, RSP, slots.count, false); w.branch(Some(3), "tick");
    w.move_register(0, R10, false); w.multiply_small(0, 0, 12);
    w.load(R9, RSP, slots.list, true); w.add_register(R9, 0);
    w.load(R11, RSP, slots.frame, false);
    w.load(0, R9, 0, false);
    w.cmp_register(0, R11, false); w.branch(Some(7), "tick");
    w.branch(Some(2), "advance_event");
    // Recheck reloaded indexes before deriving the writable address.
    w.load(0, R9, 4, false);
    w.cmp_immediate(0, plan.parameter_initial.len() as u32, false); w.branch(Some(3), "advance_event");
    w.load(R10, R9, 8, false);
    w.emit(&[0x48, 0xc1, 0xe0, 2], "shl rax, 2"); w.add_register(0, RDX);
    w.store(R10, 0, 0, false);
    w.label("advance_event");
    w.load(0, RSP, slots.cursor, false); w.imm(0, 0, 1, false, "add"); w.store(0, RSP, slots.cursor, false);
    w.branch(None, "apply_events");
    w.label("tick");
}

fn emit_events(plan: &Plan, layout: &Layout, frame: usize, body: Body, w: &mut Writer) -> Result<Option<TableBody>> {
    let completion = body.completion_profile().is_some();
    let public_report = if completion {
        Some(layout.completion_offset(plan).ok_or("public Native event completion tail absent")?)
    } else {
        crate::completion::require_none(plan)?;
        None
    };
    emit_event_query(w);

    w.start("aud_process_events", frame);
    // The fifth and sixth Win64 arguments are beyond the return address and
    // caller shadow space, measured from RSP before our fixed subtraction.
    for (register, slot, wide) in [(RCX, 0, true), (RDX, 8, true), (R8, 16, true), (R9, 24, false)] {
        w.store(register, RSP, slot, wide);
    }
    w.load(R10, RSP, frame as u32 + 40, true); w.store(R10, RSP, 56, true);
    w.load(R10, RSP, frame as u32 + 48, false); w.store(R10, RSP, 64, false);
    w.state(layout);
    w.store(0, RSP, 32, true);
    w.cmp_immediate(R9, 4096, false); w.branch(Some(7), "badframes");
    w.cmp_memory(R9, RCX, 4, false); w.branch(Some(7), "badframes");
    w.load(R10, RSP, 64, false);
    w.cmp_immediate(R10, 4096, false); w.branch(Some(7), "badevents");
    w.cmp_immediate(R10, 0, false); w.branch(Some(4), "events_valid");
    w.cmp_immediate(R9, 0, false); w.branch(Some(4), "badevents");
    w.load(R10, RSP, 56, true);
    w.pointer(R10, "badevents");
    w.load(0, RSP, 64, false);
    w.multiply_small(0, 0, 12); w.add_register(0, R10);
    w.cmp_register(0, R11, true); w.branch(Some(7), "badevents");
    // Event reads must be disjoint from every byte that this call may write.
    // Input is read-only and may overlap the event records.
    w.cmp_register(0, RCX, true); w.branch(Some(6), "events_state_separate");
    w.load(R11, RSP, 32, true);
    w.cmp_register(R10, R11, true); w.branch(Some(3), "events_state_separate");
    w.branch(None, "badevents");
    w.label("events_state_separate");
    w.cmp_register(0, R8, true); w.branch(Some(6), "events_output_separate");
    // Here output < checked event-end <= ADDRESS_LIMIT, so adding the bounded
    // frame extent cannot wrap a u64 even before output placement is checked.
    w.move_register(0, R9, false);
    w.emit(&[0x48, 0xc1, 0xe0, 2], "shl rax, 2"); w.add_register(0, R8);
    w.cmp_register(0, R10, true); w.branch(Some(6), "events_output_separate");
    w.branch(None, "badevents");
    w.label("events_output_separate");
    emit_event_record_scan(plan, MONO_EVENTS, w);
    w.label("events_valid");
    w.cmp_immediate(R9, 0, false); w.branch(Some(4), "success");
    w.buffer(R8, 48);
    if plan.has_input {
        w.buffer(RDX, 40);
        w.cmp_register(RDX, R8, true); w.branch(Some(4), "buffers_valid");
        w.cmp_register(0, R8, true); w.branch(Some(6), "buffers_valid");
        w.load(R10, RSP, 48, true);
        w.cmp_register(R10, RDX, true); w.branch(Some(6), "buffers_valid");
        w.branch(None, "badbuffers");
    }
    w.label("buffers_valid");
    w.import_public_state(plan, layout, completion, EVENT_CONTEXT_OFFSET)?;
    w.load(R8, RSP, 0, true);
    w.lea(RDX, R8, layout.parameter_offset);
    w.lea(RCX, RSP, EVENT_CONTEXT_OFFSET);
    w.scalar_memory(true, 3, R8, 8);
    w.store_immediate(RSP, 72, 0); // cursor bounded by the original event count
    w.store_immediate(RSP, 80, 0); // monotonically increasing frame index
    w.mxcsr(false, layout.saved_mode_offset(plan));
    w.store_immediate(RCX, layout.mode_offset(plan), FP_MODE);
    w.mxcsr(true, layout.mode_offset(plan));
    w.label("frame_loop");
    emit_apply_events(plan, MONO_EVENTS, w);
    w.load(R9, RSP, 8, true); w.load(R10, RSP, 16, true);
    if plan.has_input { w.scalar_memory(true, 2, R9, 0); }
    let table_body = emit_body(plan, layout, body, "aud_process_events", w)?;
    w.scalar_memory(false, 0, R10, 0);
    if plan.has_input { w.imm(0, R9, 4, true, "add"); w.store(R9, RSP, 8, true); }
    w.imm(0, R10, 4, true, "add"); w.store(R10, RSP, 16, true);
    w.load(0, RSP, 80, false); w.imm(0, 0, 1, false, "add"); w.store(0, RSP, 80, false);
    w.cmp_memory(0, RSP, 24, false); w.branch(Some(2), "frame_loop");
    w.mxcsr(true, layout.saved_mode_offset(plan));
    if table_body.is_some() || body.uses_mono_completion_rings() || native::scalar_body_clobbers_r8(plan) {
        w.load(R8, RSP, 0, true);
    }
    for slot in 0..plan.state_initial.len() {
        w.load(0, RCX, slot as u32 * 4, false);
        w.store(0, R8, ((layout.header_words() + slot) * 4) as u32, false);
    }
    if let Some(destination) = public_report {
        let source = layout.report_offset(plan).ok_or("private Native event completion tail absent")?;
        for word in 0..4 {
            w.load(0, RCX, source + word * 4, false);
            w.store(0, R8, destination + word * 4, false);
        }
    }
    w.label("success"); w.status(0); w.branch(None, "return");
    w.label("badstate"); w.status(1); w.branch(None, "return");
    w.label("badframes"); w.status(2); w.branch(None, "return");
    w.label("badevents"); w.status(4); w.branch(None, "return");
    w.label("badbuffers"); w.status(3);
    w.label("return");
    w.functions.last_mut().unwrap().epilog_start = Some(w.encoding.bytes.len() as u32);
    w.imm(0, RSP, frame as u32, true, "add"); w.ret();
    w.finish();
    Ok(table_body)
}

fn u16le(out: &mut Vec<u8>, value: u16) { out.extend_from_slice(&value.to_le_bytes()); }
fn u32le(out: &mut Vec<u8>, value: u32) { out.extend_from_slice(&value.to_le_bytes()); }

fn section_header(out: &mut Vec<u8>, name: &[u8; 8], size: u32, offset: u32, relocations: u32, count: u16, flags: u32) {
    out.extend_from_slice(name); u32le(out, 0); u32le(out, 0); u32le(out, size);
    u32le(out, offset); u32le(out, relocations); u32le(out, 0);
    u16le(out, count); u16le(out, 0); u32le(out, flags);
}

pub(crate) fn unwind(function: &Function) -> Result<Vec<u8>> {
    let frame = function.stack_bytes;
    if frame == 0 || frame >= 4096 || frame % 16 != 8 || ![4, 7].contains(&function.prolog_bytes) {
        return Err("unsupported public native unwind frame/prolog".into());
    }
    let mut bytes = vec![1, function.prolog_bytes, if frame <= 128 { 1 } else { 2 }, 0];
    if frame <= 128 {
        bytes.extend_from_slice(&[function.prolog_bytes, (((frame - 8) / 8) as u8) << 4 | 2, 0, 0]);
    } else {
        bytes.extend_from_slice(&[function.prolog_bytes, 1]);
        u16le(&mut bytes, (frame / 8) as u16);
    }
    Ok(bytes)
}

/// Write the original three-section COFF object and framed process tables.
/// Every .pdata word has an IMAGE_REL_AMD64_ADDR32NB relocation to its matching
/// original function symbol, end label, or static unwind-data label.
pub fn coff(code: &[u8], functions: &[Function]) -> Result<Vec<u8>> {
    coff_mode(code, functions, false, None)
}

pub(crate) fn coff_planar_tables(plan: &Plan, code: &[u8], functions: &[Function], body: &TableBody) -> Result<Vec<u8>> {
    coff_mode(code, functions, false, Some((plan, std::slice::from_ref(body))))
}

fn coff_mode(code: &[u8], functions: &[Function], completion: bool, tables: Option<(&Plan, &[TableBody])>) -> Result<Vec<u8>> {
    let stereo = functions.get(5).is_some_and(|function| function.name == "aud_process_channels");
    let internal_planar = functions.first().is_some_and(|function| function.name == crate::module::PLANAR_EXPORTS[0]);
    let expected: &[&str] = if internal_planar {
        if completion { return Err("invalid internal Native planar COFF profile".into()); }
        &crate::module::PLANAR_EXPORTS
    } else if stereo && completion && functions.len() == 10 {
        &PLANAR_COMPLETION_EVENT_EXPORTS
    } else if stereo && completion {
        &PLANAR_COMPLETION_EXPORTS
    } else if stereo && functions.len() == 8 {
        &crate::public::CHANNEL_EVENT_EXPORTS
    } else if stereo {
        &crate::public::CHANNEL_EXPORTS
    } else if completion && functions.len() == 10 {
        &COMPLETION_EVENT_EXPORTS
    } else if completion {
        &COMPLETION_EXPORTS
    } else {
        &["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process",
          "aud_query_events", "aud_process_events"]
    };
    let valid_count = if internal_planar { functions.len() == 2 }
        else if completion { [8, 10].contains(&functions.len()) }
        else { [6, 8].contains(&functions.len()) };
    if !valid_count || code.is_empty() || code.len() > u32::MAX as usize {
        return Err("invalid public native COFF extent/functions".into());
    }
    let is_process = |name| matches!(name, "aud_process" | "aud_process_events" | "aud_process_channels" | "aud_process_channels_events" | "mq_process_channels_v1");
    let mut previous = 0;
    for (function, name) in functions.iter().zip(expected.iter().copied()) {
        let query_alignment = internal_planar && name == crate::module::PLANAR_EXPORTS[1]
            && (previous as usize).checked_add(15).map(|end| end & !15) == Some(function.start as usize)
            && code.get(previous as usize..function.start as usize).is_some_and(|bytes| bytes.iter().all(|&byte| byte == 0x90));
        if function.name != name || (function.start != previous && !query_alignment) || function.end <= function.start
            || function.end as usize > code.len() || (!is_process(function.name)
                && (function.stack_bytes != 0 || function.prolog_bytes != 0 || function.epilog_start.is_some())) {
            return Err("invalid public native COFF function ranges".into());
        }
        previous = function.end;
    }
    if previous as usize != code.len() { return Err("unowned public native text bytes".into()); }
    let processes: Vec<_> = functions.iter().enumerate()
        .filter(|(_, function)| is_process(function.name)).collect();
    let mut xdata = Vec::new();
    for (_, process) in &processes {
        xdata.extend_from_slice(&unwind(process)?);
        let adjust = |subtract: bool| {
            let operation = if subtract { 0xec } else { 0xc4 };
            if process.stack_bytes <= 127 { vec![0x48, 0x83, operation, process.stack_bytes as u8] }
            else {
                let mut bytes = vec![0x48, 0x81, operation];
                bytes.extend_from_slice(&(process.stack_bytes as u32).to_le_bytes()); bytes
            }
        };
        let prolog = adjust(true);
        let mut epilog = adjust(false); epilog.push(0xc3);
        let epilog_start = process.epilog_start.ok_or("missing public native framed epilog")? as usize;
        if process.prolog_bytes as usize != prolog.len()
            || code.get(process.start as usize..process.start as usize + prolog.len()) != Some(prolog.as_slice())
            || epilog_start < process.start as usize + prolog.len()
            || epilog_start.checked_add(epilog.len()) != Some(process.end as usize)
            || code.get(epilog_start..process.end as usize) != Some(epilog.as_slice()) {
            return Err("public native unwind metadata differs from its prolog/epilog instructions".into());
        }
    }
    let pdata_bytes = processes.len() as u32 * 12;
    let relocation_bytes = processes.len() as u32 * 30;
    let align4 = |n: u32| n.checked_add(3).map(|v| v & !3).ok_or("public COFF alignment overflow");
    let section_count = if tables.is_some() { 4 } else { 3 };
    let text_offset = 20 + 40 * u32::from(section_count);
    let pdata_offset = align4(text_offset.checked_add(code.len() as u32).ok_or("public COFF offset overflow")?)?;
    let xdata_offset = pdata_offset.checked_add(pdata_bytes).ok_or("public COFF offset overflow")?;
    let relocation_offset = xdata_offset.checked_add(xdata.len() as u32).ok_or("public COFF offset overflow")?;
    let data_offset = align4(relocation_offset.checked_add(relocation_bytes).ok_or("public COFF offset overflow")?)?;
    let mut strings = vec![0u8; 4];
    let mut symbols = Vec::new();
    for function in functions {
        symbols.push((function.name.to_owned(), function.start, 1u16, 0x20u16, 2u8));
    }
    for (ordinal, (_, process)) in processes.iter().enumerate() {
        symbols.push((format!("{}$end", process.name), process.end, 1, 0, 3));
        symbols.push((format!(".xdata${}", process.name), ordinal as u32 * 8, 3, 0, 3));
    }
    let mut data = Vec::new();
    let mut text_relocations = Vec::new();
    let mut text_relocation_count = 0;
    if let Some((plan, bodies)) = tables {
        if bodies.len() != processes.len() { return Err("missing public Native table body".into()); }
        for ((_, process), body) in processes.iter().zip(bodies) {
            let body_extent = body.start < body.end || (internal_planar && body.start == body.end);
            if !(process.start < body.start && body_extent && body.end < process.end) {
                return Err("invalid public Native table body bounds".into());
            }
            let (begin, finish) = table_markers(process.name);
            symbols.push((begin.into(), body.start, 1, 0, 3));
            symbols.push((finish.into(), body.end, 1, 0, 3));
        }
        let table_symbol_base = symbols.len() as u32;
        for (resource, words) in plan.tables.iter().enumerate() {
            symbols.push((format!("mq_table_{resource}"), data.len() as u32, 4, 0, 2));
            for word in words { u32le(&mut data, *word); }
        }
        for body in bodies {
            let mut previous = body.start;
            for site in &body.relocations {
                let start = site.offset.checked_sub(3).ok_or("public table displacement precedes instruction")?;
                let end = site.offset.checked_add(4).ok_or("public table displacement overflow")?;
                if start < previous || end > body.end || site.resource as usize >= plan.tables.len()
                    || code.get(start as usize..end as usize) != Some(&[0x4c, 0x8d, 0x05, 0, 0, 0, 0]) {
                    return Err("invalid public COFF table displacement".into());
                }
                u32le(&mut text_relocations, site.offset);
                u32le(&mut text_relocations, table_symbol_base + site.resource);
                u16le(&mut text_relocations, 0x0004);
                previous = end;
            }
        }
        text_relocation_count = u16::try_from(text_relocations.len() / 10).map_err(|_| "public COFF table relocation count overflow")?;
    }
    let text_relocation_offset = data_offset.checked_add(data.len() as u32).ok_or("public COFF data extent overflow")?;
    let symbol_offset = align4(text_relocation_offset.checked_add(text_relocations.len() as u32).ok_or("public COFF relocation extent overflow")?)?;
    let mut symbol_bytes = Vec::new();
    for (name, value, section, kind, storage) in &symbols {
        u32le(&mut symbol_bytes, 0);
        u32le(&mut symbol_bytes, u32::try_from(strings.len()).map_err(|_| "public COFF string offset overflow")?);
        strings.extend_from_slice(name.as_bytes()); strings.push(0);
        u32le(&mut symbol_bytes, *value); u16le(&mut symbol_bytes, *section); u16le(&mut symbol_bytes, *kind);
        symbol_bytes.extend_from_slice(&[*storage, 0]);
    }
    let string_size = u32::try_from(strings.len()).map_err(|_| "public COFF string size overflow")?;
    strings[..4].copy_from_slice(&string_size.to_le_bytes());
    symbol_offset.checked_add(symbol_bytes.len() as u32).and_then(|n| n.checked_add(string_size))
        .ok_or("public COFF total size overflow")?;
    let mut out = Vec::new();
    u16le(&mut out, 0x8664); u16le(&mut out, section_count); u32le(&mut out, 0);
    u32le(&mut out, symbol_offset); u32le(&mut out, symbols.len() as u32); u16le(&mut out, 0); u16le(&mut out, 0);
    for (name, size, offset, relocations, count, characteristics) in [
        (b".text\0\0\0", code.len() as u32, text_offset, if text_relocations.is_empty() { 0 } else { text_relocation_offset }, text_relocation_count, 0x6050_0020u32),
        (b".pdata\0\0", pdata_bytes, pdata_offset, relocation_offset, processes.len() as u16 * 3, 0x4030_0040),
        (b".xdata\0\0", xdata.len() as u32, xdata_offset, 0, 0, 0x4030_0040),
    ] {
        section_header(&mut out, name, size, offset, relocations, count, characteristics);
    }
    if tables.is_some() {
        section_header(&mut out, b".rdata\0\0", data.len() as u32, data_offset, 0, 0, 0x4030_0040);
    }
    out.extend_from_slice(code); out.resize(pdata_offset as usize, 0);
    out.resize(xdata_offset as usize, 0); out.extend_from_slice(&xdata);
    for (ordinal, (index, _)) in processes.iter().enumerate() {
        let at = ordinal as u32 * 12;
        let static_start = functions.len() as u32 + ordinal as u32 * 2;
        for (offset, symbol) in [(at, *index as u32), (at + 4, static_start), (at + 8, static_start + 1)] {
            u32le(&mut out, offset); u32le(&mut out, symbol); u16le(&mut out, 0x0003);
        }
    }
    out.resize(data_offset as usize, 0);
    out.extend_from_slice(&data);
    out.extend_from_slice(&text_relocations);
    out.resize(symbol_offset as usize, 0); out.extend_from_slice(&symbol_bytes); out.extend_from_slice(&strings);
    Ok(out)
}

#[cfg(test)]
#[path = "../tests/support/c055_native.rs"]
mod completion_native_tests;

#[cfg(test)]
#[path = "../tests/support/c057_native_events.rs"]
mod completion_native_event_tests;

#[cfg(test)]
#[path = "../tests/support/c060_native_arithmetic_events.rs"]
mod completion_native_arithmetic_event_tests;

#[cfg(test)]
#[path = "../tests/support/c064_incoming_events.rs"]
mod completion_incoming_event_tests;

#[cfg(test)]
#[path = "../tests/support/c068_computed_events.rs"]
mod completion_computed_event_tests;
