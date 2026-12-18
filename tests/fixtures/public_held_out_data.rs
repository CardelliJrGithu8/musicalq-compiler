// C011 v2 grammar repair changes only source/manifest bindings. The independently
// frozen numeric words, events, rates and partitions remain identical to v1.
pub const SOURCE_SHA256: &str = "5f3974bafca2e5748828cc604ce531fc9fec617fe591bbd6971d9b5d1d0f291d";
pub const MANIFEST_SHA256: &str = "b2097e6cf1cfe43c2613f42e994fcb210b7a5ad2c7cb8550538f0fbc89462f18";
pub const INITIAL_STATE: [u32; 4] = [0x80000000, 0x3e000000, 0xfffffffe, 0x00000001];
pub const INITIAL_PARAMETERS: [u32; 1] = [0x80000000];
pub const STATES: [[u32; 4]; 8] = [
    [0x3e000000, 0x80000000, 0xffffffff, 0x00000000],
    [0x80000000, 0x3e000000, 0x00000000, 0x00000001],
    [0x3e000000, 0xbe000000, 0x00000001, 0x00000000],
    [0xbe000000, 0x3e000000, 0x00000002, 0x00000001],
    [0x3e000000, 0xbe000000, 0x00000003, 0x00000000],
    [0xbe000000, 0x3e000000, 0x00000004, 0x00000001],
    [0x3e000000, 0x80000000, 0x00000005, 0x00000000],
    [0x80000000, 0x3e000000, 0x00000006, 0x00000001],
];
pub const PARAMETERS: [[u32; 1]; 8] = [
    [0x80000000], [0x80000000], [0xbe000000], [0xbe000000],
    [0xbe000000], [0x80000000], [0x80000000], [0x80000000],
];
pub const EVENTS: [(u32, u32, u32); 4] = [
    (0, 0, 0x80000000), (2, 0, 0x00000000),
    (2, 0, 0xbe000000), (5, 0, 0x80000000),
];
pub const PARTITIONS: [&[usize]; 4] = [
    &[8], &[1, 1, 1, 1, 1, 1, 1, 1],
    &[0, 3, 0, 2, 3, 0], &[2, 0, 1, 2, 0, 3],
];
pub const RATES: [(u32, [u32; 8]); 3] = [
    (8000, [0x80000000, 0x3f400000, 0x80000000, 0x3f900000, 0xbe000000, 0x3fd00000, 0xbe000000, 0x40100000]),
    (48000, [0x80000000, 0x40b80000, 0x80000000, 0x40c40000, 0xbe000000, 0x40d40000, 0xbe000000, 0x40e80000]),
    (192000, [0x80000000, 0x41be0000, 0x80000000, 0x41c10000, 0xbe000000, 0x41c50000, 0xbe000000, 0x41ca0000]),
];
