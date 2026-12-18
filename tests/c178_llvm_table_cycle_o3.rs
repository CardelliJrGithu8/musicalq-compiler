use musicalqcompiler::llvm_table_audit::{
    audit_cycle_linked_o3, audit_cycle_object_o3, CycleO3LinkedFacts,
};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("../docs/development/C178/cycle.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c178_llvm_table_cycle_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c178/cycle.pe");
const MAP: &str = include_str!("fixtures/c178/cycle.map");
const CELLS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];
const LITERALS: [(u32, u32); 17] = [
    (0, 0x8000_0000),
    (0x8000_0000, 0x8000_0000),
    (1, 0x8000_0000),
    (0x8000_0001, 0x8000_0000),
    (0x7f80_0000, 0x8000_0000),
    (0xff80_0000, 0x8000_0000),
    (0x7fc0_1780, 0x8000_0000),
    (0x4b00_0000, 0x8000_0000),
    (0xcb00_0000, 0x8000_0000),
    (0x3f80_0000, 0x8000_0000),
    (0xbf80_0000, 0x8000_0000),
    (0x3e80_0000, 0x3ec0_0000),
    (0xbe80_0000, 0xbfc0_0000),
    (0x3f00_0000, 0xbf40_0000),
    (0xbf00_0000, 0xbf40_0000),
    (0x4aff_ffff, 0xbf40_0000),
    (0xcaff_ffff, 0xbf40_0000),
];

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6Cycle")).unwrap()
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
    env::var_os("C178_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &CycleO3LinkedFacts) -> String {
    format!(
        "c178-llvm-cycle-table/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn exact_cycle_profile_and_refusals() {
    let program = program();
    let object = audit_cycle_object_o3(&program, OBJECT).unwrap();
    let facts = audit_cycle_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(object.table_load_offsets, [0x4bf, 0x4c3]);
    assert_eq!(
        (
            facts.table_rva,
            facts.table_bytes,
            facts.maximum_stack_bytes
        ),
        (0x2050, 12, 56)
    );
    assert_eq!(facts.phase_constant_rvas, [0x2040, 0x2048, 0x204c]);
    let root = evidence();
    if let Some(root) = &root {
        let factory = root.join("build-cycle-01");
        let mapped = root.join("map-link");
        let image = fs::read(mapped.join("public-llvm.dll")).unwrap();
        let object = fs::read(factory.join("public-llvm.obj")).unwrap();
        let map = fs::read_to_string(mapped.join("public-llvm.map")).unwrap();
        assert_eq!(image, fs::read(factory.join("public-llvm.dll")).unwrap());
        assert_eq!(image, IMAGE);
        assert_eq!(object, OBJECT);
        assert_eq!(map, MAP);
        let actual = audit_cycle_linked_o3(&program, &object, &image, &map).unwrap();
        retain(
            &root.join("ADMISSION_01.txt"),
            receipt(&object, &image, &map, &actual).as_bytes(),
        );
        fs::create_dir(root.join("controls-01")).unwrap();
    }
    let check = |name: &str, bytes: &[u8], failure: String, expected: &str| {
        if let Some(root) = &root {
            retain(&root.join(format!("controls-01/{name}.bin")), bytes);
            retain(
                &root.join(format!("controls-01/{name}.txt")),
                failure.as_bytes(),
            );
        }
        assert!(failure.contains(expected), "{name}: {failure}");
    };
    for (name, at, value, expected) in [
        ("phase-cutoff", 0x446, 0x4b, "phase normalization"),
        ("magic-index", 0x451, 0x1e, "magic sign-bit index"),
        ("position-alternate", 0x50e, 0x86, "alternate position"),
        ("index-bound", 0x49f, 4, "float-to-index and unsigned guard"),
        ("adjacent-wrap", 0x4bd, 0x44, "adjacent-cell wrap"),
        ("first-load-scale", 0x4c2, 0xd2, "table index scale"),
        (
            "second-load-register",
            0x4c6,
            0x92,
            "table base/index registers",
        ),
    ] {
        let mut changed = OBJECT.to_vec();
        assert_ne!(changed[0x244 + at], value);
        changed[0x244 + at] = value;
        check(
            name,
            &changed,
            audit_cycle_object_o3(&program, &changed).unwrap_err(),
            expected,
        );
    }
    for (name, at, value, expected) in [
        ("table-base", 0x400 + 0x3dd, 0, "linked REL32 destination"),
        ("magic-base", 0x400 + 0x3c6, 0, "linked REL32 destination"),
        ("wrong-phase-word", 0xa43, 0, "linked query constant"),
    ] {
        let mut changed = IMAGE.to_vec();
        assert_ne!(changed[at], value);
        changed[at] = value;
        check(
            name,
            &changed,
            audit_cycle_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err(),
            expected,
        );
    }
}

#[test]
fn literal_phase_boundaries_agree_with_the_reference() {
    for (phase, expected) in LITERALS {
        assert_eq!(
            musicalqlang::table_resource::cycle(&CELLS, f32::from_bits(phase)),
            expected,
            "{phase:08x}"
        );
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "Requires C178 offline admission and a bounded Windows execution plan"]
fn replay_exact_cycle_image() {
    use musicalqlang::{host::Module, table_resource::cycle};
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

    let root = evidence().expect("C178 evidence directory required");
    let output = PathBuf::from(env::var_os("C178_NATIVE_OUTPUT").expect("native output required"));
    let expected_receipt =
        env::var("C178_ADMISSION_SHA256").expect("approved receipt digest required");
    let path = root.join("map-link/public-llvm.dll");
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    let object = fs::read(root.join("build-cycle-01/public-llvm.obj")).unwrap();
    let map = fs::read_to_string(root.join("map-link/public-llvm.map")).unwrap();
    let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
    assert_eq!(
        sha256(&reviewed),
        expected_receipt,
        "approved admission digest mismatch before load"
    );
    let program = program();
    let actual = audit_cycle_linked_o3(&program, &object, &image, &map).unwrap();
    assert_eq!(reviewed, receipt(&object, &image, &map, &actual).as_bytes());
    assert_eq!(image, IMAGE);
    assert_eq!(
        image,
        fs::read(root.join("build-cycle-01/public-llvm.dll")).unwrap()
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
        "c178-native/1\timage={}\tadmission={expected_receipt}",
        sha256(&image)
    )
    .unwrap();
    trace.flush().unwrap();
    let restore = Restore(mode());
    let module = unsafe { Module::load(&path) }.unwrap();
    let inputs: Vec<f32> = LITERALS
        .into_iter()
        .map(|(phase, _)| f32::from_bits(phase))
        .chain((17..4096).scan(0x2829_e137u32, |state, _| {
            *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            Some(f32::from_bits(*state))
        }))
        .collect();
    let expected: Vec<u32> = inputs.iter().map(|&phase| cycle(&CELLS, phase)).collect();
    assert!(expected
        .iter()
        .zip(LITERALS)
        .all(|(&actual, (_, want))| actual == want));
    let sentinel = 0x7fc0_1785;
    let mut calls = 0;
    let mut words = 0;
    for caller in [0x1f80u32, 0xdfc0, 0x9fe5] {
        set_mode(caller);
        let mut host = module.instance(48000.0, 4096).unwrap();
        host.check_identity(&program, &path).unwrap();
        let header = [0x4155_4401, 4096, 0x473b_8000, 0x42be22];
        assert_eq!((host.state_bits(), mode()), (header.as_slice(), caller));
        for split in [false, true] {
            let chunks: &[usize] = if split {
                &[0, 1, 16, 255, 3824]
            } else {
                &[4096]
            };
            let mut output = vec![f32::from_bits(sentinel); 4098];
            let mut begin = 0;
            for &count in chunks {
                let end = begin + count;
                let status =
                    host.process(Some(&inputs[begin..end]), &mut output[1 + begin..1 + end]);
                let observed = mode();
                assert_eq!(
                    (status, observed, host.state_bits()),
                    (0, caller, header.as_slice())
                );
                assert!(output[1 + begin..1 + end]
                    .iter()
                    .map(|x| x.to_bits())
                    .eq(expected[begin..end].iter().copied()));
                assert_eq!(
                    (output[0].to_bits(), output[4097].to_bits()),
                    (sentinel, sentinel)
                );
                assert!(output[1 + end..].iter().all(|x| x.to_bits() == sentinel));
                let captured: Vec<_> = output[1 + begin..1 + end]
                    .iter()
                    .map(|x| x.to_bits())
                    .collect();
                writeln!(trace, "block\t{caller:08x}\t{split}\t{begin}\t{count}\t{status}\t{observed:08x}\t{captured:08x?}").unwrap();
                calls += 1;
                words += count;
                begin = end;
            }
            assert_eq!(begin, 4096);
        }
        drop(host);
        assert_eq!(mode(), caller);
    }
    drop(module);
    drop(restore);
    drop(held);
    writeln!(trace, "success\tcalls={calls}\twords={words}").unwrap();
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
    println!("C178 native calls={calls}, output words={words}");
}
