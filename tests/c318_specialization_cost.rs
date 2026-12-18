#![cfg(all(windows, target_arch = "x86_64"))]

#[path = "c316_static_choices.rs"]
mod c316;

use musicalqcompiler::{
    host::{Instance, ParameterEvent},
    plan::Plan,
    specialize::fold_static_choices,
};
use std::{path::Path, time::Instant};

const FRAMES: usize = 256;
const BLOCKS: usize = 2048;
const ROUNDS: usize = 24;
const BACKENDS: [(&str, &str); 3] = [
    ("native", "native"),
    ("llvm-o0", "llvm"),
    ("llvm-o3", "llvm"),
];
const STATE: [u32; 4] = [0x8000_0001, 0, 0xcf00_0000, 0x3f80_0000];
const PARAMETERS: [f32; 4] = [2.0, 4.0, 2.0, 0.0];

fn sample_schedule() -> ([f32; FRAMES], [ParameterEvent; 5], [u32; FRAMES]) {
    const INPUTS: [f32; 4] = [3.0, 3.0, -1.0, 1.0];
    // The three patterns recur over each 64-frame interval at thresholds 2, 4, 2, 0.
    const EXPECTED: [[u32; 4]; 4] = [
        [0x8000_0000, 0x8000_0000, 0x7fc1_2345, 0x7fc1_2345],
        [0x7fc1_2345; 4],
        [0x8000_0000, 0x8000_0000, 0x7fc1_2345, 0x7fc1_2345],
        [0x8000_0000, 0x8000_0000, 0x7fc1_2345, 0x8000_0000],
    ];
    (
        std::array::from_fn(|index| INPUTS[index % 4]),
        [
            event(0, PARAMETERS[0]),
            event(64, 1.0),
            event(64, PARAMETERS[1]),
            event(128, PARAMETERS[2]),
            event(192, PARAMETERS[3]),
        ],
        std::array::from_fn(|index| EXPECTED[index / 64][index % 4]),
    )
}

fn event(offset: u32, value: f32) -> ParameterEvent {
    ParameterEvent {
        offset,
        parameter: 0,
        value,
    }
}

#[test]
fn benchmark_input_matches_literal_schedule() {
    let (input, events, literal) = sample_schedule();
    let mut threshold = 2.0;
    let mut events = events.into_iter().peekable();
    for (index, sample) in input.into_iter().enumerate() {
        while let Some(event) = events.next_if(|event| event.offset as usize == index) {
            threshold = event.value;
        }
        assert_eq!(
            literal[index],
            if sample > threshold {
                0x8000_0000
            } else {
                0x7fc1_2345
            }
        );
    }
    assert!(events.next().is_none());
}

struct Arm {
    instance: Instance,
    output: [f32; FRAMES],
}

impl Arm {
    fn prepare(path: &Path, plan: &Plan) -> Self {
        Self {
            instance: unsafe { Instance::load_prepared(path, plan, 48000.0, FRAMES) }.unwrap(),
            output: [0.0; FRAMES],
        }
    }

    fn measure(
        &mut self,
        blocks: usize,
        input: &[f32],
        events: &[ParameterEvent],
        expected: &[u32],
    ) -> u128 {
        self.instance.reset();
        self.output.fill(f32::from_bits(0xdead_beef));
        let start = Instant::now();
        for _ in 0..blocks {
            self.instance
                .process_events(input, &mut self.output, events)
                .unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        assert!(elapsed > 0);
        for (observed, expected) in self.output.iter().zip(expected) {
            assert_eq!(observed.to_bits(), *expected);
        }
        assert_eq!(self.instance.state(), STATE);
        elapsed
    }
}

#[test]
#[ignore = "requires admitted C316 images and a bounded timing launch"]
fn measure_admitted_specialization_pairs() {
    let root = std::env::var_os("MUSICALQ_C318_IMAGES").expect("exact admitted image root");
    let root = Path::new(&root);
    let trial: usize = std::env::var("MUSICALQ_C318_TRIAL")
        .unwrap()
        .parse()
        .unwrap();
    assert!(root.is_absolute() && trial < 3);
    let plan = c316::fixture(false);
    let specialized = fold_static_choices(&plan).unwrap().plan;
    let (input, events, expected) = sample_schedule();
    let mut groups = Vec::new();
    for (backend, filename) in BACKENDS {
        let path = root.join(backend);
        let baseline = path.join("baseline").join(format!("{filename}.dll"));
        let candidate = path.join("specialized").join(format!("{filename}.dll"));
        groups.push((
            backend,
            "candidate",
            Arm::prepare(&baseline, &plan),
            Arm::prepare(&candidate, &specialized),
        ));
        groups.push((
            backend,
            "control",
            Arm::prepare(&baseline, &plan),
            Arm::prepare(&baseline, &plan),
        ));
    }
    for (_, _, a, b) in &mut groups {
        a.measure(64, &input, &events, &expected);
        b.measure(64, &input, &events, &expected);
    }
    // Each round rotates group order. Alternating arm order balances the same
    // timing sequence in both directions within every process.
    for round in 0..ROUNDS {
        for index in 0..groups.len() {
            let slot = (index + round + 2 * trial) % groups.len();
            let (backend, kind, a, b) = &mut groups[slot];
            let first_a = (round + trial + slot) % 2 == 0;
            let (a_ns, b_ns) = if first_a {
                (
                    a.measure(BLOCKS, &input, &events, &expected),
                    b.measure(BLOCKS, &input, &events, &expected),
                )
            } else {
                let b_ns = b.measure(BLOCKS, &input, &events, &expected);
                (a.measure(BLOCKS, &input, &events, &expected), b_ns)
            };
            let first = if first_a { 'a' } else { 'b' };
            println!("C318 {trial} {round} {backend} {kind} {first} {a_ns} {b_ns}");
        }
    }
}
