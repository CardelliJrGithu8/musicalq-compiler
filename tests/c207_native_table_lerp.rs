#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    artifact,
    host::{ExecutionMode, Instance},
    native,
    plan::Plan,
    table_audit,
};
use musicalqlang::table_resource::{lerp_wrap, sha256};
use std::{
    env, fs,
    io::{BufWriter, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
};

const SOURCE: &str = include_str!("../docs/development/C177/lerp.aud");
const CASES: [(&str, i32); 4] = [
    ("three", -1),
    ("singleton", i32::MIN),
    ("extremes", i32::MIN),
    ("maximum", i32::MAX),
];
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const GUARD: u32 = 0x7fc0_2070;
const FRACTIONS: [u32; 23] = [
    0,
    0x8000_0000,
    0x007f_ffff,
    0x0080_0000,
    0x8000_0001,
    0xbf00_0000,
    0xffc0_0140,
    0x7fc0_0110,
    0x7f80_0001,
    0x7f80_0000,
    0xff80_0000,
    0x3d00_0000,
    0x3e00_0000,
    0x3e80_0000,
    0x3eff_ffff,
    0x3f00_0000,
    0x3f40_0000,
    0x3f7f_ffff,
    0x3f80_0000,
    0x3f80_0001,
    0x4000_0000,
    0x7f7f_ffff,
    0x3f33_3333,
];

fn plan(case: usize) -> Plan {
    let mut plan = musicalqcompiler::compile(SOURCE, Some("D6Lerp")).unwrap();
    plan.state_initial[0] = CASES[case].1 as u32;
    match case {
        1 => plan.tables[0] = vec![0x8000_0000],
        2 => {
            plan.tables[0] = [f32::MAX, -f32::MAX, f32::MIN_POSITIVE, -f32::MIN_POSITIVE]
                .map(f32::to_bits)
                .to_vec()
        }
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

#[test]
fn exact_lerp_objects_and_linked_resource_intervals() {
    let root = env::var_os("C207_CONSTRUCTION_OUT").map(PathBuf::from);
    if let Some(root) = &root {
        assert!(root.is_absolute());
        fs::create_dir(root).unwrap();
    }
    for (case, &(name, _)) in CASES.iter().enumerate() {
        let plan = plan(case);
        for emitted in [
            native::encode_table_tick(&plan).unwrap(),
            native::encode_table_block(&plan).unwrap(),
        ] {
            let [site] = emitted.relocations.as_slice() else {
                panic!("one base for two cells")
            };
            let field = site.offset as usize;
            assert_eq!(site.resource, 0);
            assert_eq!(
                &emitted.encoding.bytes[field - 31..field - 27],
                &(plan.tables[0].len() as u32).to_le_bytes()
            );
            assert_eq!(
                &emitted.encoding.bytes[field..field + 16],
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
                assert_eq!(site.relocation_offset - site.clamp_offset, 45);
                assert_eq!(site.upper_bound + 1, plan.tables[0].len() as u32);
                assert_eq!(linked.target_rva, audit.resources[0].rva);
            }
            if case == 0 {
                let controls = directory.join("controls");
                fs::create_dir(&controls).unwrap();
                for site in &audit.object.sites {
                    let at = (audit.object.text_file_offset + site.clamp_offset) as usize;
                    for (label, offset, flip, reason) in [
                        ("successor-mask", 37, 0x30, "instruction mismatch"),
                        ("second-cell-scale", 60, 0xc0, "instruction mismatch"),
                        ("fraction-offset", 68, 4, "instruction mismatch"),
                        ("interior-target", 101, 1, "lerp interior target"),
                        ("invalid-target", 90, 1, "lerp endpoint target"),
                        ("subtract-opcode", 137, 4, "instruction mismatch"),
                    ] {
                        let mut changed = object.clone();
                        changed[at + offset] ^= flip;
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
#[ignore = "Requires the four admitted images and a reviewed bounded execution plan"]
fn replay_admitted_lerp_cases() {
    let root = PathBuf::from(env::var_os("C207_IMAGE_ROOT").expect("image root"));
    let output = PathBuf::from(env::var_os("C207_CAPTURE").expect("exclusive capture"));
    let hashes = env::var("C207_IMAGE_SHA256").expect("admitted image hashes");
    let digests: Vec<_> = hashes.split(',').collect();
    assert!(root.is_absolute() && output.is_absolute());
    assert_eq!(digests.len(), CASES.len());
    let admitted = CASES
        .iter()
        .zip(digests.iter())
        .enumerate()
        .map(|(case, (&(name, _), digest))| {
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
    trace.write_all(b"MQC207\0\x01").unwrap();
    record(&mut trace, [std::process::id()]);
    for digest in digests {
        trace.write_all(digest.as_bytes()).unwrap();
    }
    for (case, (dll, _held, plan)) in admitted.iter().enumerate() {
        let (name, seed) = CASES[case];
        let parts = if name == "maximum" {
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
                    let input: Vec<_> = (start..end)
                        .map(|pos| f32::from_bits(FRACTIONS[pos % FRACTIONS.len()]))
                        .collect();
                    let mut buffer = vec![f32::from_bits(GUARD); count + 2];
                    let previous = mxcsr();
                    set_mxcsr(mode);
                    let result = host.process(&input, &mut buffer[1..count + 1]);
                    let seen = mxcsr();
                    set_mxcsr(previous);
                    result.unwrap();
                    let committed = seed.wrapping_add(end as i32) as u32;
                    assert_eq!((host.state(), seen), (&[committed][..], mode));
                    assert_eq!(
                        (buffer[0].to_bits(), buffer[count + 1].to_bits()),
                        (GUARD, GUARD)
                    );
                    let expected = input.iter().enumerate().map(|(i, &fraction)| {
                        lerp_wrap(
                            &plan.tables[0],
                            seed.wrapping_add((start + i) as i32),
                            fraction,
                        )
                    });
                    assert!(
                        buffer[1..count + 1]
                            .iter()
                            .map(|value| value.to_bits())
                            .eq(expected),
                        "{name} {route} {start}"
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
                            committed,
                        ],
                    );
                    record(&mut trace, buffer.iter().map(|sample| sample.to_bits()));
                    start = end;
                }
            }
        }
    }
    record(&mut trace, [0x207]);
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
}
