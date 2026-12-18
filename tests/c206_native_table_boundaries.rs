#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    artifact,
    host::{ExecutionMode, Instance},
    plan::{Plan, MAX_TABLE_ELEMENTS},
    table_audit,
};
use musicalqlang::table_resource::sha256;
use std::{
    env, fs,
    io::{BufWriter, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const SEED: i32 = i32::MAX;
const GUARD: u32 = 0x7fc0_2060;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const SOURCE: &str = include_str!("../docs/development/C206/boundary_shape.aud");

fn fixture() -> Plan {
    let mut plan = musicalqcompiler::compile(SOURCE, Some("BoundaryTables")).unwrap();
    assert_eq!(plan.tables[1].len(), 3);
    // A 65,536-element literal exceeds the accepted frontend's token budget.
    // Exercise the backend resource limit using a verified Plan instead.
    plan.tables[1] = (-32768..32768)
        .map(|value| (value as f32).to_bits())
        .collect();
    plan.verify().unwrap();
    plan
}

fn sample(frame: u32) -> u32 {
    let index = SEED.wrapping_add(frame as i32).rem_euclid(65536);
    ((index - 32768) as f32 * -2.0).to_bits()
}

fn write_words(output: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words {
        output.write_all(&word.to_le_bytes()).unwrap();
    }
}

fn mode_word() -> u32 {
    let mut word = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags));
    }
    word
}

fn set_mode(word: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack, readonly, preserves_flags));
    }
}

#[test]
fn exact_resource_length_boundaries_build_without_dsp() {
    let plan = fixture();
    assert_eq!(plan.state_initial, [SEED as u32]);
    assert_eq!(plan.tables[0], [(-2.0_f32).to_bits()]);
    assert_eq!(plan.tables[1].len(), MAX_TABLE_ELEMENTS);
    assert_eq!(plan.tables[1][0], (-32768.0_f32).to_bits());
    assert_eq!(plan.tables[1][65535], 32767.0_f32.to_bits());
    assert_eq!(sample(1), 65536.0_f32.to_bits());
    assert_eq!(sample(32769), 0x8000_0000);
    for size in [0, MAX_TABLE_ELEMENTS + 1] {
        let mut invalid = plan.clone();
        invalid.tables[1].resize(size, 0);
        assert!(invalid.verify().is_err());
    }

    if let Some(root) = env::var_os("C206_CONSTRUCTION_OUT") {
        let root = Path::new(&root);
        assert!(root.is_absolute());
        fs::create_dir(root).unwrap();
        fs::write(root.join("boundary-shape.aud"), SOURCE).unwrap();
        let output = root.join("selected");
        let artifact = artifact::build_table_native(&plan, &output).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        let map = fs::read_to_string(artifact.dll.with_extension("map")).unwrap();
        let audit = table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
        assert_eq!(
            audit
                .object
                .resources
                .iter()
                .map(|region| region.word_count)
                .collect::<Vec<_>>(),
            [1, 65536]
        );
        assert_eq!(audit.object.sites.len(), 4);
        assert_eq!(audit.resources[1].rva, audit.resources[0].rva + 4);
        for (site, linked) in audit.object.sites.iter().zip(audit.sites.iter()) {
            let length = plan.tables[site.resource as usize].len() as u32;
            assert_eq!(site.upper_bound, length - 1);
            assert_eq!(
                linked.target_rva,
                audit.resources[site.resource as usize].rva
            );
            let start = (audit.object.text_file_offset + site.clamp_offset) as usize;
            assert_eq!(&object[start + 14..start + 18], &length.to_le_bytes());
        }
    }
}

#[test]
#[ignore = "Requires the admitted C206 image and a bounded native plan"]
fn replay_every_boundary_table_cell() {
    let dll = PathBuf::from(env::var_os("C206_IMAGE").expect("reviewed boundary image"));
    let capture = PathBuf::from(env::var_os("C206_CAPTURE").expect("exclusive capture"));
    let digest = env::var("C206_IMAGE_SHA256").expect("reviewed image digest");
    assert!(dll.is_absolute() && capture.is_absolute());
    let mut hold = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&dll)
        .unwrap();
    let mut image = Vec::new();
    hold.read_to_end(&mut image).unwrap();
    assert_eq!(sha256(&image), digest);
    let object = fs::read(dll.with_extension("obj")).unwrap();
    let map = fs::read_to_string(dll.with_extension("map")).unwrap();
    let plan = fixture();
    let admitted = table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
    assert_eq!((admitted.resources.len(), admitted.sites.len()), (2, 4));

    let output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(capture)
        .unwrap();
    let mut trace = BufWriter::new(output);
    trace.write_all(b"MQC206\0\x01").unwrap();
    write_words(&mut trace, [std::process::id()]);
    trace.write_all(digest.as_bytes()).unwrap();
    for mode in MODES {
        for (route, kind) in [ExecutionMode::Tick, ExecutionMode::Block]
            .into_iter()
            .enumerate()
        {
            let mut host = unsafe { Instance::load_prepared(&dll, &plan, 48000.0, 4096) }.unwrap();
            host.set_execution_mode(kind);
            let mut buffer = vec![f32::from_bits(GUARD); 4098];
            for start in (0..65536).step_by(4096) {
                buffer.fill(f32::from_bits(GUARD));
                let previous = mode_word();
                set_mode(mode);
                let result = host.process(&[], &mut buffer[1..4097]);
                let observed = mode_word();
                set_mode(previous);
                result.unwrap();
                let end = start + 4096;
                let state = SEED.wrapping_add(end as i32) as u32;
                assert_eq!((host.state(), observed), (&[state][..], mode));
                assert_eq!(
                    (buffer[0].to_bits(), buffer[4097].to_bits()),
                    (GUARD, GUARD)
                );
                assert!(buffer[1..4097]
                    .iter()
                    .map(|word| word.to_bits())
                    .eq((start..end).map(sample)));
                write_words(
                    &mut trace,
                    [mode, route as u32, start, end, observed, state],
                );
                write_words(&mut trace, buffer.iter().map(|value| value.to_bits()));
            }
        }
    }
    drop(hold);
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
}
