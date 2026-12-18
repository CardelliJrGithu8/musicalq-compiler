//! The finite D6Lerp public mono SSA O3 address and fraction profile.
use super::{
    audit_object_profile, join_image, load, observed, Profile, ReadProfile, TABLE_BYTES, TABLE_RVA,
};
use crate::Result;
use musicalqlang::ir::Program;

const PROFILE: Profile = Profile {
    coff: include_bytes!("profiles/c177_llvm_table_lerp_o3_coff.bin"),
    code_size: 0x4d4,
    table_fields: &[0x3e5],
    read: ReadProfile::Lerp,
};
const TABLE_LOADS: [usize; 2] = [0x437, 0x43b];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LerpO3ObjectFacts {
    pub code_bytes: usize,
    pub base_relocation_offset: usize,
    pub table_load_offsets: [usize; 2],
    pub fraction_load_offset: usize,
    pub cells: usize,
    pub load_width: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LerpO3LinkedFacts {
    pub object: LerpO3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub table_load_rvas: [usize; 2],
    pub maximum_stack_bytes: usize,
}

pub(super) fn address_chain(code: &[u8]) -> Result<()> {
    observed(
        code,
        0x3e0,
        &[0x31, 0xc0, 0x4c, 0x8d, 0x15],
        "lerp zero and table base",
    )?;
    observed(
        code,
        0x3f0,
        &[0x42, 0x8b, 0x3c, 0x9a, 0x48, 0x63, 0x34, 0x24],
        "lerp fraction and index provenance",
    )?;
    // Same quotient proof as D6Wrap, in RBX/R14 instead of RSI/RDI.
    observed(
        code,
        0x3f8,
        &[0x48, 0x69, 0xde, 0x56, 0x55, 0x55, 0x55],
        "lerp division multiplier",
    )?;
    observed(
        code,
        0x3ff,
        &[
            0x49, 0x89, 0xde, 0x49, 0xc1, 0xee, 0x3f, 0x48, 0xc1, 0xeb, 0x20, 0x44, 0x01, 0xf3,
            0x8d, 0x1c, 0x5b, 0x89, 0xf5, 0x29, 0xdd, 0xf7, 0xdb, 0x85, 0xed, 0x8d, 0x5c, 0x1e,
            0x03, 0x0f, 0x49, 0xdd,
        ],
        "lerp signed quotient and remainder correction",
    )?;
    observed(
        code,
        0x41f,
        &[0x83, 0xfb, 0x03, 0x0f, 0x43, 0xd8],
        "lerp unsigned first-index bound",
    )?;
    // RBX is zero-extended from EBX, so RBX+1 is in [1,3].
    // R15 stays zero at 3 and receives RBX+1 otherwise.
    observed(
        code,
        0x425,
        &[
            0x4c, 0x8d, 0x73, 0x01, 0x49, 0x83, 0xfe, 0x03, 0x41, 0xbf, 0, 0, 0, 0, 0x4d, 0x0f,
            0x45, 0xfe,
        ],
        "lerp adjacent-cell wrap",
    )?;
    load(code, TABLE_LOADS[0], &[0x41, 0x8b, 0x1c], 0x1a)?;
    load(code, TABLE_LOADS[1], &[0x43, 0x8b, 0x2c], 0x3a)?;
    // The unsigned folded exponent test accepts exactly [min normal, inf).
    // The sign check rejects negatives and the clamp caps the remainder to 1.
    observed(
        code,
        0x43f,
        &[
            0x41, 0x89, 0xfe, 0x41, 0x81, 0xe6, 0xff, 0xff, 0xff, 0x7f, 0x41, 0x81, 0xc6, 0, 0,
            0x80, 0xff, 0x81, 0xff, 0, 0, 0x80, 0x3f, 0x41, 0xbf, 0, 0, 0x80, 0x3f, 0x44, 0x0f,
            0x42, 0xff, 0x85, 0xff, 0x44, 0x0f, 0x48, 0xf8, 0x41, 0x81, 0xfe, 0, 0, 0, 0x7f, 0x44,
            0x0f, 0x43, 0xf8,
        ],
        "lerp fraction normalization",
    )?;
    observed(
        code,
        0x47e,
        &[
            0xf3, 0x0f, 0x5c, 0xc8, 0xf3, 0x0f, 0x59, 0xca, 0xf3, 0x0f, 0x58, 0xc8,
        ],
        "lerp separate f32 subtract/multiply/add",
    )?;
    observed(
        code,
        0x48e,
        &[
            0x41, 0x81, 0xff, 0, 0, 0x80, 0x3f, 0x0f, 0x44, 0xfd, 0x45, 0x85, 0xff, 0x0f, 0x44,
            0xfb, 0x39, 0xeb, 0x0f, 0x44, 0xfb,
        ],
        "lerp exact endpoint selection",
    )?;
    observed(
        code,
        0x4a3,
        &[0xff, 0xc6, 0x89, 0x34, 0x24],
        "lerp original-state increment",
    )
}

/// Admits the exact optimized D6Lerp object, including both indexed table reads.
pub fn audit_lerp_object_o3(program: &Program, object: &[u8]) -> Result<LerpO3ObjectFacts> {
    audit_object_profile(program, object, &PROFILE)?;
    Ok(LerpO3ObjectFacts {
        code_bytes: PROFILE.code_size,
        base_relocation_offset: PROFILE.table_fields[0],
        table_load_offsets: TABLE_LOADS,
        fraction_load_offset: 0x3f0,
        cells: 3,
        load_width: 4,
    })
}

/// Joins the exact optimized D6Lerp object and image with the retained map.
pub fn audit_lerp_linked_o3(
    program: &Program,
    object: &[u8],
    image: &[u8],
    map: &str,
) -> Result<LerpO3LinkedFacts> {
    let facts = audit_lerp_object_o3(program, object)?;
    join_image(object, image, map, &PROFILE)?;
    Ok(LerpO3LinkedFacts {
        object: facts,
        table_rva: TABLE_RVA,
        table_bytes: TABLE_BYTES.len(),
        table_load_rvas: TABLE_LOADS.map(|at| 0x1000 + at),
        maximum_stack_bytes: 72,
    })
}
