use musicalqcompiler::llvm_table_audit::{
    audit_event_cycle_linked_o3, audit_event_cycle_object_o3, EventCycleO3LinkedFacts,
};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const SOURCE: &str = include_str!("../docs/development/C180/event_cycle.aud");
const OBJECT: &[u8] = include_bytes!("../src/profiles/c180_llvm_table_event_o3_coff.bin");
const IMAGE: &[u8] = include_bytes!("fixtures/c180/event_cycle.pe");
const MAP: &str = include_str!("fixtures/c180/event_cycle.map");

fn program() -> Program {
    musicalqlang::compile(SOURCE, Some("D6EventCycle")).unwrap()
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
    env::var_os("C180_EVIDENCE").map(PathBuf::from)
}

fn receipt(object: &[u8], image: &[u8], map: &str, facts: &EventCycleO3LinkedFacts) -> String {
    format!(
        "c180-llvm-event-table/1\nsource={}\nobject={}\nimage={}\nmap={}\n{facts:?}\n",
        sha256(SOURCE.as_bytes()),
        sha256(object),
        sha256(image),
        sha256(map.as_bytes())
    )
}

#[test]
fn exact_dual_entry_image_and_changed_copies() {
    let program = program();
    let object = audit_event_cycle_object_o3(&program, OBJECT).unwrap();
    let facts = audit_event_cycle_linked_o3(&program, OBJECT, IMAGE, MAP).unwrap();
    assert_eq!(facts.object, object);
    assert_eq!(object.table_relocation_offsets, [0x360, 0x736]);
    assert_eq!(
        (facts.ordinary_table_load_rvas, facts.event_table_load_rvas),
        ([0x143f, 0x1443], [0x18cd, 0x18d1])
    );
    assert_eq!(
        (
            facts.table_rva,
            facts.table_bytes,
            facts.maximum_stack_bytes
        ),
        (0x2060, 12, 88)
    );
    let root = evidence();
    if let Some(root) = &root {
        let mapped = root.join("map-link");
        let factory = root.join("build-event-01");
        let image = fs::read(mapped.join("public-llvm.dll")).unwrap();
        let object = fs::read(factory.join("public-llvm.obj")).unwrap();
        let map = fs::read_to_string(mapped.join("public-llvm.map")).unwrap();
        assert_eq!(image, fs::read(factory.join("public-llvm.dll")).unwrap());
        assert_eq!(image, IMAGE);
        assert_eq!(object, OBJECT);
        assert_eq!(map, MAP);
        let actual = audit_event_cycle_linked_o3(&program, &object, &image, &map).unwrap();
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
        ("ordinary-index", 0x442, 0xb3, "table base/index registers"),
        ("event-index", 0x8d0, 0x9b, "table base/index registers"),
        ("event-scale", 0x8d4, 0xe3, "table index scale"),
        ("event-parameter", 0x7a0, 0x0c, "event parameter write"),
        (
            "event-bound",
            0x8b1,
            4,
            "event conversion and unsigned bound",
        ),
        ("event-adjacent", 0x8cb, 0x44, "event adjacent index wrap"),
    ] {
        let mut changed = OBJECT.to_vec();
        assert_ne!(changed[0x26c + at], value);
        changed[0x26c + at] = value;
        check(
            name,
            &changed,
            audit_event_cycle_object_o3(&program, &changed).unwrap_err(),
            expected,
        );
    }
    for (name, offset) in [("ordinary-base", 0x360), ("events-base", 0x736)] {
        let mut changed = IMAGE.to_vec();
        assert_ne!(changed[0x400 + offset], 0);
        changed[0x400 + offset] = 0;
        check(
            name,
            &changed,
            audit_event_cycle_linked_o3(&program, OBJECT, &changed, MAP).unwrap_err(),
            "linked REL32 destination",
        );
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "Requires C180 offline admission and a bounded Windows execution plan"]
fn replay_exact_event_cycle_image() {
    use musicalqlang::host::{Event, Module};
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
    fn event(offset: u32, index: u32, value: f32) -> Event {
        Event {
            offset,
            index,
            value,
        }
    }
    const EXPECTED: [u32; 8] = [
        0x3ec0_0000,
        0x3ec0_0000,
        0xbfc0_0000,
        0x8000_0000,
        0x8000_0000,
        0x8000_0000,
        0x8000_0000,
        0xbf40_0000,
    ];

    let root = evidence().expect("C180 evidence directory required");
    let output = PathBuf::from(env::var_os("C180_NATIVE_OUTPUT").expect("native output required"));
    let expected_receipt =
        env::var("C180_ADMISSION_SHA256").expect("approved receipt digest required");
    let path = root.join("map-link/public-llvm.dll");
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    let object = fs::read(root.join("build-event-01/public-llvm.obj")).unwrap();
    let map = fs::read_to_string(root.join("map-link/public-llvm.map")).unwrap();
    let reviewed = fs::read(root.join("ADMISSION_01.txt")).unwrap();
    assert_eq!(
        sha256(&reviewed),
        expected_receipt,
        "approved admission digest mismatch before load"
    );
    let program = program();
    let actual = audit_event_cycle_linked_o3(&program, &object, &image, &map).unwrap();
    assert_eq!(reviewed, receipt(&object, &image, &map, &actual).as_bytes());
    assert_eq!(image, IMAGE);
    assert_eq!(
        image,
        fs::read(root.join("build-event-01/public-llvm.dll")).unwrap()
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
        "c180-native/1\timage={}\tadmission={expected_receipt}",
        sha256(&image)
    )
    .unwrap();
    trace.flush().unwrap();

    let restore = Restore(mode());
    let module = unsafe { Module::load(&path) }.unwrap();
    let req = module.requirements();
    assert_eq!(
        (
            req.state_bytes,
            req.parameter_count,
            req.input_count,
            req.output_count
        ),
        (20, 1, 0, 1)
    );
    let event_req = module.event_requirements().expect("event pair");
    assert_eq!((event_req.event_size, event_req.event_align), (12, 4));
    let events = [
        event(0, 0, 0.25),
        event(2, 0, 0.5),
        event(2, 0, -0.25),
        event(3, 0, 1.0),
        event(5, 0, f32::INFINITY),
        event(7, 0, 0.5),
    ];
    let phases = [
        0.25f32,
        0.25,
        -0.25,
        1.0,
        1.0,
        f32::INFINITY,
        f32::INFINITY,
        0.5,
    ];
    let guard = 0x7fc0_1805;
    let mut calls = 0;
    let mut words = 0;
    let mut refusals = 0;
    for caller in [0x1f80u32, 0xdfc0, 0x9fe5] {
        set_mode(caller);
        let mut host = module.instance(48000.0, 8).unwrap();
        host.check_identity(&program, &path).unwrap();
        let header = [0x4155_4401, 8, 0x473b_8000, 0x5a2ea1];
        for schedule in [&[8u32][..], &[0, 2, 1, 2, 3], &[1, 1, 1, 1, 1, 1, 1, 1]] {
            let retained_phase = host.state_bits()[4];
            assert_eq!((host.reset(), mode()), (0, caller));
            assert_eq!(host.state_bits()[4], retained_phase);
            assert_eq!(
                (host.set_param(0, 0.0), mode(), host.state_bits()[4]),
                (0, caller, 0)
            );
            let mut output = [f32::from_bits(guard); 10];
            let mut begin = 0;
            for &count in schedule {
                let end = (begin + count) as usize;
                let chunk: Vec<_> = events
                    .iter()
                    .filter(|event| event.offset >= begin && event.offset < begin + count)
                    .map(|event| Event {
                        offset: event.offset - begin,
                        ..*event
                    })
                    .collect();
                let status =
                    host.process_events(None, &mut output[1 + begin as usize..1 + end], &chunk);
                let observed = mode();
                let parameter = if end == 0 {
                    0
                } else {
                    phases[end - 1].to_bits()
                };
                assert_eq!(
                    (
                        status,
                        observed,
                        &host.state_bits()[..4],
                        host.state_bits()[4]
                    ),
                    (0, caller, header.as_slice(), parameter)
                );
                let actual = output.map(f32::to_bits);
                assert_eq!(&actual[1..1 + end], &EXPECTED[..end]);
                assert_eq!(actual[0], guard);
                assert!(actual[1 + end..].iter().all(|&word| word == guard));
                writeln!(trace, "event\t{caller:08x}\t{schedule:?}\t{begin}\t{count}\t{status}\t{observed:08x}\t{parameter:08x}\t{actual:08x?}").unwrap();
                begin += count;
                calls += 1;
                words += count;
            }
            assert_eq!(begin, 8);
        }
        assert_eq!(host.reset(), 0);
        for (frame, phase) in phases.into_iter().enumerate() {
            assert_eq!((host.set_param(0, phase), mode()), (0, caller));
            let mut output = [f32::from_bits(guard)];
            let status = host.process(None, &mut output);
            let actual = output[0].to_bits();
            assert_eq!(
                (status, mode(), actual, host.state_bits()[4]),
                (0, caller, EXPECTED[frame], phase.to_bits())
            );
            writeln!(
                trace,
                "ordinary\t{caller:08x}\t{frame}\t{status}\t{:08x}\t{actual:08x}",
                mode()
            )
            .unwrap();
            calls += 1;
            words += 1;
        }
        for (label, bad) in [
            ("end-offset", [event(0, 0, 0.25), event(8, 0, 0.75)]),
            ("late-index", [event(0, 0, 0.25), event(7, 1, 0.75)]),
            ("decreasing", [event(4, 0, 0.25), event(3, 0, 0.75)]),
        ] {
            let before = host.state_bits().to_vec();
            let mut output = [f32::from_bits(guard); 8];
            let status = host.process_events(None, &mut output, &bad);
            assert_eq!(
                (status, mode(), host.state_bits()),
                (4, caller, before.as_slice())
            );
            assert!(output.iter().all(|word| word.to_bits() == guard));
            writeln!(
                trace,
                "refused\t{caller:08x}\t{label}\t{status}\t{:08x}",
                mode()
            )
            .unwrap();
            refusals += 1;
        }
        drop(host);
        assert_eq!(mode(), caller);
    }
    drop(module);
    drop(restore);
    drop(held);
    writeln!(
        trace,
        "success\tcalls={calls}\twords={words}\trefusals={refusals}"
    )
    .unwrap();
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
    println!("C180 native calls={calls}, output words={words}, refusals={refusals}");
}
