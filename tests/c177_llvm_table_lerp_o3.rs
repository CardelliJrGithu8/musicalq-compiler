use musicalqcompiler::llvm_table_audit::{
    audit_lerp_linked_o3, audit_lerp_object_o3, LerpO3LinkedFacts,
};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("../docs/development/C177/lerp.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c177_llvm_table_lerp_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c177/lerp.pe");
const MAP: &str = include_str!("fixtures/c177/lerp.map");
const CELLS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];
const FRACTIONS: [u32; 15] = [
    0,
    0x8000_0000,
    1,
    0x007f_ffff,
    0x0080_0000,
    0x3e80_0000,
    0x3f00_0000,
    0x3f7f_ffff,
    0x3f80_0000,
    0x3f80_0001,
    0x7f7f_ffff,
    0x7f80_0000,
    0x7fc0_1770,
    0xbf00_0000,
    0xff80_0000,
];

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6Lerp")).unwrap()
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

fn evidence() -> Option<PathBuf> {
    env::var_os("C177_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &LerpO3LinkedFacts) -> String {
    format!(
        "c177-llvm-lerp-table/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn linked_profile_and_changed_copies() {
    let program = program();
    let object = audit_lerp_object_o3(&program, OBJECT).unwrap();
    let facts = audit_lerp_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(
        (object.base_relocation_offset, object.table_load_offsets),
        (0x3e5, [0x437, 0x43b])
    );
    assert_eq!(
        (
            facts.table_rva,
            facts.table_bytes,
            facts.maximum_stack_bytes
        ),
        (0x2040, 12, 72)
    );
    let root = evidence();
    if let Some(root) = &root {
        let factory = root.join("build-lerp-01");
        let mapped = root.join("map-link");
        let image = fs::read(mapped.join("public-llvm.dll")).unwrap();
        let object = fs::read(factory.join("public-llvm.obj")).unwrap();
        let map = fs::read_to_string(mapped.join("public-llvm.map")).unwrap();
        assert_eq!(image, fs::read(factory.join("public-llvm.dll")).unwrap());
        assert_eq!(image, IMAGE);
        assert_eq!(object, OBJECT);
        assert_eq!(map, MAP);
        let actual = audit_lerp_linked_o3(&program, &object, &image, &map).unwrap();
        retain(
            &root.join("ADMISSION_01.txt"),
            receipt(&object, &image, &map, &actual).as_bytes(),
        );
        fs::create_dir(root.join("controls-01")).unwrap();
    }

    let check = |name: &str, bytes: &[u8], error: String, expected: &str| {
        if let Some(root) = &root {
            retain(&root.join(format!("controls-01/{name}.bin")), bytes);
            retain(
                &root.join(format!("controls-01/{name}.txt")),
                error.as_bytes(),
            );
        }
        assert!(error.contains(expected), "{name}: {error}");
    };
    for (name, at, value, expected) in [
        (
            "source-load-scale",
            0x3f3,
            0xda,
            "fraction and index provenance",
        ),
        ("first-bound", 0x421, 4, "first-index bound"),
        ("adjacent-wrap", 0x435, 0x44, "adjacent-cell wrap"),
        ("first-load-scale", 0x43a, 0xda, "table index scale"),
        (
            "second-load-index",
            0x43e,
            0xb2,
            "table base/index registers",
        ),
        ("fraction-upper", 0x455, 0x40, "fraction normalization"),
        ("float-operation", 0x484, 0x58, "separate f32"),
        ("last-cell-sign", 0x496, 0x45, "exact endpoint selection"),
        ("loop-edge", 0x4b4, 0x37, "remaining fixed COFF/text"),
    ] {
        let mut changed = OBJECT.to_vec();
        assert_ne!(changed[0x1cc + at], value);
        changed[0x1cc + at] = value;
        check(
            name,
            &changed,
            audit_lerp_object_o3(&program, &changed).unwrap_err(),
            expected,
        );
    }
    let mut changed = IMAGE.to_vec();
    changed[0x400 + 0x3e5] = 0;
    check(
        "wrong-table-base",
        &changed,
        audit_lerp_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err(),
        "linked REL32 destination",
    );
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "Requires C177 offline admission and a bounded Windows execution plan"]
fn replay_exact_interpolating_image() {
    use musicalqlang::{host::Module, table_resource::lerp_wrap};
    use std::{
        io::{BufWriter, Read},
        os::windows::fs::OpenOptionsExt,
    };

    fn mode() -> u32 {
        let mut word = 0;
        unsafe {
            std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags));
        }
        word
    }
    fn set_mode(word: u32) {
        unsafe {
            std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack, preserves_flags));
        }
    }
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_mode(self.0);
        }
    }

    let root = evidence().expect("C177 evidence directory required");
    let output = PathBuf::from(env::var_os("C177_NATIVE_OUTPUT").expect("native output required"));
    let expected_receipt =
        env::var("C177_ADMISSION_SHA256").expect("approved receipt digest required");
    let path = root.join("map-link/public-llvm.dll");
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    let object = fs::read(root.join("build-lerp-01/public-llvm.obj")).unwrap();
    let map = fs::read_to_string(root.join("map-link/public-llvm.map")).unwrap();
    let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
    assert_eq!(
        sha256(&reviewed),
        expected_receipt,
        "approved admission digest mismatch before load"
    );
    let program = program();
    let actual = audit_lerp_linked_o3(&program, &object, &image, &map).unwrap();
    assert_eq!(reviewed, receipt(&object, &image, &map, &actual).as_bytes());
    assert_eq!(image, IMAGE);
    assert_eq!(
        image,
        fs::read(root.join("build-lerp-01/public-llvm.dll")).unwrap()
    );

    let mut trace = BufWriter::new(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .unwrap(),
    );
    writeln!(
        trace,
        "c177-native/1\timage={}\tadmission={expected_receipt}",
        sha256(&image)
    )
    .unwrap();
    trace.flush().unwrap();
    let restore = Restore(mode());
    let module = unsafe { Module::load(&path) }.unwrap();
    let requirements = module.requirements();
    assert_eq!(
        (
            requirements.state_bytes,
            requirements.input_count,
            requirements.output_count
        ),
        (20, 1, 1)
    );
    let exports = unsafe { module.exports() };
    let sentinel = 0x7fc0_1775;
    let initial = [0x4155_4401, 4096, 0x473b_8000, 0x5cc2c6, u32::MAX];
    let mut calls = 0;
    let mut words = 0;
    for caller in [0x1f80u32, 0xdfc0, 0x9fe5] {
        set_mode(caller);
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, &path).unwrap();
        let input = [0.0f32, 0.5, 0.5, 1.0, -0.0, 2.0, f32::INFINITY];
        let literal = [
            0xc000_0000,
            0x3e80_0000,
            0xbf40_0000,
            0x8000_0000,
            0x8000_0000,
            0xc000_0000,
            0xc000_0000,
        ];
        let mut output = [f32::from_bits(sentinel); 7];
        for (begin, end) in [(0, 0), (0, 1), (1, 4), (4, 7)] {
            let status = instance.process(Some(&input[begin..end]), &mut output[begin..end]);
            let observed = mode();
            let actual = output.map(f32::to_bits);
            assert_eq!(
                (status, observed, instance.state_bits()[4]),
                (0, caller, (end as i32 - 1) as u32)
            );
            assert_eq!(actual[..end], literal[..end]);
            assert!(actual[end..].iter().all(|&word| word == sentinel));
            writeln!(
                trace,
                "host\t{caller:08x}\t{begin}\t{end}\t{status}\t{observed:08x}\t{actual:08x?}"
            )
            .unwrap();
            calls += 1;
            words += end - begin;
        }
        drop(instance);
        assert_eq!(mode(), caller);

        // Hold each signed index for one tick per fraction so every residue
        // sees every normalization boundary, including the last-to-first pair.
        for seed in [i32::MIN, -3, -2, -1, 0, 1, 2, i32::MAX] {
            for raw in FRACTIONS {
                let mut bank = [sentinel; 7];
                let state = bank[1..6].as_mut_ptr();
                let prepare = unsafe { (exports.prepare)(state, 20, 48000.0, 4096) };
                assert_eq!(
                    (prepare, mode(), &bank[1..6]),
                    (0, caller, initial.as_slice())
                );
                bank[5] = seed as u32;
                let fraction = f32::from_bits(raw);
                let mut output = [f32::from_bits(sentinel); 3];
                let status =
                    unsafe { (exports.process)(state, &fraction, output[1..].as_mut_ptr(), 1) };
                let observed = mode();
                let expected = lerp_wrap(&CELLS, seed, fraction);
                let state_word = bank[5];
                assert_eq!(
                    (status, observed, state_word),
                    (0, caller, seed.wrapping_add(1) as u32)
                );
                assert_eq!(&bank[1..5], &initial[..4]);
                let actual = output.map(f32::to_bits);
                assert_eq!(actual, [sentinel, expected, sentinel]);
                let release = unsafe { (exports.release)(state) };
                assert_eq!(
                    (release, mode(), bank[0], bank[6]),
                    (0, caller, sentinel, sentinel)
                );
                writeln!(trace, "raw\t{caller:08x}\t{seed}\t{raw:08x}\t{status}\t{observed:08x}\t{state_word:08x}\t{actual:08x?}").unwrap();
                calls += 1;
                words += 1;
            }
        }
    }
    drop(module);
    drop(restore);
    drop(held);
    writeln!(trace, "success\tcalls={calls}\twords={words}").unwrap();
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
    println!("C177 native calls={calls}, output words={words}");
}
