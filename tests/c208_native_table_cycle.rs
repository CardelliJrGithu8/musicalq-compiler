#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    artifact,
    host::{ExecutionMode, Instance},
    native,
    plan::Plan,
    table_audit,
};
use musicalqlang::table_resource::{cycle, sha256};
use std::{
    env, fs,
    io::{BufWriter, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
};

const SOURCE: &str = include_str!("../docs/development/C178/cycle.aud");
const CASES: [&str; 4] = ["three", "singleton", "extremes", "maximum"];
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const GUARD: u32 = 0x7fc0_2080;
const PHASES: [u32; 43] = [
    0,
    0x8000_0000,
    1,
    0x8000_0001,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x8080_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0110,
    0xffc0_0110,
    0x7f80_0001,
    0xff80_0001,
    0x3f7f_ffff,
    0xbf7f_ffff,
    0x3f80_0000,
    0xbf80_0000,
    0x3f80_0001,
    0xbf80_0001,
    0x3f00_0000,
    0xbf00_0000,
    0x3eff_ffff,
    0xbeff_ffff,
    0x3eaa_aaab,
    0xbeaa_aaab,
    0x3d00_0000,
    0xbd00_0000,
    0x3f40_0000,
    0xbf40_0000,
    0x4aff_ffff,
    0xcaff_ffff,
    0x4b00_0000,
    0xcb00_0000,
    0x4a80_0001,
    0xca80_0001,
    0x4a7f_ffff,
    0xca7f_ffff,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x418a_0000,
    0xc18a_0000,
    0x3f33_3333,
];

fn plan(case: usize) -> Plan {
    let mut plan = musicalqcompiler::compile(SOURCE, Some("D6Cycle")).unwrap();
    match case {
        1 => plan.tables[0] = vec![0x8000_0000],
        2 => plan.tables[0] = vec![0x7f7f_ffff, 0xff7f_ffff, 0x8000_0000, 0],
        3 => {
            plan.tables[0] = (-32768..32768)
                .map(|value| (value as f32).to_bits())
                .collect()
        }
        _ => {}
    }
    plan.verify().unwrap();
    plan
}

fn offset(code: &[u8], pattern: &[u8]) -> usize {
    let mut matches = code
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == pattern);
    let first = matches.next().unwrap().0;
    assert!(matches.next().is_none());
    first
}

#[test]
fn cycle_guards_and_linked_table_addresses_are_exact() {
    let root = env::var_os("C208_CONSTRUCTION_OUT").map(PathBuf::from);
    if let Some(root) = &root {
        assert!(root.is_absolute());
        fs::create_dir(root).unwrap();
    }
    for (case, name) in CASES.iter().enumerate() {
        let plan = plan(case);
        for emitted in [
            native::encode_table_tick(&plan).unwrap(),
            native::encode_table_block(&plan).unwrap(),
        ] {
            let [site] = emitted.relocations.as_slice() else {
                panic!("one table base for both cycle cells")
            };
            let base = site.offset as usize;
            assert_eq!(site.resource, 0);
            assert_eq!(
                &emitted.encoding.bytes[base..base + 16],
                &[
                    0, 0, 0, 0, 0xf3, 0x41, 0x0f, 0x10, 0x04, 0x80, 0xf3, 0x41, 0x0f, 0x10, 0x0c,
                    0x90
                ]
            );
        }
        assert!(native::encode(&plan)
            .err()
            .unwrap()
            .contains("unsupported in C028"));
        if let Some(root) = &root {
            let directory = root.join(name);
            let built = artifact::build_table_native(&plan, &directory).unwrap();
            let object = fs::read(&built.object).unwrap();
            let image = fs::read(&built.dll).unwrap();
            let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
            let audit = table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
            assert_eq!(audit.object.sites.len(), 2);
            for (site, linked) in audit.object.sites.iter().zip(&audit.sites) {
                assert_eq!(site.upper_bound + 1, plan.tables[0].len() as u32);
                assert_eq!(linked.target_rva, audit.resources[0].rva);
            }
            if case == 0 {
                let controls = directory.join("controls");
                fs::create_dir(&controls).unwrap();
                for site in &audit.object.sites {
                    let start = (audit.object.text_file_offset + site.clamp_offset) as usize;
                    let base = (audit.object.text_file_offset + site.relocation_offset) as usize;
                    let code = &object[start..base];
                    let converted = offset(code, &[0xf3, 0x0f, 0x2c, 0xc0]);
                    let positioned = offset(code, &[0x3d, 0, 0, 0x40, 0x40, 0x0f, 0x82]);
                    let floor = offset(code, &[0x0f, 0x2e, 0xe8, 0x0f, 0x86]);
                    let magnitude = offset(code, &[0x41, 0x81, 0xf8, 0, 0, 0x80, 0x4a]);
                    for (label, at, flip, reason) in [
                        (
                            "magnitude-bound",
                            start + magnitude + 6,
                            1,
                            "instruction mismatch",
                        ),
                        (
                            "floor-target",
                            start + floor + 5,
                            1,
                            "cycle floor correction target",
                        ),
                        (
                            "position-bound",
                            start + positioned + 3,
                            0x40,
                            "instruction mismatch",
                        ),
                        (
                            "position-target",
                            start + positioned + 7,
                            1,
                            "cycle position target",
                        ),
                        (
                            "rounded-index",
                            start + converted + 2,
                            1,
                            "instruction mismatch",
                        ),
                        ("successor-scale", base + 15, 0xc0, "instruction mismatch"),
                    ] {
                        let mut changed = object.clone();
                        changed[at] ^= flip;
                        fs::write(
                            controls.join(format!("{}-{label}.obj", site.entry)),
                            &changed,
                        )
                        .unwrap();
                        assert!(
                            table_audit::audit_object(&plan, &changed)
                                .unwrap_err()
                                .contains(reason),
                            "{} {label}",
                            site.entry
                        );
                    }
                }
            }
        }
    }
}

fn phase(case: usize, position: usize) -> f32 {
    if case == 3 {
        (position as f32 + 0.5) / 65536.0
    } else {
        f32::from_bits(PHASES[position % PHASES.len()])
    }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags));
    }
    value
}

fn set_mxcsr(value: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags));
    }
}

fn record(out: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
}

#[test]
#[ignore = "Requires four exact admitted images and a reviewed bounded execution plan"]
fn replay_admitted_cycle_cases() {
    let root = PathBuf::from(env::var_os("C208_IMAGE_ROOT").expect("image root"));
    let output = PathBuf::from(env::var_os("C208_CAPTURE").expect("exclusive capture"));
    let hashes = env::var("C208_IMAGE_SHA256").expect("admitted image hashes");
    let digests: Vec<_> = hashes.split(',').collect();
    assert!(root.is_absolute() && output.is_absolute());
    assert_eq!(digests.len(), CASES.len());
    let admitted = CASES
        .iter()
        .zip(digests.iter())
        .enumerate()
        .map(|(case, (name, digest))| {
            let dll = root.join(name).join("native-tables.dll");
            let mut held = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&dll)
                .unwrap();
            let mut image = Vec::new();
            held.read_to_end(&mut image).unwrap();
            assert_eq!(sha256(&image), *digest);
            let plan = plan(case);
            let object = fs::read(dll.with_extension("obj")).unwrap();
            let map = fs::read_to_string(dll.with_extension("map")).unwrap();
            assert_eq!(
                table_audit::audit_linked(&plan, &object, &image, &map)
                    .unwrap()
                    .sites
                    .len(),
                2
            );
            (dll, held, plan)
        })
        .collect::<Vec<_>>();
    let output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output)
        .unwrap();
    let mut trace = BufWriter::new(output);
    trace.write_all(b"MQC208\0\x01").unwrap();
    record(&mut trace, [std::process::id()]);
    for digest in digests {
        trace.write_all(digest.as_bytes()).unwrap();
    }
    for (case, (dll, _held, plan)) in admitted.iter().enumerate() {
        let parts = if case == 3 {
            &[4096; 16][..]
        } else {
            &[0, 1, 63, 65, 128][..]
        };
        for mode in MODES {
            for (route, kind) in [ExecutionMode::Tick, ExecutionMode::Block]
                .into_iter()
                .enumerate()
            {
                let mut host =
                    unsafe { Instance::load_prepared(dll, plan, 48000.0, 4096) }.unwrap();
                host.set_execution_mode(kind);
                let mut start = 0;
                for &count in parts {
                    let end = start + count;
                    let input: Vec<_> = (start..end).map(|pos| phase(case, pos)).collect();
                    let mut buffer = vec![f32::from_bits(GUARD); count + 2];
                    let previous = mxcsr();
                    set_mxcsr(mode);
                    let result = host.process(&input, &mut buffer[1..count + 1]);
                    let seen = mxcsr();
                    set_mxcsr(previous);
                    result.unwrap();
                    assert_eq!(seen, mode);
                    assert!(host.state().is_empty());
                    assert_eq!(
                        (buffer[0].to_bits(), buffer[count + 1].to_bits()),
                        (GUARD, GUARD)
                    );
                    let expected = input.iter().map(|&p| cycle(&plan.tables[0], p));
                    assert!(
                        buffer[1..count + 1]
                            .iter()
                            .map(|v| v.to_bits())
                            .eq(expected),
                        "case {case} route {route} start {start}"
                    );
                    record(
                        &mut trace,
                        [
                            case as u32,
                            mode,
                            route as u32,
                            start as u32,
                            count as u32,
                            seen,
                        ],
                    );
                    record(&mut trace, buffer.iter().map(|v| v.to_bits()));
                    start = end;
                }
            }
        }
    }
    record(&mut trace, [0x208]);
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
}
