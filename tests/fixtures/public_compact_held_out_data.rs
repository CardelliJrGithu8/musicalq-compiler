//! Direct transcription of the independent frozen C013 dyadic witness.
// No compiler or evaluator was used to create these expected words.
pub const SOURCE_SHA256: &str = "cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1";
pub const MANIFEST_SHA256: &str = "4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0";
pub const INPUT: [u32; 8] = [0x3f800000, 0xbf000000, 0x3e800000, 0xbf800000, 0x3f000000, 0x80000000, 0xbe800000, 0x3fc00000];
pub const OUTPUT: [u32; 8] = [0x00000000, 0x3fe00000, 0x00000000, 0x3e800000, 0x3e000000, 0x3fe00000, 0x3f900000, 0x3fd00000];
pub const INITIAL_STATE: [u32; 5] = [0x3f000000, 0xbe800000, 0x3e000000, 0xffffffff, 0x00000001];
pub const INITIAL_PARAMETERS: [u32; 2] = [0x3f000000, 0x80000000];
pub const STATES: [[u32; 5]; 8] = [
    [0xbe800000, 0x3f000000, 0x3f800000, 0x00000000, 0x00000000],
    [0x3f000000, 0xbe800000, 0xbf000000, 0x00000001, 0x00000001],
    [0x00000000, 0x3e800000, 0x3e800000, 0x00000002, 0x00000000],
    [0x3f000000, 0xbe800000, 0xbf800000, 0x00000003, 0x00000001],
    [0xbf000000, 0x3f400000, 0x3f000000, 0x00000004, 0x00000000],
    [0x3f000000, 0xbe800000, 0x80000000, 0x00000005, 0x00000001],
    [0xbf000000, 0x3f400000, 0xbe800000, 0x00000006, 0x00000000],
    [0x3f400000, 0xbf000000, 0x3fc00000, 0x00000007, 0x00000001],
];
pub const PARAMETERS: [[u32; 2]; 8] = [
    [0xbf000000, 0x80000000],
    [0xbf000000, 0x80000000],
    [0xbf000000, 0x3e800000],
    [0x3f000000, 0x3e800000],
    [0x3f000000, 0xbe800000],
    [0x3f000000, 0xbe800000],
    [0x80000000, 0xbe800000],
    [0x3e800000, 0x80000000],
];
pub const RATES: [u32; 3] = [8000, 48000, 192000];
pub const EVENTS: [(u32, u32, u32); 9] = [
    (0, 0, 0x3e800000),
    (0, 0, 0xbf000000),
    (2, 1, 0x3e800000),
    (3, 0, 0x3f800000),
    (3, 0, 0x3f000000),
    (4, 1, 0xbe800000),
    (6, 0, 0x80000000),
    (7, 1, 0x80000000),
    (7, 0, 0x3e800000),
];
pub const PARTITIONS: [&[usize]; 4] = [
    &[8],
    &[1, 1, 1, 1, 1, 1, 1, 1],
    &[0, 2, 0, 3, 1, 0, 2, 0],
    &[3, 0, 1, 4],
];
