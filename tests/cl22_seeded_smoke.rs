#[path = "support/cl22_gen.rs"]
mod cl22_gen;

use musicalqcompiler::{artifact::{self, Artifact, Backend}, host::{ExecutionMode, Instance}, lanes, llvm,
    plan::{DelayPolicy, Plan}, reference::Evaluator};
use std::path::{Path, PathBuf};

const FRAMES: usize = 6_000;
const SIZE: u32 = 3;
const SEEDS: [u64; 40] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39,
];
const DOCUMENTED_REFUSALS: [&str; 2] = [
    "unsupported compiler feature: delay lowering; no backend fallback",
    "invalid compiler voice metadata 'Main.v': delay state is unsupported",
];
const STACK_PROBE: &str = "generated kernel contains an unsupported call";
const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL22"))
        .join("cl22").join(name)
}

fn same(a: u32, b: u32) -> bool {
    let nan = |w: u32| w & 0x7F80_0000 == 0x7F80_0000 && w & 0x007F_FFFF != 0;
    a == b || (nan(a) && nan(b))
}

fn first_difference(want: &[u32], got: &[u32]) -> Option<usize> {
    if want.len() != got.len() { return Some(want.len().min(got.len())); }
    want.iter().zip(got).position(|(a, b)| !same(*a, *b))
}

fn input(channel: usize, frame: usize) -> f32 {
    let mut x = (frame as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (channel as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    match frame % 997 {
        0 => 0.0,
        1 => -0.0,
        2 => 1.0e-39,
        _ => (x % 20_001) as f32 / 10_000.0 - 1.0,
    }
}

struct Shape { inputs: usize, outputs: usize, mono: bool }

fn shape(plan: &Plan) -> Shape {
    match &plan.channels {
        Some(channels) => Shape { inputs: channels.inputs as usize, outputs: channels.outputs.len(), mono: false },
        None => Shape { inputs: usize::from(plan.has_input), outputs: 1, mono: true },
    }
}

fn reference(plan: &Plan) -> (Vec<u32>, Vec<u32>) {
    let s = shape(plan);
    let mut evaluator = Evaluator::new(plan);
    let mut out = vec![vec![0u32; FRAMES]; s.outputs];
    let mut frame = vec![0.0f32; s.outputs];
    for at in 0..FRAMES {
        if s.mono {
            frame[0] = evaluator.tick(plan, if s.inputs == 1 { input(0, at) } else { 0.0 }, 48000.0);
        } else {
            let inputs: Vec<f32> = (0..s.inputs).map(|channel| input(channel, at)).collect();
            evaluator.tick_channels(plan, &inputs, 48000.0, &mut frame);
        }
        for (channel, value) in frame.iter().enumerate() { out[channel][at] = value.to_bits(); }
    }
    (out.concat(), evaluator.state().iter().map(|word| word.to_bits()).collect())
}

fn run(artifact: &Artifact, plan: &Plan, mode: ExecutionMode, chunks: &[usize]) -> (Vec<u32>, Vec<u32>) {
    let s = shape(plan);
    let mut instance = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(mode);
    let inputs: Vec<Vec<f32>> = (0..s.inputs).map(|channel| (0..FRAMES).map(|at| input(channel, at)).collect()).collect();
    let mut out = vec![vec![f32::from_bits(0x7fc0_1545); FRAMES]; s.outputs];
    let (mut at, mut turn) = (0, 0);
    while at < FRAMES {
        let count = chunks[turn % chunks.len()].min(FRAMES - at);
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
        if s.mono {
            let given: &[f32] = if s.inputs == 1 { &inputs[0][at..at + count] } else { &[] };
            instance.process(given, slices.remove(0)).unwrap();
        } else {
            let given: Vec<&[f32]> = inputs.iter().map(|channel| &channel[at..at + count]).collect();
            instance.process_channels(&given, &mut slices).unwrap();
        }
        at += count;
        turn += 1;
    }
    (out.concat().iter().map(|sample| sample.to_bits()).collect(), instance.state().to_vec())
}

fn build(plan: &Plan, backend: Backend, dir: &Path, opt: u8) -> Result<Artifact, String> {
    match (backend, plan.tables.is_empty()) {
        (Backend::LlvmLanes(options), false) => artifact::build_lanes_tables(plan, options, dir, opt),
        (Backend::Llvm, false) => artifact::build_llvm_tables(plan, dir, opt, llvm::Options::default(), llvm::IntervalDivisions::Legacy),
        _ => artifact::build(plan, backend, dir, opt),
    }
}

#[derive(Default, Debug)]
struct Tally { generated: usize, language_refused: usize, compiler_refused: Vec<(u64, String, String)>, compared: usize, builds: usize, equal_runs: usize,
    output_words: usize, finite_nonzero_words: usize }

fn documented(message: &str) -> bool { DOCUMENTED_REFUSALS.iter().any(|known| message.contains(known)) }

fn probe_depth(line: &str) -> Option<u64> {
    let pattern = "mov\teax, 0x";
    let at = line.find(pattern).map(|at| at + pattern.len())?;
    let digits: String = line[at..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    u64::from_str_radix(&digits, 16).ok()
}

fn only_stack_probes(listing: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(listing).map_err(|error| format!("{}: {error}", listing.display()))?;
    let lines: Vec<&str> = text.lines().collect();
    let mut probes = 0;
    for (at, line) in lines.iter().enumerate() {
        if !line.split_whitespace().any(|part| part == "call" || part == "callq") { continue; }
        match at.checked_sub(1).and_then(|before| probe_depth(lines[before])) {
            Some(depth) if depth >= 4096 => probes += 1,
            _ => return Err(format!("{}: a call that is not a stack probe of a frame of 4096 bytes or more: {line}", listing.display())),
        }
    }
    if probes == 0 { return Err(format!("{}: no call found", listing.display())); }
    Ok(probes)
}

fn refusal_is_documented(error: &str, label: &str, dir: &Path) -> Result<(), String> {
    if documented(error) { return Ok(()); }
    if error.contains(STACK_PROBE) {
        let stem = if label.starts_with("lanes") { "llvm-lanes" } else { "llvm" };
        return only_stack_probes(&dir.join(format!("{stem}.disassembly.txt"))).map(|_| ());
    }
    Err(format!("undocumented refusal: {error}"))
}

fn smoke(seeds: &[u64]) -> Tally {
    let mut tally = Tally::default();
    let mut failures = Vec::new();
    for &seed in seeds {
        tally.generated += 1;
        let source = cl22_gen::generate(seed, SIZE);
        let program = match musicalqlang::compile(&source, None) {
            Ok(program) => program,
            Err(_) => { tally.language_refused += 1; continue; }
        };
        let plan = match Plan::lower_with_delays(&program, DelayPolicy::Ring) {
            Ok(plan) => plan,
            Err(error) => {
                assert!(documented(&error), "seed {seed}: undocumented lowering refusal: {error}\n{source}");
                tally.compiler_refused.push((seed, "lower".into(), error));
                continue;
            }
        };
        let want = reference(&plan);
        tally.compared += 1;
        tally.output_words += want.0.len();
        tally.finite_nonzero_words += want.0.iter().filter(|word| { let value = f32::from_bits(**word); value.is_finite() && value != 0.0 }).count();
        for (label, backend, opt) in [("llvm", Backend::Llvm, 3u8), ("llvm-O0", Backend::Llvm, 0), ("lanes", LANES, 3), ("lanes-O0", LANES, 0)] {
            let dir = directory(&format!("seed{seed}-{label}"));
            let built = match build(&plan, backend, &dir, opt) {
                Ok(built) => built,
                Err(error) => {
                    if let Err(why) = refusal_is_documented(&error, label, &dir) { panic!("seed {seed} {label}: {why}\n{source}"); }
                    tally.compiler_refused.push((seed, label.into(), error));
                    continue;
                }
            };
            tally.builds += 1;
            let mut runs: Vec<(String, ExecutionMode, &[usize])> = vec![
                (format!("{label} block 4096"), ExecutionMode::Block, &[4096]),
                (format!("{label} block 7,61,3,128"), ExecutionMode::Block, &[7, 61, 3, 128]),
            ];
            if label.starts_with("llvm") && shape(&plan).mono { runs.push((format!("{label} tick"), ExecutionMode::Tick, &[4096])); }
            for (name, mode, chunks) in runs {
                let got = run(&built, &plan, mode, chunks);
                match (first_difference(&want.0, &got.0), first_difference(&want.1, &got.1)) {
                    (None, None) => tally.equal_runs += 1,
                    (samples, state) => failures.push(format!("seed {seed} {name}: first sample difference {samples:?}, first state difference {state:?}")),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} runs differ from the reference evaluator:\n{}", failures.len(), failures.join("\n"));
    eprintln!("{tally:?}");
    tally
}

fn quarter(k: usize) -> Tally {
    let tally = smoke(&SEEDS[k * 10..k * 10 + 10]);
    assert!(tally.compared >= 8, "too few programs compared: {tally:?}");
    tally
}

#[test]
fn seeds_0_to_9_equal_the_reference_on_llvm_block_tick_and_lanes() { quarter(0); }

#[test]
fn seeds_10_to_19_equal_the_reference_on_llvm_block_tick_and_lanes() { quarter(1); }

#[test]
fn seeds_20_to_29_equal_the_reference_on_llvm_block_tick_and_lanes() { quarter(2); }

#[test]
fn seeds_30_to_39_equal_the_reference_on_llvm_block_tick_and_lanes() { quarter(3); }

fn fnv(text: &str, mut hash: u64) -> u64 {
    for byte in text.bytes() { hash = (hash ^ byte as u64).wrapping_mul(0x0100_0000_01B3); }
    hash
}

#[test]
fn the_generator_is_deterministic_and_covers_every_shape_it_names() {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    let mut seen: Vec<String> = Vec::new();
    for &seed in &SEEDS {
        let first = cl22_gen::generate_with_features(seed, SIZE);
        assert_eq!(first.source, cl22_gen::generate(seed, SIZE), "seed {seed}");
        hash = fnv(&first.source, hash);
        for feature in first.features { if !seen.contains(&feature) { seen.push(feature); } }
    }
    for wanted in ["tables", "delays", "constant_tap", "computed_tap", "nodes", "voices", "rest", "resting", "voice_index",
        "notes", "params", "per_voice_list", "child_delay", "inputs0", "inputs1", "inputs2", "outputs1", "outputs2", "outputs3"] {
        assert!(seen.iter().any(|feature| feature == wanted), "the fixed seeds never generate {wanted}: {seen:?}");
    }
    let text = (0..300u64).map(|seed| cl22_gen::generate(seed, SIZE)).collect::<String>();
    for operator in ["sqrt(", "abs(", "min(", "max(", "clamp(", "to_i32(", "log2(", " & ", " | ", " ^ ", " << ", " >> ", " >>> ", "(!(",
        "select(", "table_read(", "table_read_wrap(", "table_lerp_wrap(", "table_cycle(", "tap(", "rest when", "resting(", "voice_index()",
        "voice_count()", "note ", "param ", "voices ", "node "] {
        assert!(text.contains(operator), "300 seeds never write {operator}");
    }
    assert_eq!(hash, PINNED, "the generator's output for the fixed seeds changed: campaigns by seed are no longer reproducible (hash {hash:#x})");
}

const PINNED: u64 = 0x27db_2c96_e1ba_256b;
