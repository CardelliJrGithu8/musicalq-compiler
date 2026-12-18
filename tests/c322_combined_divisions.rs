#![cfg(all(windows, target_arch = "x86_64"))]

use musicalqcompiler::{
    compile_file,
    host::{ExecutionMode, Instance, ParameterEvent},
    module,
    plan::{DelayPolicy, Plan},
    reference::Evaluator,
    specialize::fold_static_choices,
};
use std::{arch::asm, fs, path::Path};

const INPUT: [f32; 8] = [0.0, 6000.0, 0.0, -6000.0, 12000.0, 0.0, -12000.0, 0.0];
const PCM: [f32; 8] = [
    0.0, 0.09375, 0.125, 0.03125, 0.0625, -0.0625, -0.125, -0.0625,
];
const STATE: [f32; 8] = [0.25, 0.5, 0.25, 0.0, -0.25, -0.25, -0.25, 0.25];
const PARAM: [f32; 8] = [
    12000.0, 12000.0, -12000.0, -12000.0, -12000.0, 0.0, 0.0, 24000.0,
];
const EVENTS: [(usize, f32); 5] = [
    (0, 12000.0),
    (2, 24000.0),
    (2, -12000.0),
    (5, 0.0),
    (7, 24000.0),
];
const PARTITIONS: [(&str, ExecutionMode, &[usize]); 3] = [
    ("tick", ExecutionMode::Tick, &[1, 2, 3, 4, 5, 6, 7, 8]),
    ("whole", ExecutionMode::Block, &[8]),
    ("split", ExecutionMode::Block, &[2, 5, 7, 8]),
];

fn plans() -> [Plan; 2] {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C322/fixtures");
    let source = root.join("division_mix.aud");
    let ordinary = compile_file(
        &fs::read_to_string(&source).unwrap(),
        None,
        &source,
        Some(&root),
        DelayPolicy::Fixed,
    )
    .unwrap();
    let specialized = fold_static_choices(&ordinary).unwrap().plan;
    [ordinary, specialized]
}

#[test]
fn combined_division_reference_oracle() {
    for plan in plans() {
        let mut eval = Evaluator::new(&plan);
        for frame in 0..INPUT.len() {
            eval.parameters_mut()[0] = PARAM[frame];
            let output = eval.tick(&plan, INPUT[frame], 48_000.0);
            assert_eq!(output.to_bits(), PCM[frame].to_bits());
            assert_eq!(eval.state()[0].to_bits(), STATE[frame].to_bits());
        }
    }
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
#[ignore = "requires all four C322 admitted images and a bounded native launch"]
fn combined_division_native_oracle() {
    let root = std::env::var_os("MUSICALQ_C322_IMAGES").expect("admitted C322 cold build root");
    let root = Path::new(&root);
    assert!(root.is_absolute());
    let plans = plans();
    let _restore = RestoreMxcsr(read_mxcsr());
    for (index, choice) in ["off", "on"].into_iter().enumerate() {
        let plan = &plans[index];
        for policy in ["legacy", "first-frame"] {
            let role = format!("{choice}-{policy}");
            let image = root.join(format!("cold-{role}")).join("out/llvm.dll");
            assert_eq!(
                fs::read(image.with_extension("descriptor.bin")).unwrap(),
                module::descriptor(plan).unwrap()
            );
            assert_eq!(
                fs::read_to_string(image.with_extension("plan")).unwrap(),
                plan.dump()
            );
            let error = unsafe { Instance::load_prepared(&image, &plans[1 - index], 48_000.0, 8) }
                .err()
                .unwrap();
            assert_eq!(error, "module semantic Plan identity mismatch");
            let mut instance =
                unsafe { Instance::load_prepared(&image, plan, 48_000.0, 8) }.unwrap();
            println!("C322 refusal {role} semantic-plan-identity");
            for csr in [0x1f80, 0x3f80, 0x5fa0, 0xffc0] {
                for (label, mode, stops) in PARTITIONS {
                    instance.reset();
                    instance.set_execution_mode(mode);
                    let mut output = [f32::from_bits(0xdead_beef); 8];
                    let mut first = 0;
                    for &end in stops {
                        let events = EVENTS
                            .iter()
                            .filter(|&&(frame, _)| (first..end).contains(&frame))
                            .map(|&(frame, value)| ParameterEvent {
                                offset: (frame - first) as u32,
                                parameter: 0,
                                value,
                            })
                            .collect::<Vec<_>>();
                        write_mxcsr(csr);
                        let result = instance.process_events(
                            &INPUT[first..end],
                            &mut output[first..end],
                            &events,
                        );
                        let restored = read_mxcsr();
                        result.unwrap();
                        assert_eq!(restored, csr);
                        let pcm = output[first..end]
                            .iter()
                            .map(|sample| sample.to_bits())
                            .collect::<Vec<_>>();
                        assert!(pcm
                            .iter()
                            .copied()
                            .eq(PCM[first..end].iter().map(|sample| sample.to_bits())));
                        assert_eq!(instance.state(), [STATE[end - 1].to_bits()]);
                        assert_eq!(instance.parameters()[0].to_bits(), PARAM[end - 1].to_bits());
                        println!("C322 run {role} {label} {csr:04x} {first} {end} {pcm:08x?} {:08x} {:08x} {restored:04x}",
                                 instance.state()[0], instance.parameters()[0].to_bits());
                        first = end;
                    }
                    assert_eq!(first, INPUT.len());
                }
            }
        }
    }
}
