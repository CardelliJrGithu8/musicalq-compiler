#![cfg(all(windows, target_arch = "x86_64"))]

use musicalqcompiler::{
    compile_file,
    host::{ExecutionMode, Instance, ParameterEvent},
    module,
    plan::{DelayPolicy, Plan},
    specialize::fold_static_choices,
};
use std::{arch::asm, fs, path::Path};

const INPUT: [f32; 4] = [0.0, 3.0, -1.0, 1.0];
const PCM: [u32; 4] = [0x8000_0000, 0x4040_0000, 0x4040_0000, 0x3f80_0000];
const STATE: [[u32; 3]; 4] = [
    [0x8000_0000, 1, PCM[0]],
    [0x8000_0001, 0, PCM[1]],
    [0x8000_0000, 1, PCM[2]],
    [0x8000_0001, 0, PCM[3]],
];
const EVENTS: [(usize, f32); 3] = [(0, 2.0), (3, 2.0), (3, 0.0)];
const PARTITIONS: [(&str, ExecutionMode, &[usize]); 3] = [
    ("tick", ExecutionMode::Tick, &[1, 2, 3, 4]),
    ("whole", ExecutionMode::Block, &[4]),
    ("split", ExecutionMode::Block, &[1, 3, 4]),
];

fn plans() -> (Plan, Plan) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C319/fixtures");
    let source = root.join("held_input.aud");
    let baseline = compile_file(
        &fs::read_to_string(&source).unwrap(),
        None,
        &source,
        Some(&root),
        DelayPolicy::Fixed,
    )
    .unwrap();
    let candidate = fold_static_choices(&baseline).unwrap().plan;
    (baseline, candidate)
}

fn events(first: usize, end: usize) -> Vec<ParameterEvent> {
    EVENTS
        .iter()
        .filter(|&&(frame, _)| (first..end).contains(&frame))
        .map(|&(frame, value)| ParameterEvent {
            offset: (frame - first) as u32,
            parameter: 0,
            value,
        })
        .collect()
}

#[test]
fn rooted_plan_headers_and_tied_events() {
    let (baseline, candidate) = plans();
    let baseline = module::descriptor(&baseline).unwrap();
    let candidate = module::descriptor(&candidate).unwrap();
    assert_eq!(
        &baseline[..module::HEADER_BYTES],
        &candidate[..module::HEADER_BYTES]
    );
    assert_ne!(baseline, candidate);
    assert_eq!(
        events(3, 4)
            .iter()
            .map(|event| (event.offset, event.value))
            .collect::<Vec<_>>(),
        [(0, 2.0), (0, 0.0)]
    );
}

fn read_mxcsr() -> u32 {
    let mut word = 0u32;
    unsafe { asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags)) };
    word
}

fn write_mxcsr(word: u32) {
    unsafe {
        asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack, readonly, preserves_flags))
    };
}

struct RestoreMxcsr(u32);

impl Drop for RestoreMxcsr {
    fn drop(&mut self) {
        write_mxcsr(self.0);
    }
}

#[test]
#[ignore = "requires C320 admission and a bounded Windows Job"]
fn admitted_rooted_images_preserve_choices() {
    let root = std::env::var_os("MUSICALQ_C320_IMAGES").expect("admitted C319 build root");
    let root = Path::new(&root);
    assert!(root.is_absolute());
    let (baseline, candidate) = plans();
    let _restore = RestoreMxcsr(read_mxcsr());
    for (profile, filename) in [("native", "native.dll"), ("llvm-o3", "llvm.dll")] {
        for (role, plan, crossed) in [
            ("baseline", &baseline, &candidate),
            ("specialized", &candidate, &baseline),
        ] {
            let path = root.join(profile).join(role).join(filename);
            assert_eq!(
                fs::read(path.with_extension("descriptor.bin")).unwrap(),
                module::descriptor(plan).unwrap()
            );
            assert_eq!(
                fs::read_to_string(path.with_extension("plan")).unwrap(),
                plan.dump()
            );
            let error = unsafe { Instance::load_prepared(&path, crossed, 48_000.0, 4) }
                .err()
                .unwrap();
            assert_eq!(error, "module semantic Plan identity mismatch");
            println!("C320 refusal {profile}/{role} semantic-plan-identity");
            let mut host = unsafe { Instance::load_prepared(&path, plan, 48_000.0, 4) }.unwrap();
            for caller in [0x1f80, 0x3f80, 0x5fa0, 0xffc0] {
                for (name, mode, stops) in PARTITIONS {
                    host.reset();
                    host.set_execution_mode(mode);
                    let mut output = [f32::from_bits(0xdead_beef); 4];
                    let mut first = 0;
                    for &end in stops {
                        let events = events(first, end);
                        write_mxcsr(caller);
                        let outcome = host.process_events(
                            &INPUT[first..end],
                            &mut output[first..end],
                            &events,
                        );
                        let restored = read_mxcsr();
                        outcome.unwrap();
                        let observed = output[first..end]
                            .iter()
                            .map(|word| word.to_bits())
                            .collect::<Vec<_>>();
                        assert_eq!(observed, PCM[first..end]);
                        assert_eq!(host.state(), STATE[end - 1]);
                        assert_eq!(restored, caller);
                        println!("C320 run {profile}/{role} {name} {caller:04x} {first} {end} {observed:08x?} {:08x?} {restored:04x}", host.state());
                        first = end;
                    }
                    assert_eq!(first, INPUT.len());
                }
            }
        }
    }
}
