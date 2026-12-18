// C029 literal pre-execution word/control arrays. No production oracle helper.
pub const INDICES: [i32; 7] = [i32::MIN, -1, 0, 1, 2, 3, i32::MAX];
pub const SINGLE: [u32; 7] = [0x80000000; 7];
pub const STEPS: [u32; 7] = [0x80000000,0x80000000,0x80000000,0x3f800000,0xc0000000,0xc0000000,0xc0000000];
pub const EDGE_STATES: [u32; 7] = [0x80000001,0,1,2,3,4,0x80000000];
pub const STEP_WORDS: [u32; 10] = [0x80000000,0x80000000,0x80000000,0x3f800000,0xc0000000,0xc0000000,0xc0000000,0xc0000000,0xc0000000,0xc0000000];
pub const STEP_STATES: [u32; 10] = [0xffffffff,0,1,2,3,4,5,6,7,8];
pub const EVENT_WORDS: [u32; 10] = [0x80000000,0x80000000,0x80000000,0x3f800000,0x80000000,0x80000000,0x80000000,0x80000000,0xc0000000,0xc0000000];
pub const EVENT_OFFSETS: [u32; 5] = [0,0,0,4,8];
pub const EVENT_VALUES: [u32; 5] = [0x3f800000,0,0x3f800000,0,0x3f800000];
pub const PARTITION: [usize; 7] = [0,3,0,2,0,5,0];
pub const RATES: [u32; 3] = [8000,48000,192000];
pub const MAX_INDICES: [i32; 9] = [i32::MIN,-1,0,1,65533,65534,65535,65536,i32::MAX];
pub const MAX_WORDS: [u32; 9] = [0x80000000,0x80000000,0x80000000,0x3f800000,0,0x3f800000,0xc0000000,0xc0000000,0xc0000000];
pub const RESOURCE_OFFSETS: [u32; 4] = [0,4,16,28];
pub const RESOURCE_WORDS: [&[u32];4] = [&[0x80000000],&[0x80000000,0x3f800000,0xc0000000],&[0x80000000,0x3f800000,0xc0000000],&[0x41000000,0x41800000]];
pub const RESOURCE_COUNTS: [usize; 4] = [1,3,3,2];
pub const CLAMP_TEMPLATE: [u8; 49] = [
    0x8b,0x81,0,0,0,0, 0x45,0x31,0xc0, 0x85,0xc0, 0x41,0x0f,0x48,0xc0,
    0x41,0xb8,0,0,0,0, 0x44,0x39,0xc0, 0x41,0x0f,0x4f,0xc0,
    0x4c,0x8d,0x05,0,0,0,0, 0xf3,0x41,0x0f,0x10,0x04,0x80,
    0xf3,0x0f,0x11,0x81,0,0,0,0,
];
pub const MAX_STATES: [u32; 9] = [0x80000001,0,1,2,0xfffe,0xffff,0x10000,0x10001,0x80000000];
