#[path = "support/cl22_gen.rs"]
mod cl22_gen;

use musicalqcompiler::{artifact::{self, Artifact, Backend}, host::{ExecutionMode, Instance}, lanes, llvm, plan::{DelayPolicy, Plan}, reference::Evaluator};
use std::path::{Path, PathBuf};

const FRAMES: usize = 6_000;
const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);
fn plan(seed: u64) -> Plan {
    let program = musicalqlang::compile(&cl22_gen::generate(seed, 3), None).unwrap_or_else(|error| panic!("seed {seed}: {error}"));
    Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap_or_else(|error| panic!("seed {seed}: {error}"))
}

const REMEDY: &str = "try --llvm-literals interned, or --backend llvm-lanes";

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL24"))
        .join("cl24").join(name)
}

fn input(channel: usize, frame: usize) -> f32 {
    ((frame * 7 + channel * 13) % 101) as f32 / 50.0 - 1.0
}

fn channels(plan: &Plan) -> (usize, usize, bool) {
    match &plan.channels {
        Some(channels) => (channels.inputs as usize, channels.outputs.len(), false),
        None => (usize::from(plan.has_input), 1, true),
    }
}

fn reference(plan: &Plan) -> (Vec<u32>, Vec<u32>) {
    let (inputs, outputs, mono) = channels(plan);
    let mut evaluator = Evaluator::new(plan);
    let mut out = vec![vec![0u32; FRAMES]; outputs];
    let mut frame = vec![0.0f32; outputs];
    for at in 0..FRAMES {
        if mono {
            frame[0] = evaluator.tick(plan, if inputs == 1 { input(0, at) } else { 0.0 }, 48000.0);
        } else {
            let given: Vec<f32> = (0..inputs).map(|channel| input(channel, at)).collect();
            evaluator.tick_channels(plan, &given, 48000.0, &mut frame);
        }
        for (channel, value) in frame.iter().enumerate() { out[channel][at] = value.to_bits(); }
    }
    (out.concat(), evaluator.state().iter().map(|word| word.to_bits()).collect())
}

fn run(artifact: &Artifact, plan: &Plan) -> (Vec<u32>, Vec<u32>) {
    let (inputs, outputs, mono) = channels(plan);
    let mut instance = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(ExecutionMode::Block);
    let given: Vec<Vec<f32>> = (0..inputs).map(|channel| (0..FRAMES).map(|at| input(channel, at)).collect()).collect();
    let mut out = vec![vec![f32::from_bits(0x7fc0_1545); FRAMES]; outputs];
    for at in (0..FRAMES).step_by(1000) {
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + 1000]).collect();
        if mono {
            let one: &[f32] = if inputs == 1 { &given[0][at..at + 1000] } else { &[] };
            instance.process(one, slices.remove(0)).unwrap();
        } else {
            let all: Vec<&[f32]> = given.iter().map(|channel| &channel[at..at + 1000]).collect();
            instance.process_channels(&all, &mut slices).unwrap();
        }
    }
    (out.concat().iter().map(|sample| sample.to_bits()).collect(), instance.state().to_vec())
}

fn same(want: &(Vec<u32>, Vec<u32>), got: &(Vec<u32>, Vec<u32>)) -> bool {
    let nan = |w: u32| w & 0x7F80_0000 == 0x7F80_0000 && w & 0x007F_FFFF != 0;
    let words = |a: &[u32], b: &[u32]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y || (nan(*x) && nan(*y)));
    words(&want.0, &got.0) && words(&want.1, &got.1)
}

fn listed_allocation(dir: &Path) -> u64 {
    let text = std::fs::read_to_string(dir.join("llvm.disassembly.txt")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    lines.windows(3).filter(|w| w[1].contains("\tcall") && w[2].contains("\tsub\trsp, rax")).filter_map(|w| {
        let at = w[0].find("mov\teax, 0x")? + "mov\teax, 0x".len();
        u64::from_str_radix(&w[0][at..].chars().take_while(|c| c.is_ascii_hexdigit()).collect::<String>(), 16).ok()
    }).max().expect("no probe in the listing")
}

fn stated_allocation(error: &str) -> u64 {
    let at = error.find("the stack probe of a frame allocation of ").unwrap_or_else(|| panic!("no frame size in: {error}"))
        + "the stack probe of a frame allocation of ".len();
    error[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap()
}

#[test]
fn a_small_program_with_a_frame_past_one_page_is_told_its_size_and_what_to_try() {
    for seed in [4u64, 6] {
        let plan = plan(seed);
        assert!(plan.values.len() < 4096, "seed {seed}: {} values; this test is about small programs", plan.values.len());
        assert!(plan.tables.is_empty(), "seed {seed} has tables");
        let want = reference(&plan);
        let dir = directory(&format!("seed{seed}-O3"));
        let error = artifact::build(&plan, Backend::Llvm, &dir, 3).err().unwrap_or_else(|| panic!("seed {seed}: the -O3 block built; pick a seed whose frame passes a page"));
        assert!(error.starts_with("generated kernel contains an unsupported call (the stack probe of a frame allocation of "), "seed {seed}: {error}");
        assert!(error.contains(REMEDY) && !error.contains("--llvm-opt 3"), "seed {seed}: {error}");
        let size = stated_allocation(&error);
        assert!(size >= 4096, "seed {seed}: {size}");
        assert_eq!(size, listed_allocation(&dir), "seed {seed}: the size said is the listing's");
        let interned = artifact::build_with_literals(&plan, Backend::Llvm, &directory(&format!("seed{seed}-interned")), 3, llvm::Literals::Interned)
            .unwrap_or_else(|error| panic!("seed {seed} interned: {error}"));
        assert!(same(&want, &run(&interned, &plan)), "seed {seed}: interned literals differ from the reference");
        let lanes = artifact::build(&plan, LANES, &directory(&format!("seed{seed}-lanes")), 3).unwrap_or_else(|error| panic!("seed {seed} lanes: {error}"));
        assert!(same(&want, &run(&lanes, &plan)), "seed {seed}: lanes differ from the reference");
    }
}

#[test]
fn at_o0_the_hint_also_names_o3() {
    let plan = plan(4);
    let dir = directory("seed4-O0");
    let error = artifact::build(&plan, Backend::Llvm, &dir, 0).err().expect("seed 4 at -O0 built");
    assert!(error.contains("try --llvm-literals interned, or --backend llvm-lanes, or --llvm-opt 3)"), "{error}");
    assert_eq!(stated_allocation(&error), listed_allocation(&dir));
}

#[test]
fn interned_literals_past_one_page_are_told_only_of_lanes() {
    let plan = plan(412);
    assert!(plan.values.len() < 4096, "{} values", plan.values.len());
    let want = reference(&plan);
    for opt in [3u8, 0] {
        let dir = directory(&format!("seed412-interned-O{opt}"));
        let error = artifact::build_with_literals(&plan, Backend::Llvm, &dir, opt, llvm::Literals::Interned).err()
            .unwrap_or_else(|| panic!("seed 412 interned O{opt} built; pick a seed whose interned frame passes a page"));
        let remedy = if opt == 0 { "try --backend llvm-lanes, or --llvm-opt 3)" } else { "try --backend llvm-lanes)" };
        assert!(error.contains(remedy) && !error.contains("--llvm-literals interned"), "O{opt}: {error}");
        assert_eq!(stated_allocation(&error), listed_allocation(&dir), "O{opt}");
    }
    let lanes = artifact::build(&plan, LANES, &directory("seed412-lanes"), 3).unwrap_or_else(|error| panic!("seed 412 lanes: {error}"));
    assert!(same(&want, &run(&lanes, &plan)), "seed 412: lanes differ from the reference");
}
