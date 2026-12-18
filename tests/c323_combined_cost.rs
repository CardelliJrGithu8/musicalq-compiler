#![cfg(all(windows, target_arch = "x86_64"))]

use musicalqcompiler::{
    compile_file,
    host::{Instance, ParameterEvent},
    module,
    plan::{DelayPolicy, Plan},
    reference::Evaluator,
    specialize::fold_static_choices,
};
use std::{arch::asm, fs, path::Path, time::Instant};

const RATE: f32 = 48_000.0;
const BLOCK_SIZES: [usize; 2] = [64, 1024];
const FRAMES_PER_SAMPLE: usize = 262_144;
const ROUNDS: usize = 20;
const CALLER_MXCSR: u32 = 0x3f80;
const ARM_NAMES: [&str; 5] = ["baseline", "first-frame", "literal", "both", "control"];
const BUILDS: [(&str, usize); 5] = [
    ("off-legacy", 0),
    ("off-first-frame", 0),
    ("on-legacy", 1),
    ("on-first-frame", 1),
    ("off-legacy", 0),
];

fn plans() -> [Plan; 2] {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C322/fixtures");
    let source = root.join("division_mix.aud");
    let baseline = compile_file(
        &fs::read_to_string(&source).unwrap(),
        None,
        &source,
        Some(&root),
        DelayPolicy::Fixed,
    )
    .unwrap();
    let specialized = fold_static_choices(&baseline).unwrap().plan;
    [baseline, specialized]
}

struct Schedule {
    input: Vec<f32>,
    expected: Vec<u32>,
    events: [ParameterEvent; 2],
}

impl Schedule {
    fn new(frames: usize) -> Self {
        assert!(BLOCK_SIZES.contains(&frames));
        let halfway = frames / 2;
        let mut input = Vec::with_capacity(frames);
        let mut expected = Vec::with_capacity(frames);
        for frame in 0..frames {
            let sign = if frame % 2 == 0 { 1i32 } else { -1 };
            let quarters = frame.min(frames - frame) as i32;
            input.push((sign * 6000) as f32);
            expected.push(((quarters * 2 + sign) as f32 / 32.0).to_bits());
        }
        let events = [
            ParameterEvent {
                offset: 0,
                parameter: 0,
                value: 12000.0,
            },
            ParameterEvent {
                offset: halfway as u32,
                parameter: 0,
                value: -12000.0,
            },
        ];
        Self {
            input,
            expected,
            events,
        }
    }
}

fn arm_at(round: usize, trial: usize, slot: usize) -> usize {
    let rotation = (round / 2 + trial) % ARM_NAMES.len();
    let position = if (round + trial) % 2 == 0 {
        slot
    } else {
        ARM_NAMES.len() - 1 - slot
    };
    (rotation + position) % ARM_NAMES.len()
}

#[test]
fn exact_schedule_and_balanced_orders() {
    for plan in plans() {
        for frames in BLOCK_SIZES {
            let schedule = Schedule::new(frames);
            let mut eval = Evaluator::new(&plan);
            for _ in 0..2 {
                for (frame, sample) in schedule.input.iter().enumerate() {
                    for event in &schedule.events {
                        if event.offset as usize == frame {
                            eval.parameters_mut()[0] = event.value;
                        }
                    }
                    assert_eq!(
                        eval.tick(&plan, *sample, RATE).to_bits(),
                        schedule.expected[frame]
                    );
                }
                assert_eq!(eval.state()[0].to_bits(), 0);
            }
        }
    }
    for trial in 0..3 {
        let mut slots = [[0usize; 5]; 5];
        for round in 0..ROUNDS {
            for (slot, histogram) in slots.iter_mut().enumerate() {
                histogram[arm_at(round, trial, slot)] += 1;
            }
        }
        assert_eq!(slots, [[4; 5]; 5]);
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

struct Arm {
    host: Instance,
    output: Vec<f32>,
}

impl Arm {
    fn prepare(root: &Path, label: &str, plan: &Plan, frames: usize) -> Self {
        let image = root.join(format!("cold-{label}/out/llvm.dll"));
        assert_eq!(
            fs::read(image.with_extension("descriptor.bin")).unwrap(),
            module::descriptor(plan).unwrap()
        );
        assert_eq!(
            fs::read_to_string(image.with_extension("plan")).unwrap(),
            plan.dump()
        );
        let host = unsafe { Instance::load_prepared(&image, plan, RATE, frames) }.unwrap();
        Self {
            host,
            output: vec![0.0; frames],
        }
    }

    fn run(&mut self, schedule: &Schedule, blocks: usize) -> u128 {
        self.host.reset();
        self.output.fill(f32::from_bits(0xdead_beef));
        write_mxcsr(CALLER_MXCSR);
        let start = Instant::now();
        for _ in 0..blocks {
            self.host
                .process_events(&schedule.input, &mut self.output, &schedule.events)
                .unwrap();
        }
        let nanos = start.elapsed().as_nanos();
        let mxcsr = read_mxcsr();
        assert!(nanos > 0 && mxcsr == CALLER_MXCSR);
        assert!(self
            .output
            .iter()
            .map(|sample| sample.to_bits())
            .eq(schedule.expected.iter().copied()));
        assert_eq!(self.host.state(), [0]);
        assert_eq!(self.host.parameters()[0].to_bits(), (-12000.0f32).to_bits());
        nanos
    }
}

#[test]
#[ignore = "requires exact C322 admitted images and a bounded C323 benchmark plan"]
fn measure_combined_passes() {
    let root = std::env::var_os("MUSICALQ_C323_IMAGES").expect("admitted C322 build root");
    let root = Path::new(&root);
    let trial: usize = std::env::var("MUSICALQ_C323_TRIAL")
        .unwrap()
        .parse()
        .unwrap();
    assert!(root.is_absolute() && trial < 3);
    let plans = plans();
    let schedules = BLOCK_SIZES.map(Schedule::new);
    let _restore = RestoreMxcsr(read_mxcsr());
    let mut banks = BLOCK_SIZES
        .map(|frames| BUILDS.map(|(label, plan)| Arm::prepare(root, label, &plans[plan], frames)));
    for (schedule, bank) in schedules.iter().zip(&mut banks) {
        for arm in bank {
            arm.run(schedule, 64);
        }
    }
    for round in 0..ROUNDS {
        for block_slot in 0..BLOCK_SIZES.len() {
            let kind = (round + trial + block_slot) % BLOCK_SIZES.len();
            let frames = BLOCK_SIZES[kind];
            let blocks = FRAMES_PER_SAMPLE / frames;
            for slot in 0..ARM_NAMES.len() {
                let arm = arm_at(round, trial, slot);
                let nanos = banks[kind][arm].run(&schedules[kind], blocks);
                println!(
                    "C323 {trial} {round} {frames} {slot} {} {blocks} {nanos}",
                    ARM_NAMES[arm]
                );
            }
        }
    }
}
