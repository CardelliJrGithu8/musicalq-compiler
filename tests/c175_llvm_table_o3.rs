use musicalqcompiler::llvm_table_audit::{audit_linked_o3, audit_object_o3, O3LinkedFacts};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("fixtures/c154/clamp.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c175_llvm_table_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c175/public-llvm.dll.bin");
const MAP: &str = include_str!("fixtures/c175/public-llvm.map");

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6Clamp")).unwrap()
}

fn retain(path: &Path, bytes: &[u8]) {
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
    file.sync_all().unwrap();
}

fn evidence_root() -> Option<PathBuf> {
    env::var_os("C175_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &O3LinkedFacts) -> String {
    format!(
        "c175-llvm-table-address/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn exact_optimized_object_and_image() {
    let program = program();
    let object = audit_object_o3(&program, OBJECT).unwrap();
    assert_eq!(object.table_relocation_offsets, [0x374, 0x3ef]);
    assert_eq!(object.table_load_offsets, [0x394, 0x3b8, 0x3f3]);
    let facts = audit_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(facts.table_rva, 0x2040);
    assert_eq!(facts.table_bytes, 12);
    assert_eq!(facts.table_rip_end_rvas, [0x1378, 0x13f3]);
    assert_eq!(facts.maximum_stack_bytes, 40);
    if let Some(root) = evidence_root() {
        let factory = root.join("build-o3-01");
        let mapped = root.join("map-link");
        let object = fs::read(factory.join("public-llvm.obj")).unwrap();
        let image = fs::read(mapped.join("public-llvm.dll")).unwrap();
        let map = fs::read_to_string(mapped.join("public-llvm.map")).unwrap();
        assert_eq!(object, OBJECT);
        assert_eq!(image, IMAGE);
        assert_eq!(image, fs::read(factory.join("public-llvm.dll")).unwrap());
        assert_eq!(map, MAP);
        let actual = audit_linked_o3(&program, &object, &image, &map).unwrap();
        retain(
            &root.join("ADMISSION_01.txt"),
            receipt(&object, &image, &map, &actual).as_bytes(),
        );
    }
}

#[test]
fn optimized_address_changes_are_refused() {
    let program = program();
    let root = evidence_root().map(|p| {
        let path = p.join("controls-01");
        fs::create_dir(&path).unwrap();
        path
    });
    let check = |name: &str, extension: &str, payload: &[u8], error: String, expected: &str| {
        if let Some(root) = &root {
            retain(&root.join(format!("{name}.{extension}")), payload);
            retain(&root.join(format!("{name}.txt")), error.as_bytes());
        }
        assert!(error.contains(expected), "{name}: {error}");
    };
    for (name, at, replacement, expected) in [
        ("pair01-signed", 0x38b, 0x47, "pair signed lower clamp"),
        ("pair01-scale", 0x398, 0xde, "table index scale"),
        ("pair02-upper", 0x3b3, 3, "pair signed upper clamp"),
        ("pair02-width", 0x3b8, 0xf2, "four-byte table load"),
        ("tail-index", 0x3f8, 0x98, "table base/index registers"),
        ("tail-addend", 0x3ef, 1, "nonzero addend"),
        ("loop-target", 0x3d1, 0xad, "remaining fixed COFF/text"),
    ] {
        let mut changed = OBJECT.to_vec();
        changed[0x1cc + at] = replacement;
        let error = audit_object_o3(&program, &changed).unwrap_err();
        check(name, "obj.bin", &changed, error, expected);
    }
    for (name, at, replacement, expected) in [
        ("pair-rip", 0x400 + 0x374, 0, "linked REL32 destination"),
        ("tail-rip", 0x400 + 0x3ef, 0, "linked REL32 destination"),
        ("query-rip", 0x400 + 0x36, 0, "linked REL32 destination"),
        ("tail-output", 0x400 + 0x3fe, 0xf2, "linked text outside"),
        ("table-word", 0xa40 + 3, 0, "linked table extent or words"),
        ("extra-code", 0x400 + 0x419, 0x90, "PE section padding"),
        (
            "unwind-word",
            0xc00 + 4,
            0x18,
            "linked runtime-function fixup",
        ),
    ] {
        let mut changed = IMAGE.to_vec();
        assert_ne!(changed[at], replacement);
        changed[at] = replacement;
        let error = audit_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err();
        check(name, "dll.bin", &changed, error, expected);
    }
    let changed = MAP.replace("0000000180002040", "0000000180002030");
    let error = audit_linked_o3(&program, OBJECT, IMAGE, &changed).unwrap_err();
    check(
        "table-map",
        "map",
        changed.as_bytes(),
        error,
        "anchor identity or address",
    );
    let o0 = include_bytes!("fixtures/c154/clamp.coff");
    assert!(audit_object_o3(&program, o0).is_err());
    assert!(musicalqcompiler::llvm_table_audit::audit_object(&program, OBJECT).is_err());
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod native {
    use super::*;
    use musicalqlang::host::Module;
    use std::{
        io::{BufWriter, Read},
        os::windows::fs::OpenOptionsExt,
        ptr,
    };

    const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x9fe5];
    const SENTINEL: u32 = 0x7fc0_1750;
    const LENGTH: u32 = 4096;
    const INITIAL: [u32; 5] = [0x4155_4401, LENGTH, 0x473b_8000, 0x53c805, u32::MAX];

    fn mxcsr() -> u32 {
        let mut value = 0;
        unsafe {
            std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags));
        }
        value
    }

    fn set_mxcsr(value: u32) {
        unsafe {
            std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags));
        }
    }

    struct RestoreMxcsr(u32);

    impl Drop for RestoreMxcsr {
        fn drop(&mut self) {
            set_mxcsr(self.0);
        }
    }

    fn expected_word(index: i32) -> u32 {
        match index {
            i32::MIN..=0 => 0x8000_0000,
            1 => 0x3f00_0000,
            _ => 0xc000_0000,
        }
    }

    #[test]
    #[ignore = "Requires C175 offline admission and a bounded Windows execution plan"]
    fn replay_admitted_optimized_image() {
        let root = evidence_root().expect("C175 evidence input required");
        let output =
            PathBuf::from(env::var_os("C175_NATIVE_OUTPUT").expect("native output required"));
        let expected_receipt =
            env::var("C175_ADMISSION_SHA256").expect("approved receipt digest required");
        let path = root.join("map-link/public-llvm.dll");
        let mut locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let mut image = Vec::new();
        locked.read_to_end(&mut image).unwrap();
        let object = fs::read(root.join("build-o3-01/public-llvm.obj")).unwrap();
        let map = fs::read_to_string(root.join("map-link/public-llvm.map")).unwrap();
        let program = program();
        assert_eq!(image, IMAGE);
        let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
        assert_eq!(
            sha256(&reviewed),
            expected_receipt,
            "approved admission digest mismatch before load"
        );
        let facts = audit_linked_o3(&program, &object, &image, &map).unwrap();
        assert_eq!(reviewed, receipt(&object, &image, &map, &facts).as_bytes());
        assert_eq!(
            fs::read(root.join("build-o3-01/public-llvm.dll")).unwrap(),
            image
        );

        // No DLL load can occur above this line. The held image handle
        // denies write/delete and remains held through module unload.
        let capture = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)
            .unwrap();
        let mut trace = BufWriter::new(capture);
        writeln!(
            trace,
            "c175-native/1\timage={}\tadmission={expected_receipt}",
            sha256(&image)
        )
        .unwrap();
        trace.flush().unwrap();
        let restore = RestoreMxcsr(mxcsr());
        let module = unsafe { Module::load(&path) }.unwrap();
        let requirements = module.requirements();
        assert_eq!(
            (
                requirements.state_bytes,
                requirements.input_count,
                requirements.output_count,
                requirements.parameter_count
            ),
            (20, 0, 1, 0)
        );
        assert!(module.event_requirements().is_none());
        let exports = unsafe { module.exports() };
        let mut word_count = 0;
        let mut call_count = 0;
        for mode in MODES {
            set_mxcsr(mode);
            let mut instance = module.instance(48000.0, LENGTH).unwrap();
            instance.check_identity(&program, &path).unwrap();
            for (pass, chunks) in [[5, 4, 0, 0], [0, 1, 2, 6], [1, 0, 3, 5]]
                .into_iter()
                .enumerate()
            {
                let status = match pass {
                    0 => 0,
                    1 => instance.reset(),
                    _ => instance.prepare(48000.0, LENGTH),
                };
                assert_eq!(
                    (status, mxcsr(), instance.state_bits()),
                    (0, mode, &INITIAL[..])
                );
                let mut at = 0;
                let mut output = [f32::from_bits(SENTINEL); 11];
                for frames in chunks {
                    let status = instance.process(None, &mut output[1 + at..1 + at + frames]);
                    at += frames;
                    let mut expected = INITIAL;
                    expected[4] = (at as i32 - 1) as u32;
                    assert_eq!(
                        (status, mxcsr(), instance.state_bits()),
                        (0, mode, &expected[..])
                    );
                    let words = output.map(f32::to_bits);
                    assert_eq!(words[0], SENTINEL);
                    assert!(words[1 + at..].iter().all(|&v| v == SENTINEL));
                    assert!(words[1..1 + at]
                        .iter()
                        .copied()
                        .eq((0..at).map(|i| expected_word(i as i32 - 1))));
                    writeln!(
                        trace,
                        "host\t{mode:08x}\t{pass}\t{frames}\t{at}\t{status}\t{:08x?}\t{words:08x?}",
                        instance.state_bits()
                    )
                    .unwrap();
                    call_count += 1;
                    word_count += frames;
                }
                assert_eq!(at, 9);
            }
            drop(instance);
            assert_eq!(mxcsr(), mode);

            // Seed state only through this raw ABI fixture, after normal
            // preparation. This reaches signed endpoints without billions of ticks.
            for seed in [i32::MIN, -1, 0, 1, 2, i32::MAX - 1, i32::MAX] {
                for frames in [0u32, 1, 2, 3, 5, LENGTH - 1, LENGTH] {
                    let mut bank = [SENTINEL; 7];
                    let state = bank[1..6].as_mut_ptr();
                    let status = unsafe { (exports.prepare)(state, 20, 48000.0, LENGTH) };
                    assert_eq!((status, mxcsr(), &bank[1..6]), (0, mode, &INITIAL[..]));
                    bank[5] = seed as u32;
                    let mut output = vec![f32::from_bits(SENTINEL); frames as usize + 2];
                    let status = unsafe {
                        (exports.process)(state, ptr::null(), output[1..].as_mut_ptr(), frames)
                    };
                    assert_eq!(
                        (status, mxcsr(), bank[0], bank[6]),
                        (0, mode, SENTINEL, SENTINEL)
                    );
                    let end = seed.wrapping_add(frames as i32) as u32;
                    assert_eq!((&bank[1..5], bank[5]), (&INITIAL[..4], end));
                    let words: Vec<_> = output.into_iter().map(f32::to_bits).collect();
                    assert_eq!((words[0], words[words.len() - 1]), (SENTINEL, SENTINEL));
                    assert!(words[1..1 + frames as usize]
                        .iter()
                        .copied()
                        .eq((0..frames).map(|i| expected_word(seed.wrapping_add(i as i32)))));
                    let release = unsafe { (exports.release)(state) };
                    assert_eq!(
                        (release, mxcsr(), bank[0], bank[6]),
                        (0, mode, SENTINEL, SENTINEL)
                    );
                    writeln!(trace, "raw\t{mode:08x}\t{seed}\t{frames}\t{status}\t{release}\t{end:08x}\t{words:08x?}").unwrap();
                    call_count += 1;
                    word_count += frames as usize;
                }
            }
        }
        drop(module);
        drop(restore);
        drop(locked);
        writeln!(trace, "success\tcalls={call_count}\twords={word_count}").unwrap();
        trace.flush().unwrap();
        trace.get_ref().sync_all().unwrap();
        println!("C175 native calls={call_count}, output words={word_count}");
    }
}
