//! Bounded full-table replay for the exact admitted C217 DLL.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Module}, ir::Program, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C217/boundary.aud");
const IMAGE: &str = "ff440fd84695d1cbbd5ae9287d8780b299589ed0c6119105db22d73aec5c1c3d";
const SEAL: &str = "91f8a38ad383e7635e330d86dfba5bd5a7f48c383a44c0e31093c10c21f4a1f9";
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const GUARD: u32 = 0x7fc0_0218;
const FRAMES: usize = 4096;

fn fixture() -> Program {
    let mut program = musicalqlang::compile(SOURCE, Some("NativeEventBoundary")).unwrap();
    program.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    program
}

fn phase(frame: usize) -> f32 {
    let index = ((frame + 65_535) & 65_535) as f32;
    (index + 0.5) / 65_536.0
}

fn events(block: usize) -> [Event; 3] {
    let (first, last) = if block % 2 == 0 { (-0.5, 1.0) } else { (0.75, -2.0) };
    [
        Event { offset: 0, index: 0, value: 2.0 },
        Event { offset: 0, index: 0, value: first },
        Event { offset: (FRAMES - 1) as u32, index: 0, value: last },
    ]
}

fn mode() -> u32 {
    let mut word = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}

fn set_mode(word: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &word, options(nostack, readonly, preserves_flags)); }
}

fn record(trace: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

#[test]
fn full_table_event_fixture_visits_each_midpoint() {
    let program = fixture();
    assert_eq!(program.tables[0].elements, [0x8000_0000]);
    assert_eq!(program.tables[1].elements.len(), 65_536);
    let plan = musicalqcompiler::public::lower(&program).unwrap();
    assert_eq!(plan.state_initial, [i32::MAX as u32]);
    assert_eq!(musicalqlang::backend::module_identity(&program).unwrap(), 7_230_752);
    let mut visited = vec![false; 65_536];
    for i in 0..65_536 {
        let p = phase(i) * 65_536.0;
        let cell = p as usize;
        assert_eq!(p - cell as f32, 0.5);
        assert!(!visited[cell]);
        visited[cell] = true;
    }
    assert!(visited.iter().all(|&cell| cell));
}

#[test]
#[ignore = "Needs the exact C217 checkpoint and reviewed fresh bounded execution"]
fn bounded_full_table_event_sweeps() {
    let path = PathBuf::from(env::var_os("C218_IMAGE").expect("admitted image"));
    let checkpoint = PathBuf::from(env::var_os("C218_ADMISSION").expect("C217 checkpoint"));
    let target = PathBuf::from(env::var_os("C218_CAPTURE").expect("exclusive capture"));
    assert!(path.is_absolute() && checkpoint.is_absolute() && target.is_absolute());
    assert_eq!(sha256(&fs::read(checkpoint).unwrap()), SEAL);
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    let mut bytes = Vec::new();
    (&held).take(268_801).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 268_800);
    assert_eq!(sha256(&bytes), IMAGE);
    let module = unsafe { Module::load(&path).unwrap() };
    let program = fixture();
    let input: Vec<_> = (0..65_536).map(phase).collect();
    let output = fs::OpenOptions::new().write(true).create_new(true).open(target).unwrap();
    let mut capture = BufWriter::new(output);
    record(&mut capture, [0x4332_3138, 1]);
    for (m, caller) in MODES.into_iter().enumerate() {
        for route in 0..2 {
            let mut instance = module.instance(48_000.0, FRAMES as u32).unwrap();
            instance.check_identity(&program, &path).unwrap();
            for (block, input) in input.chunks_exact(FRAMES).enumerate() {
                let events = events(block);
                let mut out = vec![f32::from_bits(GUARD); FRAMES + 2];
                let before = mode();
                set_mode(caller);
                let status = if route == 0 {
                    instance.process_events(Some(input), &mut out[1..FRAMES + 1], &events)
                } else {
                    instance.process_events_by_splitting(Some(input), &mut out[1..FRAMES + 1], &events)
                };
                let after = mode();
                set_mode(before);
                record(&mut capture, [m as u32, route, block as u32, status as u32, after]);
                record(&mut capture, instance.state_bits().iter().copied());
                record(&mut capture, out.iter().map(|sample| sample.to_bits()));
                assert!(input.iter().enumerate().all(|(i, sample)| sample.to_bits() == phase(block * FRAMES + i).to_bits()));
            }
        }
    }
    capture.flush().unwrap();
    drop(module);
    drop(held);
}
