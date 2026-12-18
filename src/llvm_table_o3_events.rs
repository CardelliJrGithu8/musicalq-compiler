//! Finite dual-entry D6EventCycle address profile.
use super::{
    audit_object_profile, join_image, load, observed, Fixup, Profile, ReadProfile, TABLE_BYTES,
};
use crate::Result;
use musicalqlang::ir::Program;

const PROFILE: Profile = Profile {
    coff: include_bytes!("profiles/c180_llvm_table_event_o3_coff.bin"),
    code_size: 0x976,
    table_fields: &[0x360, 0x736],
    read: ReadProfile::EventCycle,
};
const ORDINARY_LOADS: [usize; 2] = [0x43f, 0x443];
const EVENT_LOADS: [usize; 2] = [0x8cd, 0x8d1];

pub(super) const CONSTANTS: [Fixup; 4] = [
    (0x349, 17, 6, 0x2040, "__real@cb0000004b000000"),
    (0x351, 20, 7, 0x2048, "__real@3f800000"),
    (0x359, 23, 8, 0x204c, "__real@40400000"),
    (
        0x536,
        28,
        10,
        0x2050,
        "__xmm@000000040000000c0000001400000001",
    ),
];
pub(super) const REPEATED_CONSTANT_FIXUPS: [Fixup; 3] = [
    (0x71f, 17, 6, 0x2040, "__real@cb0000004b000000"),
    (0x727, 20, 7, 0x2048, "__real@3f800000"),
    (0x72f, 23, 8, 0x204c, "__real@40400000"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventCycleO3ObjectFacts {
    pub code_bytes: usize,
    pub table_relocation_offsets: [usize; 2],
    pub ordinary_table_load_offsets: [usize; 2],
    pub event_table_load_offsets: [usize; 2],
    pub parameter_offset: usize,
    pub load_width: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventCycleO3LinkedFacts {
    pub object: EventCycleO3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub ordinary_table_load_rvas: [usize; 2],
    pub event_table_load_rvas: [usize; 2],
    pub maximum_stack_bytes: usize,
}

pub(super) fn address_chain(code: &[u8]) -> Result<()> {
    observed(
        code,
        0x344,
        &[0x31, 0xc0, 0x4c, 0x8d, 0x0d],
        "ordinary zero and phase magic base",
    )?;
    observed(code, 0x35d, &[0x4c, 0x8d, 0x15], "ordinary table base")?;
    observed(
        code,
        0x3af,
        &[
            0x8b, 0x71, 0x10, 0x89, 0xf7, 0x81, 0xe7, 0xff, 0xff, 0xff, 0x7f, 0x81, 0xc7, 0, 0,
            0x80, 0xff, 0x81, 0xff, 0, 0, 0x80, 0x4a, 0x72, 0x02, 0x31, 0xf6,
        ],
        "ordinary phase parameter and cutoff",
    )?;
    observed(code, 0x3ce, &[0xc1, 0xee, 0x1f], "ordinary magic sign bit")?;
    load(code, 0x3d1, &[0xf3, 0x41, 0x0f, 0x10, 0x24], 0x31)?;
    observed(
        code,
        0x419,
        &[0xf3, 0x0f, 0x2c, 0xf2, 0x83, 0xfe, 0x03, 0x0f, 0x43, 0xf0],
        "ordinary conversion and unsigned bound",
    )?;
    observed(
        code,
        0x42e,
        &[
            0x48, 0x8d, 0x7e, 0x01, 0x48, 0x83, 0xff, 0x03, 0xbb, 0, 0, 0, 0, 0x48, 0x0f, 0x45,
            0xdf,
        ],
        "ordinary adjacent index wrap",
    )?;
    load(code, ORDINARY_LOADS[0], &[0x41, 0x8b, 0x34], 0x32)?;
    load(code, ORDINARY_LOADS[1], &[0x41, 0x8b, 0x3c], 0x1a)?;

    observed(code, 0x71c, &[0x48, 0x8d, 0x05], "event phase magic base")?;
    observed(code, 0x733, &[0x4c, 0x8d, 0x1d], "event table base")?;
    // Event segment preparation copies the raw value to the same word
    // that supplies each tick's phase. The surrounding template fixes
    // preflight, ordering, the ties loop and segment lengths.
    observed(
        code,
        0x79c,
        &[0x8b, 0x13, 0x89, 0x51, 0x10],
        "event parameter write",
    )?;
    observed(
        code,
        0x835,
        &[
            0x44, 0x8b, 0x51, 0x10, 0x44, 0x89, 0xd2, 0x81, 0xe2, 0xff, 0xff, 0xff, 0x7f, 0x81,
            0xc2, 0, 0, 0x80, 0xff, 0x45, 0x31, 0xe4, 0x81, 0xfa, 0, 0, 0x80, 0x4a, 0x72, 0x03,
            0x45, 0x31, 0xd2,
        ],
        "event phase parameter and cutoff",
    )?;
    observed(
        code,
        0x85b,
        &[0x41, 0xc1, 0xea, 0x1f],
        "event magic sign bit",
    )?;
    load(code, 0x85f, &[0xf3, 0x42, 0x0f, 0x10, 0x24], 0x10)?;
    observed(
        code,
        0x8ab,
        &[
            0xf3, 0x0f, 0x2c, 0xd2, 0x83, 0xfa, 0x03, 0x41, 0x0f, 0x43, 0xd4,
        ],
        "event conversion and unsigned bound",
    )?;
    observed(
        code,
        0x8c1,
        &[
            0x4c, 0x8d, 0x52, 0x01, 0x49, 0x83, 0xfa, 0x03, 0x4d, 0x0f, 0x45, 0xe2,
        ],
        "event adjacent index wrap",
    )?;
    load(code, EVENT_LOADS[0], &[0x41, 0x8b, 0x2c], 0x13)?;
    load(code, EVENT_LOADS[1], &[0x47, 0x8b, 0x24], 0x23)
}

/// Admits the exact D6EventCycle object and both four-byte table load pairs.
pub fn audit_event_cycle_object_o3(
    program: &Program,
    object: &[u8],
) -> Result<EventCycleO3ObjectFacts> {
    audit_object_profile(program, object, &PROFILE)?;
    Ok(EventCycleO3ObjectFacts {
        code_bytes: PROFILE.code_size,
        table_relocation_offsets: [0x360, 0x736],
        ordinary_table_load_offsets: ORDINARY_LOADS,
        event_table_load_offsets: EVENT_LOADS,
        parameter_offset: 16,
        load_width: 4,
    })
}

/// Admits the exact event-enabled image, including both table-base destinations.
pub fn audit_event_cycle_linked_o3(
    program: &Program,
    object: &[u8],
    image: &[u8],
    map: &str,
) -> Result<EventCycleO3LinkedFacts> {
    let facts = audit_event_cycle_object_o3(program, object)?;
    join_image(object, image, map, &PROFILE)?;
    Ok(EventCycleO3LinkedFacts {
        object: facts,
        table_rva: PROFILE.shape().table_rva(),
        table_bytes: TABLE_BYTES.len(),
        ordinary_table_load_rvas: ORDINARY_LOADS.map(|at| 0x1000 + at),
        event_table_load_rvas: EVENT_LOADS.map(|at| 0x1000 + at),
        maximum_stack_bytes: 88,
    })
}
