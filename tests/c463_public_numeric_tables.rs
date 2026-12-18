//! Bounded public host for the four exact C462 numeric table images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Module}, table_resource::sha256};
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

const ADMISSION: &str = "b3a7a98cb84697d8ff868e652a05255466756faf4e4ea03be55e8ec97042a2b8";
const LIMIT: usize = 4096;
const SENTINEL: u32 = 0x7fc01234;
const FLOAT_INPUT: [u32; 26] = [
    0, 0x80000000, 1, 0x80000001, 0x00800000, 0x80800000, 0x3f000000, 0xbf000000,
    0x3f800000, 0xbf800000, 0x3fc00000, 0xbfc00000, 0x40100000, 0x41000000,
    0x417fffff, 0x41800000, 0x427fffff, 0x42800000, 0x4effffff, 0x4f000000,
    0xcf000000, 0xcf000001, 0x7f800000, 0xff800000, 0x7fc00021, 0xff800001,
];
const INTEGER_INPUT: [u32; 24] = [
    0, 0x80000000, 1, 0x80000001, 0x3f800000, 0xbf800000, 0x3fe00000, 0xbfe00000,
    0x40500000, 0xc0500000, 0x41f80000, 0x42000000, 0xc2000000, 0x4effffff, 0x4f000000,
    0xceffffff, 0xcf000000, 0xcf000001, 0x7f7fffff, 0x7f800000, 0xff800000,
    0x7fc00021, 0xffc00045, 0x7f800001,
];
const UPDATES: [(usize, u32, f32); 8] = [
    (0, 0, 31.0), (0, 1, 0.25), (63, 0, 32.0), (63, 0, -33.0), (63, 1, -0.5),
    (4096, 0, 65.0), (4096, 1, 0.75), (4119, 0, -32.0),
];

struct Case {
    label: &'static str,
    source: &'static str,
    inputs: &'static [u32],
    frames: usize,
    updates: &'static [(usize, u32, f32)],
    images: [&'static str; 2],
}

const CASES: [Case; 2] = [
    Case {
        label: "float", source: include_str!("../docs/development/C430/numeric-tables.aud"), inputs: &FLOAT_INPUT,
        frames: 5128, updates: &[], images: [
            "8d865a252630ddc545647faa4fbfe493e445b511da59bc310bc24fd08168218c",
            "23424647d546eb20c0d83c596fd6f4b853f729fb7034b59918f124626af179ad",
        ],
    },
    Case {
        label: "integer", source: include_str!("../docs/development/C443/integer-tables.aud"), inputs: &INTEGER_INPUT,
        frames: 4120, updates: &UPDATES, images: [
            "decc74efab94e66af8ff7d45567fd1643d0709a2cb51b1195f24be25a4dde3f0",
            "0b6202e0fe8445abb2cd3b80bf4969d9b2ceb33803bd7029f557ca63011108f8",
        ],
    },
];

fn mxcsr() -> u32 {
    let mut word = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}

fn set_mxcsr(word: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack, readonly, preserves_flags)); }
}

fn observe(mode: u32, call: impl FnOnce() -> i32) -> (i32, u32) {
    let before = mxcsr();
    set_mxcsr(mode);
    let status = call();
    let restored = mxcsr();
    set_mxcsr(before);
    (status, restored)
}

fn save_pcm(path: &Path, words: &[f32]) {
    let mut file = BufWriter::new(File::create_new(path).unwrap());
    for word in words { file.write_all(&word.to_bits().to_le_bytes()).unwrap(); }
    file.flush().unwrap();
}

fn exercise(case: &Case, admitted: &Path, expected: &Path, output: &Path, trace: &mut impl Write) {
    let program = musicalqlang::compile(case.source, None).unwrap();
    let input: Vec<_> = (0..case.frames).map(|n| f32::from_bits(case.inputs[n % case.inputs.len()])).collect();
    let expected = fs::read(expected).unwrap();
    assert_eq!(expected.len(), 4 * case.frames);
    let paths = ["ordinary", "events"].map(|name| admitted.join(case.label).join(name).join("public-native.dll"));
    for (path, expected) in paths.iter().zip(case.images) { assert_eq!(sha256(&fs::read(path).unwrap()), expected); }
    let ordinary = unsafe { Module::load(&paths[0]) }.unwrap();
    let events = unsafe { Module::load(&paths[1]) }.unwrap();
    assert!(ordinary.event_requirements().is_none());
    assert_eq!(events.event_requirements().unwrap().capacity, LIMIT as u32);
    let canary = f32::from_bits(SENTINEL);
    for (label, module, path, direct, alias) in [
        ("ordinary", &ordinary, &paths[0], false, false),
        ("events", &events, &paths[1], true, false),
        ("in-place", &events, &paths[1], true, true),
    ] {
        for (partition, sizes) in [("wide", &[LIMIT][..]), ("mixed", &[1, 63, 257, LIMIT, 17][..])] {
            for caller in [0x1f80, 0x7fe5] {
                let mut host = module.instance(48_000.0, LIMIT as u32).unwrap();
                host.check_identity(&program, path).unwrap();
                let header = host.state_bits()[..4].to_vec();
                let mut pcm = vec![canary; case.frames+2];
                if alias { pcm[1..=case.frames].copy_from_slice(&input); }
                let (mut start, mut call) = (0, 0);
                while start < case.frames {
                    let end = (start + sizes[call % sizes.len()]).min(case.frames);
                    let list: Vec<_> = case.updates.iter().filter(|x| (start..end).contains(&x.0))
                        .map(|&(at,index,value)| Event { offset: (at-start) as u32, index, value }).collect();
                    let (status, after) = observe(caller, || {
                        let target = &mut pcm[start+1..=end];
                        if alias { host.process_events_in_place(target, &list) }
                        else if direct { host.process_events(Some(&input[start..end]), target, &list) }
                        else { host.process_events_by_splitting(Some(&input[start..end]), target, &list) }
                    });
                    assert_eq!((status, after), (0, caller));
                    assert_eq!(&host.state_bits()[..4], header);
                    write!(trace, "{},{label},{partition},{caller},{start},{end},{status},{after}", case.label).unwrap();
                    for word in host.state_bits() { write!(trace, ",{word}").unwrap(); }
                    writeln!(trace).unwrap();
                    start = end;
                    call += 1;
                }
                assert_eq!([pcm[0].to_bits(), pcm[case.frames+1].to_bits()], [SENTINEL;2]);
                for (frame, (actual, expected)) in pcm[1..=case.frames].iter().zip(expected.chunks_exact(4)).enumerate() {
                    assert_eq!(&actual.to_bits().to_le_bytes()[..], expected, "{} {label} {partition} frame {frame}", case.label);
                }
                save_pcm(&output.join(format!("{}-{label}-{partition}-{caller}.pcm", case.label)), &pcm[1..=case.frames]);
                let before = host.state_bits().to_vec();
                let late = Event { offset: LIMIT as u32 - 1, index: u32::MAX, value: 0.25 };
                let invalid = [Event { offset: 0, index: 0, value: 1.25 }, late];
                let list = if case.updates.is_empty() { &invalid[1..] } else { &invalid[..] };
                let mut refuse = if alias { input[..LIMIT].to_vec() } else { vec![canary; LIMIT] };
                let preserved = refuse.clone();
                let (status, after) = observe(caller, || {
                    if alias { host.process_events_in_place(&mut refuse, list) }
                    else if direct { host.process_events(Some(&input[..LIMIT]), &mut refuse, list) }
                    else { host.process_events_by_splitting(Some(&input[..LIMIT]), &mut refuse, list) }
                });
                assert_eq!((status, after), (4, caller));
                assert_eq!(host.state_bits(), before);
                assert!(refuse.iter().zip(&preserved).all(|(x,y)| x.to_bits() == y.to_bits()));
                writeln!(trace, "{},{label},{partition},{caller},0,0,{status},{after}", case.label).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "Requires the exact C462 images and a reviewed bounded C463 launch"]
fn c463_public_numeric_tables_match_both_prior_native_families() {
    let env = |name| PathBuf::from(std::env::var_os(name).unwrap());
    assert_eq!(sha256(&fs::read(env("C463_ADMISSION")).unwrap()), ADMISSION);
    let output = env("MUSICALQ_TEST_ARTIFACT_ROOT");
    let mut trace = BufWriter::new(File::create_new(output.join("calls.csv")).unwrap());
    for (case, pcm) in CASES.iter().zip(["C463_PCM_C431", "C463_PCM_C444"]) {
        exercise(case, &env("C463_IMAGES"), &env(pcm), &output, &mut trace);
    }
    trace.flush().unwrap();
}
