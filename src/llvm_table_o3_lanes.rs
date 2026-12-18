//! One exact SSE2 lane profile with four independently bounded table indices.
use super::{
    audit_object_profile, join_image, load, observed, Fixup, Profile, ReadProfile, TABLE_BYTES,
};
use crate::Result;
use musicalqlang::ir::Program;

const PROFILE: Profile = Profile {
    coff: include_bytes!("profiles/c179_llvm_table_lanes_o3_coff.bin"),
    code_size: 0x539,
    table_fields: &[0x3ce],
    read: ReadProfile::Lanes,
};
const LOADS_IN_LANE_ORDER: [usize; 4] = [0x49b, 0x4a1, 0x491, 0x48b];

pub(super) const CONSTANTS: [Fixup; 9] = [
    (
        0xc7,
        17,
        6,
        0x2040,
        "__xmm@ffffffffffffffffffffffff0088c263",
    ),
    (0x387, 20, 7, 0x2050, "__real@3f800000"),
    (0x38f, 23, 8, 0x2054, "__real@41000000"),
    (0x397, 26, 9, 0x2058, "__real@42800000"),
    (0x39f, 29, 10, 0x205c, "__real@44000000"),
    (
        0x3b7,
        32,
        11,
        0x2060,
        "__xmm@55555556555555565555555655555556",
    ),
    (
        0x3bf,
        35,
        12,
        0x2070,
        "__xmm@80000000800000008000000080000000",
    ),
    (
        0x3c7,
        38,
        13,
        0x2080,
        "__xmm@80000002800000028000000280000002",
    ),
    (
        0x3d6,
        41,
        14,
        0x2090,
        "__xmm@00000004000000030000000200000001",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanesO3ObjectFacts {
    pub code_bytes: usize,
    pub table_relocation_offset: usize,
    pub table_load_offsets_in_lane_order: [usize; 4],
    pub upper_bound: u32,
    pub load_width: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanesO3LinkedFacts {
    pub object: LanesO3ObjectFacts,
    pub table_rva: usize,
    pub table_bytes: usize,
    pub table_load_rvas_in_lane_order: [usize; 4],
    pub maximum_stack_bytes: usize,
}

pub(super) fn address_chain(code: &[u8]) -> Result<()> {
    observed(
        code,
        0x3a3,
        &[0x66, 0x0f, 0x6f, 0x14, 0x24],
        "lane state provenance",
    )?;
    observed(code, 0x3cb, &[0x4c, 0x8d, 0x0d], "lane shared table base")?;
    // Unsigned products of even and odd dwords are shuffled back to the
    // four original lane positions. For a negative input the unsigned
    // high word is signed high + M, where M = 0x55555556.
    observed(
        code,
        0x3e0,
        &[
            0x66, 0x0f, 0x6f, 0xfa, 0x66, 0x0f, 0xf4, 0xfb, 0x66, 0x44, 0x0f, 0x70, 0xc2, 0xf5,
            0x66, 0x44, 0x0f, 0xf4, 0xc3, 0x66, 0x0f, 0x70, 0xff, 0xed, 0x66, 0x45, 0x0f, 0x70,
            0xc0, 0xed,
        ],
        "lane even/odd quotient shuffles",
    )?;
    observed(
        code,
        0x3fe,
        &[
            0x66, 0x45, 0x0f, 0xef, 0xc9, 0x66, 0x44, 0x0f, 0x66, 0xca, 0x66, 0x41, 0x0f, 0x62,
            0xf8, 0x66, 0x44, 0x0f, 0xdb, 0xcb, 0x66, 0x41, 0x0f, 0xfa, 0xf9, 0x66, 0x44, 0x0f,
            0x6f, 0xc7, 0x66, 0x41, 0x0f, 0x72, 0xd0, 0x1f, 0x66, 0x44, 0x0f, 0xfe, 0xc7,
        ],
        "lane signed-high and truncation corrections",
    )?;
    observed(
        code,
        0x427,
        &[
            0x66, 0x41, 0x0f, 0x6f, 0xf8, 0x66, 0x0f, 0xfe, 0xff, 0x66, 0x41, 0x0f, 0xfe, 0xf8,
            0x66, 0x44, 0x0f, 0x6f, 0xc2, 0x66, 0x44, 0x0f, 0xfa, 0xc7, 0x66, 0x0f, 0xef, 0xff,
            0x66, 0x41, 0x0f, 0x66, 0xf8, 0x66, 0x0f, 0x72, 0xd7, 0x1e, 0x66, 0x41, 0x0f, 0xfe,
            0xf8,
        ],
        "lane Euclidean remainder correction",
    )?;
    // XOR bias makes the signed compare equivalent to unsigned > 2.
    // PANDN clears each excessive index independently, before extraction.
    observed(
        code,
        0x452,
        &[
            0x66, 0x44, 0x0f, 0x6f, 0xc7, 0x66, 0x44, 0x0f, 0xef, 0xc4, 0x66, 0x44, 0x0f, 0x66,
            0xc5, 0x66, 0x44, 0x0f, 0xdf, 0xc7,
        ],
        "lane unsigned range mask",
    )?;
    observed(
        code,
        0x466,
        &[
            0x66, 0x45, 0x0f, 0x7e, 0xc2, 0x66, 0x41, 0x0f, 0x70, 0xf8, 0x55, 0x66, 0x41, 0x0f,
            0x7e, 0xfb, 0x66, 0x41, 0x0f, 0x70, 0xf8, 0xee, 0x66, 0x45, 0x0f, 0x70, 0xc0, 0xff,
            0x66, 0x0f, 0x7e, 0xfe, 0x66, 0x44, 0x0f, 0x7e, 0xc7,
        ],
        "lane ordered zero-extending extraction",
    )?;
    load(
        code,
        LOADS_IN_LANE_ORDER[0],
        &[0xf3, 0x43, 0x0f, 0x10, 0x3c],
        0x11,
    )?;
    load(
        code,
        LOADS_IN_LANE_ORDER[1],
        &[0xf3, 0x47, 0x0f, 0x10, 0x0c],
        0x19,
    )?;
    load(
        code,
        LOADS_IN_LANE_ORDER[2],
        &[0xf3, 0x45, 0x0f, 0x10, 0x04],
        0x31,
    )?;
    load(
        code,
        LOADS_IN_LANE_ORDER[3],
        &[0xf3, 0x41, 0x0f, 0x10, 0x3c],
        0x39,
    )?;
    observed(
        code,
        0x4a7,
        &[
            0x41, 0x0f, 0x14, 0xf9, 0x41, 0x0f, 0x16, 0xf8, 0x0f, 0x59, 0xf9,
        ],
        "lane reassembly and per-voice weights",
    )?;
    observed(
        code,
        0x4de,
        &[0x66, 0x0f, 0xfe, 0xd6],
        "lane original-state updates",
    )
}

/// Admits the exact optimized D6LaneWrap SSE2 object offline.
pub fn audit_lanes_object_o3(program: &Program, object: &[u8]) -> Result<LanesO3ObjectFacts> {
    audit_object_profile(program, object, &PROFILE)?;
    Ok(LanesO3ObjectFacts {
        code_bytes: PROFILE.code_size,
        table_relocation_offset: PROFILE.table_fields[0],
        table_load_offsets_in_lane_order: LOADS_IN_LANE_ORDER,
        upper_bound: 2,
        load_width: 4,
    })
}

/// Joins four admitted lane-address sites to the exact mapped read-only table.
pub fn audit_lanes_linked_o3(
    program: &Program,
    object: &[u8],
    image: &[u8],
    map: &str,
) -> Result<LanesO3LinkedFacts> {
    let facts = audit_lanes_object_o3(program, object)?;
    join_image(object, image, map, &PROFILE)?;
    Ok(LanesO3LinkedFacts {
        object: facts,
        table_rva: PROFILE.shape().table_rva(),
        table_bytes: TABLE_BYTES.len(),
        table_load_rvas_in_lane_order: LOADS_IN_LANE_ORDER.map(|at| 0x1000 + at),
        maximum_stack_bytes: 152,
    })
}
