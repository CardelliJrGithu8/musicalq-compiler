//! Hand-authored C033 data oracles. No compiler/reference/serializer call is an oracle.
//! All words are raw LE u32 when serialized; tuples are flags/on/off/reserved.

pub const CORE_A_IDENTITY_WORDS: [u32; 38] = [
    5, 0, 5, 1, 2, 0, 4,
    10, 1, 0, 0,
    10, 0, 0, 0,
    3, 0, 0, 0,
    3, 1, 0, 0,
    0, 0, 0, 0,
    0,
    0x80000000, 0, 0,
    0,
    1, 0, 2, 3, 0, 1,
];
pub const CORE_A_DESCRIPTOR_HEADER: [u32; 16] = [
    0x3143514d, 216, 1, 0, 12, 1, 2, 4096, 1024, 0x9fc0, 0, 1, 1, 152, 0, 0,
];
pub const CORE_A_COMPLETION_TAIL: [u32; 6] = [1, 0, 2, 3, 0, 1];
pub const CORE_A_FALSE_COMPLETE_TAIL: [u32; 6] = [1, 1, 2, 3, 0, 1];
pub const CORE_A_SWAPPED_TOKEN_ROOTS_TAIL: [u32; 6] = [1, 0, 3, 2, 0, 1];
pub const CORE_A_SWAPPED_CONTROLS_TAIL: [u32; 6] = [1, 0, 2, 3, 1, 0];
pub const CORE_A_SHARED_TOKEN_ROOT_TAIL: [u32; 6] = [1, 0, 2, 2, 0, 1];

pub const TYPED_A_IDENTITY_WORDS: [u32; 42] = [
    5, 0, 5, 3, 2, 0, 4,
    10, 1, 0, 0,
    10, 0, 0, 0,
    3, 0, 0, 0,
    3, 1, 0, 0,
    0, 0, 0, 0,
    0, 1, 2,
    0x80000000, 0xffffffff, 1, 0, 0,
    0,
    1, 0, 2, 3, 0, 1,
];
pub const TYPED_A_DESCRIPTOR_HEADER: [u32; 16] = [
    0x3143514d, 232, 1, 0, 14, 3, 2, 4096, 1024, 0x9fc0, 0, 1, 1, 168, 0, 0,
];
pub const RESOURCE_A_IDENTITY_WORDS: [u32; 51] = [
    5, 0, 5, 1, 2, 0, 4,
    10, 1, 0, 0,
    10, 0, 0, 0,
    3, 0, 0, 0,
    3, 1, 0, 0,
    0, 0, 0, 0,
    0,
    0x80000000, 0, 0,
    4,
    1, 0x80000000,
    3, 0x80000000, 0x3f800000, 0xc0000000,
    3, 0x80000000, 0x3f800000, 0xc0000000,
    2, 0x41000000, 0x41800000,
    1, 0, 2, 3, 0, 1,
];
pub const RESOURCE_A_DESCRIPTOR_HEADER: [u32; 16] = [
    0x3143514d, 268, 1, 0, 12, 1, 2, 4096, 1024, 0x9fc0, 0, 1, 1, 204, 0, 0,
];

pub const FRESH_REPORT: [u32; 4] = [0, 0, 0, 0];
pub const INCOMING_CONTROLS: [u32; 2] = [0x3f800000, 0x40000000];
pub const INCOMING_AUDIO_WORDS: [u32; 2] = [0, 0];
pub const INCOMING_STATE_WORDS: [u32; 2] = [1, 1];
pub const INCOMING_REPORTS: [[u32; 4]; 2] = [
    [1, 0x3f800000, 0x40000000, 0],
    [3, 0x3f800000, 0x40000000, 0],
];
pub const EXPLICIT_NEXT_REPORTS: [[u32; 4]; 2] = [
    [3, 0x3f800000, 0x40000000, 0],
    [3, 0x3f800000, 0x40000000, 0],
];

pub const LATCHED_CONTROLS_A: [u32; 2] = [0x3f800000, 0x80000000];
pub const LATCHED_CONTROLS_B: [u32; 2] = [0x40000000, 0x7fc12345];
// Rows: new; tick1; controls changed without a tick; tick2; tick3.
pub const LATCHED_REPORTS: [[u32; 4]; 5] = [
    [0, 0, 0, 0],
    [3, 0, 0, 0],
    [3, 0, 0, 0],
    [3, 0x3f800000, 0x80000000, 0],
    [3, 0x40000000, 0x7fc12345, 0],
];
pub const LATCHED_STATE_WORDS: [[u32; 2]; 5] = [
    [0, 0],
    [0x3f800000, 0x80000000],
    [0x3f800000, 0x80000000],
    [0x40000000, 0x7fc12345],
    [0x40000000, 0x7fc12345],
];
pub const LATCHED_AUDIO_WORDS: [u32; 3] = [0, 0, 0];
pub const LATCHED_SCOPE_COUNTS_STATIC_EVENT_SAMPLE: [usize; 3] = [2, 2, 2];
pub const LATCHED_WRITTEN_STATES: [usize; 2] = [0, 1];

pub const CORE_A_COMPACT_LAST_USES: [usize; 5] = [5, 1, 5, 5, 5];
pub const CORE_A_COMPACT_OFFSETS: [u32; 5] = [4, 8, 8, 12, 16];
pub const CORE_A_COMPACT_SCRATCH_WORDS: usize = 4;
pub const COMPACT_PRESSURE_LAST_USES: [usize; 8] = [8, 8, 8, 5, 5, 7, 8, 8];
pub const COMPACT_PRESSURE_OFFSETS: [u32; 8] = [4, 8, 12, 16, 20, 24, 16, 20];
pub const COMPACT_PRESSURE_SCRATCH_WORDS: usize = 6;
pub const COMPACT_PRESSURE_AUDIO_WORD: u32 = 0;
pub const COMPACT_PRESSURE_STATE_WORD: u32 = 0xbfc00000;

// Policy rows: Legacy, Compact, SSA. All offsets are bytes from their own base.
pub const CORE_A_CANONICAL_CONTEXT_WORDS: usize = 12;
pub const CORE_A_PRIVATE_CONTEXT_WORDS: [usize; 3] = [12, 11, 7];
pub const CORE_A_MXCSR_OFFSETS: [[u32; 2]; 3] = [[24, 28], [20, 24], [4, 8]];
pub const CORE_A_PRIVATE_REPORT_OFFSETS: [[u32; 4]; 3] = [
    [32, 36, 40, 44], [28, 32, 36, 40], [12, 16, 20, 24],
];
pub const CORE_A_ORDINARY_EVENT_FRAMES: [[usize; 2]; 3] = [[120, 152], [120, 152], [104, 136]];
pub const CORE_A_PUBLIC_PARAMETER_OFFSET: u32 = 20;
pub const CORE_A_PUBLIC_COMPLETION_OFFSET: u32 = 28;
pub const CORE_A_PUBLIC_STATE_BYTES: u32 = 44;
pub const CORE_A_PUBLIC_FINGERPRINT_WORD_COUNT: u32 = 11;

pub const PRESSURE_CANONICAL_CONTEXT_WORDS: usize = 15;
pub const PRESSURE_PRIVATE_CONTEXT_WORDS: [usize; 3] = [15, 13, 7];
pub const PRESSURE_MXCSR_OFFSETS: [[u32; 2]; 3] = [[36, 40], [28, 32], [4, 8]];
pub const PRESSURE_PRIVATE_REPORT_OFFSETS: [[u32; 4]; 3] = [
    [44, 48, 52, 56], [36, 40, 44, 48], [12, 16, 20, 24],
];
pub const PRESSURE_ORDINARY_EVENT_FRAMES: [[usize; 2]; 3] = [[136, 168], [136, 168], [104, 136]];

// S=0/P=2 Legacy data-only boundaries: V, Some context, ordinary frame, event frame.
pub const LEGACY_BOUNDARY_ROWS: [[usize; 4]; 4] = [
    [998, 1004, 4088, 4120],
    [999, 1005, 4104, 4136],
    [990, 996, 4056, 4088],
    [991, 997, 4072, 4104],
];
pub const LEGACY_BOUNDARY_ORDINARY_ADMITTED: [bool; 4] = [true, false, true, true];
pub const LEGACY_BOUNDARY_EVENTS_ADMITTED: [bool; 4] = [false, false, true, false];
pub const LEGACY_NONE_V999_CONTEXT_WORDS: usize = 1001;
pub const LEGACY_NONE_V999_ORDINARY_FRAME: usize = 4088;

// Actual retained None fixtures, not newly generated baselines.
pub const NONE_FIXTURE_NAMES: [&str; 5] = [
    "v1-gain", "v2-typed-descriptor", "v3-integer-pulse", "v4-dynamic-tables", "v4-folded-tables",
];
pub const NONE_DESCRIPTOR_HEADERS: [[u32; 16]; 5] = [
    [0x3143514d, 132, 1, 0, 5, 0, 1, 4096, 1024, 0x9fc0, 1, 1, 1, 68, 0, 0],
    [0x3143514d, 300, 1, 0, 15, 1, 1, 4096, 1024, 0x9fc0, 1, 1, 1, 236, 0, 0],
    [0x3143514d, 400, 1, 0, 21, 2, 1, 4096, 1024, 0x9fc0, 0, 1, 1, 336, 0, 0],
    [0x3143514d, 440, 1, 0, 20, 1, 1, 4096, 1024, 0x9fc0, 1, 1, 1, 376, 0, 0],
    [0x3143514d, 164, 1, 0, 3, 0, 0, 4096, 1024, 0x9fc0, 0, 1, 1, 100, 0, 0],
];
pub const NONE_IDENTITY_HEADERS: [[u32; 7]; 5] = [
    [1, 1, 3, 0, 1, 0, 2],
    [2, 1, 12, 1, 1, 1, 11],
    [3, 0, 17, 2, 1, 2, 12],
    [4, 1, 17, 1, 1, 1, 14],
    [4, 0, 1, 0, 0, 0, 0],
];
