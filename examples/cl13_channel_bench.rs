// CL13 timing (Claude, 2026-11-11): llvm against llvm-lanes on programs given as source files, multichannel programs
// and ring delays included. The protocol is examples/lanes_bench.rs's, unchanged: the two builds render the same audio
// at the same time on two pinned P-cores, swapped every round, with an llvm/llvm control pair; thread CPU cycles
// (QueryThreadCycleTime) and wall time per frame are recorded. Every program plays itself (inputs are silent), and the
// two builds' outputs are compared on every channel before anything is timed.
// `--versus scalar` times llvm-lanes with voices kept scalar (A) against llvm-lanes with them in vectors (B), everything
// else on in both, with a scalar/scalar control: for synths whose size the llvm block refuses.
// Usage: cargo run --release --example cl13_channel_bench -- [--rounds N] [--seconds S] [--cores A,B] [--out FILE] [--versus scalar] SOURCE.aud...
use musicalqcompiler::{artifact::{self, Artifact, Backend}, host::Instance, lanes::Options, plan::{DelayPolicy, Plan}};
use std::{fmt::Write, hint::black_box, path::PathBuf, sync::{Arc, Barrier}, time::Instant};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
}

fn cycles() -> u64 { let mut c = 0; unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c); } c }

fn instance(artifact: &Artifact) -> Instance { unsafe { Instance::load_prepared(&artifact.dll, &artifact.plan, 48000.0, 4096).unwrap() } }

/// Renders `frames` through the checked host (its per-block validation and dispatch are inside the timing, on both
/// sides): every output channel's words, cycles per frame, nanoseconds per frame.
fn render(instance: &mut Instance, plan: &Plan, block: usize, frames: usize) -> (Vec<u32>, f64, f64) {
    let (inputs, outputs) = plan.channels.as_ref().map_or((usize::from(plan.has_input), 1), |channels| (channels.inputs as usize, channels.outputs.len()));
    let silence = vec![0.0f32; block];
    let mut buffers = vec![vec![0.0f32; block]; outputs];
    let mut words = Vec::with_capacity(frames * outputs);
    let (c0, t0) = (cycles(), Instant::now());
    for _ in 0..frames / block {
        if plan.channels.is_some() {
            let ins: Vec<&[f32]> = (0..inputs).map(|_| silence.as_slice()).collect();
            let mut outs: Vec<&mut [f32]> = buffers.iter_mut().map(|buffer| buffer.as_mut_slice()).collect();
            instance.process_channels(&ins, &mut outs).unwrap();
        } else {
            instance.process(if inputs == 1 { &silence } else { &[] }, &mut buffers[0]).unwrap();
        }
        for buffer in &buffers { words.extend(buffer.iter().map(|x| x.to_bits())); }
    }
    let (c1, t1) = (cycles(), t0.elapsed());
    black_box(&words);
    (words, (c1 - c0) as f64 / frames as f64, t1.as_nanos() as f64 / frames as f64)
}

fn same(a: &[u32], b: &[u32]) -> bool {
    let nan = |w: u32| w & 0x7fff_ffff > 0x7f80_0000;
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y || (nan(*x) && nan(*y)))
}

/// One simultaneous pair: `left` on core A, `right` on core B, same start.
fn pair(left: &Artifact, right: &Artifact, block: usize, frames: usize, cores: (usize, usize)) -> ((f64, f64), (f64, f64)) {
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let run = |artifact: &Artifact, core: usize, barrier: Arc<Barrier>| {
            assert_ne!(unsafe { SetThreadAffinityMask(GetCurrentThread(), 1 << core) }, 0, "pinning to core {core} failed");
            assert_ne!(unsafe { SetThreadPriority(GetCurrentThread(), 2) }, 0, "thread priority failed");
            let mut module = instance(artifact);
            render(&mut module, &artifact.plan, block, frames.min(4096));
            barrier.wait();
            let (_, c, t) = render(&mut module, &artifact.plan, block, frames);
            (c, t)
        };
        let (b1, b2) = (barrier.clone(), barrier);
        let a = scope.spawn(move || run(left, cores.0, b1));
        let b = scope.spawn(move || run(right, cores.1, b2));
        (a.join().unwrap(), b.join().unwrap())
    })
}

fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); let n = v.len(); if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 } }

fn main() {
    let (mut rounds, mut seconds, mut cores, mut out) = (8usize, 0.5f64, (4usize, 12usize), PathBuf::from("artifacts/development-CL13/channel-bench.json"));
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut scalar = false;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--rounds" => rounds = args.next().expect("value").parse().unwrap(),
            "--seconds" => seconds = args.next().expect("value").parse().unwrap(),
            "--cores" => { let value = args.next().expect("value"); let (a, b) = value.split_once(',').unwrap(); cores = (a.parse().unwrap(), b.parse().unwrap()); }
            "--out" => out = PathBuf::from(args.next().expect("value")),
            "--versus" => { assert_eq!(args.next().expect("value"), "scalar", "--versus takes 'scalar'"); scalar = true; }
            flag if flag.starts_with("--") => panic!("unknown flag {flag}"),
            source => sources.push(PathBuf::from(source)),
        }
    }
    let root = std::env::temp_dir().join("mqc-cl13-channel-bench");
    let (a_backend, a_name) = if scalar { (Backend::LlvmLanes(Options { lanes: false, ..Options::ALL }), "scalar") } else { (Backend::Llvm, "llvm") };
    let mut json = format!("{{\n  \"protocol\": \"simultaneous pinned pairs, cores swapped per round, {a_name}/{a_name} control\",\n  \"a\": \"{a_name}\", \"b\": \"lanes\",\n");
    writeln!(json, "  \"cores\": [{}, {}], \"rounds\": {rounds}, \"seconds\": {seconds},\n  \"results\": [", cores.0, cores.1).unwrap();
    let mut first = true;
    for source in &sources {
        let name = source.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(source).unwrap();
        // The command line's default lowering: fixed delays where they are admitted, rings otherwise.
        let plan = match musicalqcompiler::compile_file(&text, None, source, None, DelayPolicy::Ring) {
            Ok(plan) => plan,
            Err(error) => { println!("{name}: not lowered: {error}"); continue; }
        };
        let built = |backend: Backend, tag: &str| artifact::build(&plan, backend, &root.join(format!("{name}-{tag}")), 3);
        let (llvm, lanes) = match (built(a_backend, a_name), built(Backend::LlvmLanes(Options::ALL), "lanes")) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => { println!("{name}: build refused: {a_name} {:?} lanes {:?}", a.err().map(|e| e.lines().next().unwrap_or("").to_owned()), b.err().map(|e| e.lines().next().unwrap_or("").to_owned())); continue; }
        };
        let record = std::fs::read_to_string(lanes.dll.with_extension("lanes.txt")).unwrap_or_default();
        let packed: Vec<&str> = record.lines().filter(|line| line.starts_with("lanes:") || line.starts_with("fallback") || line.starts_with("probe")).collect();
        println!("{name}: {} channels out, {} ring delays; {}", plan.channels.as_ref().map_or(1, |c| c.outputs.len()), plan.delays.len(),
            if packed.is_empty() { "no voices packed".to_owned() } else { packed.join(" | ").chars().take(220).collect() });
        for block in [32usize, 64, 256] {
            let frames = ((48000.0 * seconds) as usize / block).max(1) * block;
            let (expected, _, _) = render(&mut instance(&llvm), &plan, block, frames.min(48000));
            let (actual, _, _) = render(&mut instance(&lanes), &plan, block, frames.min(48000));
            assert!(same(&expected, &actual), "{name} block {block}: outputs differ; no timing");
            let (mut ratio, mut control, mut a_ns, mut b_ns, mut a_cyc, mut b_cyc) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for round in 0..rounds {
                let swapped = round % 2 == 1;
                let ((l_c, l_t), (r_c, r_t)) = if swapped { pair(&lanes, &llvm, block, frames, cores) } else { pair(&llvm, &lanes, block, frames, cores) };
                let ((ac, at), (bc, bt)) = if swapped { ((r_c, r_t), (l_c, l_t)) } else { ((l_c, l_t), (r_c, r_t)) };
                ratio.push(bc / ac); a_ns.push(at); b_ns.push(bt); a_cyc.push(ac); b_cyc.push(bc);
                let ((x, _), (y, _)) = pair(&llvm, &llvm, block, frames, if swapped { (cores.1, cores.0) } else { cores });
                control.push(y / x);
            }
            let (lo, hi) = (ratio.iter().cloned().fold(f64::INFINITY, f64::min), ratio.iter().cloned().fold(0.0, f64::max));
            let (clo, chi) = (control.iter().cloned().fold(f64::INFINITY, f64::min), control.iter().cloned().fold(0.0, f64::max));
            println!("{name:>18} block {block:>4}: {a_name} {:7.2} ns {:7.0} cyc | lanes {:7.2} ns {:7.0} cyc | lanes/{a_name} cycles median {:.3} [{lo:.3}, {hi:.3}] | control {:.3} [{clo:.3}, {chi:.3}]",
                median(a_ns.clone()), median(a_cyc.clone()), median(b_ns.clone()), median(b_cyc.clone()), median(ratio.clone()), median(control.clone()));
            if !first { json.push_str(",\n"); }
            first = false;
            write!(json, "    {{\"workload\": \"{name}\", \"block\": {block}, \"frames\": {frames}, \"{a_name}_cycles_per_frame\": {:?}, \"lanes_cycles_per_frame\": {:?}, \"{a_name}_ns_per_frame\": {:?}, \"lanes_ns_per_frame\": {:?}, \"ratio\": {:?}, \"control\": {:?}}}",
                a_cyc, b_cyc, a_ns, b_ns, ratio, control).unwrap();
        }
    }
    json.push_str("\n  ]\n}\n");
    if let Some(parent) = out.parent() { std::fs::create_dir_all(parent).unwrap(); }
    std::fs::write(&out, json).unwrap();
    println!("raw results: {}", out.display());
}
