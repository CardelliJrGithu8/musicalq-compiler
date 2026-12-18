//! The finite D6Cycle O3 profile, including phase-constant relocations.
use super::{audit_object_profile, join_image, load, observed, Profile, ReadProfile, TABLE_BYTES};
use crate::Result;
use musicalqlang::ir::Program;

const PROFILE: Profile = Profile {
    coff: include_bytes!("profiles/c178_llvm_table_cycle_o3_coff.bin"),
    code_size: 0x574,
    table_fields: &[0x3dd],
    read: ReadProfile::Cycle,
};
const TABLE_LOADS: [usize; 2] = [0x4bf, 0x4c3];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleO3ObjectFacts {
    pub code_bytes: usize,
    pub phase_constant_offsets: [usize; 3],
    pub table_relocation_offset: usize,
    pub table_load_offsets: [usize; 2],
    pub load_width: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleO3LinkedFacts {
    pub object: CycleO3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub phase_constant_rvas: [usize; 3],
    pub table_load_rvas: [usize; 2],
    pub maximum_stack_bytes: usize,
}

pub(super) fn address_chain(code: &[u8]) -> Result<()> {
    observed(
        code,
        0x3c1,
        &[0x31, 0xc0, 0x48, 0x8d, 0x0d],
        "cycle zero and phase-magic base",
    )?;
    observed(
        code,
        0x3ca,
        &[0xf3, 0x0f, 0x10, 0x05],
        "cycle unit-position constant",
    )?;
    observed(
        code,
        0x3d2,
        &[0xf3, 0x0f, 0x10, 0x0d],
        "cycle length constant",
    )?;
    observed(
        code,
        0x3da,
        &[0x4c, 0x8d, 0x15],
        "cycle distinct table base",
    )?;
    // The folded unsigned threshold admits magnitudes [2^-126, 2^23).
    observed(
        code,
        0x42f,
        &[
            0x42, 0x8b, 0x34, 0x9a, 0x89, 0xf7, 0x81, 0xe7, 0xff, 0xff, 0xff, 0x7f, 0x81, 0xc7, 0,
            0, 0x80, 0xff, 0x81, 0xff, 0, 0, 0x80, 0x4a, 0x72, 0x02, 0x31, 0xf6,
        ],
        "cycle input phase normalization",
    )?;
    // The 32-bit shift produces exactly 0 or 1 for the two magic words.
    observed(
        code,
        0x44b,
        &[0x66, 0x0f, 0x6e, 0xd6, 0xc1, 0xee, 0x1f],
        "cycle magic sign-bit index",
    )?;
    load(code, 0x452, &[0xf3, 0x0f, 0x10, 0x24], 0x31)?;
    observed(
        code,
        0x457,
        &[
            0x66, 0x0f, 0x6f, 0xda, 0xf3, 0x0f, 0x58, 0xdc, 0xf3, 0x0f, 0x5c, 0xdc, 0x0f, 0x2e,
            0xda, 0x0f, 0x28, 0xe3, 0xf3, 0x0f, 0x5c, 0xe0, 0x77, 0x03, 0x0f, 0x28, 0xe3, 0xf3,
            0x0f, 0x5c, 0xd4,
        ],
        "cycle nearest/floor reduction",
    )?;
    observed(
        code,
        0x476,
        &[
            0x0f, 0x2e, 0xd0, 0x0f, 0x57, 0xdb, 0x0f, 0x57, 0xe4, 0x72, 0x7f,
        ],
        "cycle wrapped range entry",
    )?;
    observed(
        code,
        0x481,
        &[
            0xf3, 0x0f, 0x59, 0xe1, 0x0f, 0x2e, 0xcc, 0x0f, 0x28, 0xd4, 0x0f, 0x86, 0x82, 0, 0, 0,
            0x0f, 0x2e, 0xe3, 0x73, 0x03, 0x0f, 0x57, 0xd2,
        ],
        "cycle position range and fallthrough",
    )?;
    observed(
        code,
        0x500,
        &[
            0x0f, 0x28, 0xe2, 0xf3, 0x0f, 0x59, 0xe1, 0x0f, 0x2e, 0xcc, 0x0f, 0x28, 0xd4, 0x0f,
            0x87, 0x7e, 0xff, 0xff, 0xff, 0x0f, 0x57, 0xd2, 0x0f, 0x2e, 0xe3, 0x0f, 0x82, 0x77,
            0xff, 0xff, 0xff, 0xe9, 0x75, 0xff, 0xff, 0xff,
        ],
        "cycle alternate position and fallback bounds",
    )?;
    // CVTTSS2SI is preceded by the finite position checks. Its separate
    // unsigned bound covers the effective address independently.
    observed(
        code,
        0x499,
        &[0xf3, 0x0f, 0x2c, 0xf2, 0x83, 0xfe, 0x03, 0x0f, 0x43, 0xf0],
        "cycle float-to-index and unsigned guard",
    )?;
    observed(
        code,
        0x4a3,
        &[
            0x0f, 0x57, 0xdb, 0xf3, 0x0f, 0x2a, 0xde, 0xf3, 0x0f, 0x5c, 0xd3,
        ],
        "cycle fractional position",
    )?;
    observed(
        code,
        0x4ae,
        &[
            0x48, 0x8d, 0x7e, 0x01, 0x48, 0x83, 0xff, 0x03, 0xbb, 0, 0, 0, 0, 0x48, 0x0f, 0x45,
            0xdf,
        ],
        "cycle adjacent-cell wrap",
    )?;
    load(code, TABLE_LOADS[0], &[0x41, 0x8b, 0x34], 0x32)?;
    load(code, TABLE_LOADS[1], &[0x41, 0x8b, 0x3c], 0x1a)
}

/// Admits the exact stateless D6Cycle O3 phase/address machine-code profile.
pub fn audit_cycle_object_o3(program: &Program, object: &[u8]) -> Result<CycleO3ObjectFacts> {
    audit_object_profile(program, object, &PROFILE)?;
    Ok(CycleO3ObjectFacts {
        code_bytes: PROFILE.code_size,
        phase_constant_offsets: [0x3c6, 0x3ce, 0x3d6],
        table_relocation_offset: PROFILE.table_fields[0],
        table_load_offsets: TABLE_LOADS,
        load_width: 4,
    })
}

/// Joins the cycle table and each phase constant to its exact linked interval.
pub fn audit_cycle_linked_o3(
    program: &Program,
    object: &[u8],
    image: &[u8],
    map: &str,
) -> Result<CycleO3LinkedFacts> {
    let facts = audit_cycle_object_o3(program, object)?;
    join_image(object, image, map, &PROFILE)?;
    Ok(CycleO3LinkedFacts {
        object: facts,
        table_rva: PROFILE.shape().table_rva(),
        table_bytes: TABLE_BYTES.len(),
        phase_constant_rvas: [0x2040, 0x2048, 0x204c],
        table_load_rvas: TABLE_LOADS.map(|at| 0x1000 + at),
        maximum_stack_bytes: 56,
    })
}
