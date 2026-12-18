use musicalqcompiler::llvm_table_audit::{
    audit_lanes_linked_o3, audit_lanes_object_o3, LanesO3LinkedFacts,
};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("../docs/development/C179/lane_wrap.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c179_llvm_table_lanes_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c179/lane_wrap.pe");
const MAP: &str = include_str!("fixtures/c179/lane_wrap.map");
const FACTORY: &str = "build-lanes-01/public-llvm-lanes";
const MAPPED: &str = "map-link/public-llvm-lanes";
const SEEDS: [[i32; 4]; 4] = [
    [-1, -1, -1, -1],
    [i32::MIN, i32::MAX, -3, 2],
    [i32::MAX, i32::MIN + 1, i32::MAX - 1, -1],
    [0, 1, 2, -2],
];

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6LaneWrap")).unwrap()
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
    env::var_os("C179_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &LanesO3LinkedFacts) -> String {
    format!(
        "c179-llvm-lane-table/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn exact_four_lane_image_and_changed_copies() {
    let program = program();
    let object = audit_lanes_object_o3(&program, OBJECT).unwrap();
    let facts = audit_lanes_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(
        object.table_load_offsets_in_lane_order,
        [0x49b, 0x4a1, 0x491, 0x48b]
    );
    assert_eq!(
        (
            facts.table_rva,
            facts.table_bytes,
            facts.maximum_stack_bytes
        ),
        (0x20a0, 12, 152)
    );
    let root = evidence();
    if let Some(root) = &root {
        let image = fs::read(root.join(format!("{MAPPED}.dll"))).unwrap();
        let object = fs::read(root.join(format!("{FACTORY}.obj"))).unwrap();
        let map = fs::read_to_string(root.join(format!("{MAPPED}.map"))).unwrap();
        assert_eq!(
            image,
            fs::read(root.join(format!("{FACTORY}.dll"))).unwrap()
        );
        assert_eq!(image, IMAGE);
        assert_eq!(object, OBJECT);
        assert_eq!(map, MAP);
        let actual = audit_lanes_linked_o3(&program, &object, &image, &map).unwrap();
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
        ("quotient-shuffle", 0x3ed, 0xf0, "quotient shuffles"),
        (
            "signed-correction",
            0x416,
            0xf8,
            "signed-high and truncation",
        ),
        ("range-mask", 0x464, 0xdb, "unsigned range mask"),
        (
            "duplicate-voice",
            0x470,
            0,
            "ordered zero-extending extraction",
        ),
        ("lane0-index", 0x4a0, 0x99, "base/index registers"),
        ("lane1-scale", 0x4a6, 0xd9, "index scale"),
        ("lane2-index", 0x496, 0xb9, "base/index registers"),
        ("lane3-scale", 0x490, 0xf9, "index scale"),
    ] {
        let mut changed = OBJECT.to_vec();
        assert_ne!(changed[0x334 + at], value);
        changed[0x334 + at] = value;
        check(
            name,
            &changed,
            audit_lanes_object_o3(&program, &changed).unwrap_err(),
            expected,
        );
    }
    for (name, at, value, expected) in [
        ("table-base", 0x400 + 0x3ce, 0, "linked REL32 destination"),
        ("changed-bound-word", 0xa80, 3, "linked query constant"),
        ("changed-state-increment", 0xa90, 2, "linked query constant"),
    ] {
        let mut changed = IMAGE.to_vec();
        assert_ne!(changed[at], value);
        changed[at] = value;
        check(
            name,
            &changed,
            audit_lanes_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err(),
            expected,
        );
    }
}

fn state_after(seed: [i32; 4], frames: usize) -> [i32; 4] {
    std::array::from_fn(|lane| {
        seed[lane].wrapping_add((frames as i32).wrapping_mul(lane as i32 + 1))
    })
}

fn sample(seed: [i32; 4], frame: usize) -> u32 {
    let indices = state_after(seed, frame);
    let half_units = indices
        .iter()
        .enumerate()
        .map(|(lane, &index)| [0, 1, -4][index.rem_euclid(3) as usize] * [1, 8, 64, 512][lane])
        .sum::<i32>();
    (half_units as f32 * 0.5).to_bits()
}

#[test]
fn weights_distinguish_all_lane_combinations() {
    let words: std::collections::BTreeSet<_> = (0..81)
        .map(|n| sample([n % 3, (n / 3) % 3, (n / 9) % 3, n / 27], 0))
        .collect();
    assert_eq!(words.len(), 81);
    assert_eq!(sample(SEEDS[0], 0), (-1170.0f32).to_bits());
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "Requires C179 offline admission and a bounded Windows execution plan"]
fn replay_exact_four_lane_image() {
    use musicalqlang::host::Module;
    use std::{
        io::{BufWriter, Read},
        os::windows::fs::OpenOptionsExt,
        ptr,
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

    let root = evidence().expect("C179 evidence directory required");
    let output = PathBuf::from(env::var_os("C179_NATIVE_OUTPUT").expect("native output required"));
    let expected = env::var("C179_ADMISSION_SHA256").expect("approved receipt digest required");
    let path = root.join(format!("{MAPPED}.dll"));
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    let object = fs::read(root.join(format!("{FACTORY}.obj"))).unwrap();
    let map = fs::read_to_string(root.join(format!("{MAPPED}.map"))).unwrap();
    let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
    assert_eq!(
        sha256(&reviewed),
        expected,
        "approved admission digest mismatch before load"
    );
    let program = program();
    let actual = audit_lanes_linked_o3(&program, &object, &image, &map).unwrap();
    assert_eq!(reviewed, receipt(&object, &image, &map, &actual).as_bytes());
    assert_eq!(image, IMAGE);
    assert_eq!(
        image,
        fs::read(root.join(format!("{FACTORY}.dll"))).unwrap()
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
        "c179-native/1\timage={}\tadmission={expected}",
        sha256(&image)
    )
    .unwrap();
    trace.flush().unwrap();

    let restore = Restore(mode());
    let module = unsafe { Module::load(&path) }.unwrap();
    let exports = unsafe { module.exports() };
    let sentinel = 0x7fc0_1795;
    let header = [0x4155_4401, 4096, 0x473b_8000, 0x88c263];
    let mut calls = 0;
    let mut words = 0;
    for caller in [0x1f80u32, 0xdfc0, 0x9fe5] {
        set_mode(caller);
        for split in [false, true] {
            let mut host = module.instance(48000.0, 4096).unwrap();
            host.check_identity(&program, &path).unwrap();
            let chunks: &[usize] = if split { &[0, 1, 3, 4092] } else { &[4096] };
            let mut samples = vec![f32::from_bits(sentinel); 4098];
            let mut begin = 0;
            for &count in chunks {
                let end = begin + count;
                let status = host.process(None, &mut samples[1 + begin..1 + end]);
                let observed = mode();
                let state = state_after(SEEDS[0], end).map(|i| i as u32);
                assert_eq!(
                    (status, observed, host.state_bits()),
                    (0, caller, &[header, state].concat()[..])
                );
                let actual: Vec<_> = samples[1 + begin..1 + end]
                    .iter()
                    .map(|f| f.to_bits())
                    .collect();
                assert!(actual
                    .iter()
                    .copied()
                    .eq((begin..end).map(|i| sample(SEEDS[0], i))));
                assert_eq!(samples[0].to_bits(), sentinel);
                assert!(samples[1 + end..].iter().all(|f| f.to_bits() == sentinel));
                writeln!(trace, "host\t{caller:08x}\t{split}\t{begin}\t{count}\t{status}\t{observed:08x}\t{state:08x?}\t{actual:08x?}").unwrap();
                begin = end;
                calls += 1;
                words += count;
            }
            assert_eq!(begin, 4096);
            drop(host);
            assert_eq!(mode(), caller);
        }

        for (seed_index, seed) in SEEDS.into_iter().enumerate() {
            for frames in [0usize, 1, 9, 4096] {
                let mut bank = [sentinel; 10];
                let state = bank[1..9].as_mut_ptr();
                let prepare = unsafe { (exports.prepare)(state, 32, 48000.0, 4096) };
                assert_eq!(
                    (prepare, mode(), &bank[1..9]),
                    (0, caller, &[header, [u32::MAX; 4]].concat()[..])
                );
                bank[5..9].copy_from_slice(&seed.map(|i| i as u32));
                let mut samples = vec![f32::from_bits(sentinel); frames + 2];
                let status = unsafe {
                    (exports.process)(state, ptr::null(), samples[1..].as_mut_ptr(), frames as u32)
                };
                let observed = mode();
                let committed: [u32; 4] = bank[5..9].try_into().unwrap();
                assert_eq!(
                    (status, observed, &bank[1..5]),
                    (0, caller, header.as_slice())
                );
                assert_eq!(committed, state_after(seed, frames).map(|i| i as u32));
                let actual: Vec<_> = samples.into_iter().map(f32::to_bits).collect();
                assert_eq!((actual[0], actual[frames + 1]), (sentinel, sentinel));
                assert!(actual[1..frames + 1]
                    .iter()
                    .copied()
                    .eq((0..frames).map(|i| sample(seed, i))));
                let release = unsafe { (exports.release)(state) };
                assert_eq!(
                    (release, mode(), bank[0], bank[9]),
                    (0, caller, sentinel, sentinel)
                );
                writeln!(trace, "raw\t{caller:08x}\t{seed_index}\t{frames}\t{status}\t{observed:08x}\t{committed:08x?}\t{actual:08x?}").unwrap();
                calls += 1;
                words += frames;
            }
        }
    }
    drop(module);
    drop(restore);
    drop(held);
    writeln!(trace, "success\tcalls={calls}\twords={words}").unwrap();
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
    println!("C179 native calls={calls}, output words={words}");
}
