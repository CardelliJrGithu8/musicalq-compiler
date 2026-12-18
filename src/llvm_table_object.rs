//! One finite C154 LLVM O0 object/address profile. No linking or native loads.
use crate::{plan::{Instruction, IntegerArithmetic, ScalarType}, public::{self, Layout, Storage}, public_object::Object, Result, LANGUAGE_REVISION};
use musicalqlang::ir::{Op, Program, Rate, Type, Value};

// C486 matches each candidate tuple to its admitted a3fe artifact.
const SUPPORTED_FRONTENDS: [&str; 2] = [
    "a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8",
    "92a9a07c04f36af034839e90415157a72ad70714",
];
const WORDS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];
const TEXT: &[u8; 1759] = include_bytes!("profiles/c154_llvm_table_o0_text.bin");
const BEGIN: usize = 0x660;
const END: usize = 0x6be;
const FIELD: usize = 0x698;

// Complete recorded COFF/header layout, checked only after semantic refusals.
const PREFIX: [&[u8]; 9] = [
    b"\x64\x86\x08\x00\x00\x00\x00\x00\x7a\x09\x00\x00\x1b\x00\x00\x00\x00\x00\x00\x00\x2e\x74\x65\x78\x74\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xdf\x06\x00\x00",
    b"\x54\x01\x00\x00\x33\x08\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x20\x00\x50\x60\x2e\x64\x61\x74\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00",
    b"\x3d\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x40\x00\x30\xc0\x2e\x62\x73\x73\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00",
    b"\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x00\x30\xc0\x2e\x78\x64\x61\x74\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x30\x00\x00\x00",
    b"\x3d\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x40\x00\x30\x40\x2e\x72\x64\x61\x74\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x04\x00\x00\x00",
    b"\x6d\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x40\x00\x30\x40\x2f\x31\x30\x30\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x0c\x00\x00\x00",
    b"\x71\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x40\x00\x30\x40\x2e\x70\x64\x61\x74\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x48\x00\x00\x00",
    b"\x7d\x08\x00\x00\xc5\x08\x00\x00\x00\x00\x00\x00\x12\x00\x00\x00\x40\x00\x30\x40\x2f\x35\x30\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00",
    b"\x79\x09\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x08\x10\x00",
];
const XDATA: &[u8] = b"\x01\x01\x01\x00\x01\x02\x00\x00\x01\x04\x01\x00\x04\x22\x00\x00\x01\x01\x01\x00\x01\x02\x00\x00\x01\x01\x01\x00\x01\x02\x00\x00\x01\x04\x01\x00\x04\x12\x00\x00\x01\x08\x02\x00\x08\xf2\x01\x30";
const FUNCTIONS: [(&str, usize, usize, usize, usize); 6] = [
    ("aud_query", 0, 0xb5, 0, 8), ("aud_prepare", 0xc0, 0x191, 8, 24),
    ("aud_reset", 0x1a0, 0x25c, 16, 8), ("aud_release", 0x260, 0x31b, 24, 8),
    ("aud_set_param", 0x320, 0x410, 32, 16), ("aud_process", 0x410, 0x6df, 40, 136),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FunctionFacts {
    pub(crate) name: String, pub(crate) index: usize, pub(crate) section: usize,
    pub(crate) offset: usize, pub(crate) end: usize, pub(crate) unwind_offset: usize, pub(crate) stack_bytes: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionFacts {
    pub(crate) index: usize, pub(crate) name: String, pub(crate) raw: usize, pub(crate) size: usize, pub(crate) flags: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectFacts {
    pub(crate) text_section: usize, pub(crate) text_raw: usize, pub(crate) text_size: usize,
    pub(crate) table_section: usize, pub(crate) table_raw: usize, pub(crate) table_size: usize,
    pub(crate) table_symbol: usize, pub(crate) relocation_offset: usize, pub(crate) upper_bound: u32,
    pub(crate) load_width: usize, pub(crate) element_scale: usize,
    pub(crate) functions: Vec<FunctionFacts>, pub(crate) sections: Vec<SectionFacts>,
    pub(crate) xdata_section: usize, pub(crate) pdata_section: usize,
}

fn bad(detail: impl std::fmt::Display) -> String { format!("LLVM table object rejected: {detail}") }
fn need(condition: bool, detail: &str) -> Result<()> { if condition { Ok(()) } else { Err(bad(detail)) } }
fn word(bytes: &[u8], at: usize) -> Result<u32> {
    let end = at.checked_add(4).ok_or_else(|| bad("word extent"))?;
    Ok(u32::from_le_bytes(bytes.get(at..end).ok_or_else(|| bad("word extent"))?.try_into().unwrap()))
}

pub(crate) fn semantic_profile(program: &Program) -> Result<Layout> {
    semantic_read_profile(program, ReadProfile::Clamp)
}

#[derive(Clone, Copy)]
pub(crate) enum ReadProfile { Clamp, Wrap, Lerp, Cycle, Lanes, EventCycle }

pub(crate) fn semantic_read_profile(program: &Program, profile: ReadProfile) -> Result<Layout> {
    need(SUPPORTED_FRONTENDS.contains(&LANGUAGE_REVISION), "unsupported frontend profile")?;
    let (name, state, fingerprint, inputs): (&str, &str, u32, &[&str]) = match profile {
        ReadProfile::Clamp => ("D6Clamp", "D6Clamp.n", 0x53c805, &[]),
        ReadProfile::Wrap => ("D6Wrap", "D6Wrap.n", 0x5e5c3c, &[]),
        ReadProfile::Lerp => ("D6Lerp", "D6Lerp.n", 0x5cc2c6, &["fraction"]),
        ReadProfile::Cycle => return semantic_cycle_profile(program, false),
        ReadProfile::Lanes => return semantic_lanes_profile(program),
        ReadProfile::EventCycle => return semantic_cycle_profile(program, true),
    };
    let first = inputs.len();
    let result = first + 1;
    let constant = first + 2;
    let increment = first + 3;
    program.verify().map_err(|error| bad(format!("source profile: {error}")))?;
    need(program.name == name && program.inputs.as_slice() == inputs && program.params.is_empty()
        && program.nodes.len() == first + 4 && program.states.len() == 1 && program.writes.len() == 1
        && program.outputs.len() == 1 && program.tables.len() == 1 && program.param_info.is_empty()
        && program.delays.is_empty() && program.delay_writes.is_empty() && program.voices.is_empty()
        && program.completion.is_none(), "unsupported source profile")?;
    need(program.states[0].name == state && program.states[0].owner == name
        && matches!(program.states[0].initial, Value::I32(-1)) && program.outputs[0].name == "y"
        && program.outputs[0].node == result && program.writes[0].slot == 0 && program.writes[0].value == increment
        && program.writes[0].owner == name && program.tables[0].id == 0
        && program.tables[0].name == "steps" && program.tables[0].elements.as_slice() == WORDS,
        "source state/output/resource profile")?;
    let nodes = &program.nodes;
    let read = matches!((&nodes[result].op, profile),
        (Op::TableRead { resource: 0, index: 0 }, ReadProfile::Clamp)
        | (Op::TableReadWrap { resource: 0, index: 0 }, ReadProfile::Wrap)
        | (Op::TableLerpWrap { resource: 0, index: 1, fraction: 0 }, ReadProfile::Lerp));
    need(matches!(nodes[first].op, Op::State(0)) && read
        && matches!(nodes[constant].op, Op::Constant(Value::I32(1)))
        && matches!(&nodes[increment].op, Op::Binary(op, a, b) if op == "+" && *a == first && *b == constant),
        "source operation profile")?;
    if first == 1 {
        let input = &nodes[0];
        need(matches!(input.op, Op::Input(0)) && input.ty == Type::F32 && input.rate == Rate::Sample
            && input.owner.is_none(), "source interpolation fraction profile")?;
    }
    for (node, (ty, rate, owner)) in nodes[first..].iter().zip([
        (Type::I32, Rate::Sample, Some(name)), (Type::F32, Rate::Sample, None),
        (Type::I32, Rate::Constant, None), (Type::I32, Rate::Sample, None),
    ]) {
        need(node.ty == ty && node.rate == rate && node.owner.as_deref() == owner, "source type/rate/owner profile")?;
    }
    let plan = public::lower_with_storage(program, Storage::Ssa)?;
    plan.verify()?;
    need(plan.name == name && plan.has_input == (first == 1) && plan.channels.is_none() && plan.completion.is_none()
        && plan.delays.is_empty() && plan.state_initial == [u32::MAX] && plan.state_types == [ScalarType::I32]
        && plan.parameter_initial.is_empty() && plan.tables == [WORDS.to_vec()] && plan.writes == [(0, increment)]
        && plan.output == result && plan.values.len() == first + 4, "lowered profile")?;
    let read = matches!((&plan.values[result].instruction, profile),
        (Instruction::TableRead { resource: 0, index: 0 }, ReadProfile::Clamp)
        | (Instruction::TableReadWrap { resource: 0, index: 0 }, ReadProfile::Wrap)
        | (Instruction::TableLerpWrap { resource: 0, index: 1, fraction: 0 }, ReadProfile::Lerp));
    need(matches!(plan.values[first].instruction, Instruction::State(0)) && read
        && matches!(plan.values[constant].instruction, Instruction::IntConstant(1))
        && matches!(plan.values[increment].instruction, Instruction::IntBinary(IntegerArithmetic::Add, a, b) if a == first && b == constant)
        && (first == 0 || matches!(plan.values[0].instruction, Instruction::Input)), "lowered operation profile")?;
    let layout = Layout::new_ssa(program, &plan)?;
    need(layout.storage == Storage::Ssa && layout.state_bytes == 20 && layout.fingerprint == fingerprint
        && layout.parameter_offset == 20 && layout.frame_bytes == 88 && layout.compact.is_none()
        && layout.completion_binding.is_none(), "public layout profile")?;
    Ok(layout)
}

fn semantic_cycle_profile(program: &Program, events: bool) -> Result<Layout> {
    program.verify().map_err(|error| bad(format!("source profile: {error}")))?;
    let name = if events { "D6EventCycle" } else { "D6Cycle" };
    let rate = if events { Rate::Parameter } else { Rate::Sample };
    let phase_source = if events {
        program.inputs.is_empty() && program.params.len() == 1
            && program.params[0].name == "D6EventCycle.phase" && program.params[0].owner == name
            && matches!(program.params[0].initial, Value::F32(v) if v.to_bits() == 0)
    } else {
        program.inputs.as_slice() == ["phase"] && program.params.is_empty()
    };
    need(program.name == name && phase_source
        && program.param_info.is_empty() && program.states.is_empty()
        && program.writes.is_empty() && program.delays.is_empty() && program.delay_writes.is_empty()
        && program.voices.is_empty() && program.completion.is_none() && program.nodes.len() == 2
        && program.outputs.len() == 1 && program.tables.len() == 1, "unsupported cycle source profile")?;
    need(program.outputs[0].name == "y" && program.outputs[0].node == 1 && program.tables[0].id == 0
        && program.tables[0].name == "steps" && program.tables[0].elements.as_slice() == WORDS
        && matches!((&program.nodes[0].op, events), (Op::Input(0), false) | (Op::Parameter(0), true))
        && matches!(program.nodes[1].op, Op::TableCycle { resource: 0, phase: 0 })
        && program.nodes[0].owner.as_deref() == events.then_some(name) && program.nodes[1].owner.is_none()
        && program.nodes.iter().all(|node| node.ty == Type::F32 && node.rate == rate),
        "cycle source nodes/resource")?;
    let plan = public::lower_with_storage(program, Storage::Ssa)?;
    plan.verify()?;
    let initial: &[u32] = if events { &[0] } else { &[] };
    need(plan.name == name && plan.has_input != events && plan.channels.is_none() && plan.completion.is_none()
        && plan.delays.is_empty() && plan.parameter_initial.as_slice() == initial && plan.state_initial.is_empty()
        && plan.writes.is_empty() && plan.tables == [WORDS.to_vec()] && plan.output == 1 && plan.values.len() == 2
        && matches!((&plan.values[0].instruction, events), (Instruction::Input, false) | (Instruction::Parameter(0), true))
        && matches!(plan.values[1].instruction, Instruction::TableCycle { resource: 0, phase: 0 }),
        "cycle lowered profile")?;
    let layout = Layout::new_ssa(program, &plan)?;
    let (state_bytes, fingerprint) = if events { (20, 0x5a2ea1) } else { (16, 0x42be22) };
    need(layout.storage == Storage::Ssa && layout.state_bytes == state_bytes && layout.fingerprint == fingerprint
        && layout.parameter_offset == 16 && layout.frame_bytes == 88 && layout.compact.is_none()
        && layout.completion_binding.is_none(), "cycle public layout")?;
    Ok(layout)
}

fn semantic_lanes_profile(program: &Program) -> Result<Layout> {
    program.verify().map_err(|error| bad(format!("source profile: {error}")))?;
    need(program.name == "D6LaneWrap" && program.inputs.is_empty()
        && program.params.is_empty() && program.param_info.is_empty()
        && program.completion.is_none() && program.delays.is_empty() && program.delay_writes.is_empty()
        && program.states.len() == 4 && program.voices.len() == 1 && program.tables.len() == 1
        && program.dump().lines().eq(include_str!("profiles/c179_lane_program.txt").lines()),
        "lane source/voice profile")?;
    let plan = public::lower_with_storage(program, Storage::Ssa)?;
    plan.verify()?;
    need(plan.completion.is_none() && plan.channels.is_none() && plan.tables == [WORDS.to_vec()]
        && plan.state_initial == [u32::MAX; 4]
        && plan.dump().lines().eq(include_str!("profiles/c179_lane_plan.txt").lines()),
        "lane lowered profile")?;
    let layout = Layout::new_ssa(program, &plan)?;
    need(layout.storage == Storage::Ssa && layout.state_bytes == 32 && layout.fingerprint == 0x88c263
        && layout.parameter_offset == 32 && layout.frame_bytes == 104 && layout.compact.is_none()
        && layout.completion_binding.is_none(), "lane public layout")?;
    Ok(layout)
}

struct Kernel<'a> { text: &'a [u8], at: usize }
impl Kernel<'_> {
    fn take(&mut self, expected: &[u8], detail: &str) -> Result<()> {
        let end = self.at.checked_add(expected.len()).ok_or_else(|| bad("kernel extent"))?;
        need(self.text.get(self.at..end) == Some(expected), detail)?;
        self.at = end; Ok(())
    }
    fn byte(&mut self) -> Result<u8> {
        let byte = *self.text.get(self.at).ok_or_else(|| bad("kernel extent"))?;
        self.at += 1; Ok(byte)
    }
}

fn kernel(text: &[u8], upper: u32) -> Result<()> {
    let mut code = Kernel { text, at: BEGIN };
    code.take(&[0x48,0x8b,0x44,0x24,0x18], "kernel frame-index provenance")?;
    code.take(&[0x48,0x8b,0x0c,0x24], "kernel frame-count provenance")?;
    code.take(&[0x48,0x8b,0x54,0x24,0x08], "kernel output provenance")?;
    code.take(&[0x44,0x8b,0x44,0x24,0x70], "kernel original-state spill")?;
    code.take(&[0x45,0x31,0xd2,0x41,0x83,0xf8,0x00,0x45,0x89,0xc1], "kernel signed lower comparison")?;
    code.take(&[0x45,0x0f,0x4c,0xca], "kernel signed CMOVL")?;
    code.take(&[0x41,0xba], "kernel upper-bound register")?;
    need(word(text, code.at)? == upper, "kernel upper bound")?; code.at += 4;
    code.take(&[0x41,0x83,0xf9], "kernel upper comparison")?;
    need(u32::from(code.byte()?) == upper, "kernel upper comparison bound")?;
    code.take(&[0x45,0x0f,0x4f,0xca], "kernel signed CMOVG")?;
    code.take(&[0x45,0x89,0xc9,0x45,0x89,0xca], "kernel 32-bit zero extension")?;
    code.take(&[0x4c,0x8d,0x0d], "kernel RIP-relative resource base")?;
    need(code.at == FIELD && word(text, code.at)? == 0, "kernel relocation addend")?; code.at += 4;
    need(code.byte()? == 0xf3, "kernel four-byte read width")?;
    code.take(&[0x43,0x0f], "kernel resource read prefix")?;
    need(code.byte()? == 0x10, "kernel resource operation must be a read")?;
    need(code.byte()? == 0x04, "kernel scalar load register/address form")?;
    let sib = code.byte()?;
    need((1usize << (sib >> 6)) == 4, "kernel element scale")?;
    need(sib & 0x3f == 0x11, "kernel R9 base and R10 index")?;
    need((upper as usize).checked_mul(4).and_then(|offset| offset.checked_add(4)) == Some(12), "kernel resource extent")?;
    code.take(&[0x41,0x83,0xc0,0x01,0x44,0x89,0x44,0x24,0x70], "kernel original-state increment/write")?;
    code.take(&[0xf3,0x0f,0x11,0x04,0x82], "kernel scalar output store")?;
    code.take(&[0x48,0x83,0xc0,0x01,0x48,0x39,0xc8,0x48,0x89,0x44,0x24,0x18,0x72], "kernel counted loop")?;
    let displacement = code.byte()? as i8;
    need(code.at == END && code.at as isize + isize::from(displacement) == BEGIN as isize, "kernel loop target")
}

pub(crate) fn audit(program: &Program, object: &[u8]) -> Result<ObjectFacts> {
    need(object.len() == 3026, "object extent profile")?;
    let layout = semantic_profile(program)?;
    let parsed = Object::read(object)?;
    let sections = parsed.sections();
    need(sections.len() == 8, "section profile")?;
    let resource = &sections[5];
    need(resource.name == ".rdata$MQ0000" && resource.size == 12, "resource extent/profile")?;
    need(resource.flags == 0x4030_0040, "resource readonly/nonexecutable permissions")?;
    let table = parsed.raw_section(5)?;
    need(table.len() == 12 && (0..3).all(|i| word(table, i * 4).ok() == Some(WORDS[i])), "resource words")?;
    let symbols = parsed.symbols();
    need(symbols.len() == 27, "symbol profile population")?;
    let table_symbol = symbols[23].as_ref().ok_or_else(|| bad("resource symbol is auxiliary"))?;
    need(table_symbol.name == "aud_table_0" && table_symbol.storage == 3 && table_symbol.section == 6
        && table_symbol.value == 0, "resource symbol identity/offset")?;
    need(symbols.iter().flatten().filter(|symbol| symbol.name.starts_with("aud_table_")).count() == 1, "resource symbol uniqueness")?;
    let text = parsed.raw_section(0)?;
    need(sections[0].name == ".text" && text.len() == TEXT.len() && sections[0].flags == 0x6050_0020, "text profile")?;
    let relocations = &sections[0].relocations;
    need(relocations.len() == 1 && relocations[0].offset == FIELD && relocations[0].kind == 4
        && relocations[0].symbol == 23, "table relocation field/type/target")?;
    kernel(text, (WORDS.len() - 1) as u32)?;

    let expected_sections = [
        (".text",0x154,1759,0x6050_0020,1), (".data",0x83d,0,0xc030_0040,0),
        (".bss",0,0,0xc030_0080,0), (".xdata",0x83d,48,0x4030_0040,0),
        (".rdata",0x86d,4,0x4030_0040,0), (".rdata$MQ0000",0x871,12,0x4030_0040,0),
        (".pdata",0x87d,72,0x4030_0040,18), (".llvm_addrsig",0x979,1,0x0010_0800,0),
    ];
    for (i, (section, &(name, raw, size, flags, relocations))) in sections.iter().zip(&expected_sections).enumerate() {
        need(section.name == name && section.raw == raw && section.size == size && section.flags == flags
            && section.relocations.len() == relocations, "section profile identity/extent/flags")?;
        for previous in &sections[..i] {
            if section.size != 0 && previous.size != 0 {
                let end = section.raw.checked_add(section.size).ok_or_else(|| bad("section profile extent"))?;
                let previous_end = previous.raw.checked_add(previous.size).ok_or_else(|| bad("section profile extent"))?;
                need(end <= previous.raw || previous_end <= section.raw, "overlapping section profile")?;
            }
        }
    }
    let mut functions = Vec::new();
    for (i, &(name, offset, end, unwind_offset, stack_bytes)) in FUNCTIONS.iter().enumerate() {
        let index = 17 + i;
        let symbol = symbols[index].as_ref().ok_or_else(|| bad("function symbol is auxiliary"))?;
        need(symbol.name == name && symbol.storage == 2 && symbol.section == 1 && symbol.value == offset, "function symbol profile")?;
        functions.push(FunctionFacts { name: name.into(), index, section: 0, offset, end, unwind_offset, stack_bytes });
    }
    for (i, name) in [".text", ".data", ".bss", ".xdata", ".rdata", ".rdata$MQ0000", ".pdata", ".llvm_addrsig"].iter().enumerate() {
        let symbol = symbols[i * 2].as_ref().ok_or_else(|| bad("section symbol profile"))?;
        need(symbol.name == *name && symbol.section == i as i16 + 1 && symbol.value == 0 && symbol.storage == 3
            && symbols[i * 2 + 1].is_none(), "section symbol profile")?;
    }
    for (index, name, section, storage) in [(16, "@feat.00", -1, 3), (24, "_fltused", 5, 2), (25, ".file", -2, 103)] {
        let symbol = symbols[index].as_ref().ok_or_else(|| bad("symbol profile"))?;
        need(symbol.name == name && symbol.section == section && symbol.storage == storage && symbol.value == 0, "symbol profile")?;
    }
    need(symbols[26].is_none() && symbols.iter().flatten().all(|symbol| symbol.section != 0), "undefined/unowned symbol profile")?;
    need(parsed.raw_section(4)? == [0; 4] && parsed.raw_section(7)? == [23], "support-data profile")?;
    let pdata = parsed.raw_section(6)?;
    for (i, &(_, begin, end, unwind, _)) in FUNCTIONS.iter().enumerate() {
        need(word(pdata, i * 12)? as usize == begin && word(pdata, i * 12 + 4)? as usize == end
            && word(pdata, i * 12 + 8)? as usize == unwind, "unwind range profile")?;
    }
    for (i, relocation) in sections[6].relocations.iter().enumerate() {
        need(relocation.offset == i * 4 && relocation.kind == 3 && relocation.symbol == if i % 3 == 2 { 6 } else { 0 }, "unwind relocation profile")?;
    }
    need(parsed.raw_section(3)? == XDATA, "unwind opcode profile")?;
    let report = crate::public_object::inspect(object, "", layout.frame_bytes).json();
    need(report.contains("\"status\":\"complete\"") && report.contains("\"diagnostic_error\":null")
        && report.contains("\"machine_instructions_verified\":false"), "existing unwind diagnostics profile")?;

    for (i, bytes) in PREFIX.iter().enumerate() {
        need(object.get(i * 40..i * 40 + bytes.len()) == Some(*bytes), "COFF metadata profile")?;
    }
    for (offset, (actual, expected)) in text.iter().zip(TEXT).enumerate() {
        if !(BEGIN..END).contains(&offset) { need(actual == expected, "fixed text profile")?; }
    }
    Ok(ObjectFacts { text_section: 0, text_raw: sections[0].raw, text_size: text.len(),
        table_section: 5, table_raw: resource.raw, table_size: resource.size, table_symbol: 23,
        relocation_offset: FIELD, upper_bound: 2, load_width: 4, element_scale: 4, functions,
        sections: sections.iter().enumerate().map(|(index, section)| SectionFacts { index, name: section.name.clone(), raw: section.raw, size: section.size, flags: section.flags }).collect(),
        xdata_section: 3, pdata_section: 6 })
}
