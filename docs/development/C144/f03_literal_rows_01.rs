// C144 frozen F03 language literals; source-only derivation: derive_f03_oracle_01.py.
// Official rows below originate in the accepted language literal, not a Rust oracle.
// Additional zero/ordered cases are explicit compiler-test specifications.
// SOURCE sha256: 3a1c6ad74a80588810a73864745d1c2cd46901f5c60272af92c2ba1583c1ecb8
// LANGUAGE_LITERAL sha256: eddb48582d25ff9b94b1c3f85cc281bee96904f1d37cfa4ed736c482a9ef4517
#[derive(Clone, Copy, Debug)]
pub struct F03Row {
    pub frame: u32, pub controls: [u32; 3], pub audio: u32,
    pub states: [u32; 2], pub report: [u32; 4], pub lease_token: u32,
    pub released: bool, pub retire: bool,
}
pub const F03_INITIAL_STATES: [u32; 2] = [0x00000000, 0x00000000];
pub const F03_INITIAL_CONTROLS: [u32; 3] = [0x00000000, 0x00000000, 0x00000000];
pub const F03_INITIAL_REPORT: [u32; 4] = [0x00000000, 0x00000000, 0x00000000, 0x00000000];
pub static F03_ROWS: [F03Row; 11] = [
    F03Row { frame: 0u32, controls: [0x3f800000, 0x00000000, 0x3f800000], audio: 0x00000000, states: [0x3f800000, 0x00000000], report: [0x00000001, 0x3f800000, 0x00000000, 0x00000000], lease_token: 0x3f800000, released: false, retire: false },
    F03Row { frame: 1u32, controls: [0x3f800000, 0x3f800000, 0x00000000], audio: 0x00000000, states: [0x3f800000, 0x00000000], report: [0x00000001, 0x3f800000, 0x00000000, 0x00000000], lease_token: 0x3f800000, released: true, retire: false },
    F03Row { frame: 2u32, controls: [0x3f800000, 0x3f800000, 0x3f800000], audio: 0x00000000, states: [0x3f800000, 0x3f800000], report: [0x00000003, 0x3f800000, 0x3f800000, 0x00000000], lease_token: 0x3f800000, released: true, retire: true },
    F03Row { frame: 3u32, controls: [0x40000000, 0x3f800000, 0x3f800000], audio: 0x00000000, states: [0x40000000, 0x3f800000], report: [0x00000001, 0x40000000, 0x3f800000, 0x00000000], lease_token: 0x40000000, released: false, retire: false },
    F03Row { frame: 4u32, controls: [0x40000000, 0x3f800000, 0x3f800000], audio: 0x00000000, states: [0x40000000, 0x3f800000], report: [0x00000001, 0x40000000, 0x3f800000, 0x00000000], lease_token: 0x40000000, released: false, retire: false },
    F03Row { frame: 5u32, controls: [0x40000000, 0x40000000, 0x00000000], audio: 0x00000000, states: [0x40000000, 0x3f800000], report: [0x00000001, 0x40000000, 0x3f800000, 0x00000000], lease_token: 0x40000000, released: true, retire: false },
    F03Row { frame: 6u32, controls: [0x40000000, 0x40000000, 0x3f800000], audio: 0x00000000, states: [0x40000000, 0x40000000], report: [0x00000003, 0x40000000, 0x40000000, 0x00000000], lease_token: 0x40000000, released: true, retire: true },
    F03Row { frame: 7u32, controls: [0x40400000, 0x40400000, 0x00000000], audio: 0x00000000, states: [0x40000000, 0x40000000], report: [0x00000003, 0x40000000, 0x40000000, 0x00000000], lease_token: 0x40400000, released: true, retire: false },
    F03Row { frame: 8u32, controls: [0x40400000, 0x40400000, 0x3f800000], audio: 0x00000000, states: [0x40400000, 0x40400000], report: [0x00000003, 0x40400000, 0x40400000, 0x00000000], lease_token: 0x40400000, released: true, retire: true },
    F03Row { frame: 9u32, controls: [0x40e00000, 0x3f800000, 0x3f800000], audio: 0x00000000, states: [0x40e00000, 0x40400000], report: [0x00000001, 0x40e00000, 0x40400000, 0x00000000], lease_token: 0x40e00000, released: false, retire: false },
    F03Row { frame: 10u32, controls: [0x40e00000, 0x40e00000, 0x3f800000], audio: 0x00000000, states: [0x40e00000, 0x40e00000], report: [0x00000003, 0x40e00000, 0x40e00000, 0x00000000], lease_token: 0x40e00000, released: true, retire: true },
];
#[derive(Clone, Copy, Debug)]
pub struct F03ZeroCase {
    pub name: &'static str, pub after_frame: Option<u32>,
    pub states: [u32; 2], pub controls: [u32; 3], pub report: [u32; 4],
    pub lease_token: u32, pub released: bool, pub retire: bool,
}
pub static F03_ZERO_CASES: [F03ZeroCase; 2] = [
    F03ZeroCase { name: "initial_zero", after_frame: None, states: [0x00000000, 0x00000000], controls: [0x00000000, 0x00000000, 0x00000000], report: [0x00000000, 0x00000000, 0x00000000, 0x00000000], lease_token: 0x00000000, released: false, retire: false },
    F03ZeroCase { name: "stale_completed_zero", after_frame: Some(7u32), states: [0x40000000, 0x40000000], controls: [0x40400000, 0x40400000, 0x00000000], report: [0x00000003, 0x40000000, 0x40000000, 0x00000000], lease_token: 0x40400000, released: true, retire: false },
];
pub static F03_ORDERED_EVENTS: [(u32, u32, u32); 11] = [
    (0u32, 0u32, 0x3f800000),
    (0u32, 0u32, 0x40000000),
    (0u32, 1u32, 0x3f800000),
    (0u32, 2u32, 0x3f800000),
    (1u32, 1u32, 0x40000000),
    (1u32, 2u32, 0x00000000),
    (1u32, 2u32, 0x3f800000),
    (2u32, 0u32, 0x40400000),
    (2u32, 1u32, 0x40400000),
    (2u32, 2u32, 0x3f800000),
    (2u32, 2u32, 0x00000000),
];
pub static F03_ORDERED_ROWS: [F03Row; 3] = [
    F03Row { frame: 0u32, controls: [0x40000000, 0x3f800000, 0x3f800000], audio: 0x00000000, states: [0x40000000, 0x00000000], report: [0x00000001, 0x40000000, 0x00000000, 0x00000000], lease_token: 0x40000000, released: false, retire: false },
    F03Row { frame: 1u32, controls: [0x40000000, 0x40000000, 0x3f800000], audio: 0x00000000, states: [0x40000000, 0x40000000], report: [0x00000003, 0x40000000, 0x40000000, 0x00000000], lease_token: 0x40000000, released: true, retire: true },
    F03Row { frame: 2u32, controls: [0x40400000, 0x40400000, 0x00000000], audio: 0x00000000, states: [0x40000000, 0x40000000], report: [0x00000003, 0x40000000, 0x40000000, 0x00000000], lease_token: 0x40400000, released: true, retire: false },
];
