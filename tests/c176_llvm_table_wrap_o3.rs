use musicalqcompiler::llvm_table_audit::{
    audit_wrapped_linked_o3, audit_wrapped_object_o3, WrappedO3LinkedFacts,
};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("../docs/development/C176/wrap.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c176_llvm_table_wrap_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c176/wrap.pe");
const MAP: &str = include_str!("fixtures/c176/wrap.map");
const WORDS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6Wrap")).unwrap()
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
    env::var_os("C176_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &WrappedO3LinkedFacts) -> String {
    format!(
        "c176-llvm-wrapped-table/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn exact_wrapped_tuple_and_changed_copies() {
    let program = program();
    let object = audit_wrapped_object_o3(&program, OBJECT).unwrap();
    let facts = audit_wrapped_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(
        (
            object.table_load_offset,
            object.table_relocation_offset,
            object.modulus
        ),
        (0x392, 0x358, 3)
    );
    assert_eq!(
        (facts.table_rva, facts.table_bytes, facts.table_rip_end_rva),
        (0x2040, 12, 0x135c)
    );
    let root = evidence_root();
    if let Some(root) = &root {
        let factory = root.join("build-wrap-01");
        let mapped = root.join("map-link");
        let object = fs::read(factory.join("public-llvm.obj")).unwrap();
        let image = fs::read(mapped.join("public-llvm.dll")).unwrap();
        let map = fs::read_to_string(mapped.join("public-llvm.map")).unwrap();
        assert_eq!(image, fs::read(factory.join("public-llvm.dll")).unwrap());
        assert_eq!(map, MAP);
        assert_eq!(object, OBJECT);
        assert_eq!(image, IMAGE);
        let actual = audit_wrapped_linked_o3(&program, &object, &image, &map).unwrap();
        retain(
            &root.join("ADMISSION_01.txt"),
            receipt(&object, &image, &map, &actual).as_bytes(),
        );
        fs::create_dir(root.join("controls-01")).unwrap();
    }
    let observe = |name: &str, changed: &[u8], error: String, expected: &str| {
        if let Some(root) = &root {
            retain(&root.join(format!("controls-01/{name}.bin")), changed);
            retain(
                &root.join(format!("controls-01/{name}.txt")),
                error.as_bytes(),
            );
        }
        assert!(error.contains(expected), "{name}: {error}");
    };
    for (name, at, replacement, expected) in [
        ("wrong-multiplier", 0x367, 0x55, "division multiplier"),
        ("wrong-sign-shift", 0x371, 0x3e, "quotient correction"),
        ("wrong-quotient-scale", 0x37a, 0xb6, "three times quotient"),
        ("wrong-remainder-select", 0x388, 4, "remainder correction"),
        ("wrong-bound", 0x38e, 4, "unsigned index bound"),
        ("wrong-load-scale", 0x397, 0xf1, "table index scale"),
        ("wrong-base-addend", 0x358, 1, "REL32 nonzero addend"),
        ("wrong-loop-edge", 0x3ac, 0xb7, "remaining fixed COFF/text"),
    ] {
        let mut changed = OBJECT.to_vec();
        assert_ne!(changed[0x1cc + at], replacement);
        changed[0x1cc + at] = replacement;
        observe(
            name,
            &changed,
            audit_wrapped_object_o3(&program, &changed).unwrap_err(),
            expected,
        );
    }
    let mut changed = IMAGE.to_vec();
    changed[0x400 + 0x358] = 0;
    observe(
        "wrong-linked-base",
        &changed,
        audit_wrapped_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err(),
        "linked REL32 destination",
    );
    let clamped =
        musicalqlang::compile(include_str!("fixtures/c154/clamp.aud"), Some("D6Clamp")).unwrap();
    assert!(audit_wrapped_object_o3(&clamped, OBJECT).is_err());
    assert!(musicalqcompiler::llvm_table_audit::audit_object_o3(&program, OBJECT).is_err());
}

#[test]
fn reciprocal_and_remainder_boundary_model() {
    let mut candidate = 0x7352_86edu32;
    let samples = (0..250_000).map(|_| {
        candidate = candidate.wrapping_mul(1664525).wrapping_add(1013904223);
        candidate as i32
    });
    for n in (i32::MIN..i32::MIN + 5)
        .chain(-7..=7)
        .chain(i32::MAX - 4..=i32::MAX)
        .chain(samples)
    {
        let product = i64::from(n) * 0x5555_5556;
        let quotient = (product >> 32) as i32 + i32::from(product < 0);
        assert_eq!(quotient, n / 3);
        let r = n - 3 * quotient;
        let selected = if r < 0 { r + 3 } else { r };
        assert_eq!(selected, n.rem_euclid(3));
        assert_eq!(
            WORDS[selected as usize],
            musicalqlang::table_resource::read_wrap(&WORDS, n)
        );
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "Requires C176 offline admission and a bounded Windows execution plan"]
fn replay_exact_wrapped_image() {
    use musicalqlang::host::Module;
    use std::{
        io::{BufWriter, Read},
        os::windows::fs::OpenOptionsExt,
        ptr,
    };

    let root = evidence_root().expect("C176 evidence input required");
    let output = PathBuf::from(env::var_os("C176_NATIVE_OUTPUT").expect("native output required"));
    let expected_receipt =
        env::var("C176_ADMISSION_SHA256").expect("approved admission digest required");
    let path = root.join("map-link/public-llvm.dll");
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    let object = fs::read(root.join("build-wrap-01/public-llvm.obj")).unwrap();
    let map = fs::read_to_string(root.join("map-link/public-llvm.map")).unwrap();
    let program = program();
    let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
    assert_eq!(
        sha256(&reviewed),
        expected_receipt,
        "approved admission digest mismatch before load"
    );
    let facts = audit_wrapped_linked_o3(&program, &object, &image, &map).unwrap();
    assert_eq!(reviewed, receipt(&object, &image, &map, &facts).as_bytes());
    assert_eq!(image, IMAGE);
    assert_eq!(
        image,
        fs::read(root.join("build-wrap-01/public-llvm.dll")).unwrap()
    );

    let capture = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    let mut trace = BufWriter::new(capture);
    writeln!(
        trace,
        "c176-native/1\timage={}\tadmission={expected_receipt}",
        sha256(&image)
    )
    .unwrap();
    trace.flush().unwrap();
    let module = unsafe { Module::load(&path) }.unwrap();
    let mut instance = module.instance(48000.0, 4096).unwrap();
    instance.check_identity(&program, &path).unwrap();
    let mut output = [0.0; 9];
    for (begin, end) in [(0, 0), (0, 1), (1, 5), (5, 9)] {
        let status = instance.process(None, &mut output[begin..end]);
        assert_eq!(status, 0);
        assert_eq!(instance.state_bits()[4], (end as i32 - 1) as u32);
        writeln!(
            trace,
            "host\t{begin}\t{end}\t{status}\t{:08x?}",
            output.map(f32::to_bits)
        )
        .unwrap();
    }
    assert_eq!(
        output.map(f32::to_bits),
        [
            WORDS[2], WORDS[0], WORDS[1], WORDS[2], WORDS[0], WORDS[1], WORDS[2], WORDS[0],
            WORDS[1]
        ]
    );
    let exports = unsafe { module.exports() };
    let guard = 0x7fc0_1760;
    let mut words = 9;
    let mut calls = 4;
    for seed in [
        i32::MIN,
        i32::MIN + 1,
        -4,
        -3,
        -2,
        -1,
        0,
        1,
        2,
        i32::MAX - 1,
        i32::MAX,
    ] {
        for frames in [0u32, 1, 3, 7, 4095, 4096] {
            let mut bank = [guard; 7];
            let state = bank[1..6].as_mut_ptr();
            let prepare = unsafe { (exports.prepare)(state, 20, 48000.0, 4096) };
            let preparation = [0x4155_4401, 4096, 0x473b_8000, 0x5e5c3c, u32::MAX];
            assert_eq!((prepare, &bank[1..6]), (0, preparation.as_slice()));
            bank[5] = seed as u32;
            let mut output = vec![f32::from_bits(guard); frames as usize + 2];
            let status =
                unsafe { (exports.process)(state, ptr::null(), output[1..].as_mut_ptr(), frames) };
            let observed_state = bank[5];
            assert_eq!(
                (status, observed_state),
                (0, seed.wrapping_add(frames as i32) as u32)
            );
            assert_eq!(&bank[1..5], &preparation[..4]);
            let actual: Vec<_> = output.into_iter().map(f32::to_bits).collect();
            assert_eq!((actual[0], actual[actual.len() - 1]), (guard, guard));
            assert!(
                actual[1..actual.len() - 1]
                    .iter()
                    .copied()
                    .eq((0..frames)
                        .map(|i| WORDS[seed.wrapping_add(i as i32).rem_euclid(3) as usize]))
            );
            let release = unsafe { (exports.release)(state) };
            assert_eq!((release, bank[0], bank[6]), (0, guard, guard));
            writeln!(trace, "raw\t{seed}\t{frames}\t{prepare}\t{status}\t{release}\t{observed_state:08x}\t{actual:08x?}").unwrap();
            words += frames;
            calls += 1;
        }
    }
    drop(instance);
    drop(module);
    drop(held);
    writeln!(trace, "success\tcalls={calls}\twords={words}").unwrap();
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
    println!("C176 native calls={calls}, output words={words}");
}
