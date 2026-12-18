//! Finite public mono SSA LLVM 22.1.8 O3 table-address profiles.
use super::{anchor_rva, contribution_rva, read_map_for, word};
use crate::{
    llvm_table_object::{semantic_read_profile, ReadProfile},
    public_image::Image,
    public_object::Object,
    Result,
};
use musicalqlang::ir::Program;

#[path = "llvm_table_o3_lerp.rs"]
mod lerp;
pub use lerp::{audit_lerp_linked_o3, audit_lerp_object_o3, LerpO3LinkedFacts, LerpO3ObjectFacts};
#[path = "llvm_table_o3_cycle.rs"]
mod cycle;
pub use cycle::{
    audit_cycle_linked_o3, audit_cycle_object_o3, CycleO3LinkedFacts, CycleO3ObjectFacts,
};
#[path = "llvm_table_o3_lanes.rs"]
mod lanes;
pub use lanes::{
    audit_lanes_linked_o3, audit_lanes_object_o3, LanesO3LinkedFacts, LanesO3ObjectFacts,
};
#[path = "llvm_table_o3_events.rs"]
mod events;
pub use events::{
    audit_event_cycle_linked_o3, audit_event_cycle_object_o3, EventCycleO3LinkedFacts,
    EventCycleO3ObjectFacts,
};

const TABLE_SECTION: usize = 8;
const TABLE_RVA: usize = 0x2040;
const TABLE_BYTES: &[u8; 12] = b"\0\0\0\x80\0\0\0\x3f\0\0\0\xc0";
const FUNCTIONS: [(&str, usize); 6] = [
    ("aud_query", 0),
    ("aud_prepare", 0x60),
    ("aud_reset", 0xe0),
    ("aud_release", 0x150),
    ("aud_set_param", 0x1c0),
    ("aud_process", 0x240),
];
const QUERY_CONSTANTS: [&str; 3] = [
    "__xmm@00000004000000140000003000000001",
    "__xmm@00001000000000010000000000000000",
    "__xmm@0002ee0000001f400000000000000000",
];
type Fixup = (usize, usize, usize, usize, &'static str);
const LOAD_OFFSETS: [usize; 3] = [0x394, 0x3b8, 0x3f3];
const WRAPPED_LOAD: usize = 0x392;

struct Profile {
    coff: &'static [u8],
    code_size: usize,
    table_fields: &'static [usize],
    read: ReadProfile,
}

struct Shape {
    function_offsets: [usize; 6],
    event_offsets: Option<[usize; 2]>,
    table_section: usize,
    xdata_section: usize,
    table_symbol: usize,
    table_offset: usize,
    image_name: &'static str,
    object_name: &'static str,
    export_size: u32,
}

impl Shape {
    fn table_rva(&self) -> usize {
        0x2000 + self.table_offset
    }
    fn xdata_offset(&self) -> usize {
        (self.table_rva() - 0x2000 + TABLE_BYTES.len() + self.export_size as usize)
            .next_multiple_of(4)
    }
}

const CLAMPED: Profile = Profile {
    coff: include_bytes!("profiles/c175_llvm_table_o3_coff.bin"),
    code_size: 0x419,
    table_fields: &[0x374, 0x3ef],
    read: ReadProfile::Clamp,
};
const WRAPPED: Profile = Profile {
    coff: include_bytes!("profiles/c176_llvm_table_wrap_o3_coff.bin"),
    code_size: 0x3c1,
    table_fields: &[0x358],
    read: ReadProfile::Wrap,
};

impl Profile {
    fn shape(&self) -> Shape {
        if matches!(self.read, ReadProfile::EventCycle) {
            return Shape {
                function_offsets: [0, 0x60, 0xd0, 0x140, 0x1b0, 0x230],
                event_offsets: Some([0x500, 0x550]),
                table_section: 12,
                xdata_section: 9,
                table_symbol: 44,
                table_offset: 0x60,
                image_name: "public-llvm",
                object_name: "public-llvm.obj",
                export_size: 0xf2,
            };
        }
        if matches!(self.read, ReadProfile::Lanes) {
            return Shape {
                function_offsets: FUNCTIONS.map(|(_, at)| at),
                table_section: 17,
                event_offsets: None,
                xdata_section: 15,
                table_symbol: 59,
                table_offset: 0xa0,
                image_name: "public-llvm-lanes",
                object_name: "public-llvm-lanes.obj",
                export_size: 0xc0,
            };
        }
        if matches!(self.read, ReadProfile::Cycle) {
            Shape {
                function_offsets: [0, 0x60, 0xd0, 0x140, 0x1b0, 0x230],
                table_section: 11,
                event_offsets: None,
                xdata_section: 9,
                table_symbol: 41,
                table_offset: 0x50,
                image_name: "public-llvm",
                object_name: "public-llvm.obj",
                export_size: 0xba,
            }
        } else {
            Shape {
                function_offsets: FUNCTIONS.map(|(_, at)| at),
                table_section: TABLE_SECTION,
                event_offsets: None,
                xdata_section: 6,
                table_symbol: 32,
                table_offset: 0x40,
                image_name: "public-llvm",
                object_name: "public-llvm.obj",
                export_size: 0xba,
            }
        }
    }

    fn constants(&self) -> Vec<Fixup> {
        let mut constants = QUERY_CONSTANTS;
        if matches!(self.read, ReadProfile::Lerp | ReadProfile::Cycle) {
            constants[1] = "__xmm@00001000000000010000000100000000";
        }
        let cycle = matches!(self.read, ReadProfile::Cycle);
        if cycle {
            constants[0] = "__xmm@00000004000000100000003000000001";
        }
        let lanes = matches!(self.read, ReadProfile::Lanes);
        if lanes {
            constants[0] = "__xmm@00000004000000200000003000000001";
        }
        let events = matches!(self.read, ReadProfile::EventCycle);
        if events {
            constants[1] = "__xmm@00001000000000010000000000000001";
        }
        let mut query = vec![
            (0x36, 8, 3, 0x2010, constants[0]),
            (0x40, 11, 4, 0x2020, constants[1]),
            (0x4b, 14, 5, 0x2030, constants[2]),
        ];
        let phase = [
            (0x3c6, 17, 6, 0x2040, "__real@cb0000004b000000"),
            (0x3ce, 20, 7, 0x2048, "__real@3f800000"),
            (0x3d6, 23, 8, 0x204c, "__real@40400000"),
        ];
        if cycle {
            query.extend(phase);
        }
        if lanes {
            query.extend(lanes::CONSTANTS);
        }
        if events {
            query.extend(events::CONSTANTS);
        }
        query
    }

    fn fixups(&self) -> Vec<Fixup> {
        let shape = self.shape();
        let mut fixups = self.constants();
        fixups.extend(self.table_fields.iter().map(move |&field| {
            (
                field,
                shape.table_symbol,
                shape.table_section,
                shape.table_rva(),
                "aud_table_0",
            )
        }));
        if matches!(self.read, ReadProfile::EventCycle) {
            fixups.extend(events::REPEATED_CONSTANT_FIXUPS);
        }
        fixups.sort_unstable_by_key(|fixup| fixup.0);
        fixups
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct O3ObjectFacts {
    pub code_bytes: usize,
    pub table_relocation_offsets: [usize; 2],
    pub table_load_offsets: [usize; 3],
    pub upper_bound: u32,
    pub load_width: usize,
    pub element_scale: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct O3LinkedFacts {
    pub object: O3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub table_load_rvas: [usize; 3],
    pub table_rip_end_rvas: [usize; 2],
    pub maximum_stack_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedO3ObjectFacts {
    pub code_bytes: usize,
    pub table_relocation_offset: usize,
    pub table_load_offset: usize,
    pub modulus: u32,
    pub load_width: usize,
    pub element_scale: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedO3LinkedFacts {
    pub object: WrappedO3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub table_load_rva: usize,
    pub table_rip_end_rva: usize,
    pub maximum_stack_bytes: usize,
}

fn require(ok: bool, detail: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(format!("LLVM O3 table rejected: {detail}"))
    }
}

fn observed(code: &[u8], at: usize, expected: &[u8], detail: &str) -> Result<()> {
    require(code.get(at..at + expected.len()) == Some(expected), detail)
}

fn load(code: &[u8], at: usize, opcode: &[u8], registers: u8) -> Result<()> {
    observed(code, at, opcode, "four-byte table load opcode")?;
    let sib = code[at + opcode.len()];
    require(sib >> 6 == 2, "table index scale")?;
    require(sib & 0x3f == registers, "table base/index registers")
}

fn address_chains(code: &[u8]) -> Result<()> {
    observed(
        code,
        0x371,
        &[0x48, 0x8d, 0x35],
        "pair RIP-relative RSI base",
    )?;
    observed(
        code,
        0x36b,
        &[0x41, 0xbb, 2, 0, 0, 0],
        "pair clamp upper constant",
    )?;
    for begin in [0x380, 0x3a4] {
        // EDI is the original signed index. EBX starts at zero, gets EDI
        // only for signed > 0, then gets 2 for signed >= 2. Every EBX
        // assignment clears the high half of RBX before the scaled read.
        observed(
            code,
            begin,
            &[
                0x8b, 0x3c, 0x24, 0x85, 0xff, 0xbb, 0, 0, 0, 0, 0x0f, 0x4f, 0xdf,
            ],
            "pair signed lower clamp and index provenance",
        )?;
        observed(
            code,
            begin + 13,
            &[0x83, 0xfb, 2, 0x41, 0x0f, 0x4d, 0xdb],
            "pair signed upper clamp",
        )?;
        load(code, begin + 20, &[0xf3, 0x0f, 0x10, 0x04], 0x1e)?;
        observed(
            code,
            begin + 25,
            &[0xff, 0xc7, 0x89, 0x3c, 0x24],
            "pair original-state increment",
        )?;
    }
    // EAX comes in zero on both tail edges. R10D receives min(clamp(n,0),2).
    observed(code, 0x357, &[0x31, 0xc0], "tail zero lower constant")?;
    observed(
        code,
        0x3d7,
        &[0x8b, 0x14, 0x24, 0x85, 0xd2, 0x0f, 0x4f, 0xc2],
        "tail signed lower clamp and index provenance",
    )?;
    observed(
        code,
        0x3df,
        &[
            0x83, 0xf8, 2, 0x41, 0xba, 2, 0, 0, 0, 0x44, 0x0f, 0x4c, 0xd0,
        ],
        "tail signed upper clamp",
    )?;
    observed(
        code,
        0x3ec,
        &[0x48, 0x8d, 0x05],
        "tail RIP-relative RAX base",
    )?;
    load(code, LOAD_OFFSETS[2], &[0xf3, 0x42, 0x0f, 0x10, 0x04], 0x10)?;
    observed(
        code,
        0x3f9,
        &[0xff, 0xc2, 0x89, 0x14, 0x24],
        "tail original-state increment",
    )
}

fn wrapped_address_chain(code: &[u8]) -> Result<()> {
    observed(code, 0x353, &[0x31, 0xc0], "wrap zero fallback provenance")?;
    observed(
        code,
        0x355,
        &[0x4c, 0x8d, 0x0d],
        "wrap RIP-relative R9 base",
    )?;
    observed(
        code,
        0x360,
        &[0x4c, 0x63, 0x1c, 0x24],
        "wrap sign extension of original state",
    )?;
    // M = (2^32 + 2) / 3. For n >= 0, floor(n*M/2^32) equals
    // floor(n/3): the extra term is less than 1/3. For n < 0,
    // write k = -n. Then floor(k/3) < k*M/2^32 <= floor(k/3)+1,
    // including k = 2^31. Signed high word plus the sign bit
    // therefore yields trunc(n/3) for every signed i32.
    observed(
        code,
        0x364,
        &[0x49, 0x69, 0xf3, 0x56, 0x55, 0x55, 0x55],
        "wrap division multiplier",
    )?;
    observed(
        code,
        0x36b,
        &[
            0x48, 0x89, 0xf7, 0x48, 0xc1, 0xef, 0x3f, 0x48, 0xc1, 0xee, 0x20, 0x01, 0xfe,
        ],
        "wrap signed quotient correction",
    )?;
    observed(
        code,
        0x378,
        &[
            0x8d, 0x34, 0x76, 0x44, 0x89, 0xdf, 0x29, 0xf7, 0xf7, 0xde, 0x85, 0xff,
        ],
        "wrap original index minus three times quotient",
    )?;
    observed(
        code,
        0x384,
        &[0x41, 0x8d, 0x74, 0x33, 0x03, 0x0f, 0x49, 0xf7],
        "wrap negative remainder correction",
    )?;
    // Even apart from quotient correctness the unsigned guard and ESI
    // writes constrain the actual scaled index to the three-word array.
    observed(
        code,
        0x38c,
        &[0x83, 0xfe, 0x03, 0x0f, 0x43, 0xf0],
        "wrap unsigned index bound",
    )?;
    load(code, WRAPPED_LOAD, &[0xf3, 0x41, 0x0f, 0x10, 0x04], 0x31)?;
    observed(
        code,
        0x398,
        &[0x41, 0xff, 0xc3, 0x44, 0x89, 0x1c, 0x24],
        "wrap original-state increment",
    )
}

/// Admits the exact optimized D6Clamp object offline. All three table load
/// forms and both base relocations are checked against the same source/Plan.
pub fn audit_object_o3(program: &Program, bytes: &[u8]) -> Result<O3ObjectFacts> {
    audit_object_profile(program, bytes, &CLAMPED)?;
    Ok(O3ObjectFacts {
        code_bytes: CLAMPED.code_size,
        table_relocation_offsets: [0x374, 0x3ef],
        table_load_offsets: LOAD_OFFSETS,
        upper_bound: 2,
        load_width: 4,
        element_scale: 4,
    })
}

/// Admits the exact optimized D6Wrap object and signed modulo-three read.
pub fn audit_wrapped_object_o3(program: &Program, bytes: &[u8]) -> Result<WrappedO3ObjectFacts> {
    audit_object_profile(program, bytes, &WRAPPED)?;
    Ok(WrappedO3ObjectFacts {
        code_bytes: WRAPPED.code_size,
        table_relocation_offset: WRAPPED.table_fields[0],
        table_load_offset: WRAPPED_LOAD,
        modulus: 3,
        load_width: 4,
        element_scale: 4,
    })
}

fn audit_object_profile(program: &Program, bytes: &[u8], profile: &Profile) -> Result<()> {
    semantic_read_profile(program, profile.read)?;
    require(bytes.len() == profile.coff.len(), "COFF extent")?;
    let shape = profile.shape();
    let object = Object::read(bytes)?;
    let sections = object.sections();
    require(
        sections.len() == shape.table_section + 3,
        "COFF section inventory",
    )?;
    let code = object.raw_section(0)?;
    require(
        sections[0].name == ".text" && code.len() == profile.code_size,
        "COFF executable extent",
    )?;
    let table = &sections[shape.table_section];
    require(
        table.name == ".rdata$MQ0000" && table.flags == 0x4030_0040,
        "COFF table identity or readonly placement",
    )?;
    require(
        object.raw_section(shape.table_section)? == TABLE_BYTES,
        "COFF table extent or words",
    )?;
    let relocations = &sections[0].relocations;
    require(
        relocations.len() == profile.fixups().len(),
        "COFF text relocation inventory",
    )?;
    for ((field, symbol, section, _, expected), relocation) in
        profile.fixups().into_iter().zip(relocations)
    {
        require(
            relocation.offset == field && relocation.kind == 4 && relocation.symbol == symbol,
            "COFF REL32 field or target index",
        )?;
        let target = object
            .symbols()
            .get(symbol)
            .and_then(Option::as_ref)
            .ok_or("missing O3 relocation symbol")?;
        require(
            target.name == expected && target.section == (section + 1) as i16 && target.value == 0,
            "COFF REL32 symbol or resource offset",
        )?;
        require(word(code, field)? == 0, "COFF REL32 nonzero addend")?;
    }
    match profile.read {
        ReadProfile::Clamp => address_chains(code)?,
        ReadProfile::Wrap => wrapped_address_chain(code)?,
        ReadProfile::Lerp => lerp::address_chain(code)?,
        ReadProfile::Cycle => cycle::address_chain(code)?,
        ReadProfile::Lanes => lanes::address_chain(code)?,
        ReadProfile::EventCycle => events::address_chain(code)?,
    }
    // This also closes reachability, fixed wrapper instructions, symbol
    // ownership, relocation kinds outside .text, and unwind metadata.
    require(bytes == profile.coff, "remaining fixed COFF/text profile")
}

fn image_geometry(
    image: &Image<'_>,
    code_size: usize,
    xdata_size: usize,
    pdata_size: usize,
    shape: &Shape,
) -> Result<()> {
    let header = image.header();
    require(
        header.machine == 0x8664
            && header.timestamp == 0
            && header.characteristics == 0x2022
            && header.image_base == 0x180000000
            && header.entry_rva == 0
            && header.image_size == 0x4000
            && header.headers_size == 0x400
            && header.section_alignment == 0x1000
            && header.file_alignment == 0x200
            && header.dll_characteristics == 0x160,
        "PE header profile",
    )?;
    let mut directories = [(0, 0); 16];
    directories[0] = (
        (shape.table_rva() + TABLE_BYTES.len()) as u32,
        shape.export_size,
    );
    directories[3] = (0x3000, pdata_size as u32);
    require(header.directories == directories, "PE directory profile")?;
    // Exact geometry establishes disjoint header, raw, backed and virtual ranges.
    let text_raw_size = code_size.next_multiple_of(0x200);
    let rdata_raw = 0x400 + text_raw_size;
    let pdata_raw = rdata_raw + 0x200;
    let expected = [
        (
            b".text\0\0\0",
            0x1000,
            code_size,
            0x400,
            text_raw_size,
            0x6000_0020,
            0xcc,
        ),
        (
            b".rdata\0\0",
            0x2000,
            shape.xdata_offset() + xdata_size,
            rdata_raw,
            0x200,
            0x4000_0040,
            0,
        ),
        (
            b".pdata\0\0",
            0x3000,
            pdata_size,
            pdata_raw,
            0x200,
            0x4000_0040,
            0,
        ),
    ];
    require(
        image.data().len() == pdata_raw + 0x200 && image.sections().len() == expected.len(),
        "PE file/section extent",
    )?;
    for (s, (name, rva, extent, raw, size, flags, fill)) in image.sections().iter().zip(expected) {
        require(
            &s.name == name
                && s.rva == rva
                && s.virtual_size == extent
                && s.raw == raw
                && s.size == size
                && s.flags == flags,
            "PE section geometry or readonly placement",
        )?;
        require(
            image.data()[raw + extent..raw + size]
                .iter()
                .all(|&byte| byte == fill),
            "PE section padding",
        )?;
    }
    Ok(())
}

/// Joins the exact optimized object to its linked image. All five text fixups
/// and the three runtime-function fixups are checked offline.
pub fn audit_linked_o3(
    program: &Program,
    bytes: &[u8],
    image: &[u8],
    map: &str,
) -> Result<O3LinkedFacts> {
    let facts = audit_object_o3(program, bytes)?;
    join_image(bytes, image, map, &CLAMPED)?;
    Ok(O3LinkedFacts {
        object: facts,
        table_rva: TABLE_RVA,
        table_bytes: TABLE_BYTES.len(),
        table_load_rvas: LOAD_OFFSETS.map(|at| at + 0x1000),
        table_rip_end_rvas: [0x1378, 0x13f3],
        maximum_stack_bytes: 40,
    })
}

/// Joins the exact optimized wrapped-read object to a read-only mapped table.
pub fn audit_wrapped_linked_o3(
    program: &Program,
    bytes: &[u8],
    image: &[u8],
    map: &str,
) -> Result<WrappedO3LinkedFacts> {
    let facts = audit_wrapped_object_o3(program, bytes)?;
    join_image(bytes, image, map, &WRAPPED)?;
    Ok(WrappedO3LinkedFacts {
        table_rip_end_rva: 0x1000 + facts.table_relocation_offset + 4,
        object: facts,
        table_rva: TABLE_RVA,
        table_bytes: TABLE_BYTES.len(),
        table_load_rva: 0x1000 + WRAPPED_LOAD,
        maximum_stack_bytes: 40,
    })
}

fn join_image(bytes: &[u8], image: &[u8], map: &str, profile: &Profile) -> Result<()> {
    let object = Object::read(bytes)?;
    let shape = profile.shape();
    let image = if shape.event_offsets.is_some() {
        Image::read_events(image)?
    } else {
        Image::read(image)?
    };
    let xdata = object.raw_section(shape.xdata_section)?;
    let pdata = object.raw_section(shape.table_section + 1)?;
    let xdata_rva = 0x2000 + shape.xdata_offset();
    image_geometry(&image, profile.code_size, xdata.len(), pdata.len(), &shape)?;
    let mut functions: Vec<_> = FUNCTIONS
        .iter()
        .map(|(name, _)| *name)
        .zip(shape.function_offsets)
        .collect();
    if let Some([query, process]) = shape.event_offsets {
        functions.extend([("aud_query_events", query), ("aud_process_events", process)]);
    }
    let map = read_map_for(
        map,
        functions.len() + 1 + profile.constants().len(),
        shape.image_name,
        shape.object_name,
    )?;
    require(
        map.image_base == image.header().image_base,
        "map preferred image base",
    )?;
    let contributions = [
        (0, 0, profile.code_size, ".text", "CODE"),
        (1, 0, shape.table_offset, ".rdata", "DATA"),
        (1, shape.table_offset, 12, ".rdata$MQ0000", "DATA"),
        (1, shape.xdata_offset(), xdata.len(), ".xdata", "DATA"),
        (2, 0, pdata.len(), ".pdata", "DATA"),
    ];
    for (row, (section, offset, size, name, class)) in map.contributions.iter().zip(contributions) {
        contribution_rva(&image, row, section, offset, size, name, class)?;
    }
    require(
        anchor_rva(&image, &map.table, 1, shape.table_offset, "aud_table_0")? == shape.table_rva(),
        "map table anchor",
    )?;
    for ((name, offset), row) in functions.iter().zip(&map.publics) {
        let rva = anchor_rva(&image, row, 0, *offset, name)?;
        let export = image
            .exports()
            .iter()
            .find(|export| export.name == *name)
            .ok_or("missing O3 export")?;
        let ordinal = functions.iter().filter(|(other, _)| other < name).count();
        require(
            export.rva == rva && export.ordinal_index == ordinal,
            "map and PE export join",
        )?;
    }
    anchor_rva(&image, &map.publics[functions.len()], 1, 0, "_fltused")?;
    require(
        image.bytes_at(0x2000, 4, false)? == object.raw_section(shape.table_section - 1)?,
        "linked _fltused",
    )?;
    require(
        image.bytes_at(0x2004, 12, false)? == [0; 12],
        "linked query constant padding",
    )?;
    for ((_, _, section, wanted, name), row) in profile
        .constants()
        .into_iter()
        .zip(&map.publics[functions.len() + 1..])
    {
        let rva = anchor_rva(&image, row, 1, wanted - 0x2000, name)?;
        let original = object.raw_section(section)?;
        require(
            image.bytes_at(rva, original.len(), false)? == original,
            "linked query constant",
        )?;
    }
    require(
        image.bytes_at(shape.table_rva(), TABLE_BYTES.len(), false)? == TABLE_BYTES,
        "linked table extent or words",
    )?;
    require(
        image.bytes_at(xdata_rva, xdata.len(), false)? == xdata,
        "linked xdata",
    )?;
    let text = image.bytes_at(0x1000, profile.code_size, true)?;
    let original = object.raw_section(0)?;
    let mut begin = 0;
    for (field, _, _, target, _) in profile.fixups() {
        require(
            text[begin..field] == original[begin..field],
            "linked text outside checked REL32 fields",
        )?;
        let rip_end = (0x1000 + field + 4) as i64;
        let displacement = i64::from(word(text, field)? as i32);
        require(
            rip_end + displacement == target as i64,
            "linked REL32 destination",
        )?;
        begin = field + 4;
    }
    require(
        text[begin..] == original[begin..],
        "linked text outside checked REL32 fields",
    )?;
    let linked_pdata = image.bytes_at(0x3000, pdata.len(), false)?;
    for offset in (0..pdata.len()).step_by(4) {
        let base = if offset % 12 == 8 {
            xdata_rva as u32
        } else {
            0x1000
        };
        require(
            word(linked_pdata, offset)? == base + word(pdata, offset)?,
            "linked runtime-function fixup",
        )?;
    }
    Ok(())
}
