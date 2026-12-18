// CL01 timing: llvm against llvm-lanes, run at the same time on two pinned P-cores and swapped every round,
// with an llvm/llvm control pair. Thread CPU cycles (QueryThreadCycleTime) and wall time per block are recorded.
// `--versus wide` (CL03) times SSE2 llvm-lanes (as A) against AVX2 llvm-lanes (as B) instead, with an SSE2/SSE2 control.
// `--versus blocks` (CL04) times llvm-lanes without guards (A) against llvm-lanes with them (B); add `--wide` for AVX2 on both.
// CL05 adds the language's self-playing synths, sweep (3, 8 and 16 voices) and synth, and `--versus scalar`: llvm-lanes
// with voices kept scalar (A) against llvm-lanes with them in vectors (B), everything else on in both.
// Usage: cargo run --release --example lanes_bench -- [--rounds N] [--seconds S] [--cores A,B] [--out FILE] [--only a,b] [--versus wide|blocks|scalar|selects] [--wide on]
use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile, host::Instance, lanes::Options, plan::Plan};
use std::{fmt::Write, hint::black_box, path::PathBuf, sync::{Arc, Barrier}, time::Instant};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
}

fn cycles() -> u64 { let mut c = 0; unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c); } c }

/// `notes` note parameters in all, `stride` per voice (on, off, pitch[, velocity]); `active` voices get a note.
struct Workload { name: String, source: String, notes: usize, active: usize, stride: usize }

fn poly(count: usize) -> String {
    include_str!("../tests/fixtures/lanes/poly.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

fn heavy(count: usize) -> String {
    include_str!("../tests/fixtures/lanes/heavy.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

fn pad(count: usize) -> String {
    include_str!("../tests/fixtures/lanes/pad.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

/// The language's sweep.aud (CL05) with `count` voices, its per-voice pitch and LFO-rate lists extended in kind, as in
/// tests/lanes.rs. It plays itself: a chord every two seconds at the default tempo.
fn sweep(count: usize) -> String {
    let shapes = ["low - 12.0", "mid", "high", "low", "mid + 12.0", "high - 12.0", "low + 12.0", "mid - 12.0"];
    let pitch: Vec<&str> = (0..count).map(|k| shapes[k % shapes.len()]).collect();
    let rates: Vec<String> = (0..count).map(|k| format!("{:.2}", 0.21 + 0.06 * k as f32)).collect();
    include_str!("../tests/fixtures/lanes/sweep.aud").replace("voices v: Voice[3];", &format!("voices v: Voice[{count}];"))
        .replace("pitch: [low - 12.0, mid, high], cutoff: cutoff, resonance: resonance, sweep: [0.21, 0.27, 0.33]",
            &format!("pitch: [{}], cutoff: cutoff, resonance: resonance, sweep: [{}]", pitch.join(", "), rates.join(", ")))
}

/// Notes on for `active` voices (on, off, pitch, then velocity where the stride has it); other voices rest.
fn prepare(instance: &mut Instance, workload: &Workload) {
    let stride = workload.stride;
    for voice in 0..workload.notes / stride.max(1) {
        let p = instance.parameters_mut();
        if voice < workload.active {
            p[stride * voice] = 1.0;
            p[stride * voice + 2] = 110.0 * (1.0 + voice as f32 * 0.37);
            if stride == 4 { p[stride * voice + 3] = 0.5; }
        }
    }
}

fn instance(artifact: &Artifact, workload: &Workload) -> Instance {
    let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &artifact.plan, 48000.0, 4096).unwrap() };
    prepare(&mut instance, workload);
    instance
}

/// Renders `frames` through the checked host (its per-block validation and dispatch are inside the timing, on both sides).
fn render(instance: &mut Instance, block: usize, frames: usize) -> (Vec<u32>, f64, f64) {
    let input = vec![0.0f32; block];
    let mut output = vec![0.0f32; block];
    let mut words = Vec::with_capacity(frames);
    let (c0, t0) = (cycles(), Instant::now());
    for _ in 0..frames / block {
        instance.process(&input, &mut output).unwrap();
        words.extend(output.iter().map(|x| x.to_bits()));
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
fn pair(left: &Artifact, right: &Artifact, workload: &Workload, block: usize, frames: usize, cores: (usize, usize)) -> ((f64, f64), (f64, f64)) {
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let run = |artifact: &Artifact, core: usize, barrier: Arc<Barrier>| {
            assert_ne!(unsafe { SetThreadAffinityMask(GetCurrentThread(), 1 << core) }, 0, "pinning to core {core} failed");
            // THREAD_PRIORITY_HIGHEST, process-local: both sides of a pair get the same priority.
            assert_ne!(unsafe { SetThreadPriority(GetCurrentThread(), 2) }, 0, "thread priority failed");
            // One loaded instance per thread: the warm-up faults in code and data that the timed run then reuses.
            let mut module = instance(artifact, workload);
            render(&mut module, block, frames.min(4096));
            barrier.wait();
            let (_, c, t) = render(&mut module, block, frames);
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
    let mut args = std::env::args().skip(1);
    let (mut rounds, mut seconds, mut cores, mut out, mut only) = (8usize, 0.5f64, (4usize, 12usize), PathBuf::from("artifacts/development-CL01/bench.json"), Vec::<String>::new());
    let (mut versus, mut both_wide) = (String::from("llvm"), false);
    while let Some(flag) = args.next() {
        let value = args.next().expect("flag value");
        match flag.as_str() {
            "--rounds" => rounds = value.parse().unwrap(),
            "--seconds" => seconds = value.parse().unwrap(),
            "--cores" => { let (a, b) = value.split_once(',').unwrap(); cores = (a.parse().unwrap(), b.parse().unwrap()); }
            "--out" => out = PathBuf::from(value),
            "--only" => only = value.split(',').map(str::to_owned).collect(),
            "--versus" => { assert!(["wide", "blocks", "scalar", "selects"].contains(&value.as_str()), "--versus takes 'wide', 'blocks', 'scalar' or 'selects'"); versus = value; }
            "--wide" => both_wide = value == "on",
            _ => panic!("unknown flag {flag}"),
        }
    }
    let fixtures = |name: &str| std::fs::read_to_string(format!("{}/tests/fixtures/lanes/{name}.aud", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut workloads: Vec<Workload> = [4usize, 8, 16, 32].iter().map(|&n| Workload { name: format!("poly{n}"), source: poly(n), notes: 4 * n, active: n, stride: 4 }).collect();
    workloads.push(Workload { name: "poly16-2active".into(), source: poly(16), notes: 64, active: 2, stride: 4 });
    workloads.push(Workload { name: "poly16-idle".into(), source: poly(16), notes: 64, active: 0, stride: 4 });
    workloads.push(Workload { name: "poly8-4active".into(), source: poly(8), notes: 32, active: 4, stride: 4 });
    workloads.push(Workload { name: "math_voice".into(), source: std::fs::read_to_string(format!("{}/examples/math_voice.aud", env!("CARGO_MANIFEST_DIR"))).unwrap(), notes: 0, active: 0, stride: 4 });
    for name in ["bell", "drive", "svf", "wah"] { workloads.push(Workload { name: name.into(), source: fixtures(name), notes: 0, active: 0, stride: 4 }); }
    for n in [4usize, 8, 12, 16] { workloads.push(Workload { name: format!("heavy{n}"), source: heavy(n), notes: 4 * n, active: n, stride: 4 }); }
    workloads.push(Workload { name: "heavy16-2active".into(), source: heavy(16), notes: 64, active: 2, stride: 4 });
    for n in [4usize, 8, 16] { workloads.push(Workload { name: format!("pad{n}"), source: pad(n), notes: 3 * n, active: n, stride: 3 }); }
    for n in [3usize, 8, 16] { workloads.push(Workload { name: format!("sweep{n}"), source: sweep(n), notes: 0, active: 0, stride: 4 }); }
    workloads.push(Workload { name: "synth".into(), source: fixtures("synth"), notes: 0, active: 0, stride: 4 });
    let root = std::env::temp_dir().join("mqc-lanes-bench");
    // A is the baseline and B the candidate: llvm and llvm-lanes; with --versus wide, SSE2 and AVX2 llvm-lanes; with
    // --versus blocks, llvm-lanes without and with CL04's guards.
    let base = if both_wide { Options::WIDE } else { Options::ALL };
    let (a_backend, b_backend, a_name, b_name) = match versus.as_str() {
        "wide" => (Backend::LlvmLanes(Options::ALL), Backend::LlvmLanes(Options::WIDE), "sse", "wide"),
        "blocks" => (Backend::LlvmLanes(Options { blocks: false, ..base }), Backend::LlvmLanes(base), "unguarded", "guarded"),
        // CL05: the same backend with and without voices in vectors, for synths whose size llvm's block refuses.
        "scalar" => (Backend::LlvmLanes(Options { lanes: false, ..base }), Backend::LlvmLanes(base), "scalar", "lanes"),
        // CL04's experimental `selects`: every select a guard source (A without, B with).
        "selects" => (Backend::LlvmLanes(base), Backend::LlvmLanes(Options { selects: true, ..base }), "blocks", "selects"),
        _ => (Backend::Llvm, Backend::LlvmLanes(Options::ALL), "llvm", "lanes"),
    };
    let mut json = format!("{{\n  \"protocol\": \"simultaneous pinned pairs, cores swapped per round, {a_name}/{a_name} control\",\n  \"a\": \"{a_name}\", \"b\": \"{b_name}\",\n");
    writeln!(json, "  \"cores\": [{}, {}], \"rounds\": {rounds}, \"seconds\": {seconds},\n  \"results\": [", cores.0, cores.1).unwrap();
    let mut first = true;
    for workload in workloads.iter().filter(|w| only.is_empty() || only.contains(&w.name)) {
        let plan: Plan = compile(&workload.source, None).unwrap();
        let built = |backend: Backend, tag: &str| artifact::build(&plan, backend, &root.join(format!("{}-{tag}", workload.name)), 3);
        let (llvm, lanes) = match (built(a_backend, a_name), built(b_backend, b_name)) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => { println!("{}: build refused: {a_name} {:?} {b_name} {:?}", workload.name, a.err(), b.err()); continue; }
        };
        for (name, artifact) in [(a_name, &llvm), (b_name, &lanes)] {
            if let Ok(report) = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")) {
                if let Some(line) = report.lines().next().filter(|l| l.starts_with("fallback")) { println!("{}: {name}: {line}", workload.name); }
            }
        }
        for block in [32usize, 64, 256] {
            let frames = ((48000.0 * seconds) as usize / block).max(1) * block;
            let (expected, _, _) = render(&mut instance(&llvm, workload), block, frames.min(48000));
            let (actual, _, _) = render(&mut instance(&lanes, workload), block, frames.min(48000));
            assert!(same(&expected, &actual), "{} block {block}: outputs differ; no timing", workload.name);
            let (mut ratio, mut control, mut a_ns, mut b_ns, mut a_cyc, mut b_cyc) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for round in 0..rounds {
                let swapped = round % 2 == 1;
                let ((l_c, l_t), (r_c, r_t)) = if swapped { pair(&lanes, &llvm, workload, block, frames, cores) } else { pair(&llvm, &lanes, workload, block, frames, cores) };
                let ((ac, at), (bc, bt)) = if swapped { ((r_c, r_t), (l_c, l_t)) } else { ((l_c, l_t), (r_c, r_t)) };
                ratio.push(bc / ac); a_ns.push(at); b_ns.push(bt); a_cyc.push(ac); b_cyc.push(bc);
                let ((x, _), (y, _)) = pair(&llvm, &llvm, workload, block, frames, if swapped { (cores.1, cores.0) } else { cores });
                control.push(y / x);
            }
            let (lo, hi) = (ratio.iter().cloned().fold(f64::INFINITY, f64::min), ratio.iter().cloned().fold(0.0, f64::max));
            let (clo, chi) = (control.iter().cloned().fold(f64::INFINITY, f64::min), control.iter().cloned().fold(0.0, f64::max));
            println!("{:>15} block {block:>4}: {a_name} {:7.2} ns {:7.0} cyc | {b_name} {:7.2} ns {:7.0} cyc | {b_name}/{a_name} cycles median {:.3} [{lo:.3}, {hi:.3}] | control {:.3} [{clo:.3}, {chi:.3}]",
                workload.name, median(a_ns.clone()), median(a_cyc.clone()), median(b_ns.clone()), median(b_cyc.clone()), median(ratio.clone()), median(control.clone()));
            if !first { json.push_str(",\n"); }
            first = false;
            write!(json, "    {{\"workload\": \"{}\", \"block\": {block}, \"frames\": {frames}, \"{a_name}_cycles_per_frame\": {:?}, \"{b_name}_cycles_per_frame\": {:?}, \"{a_name}_ns_per_frame\": {:?}, \"{b_name}_ns_per_frame\": {:?}, \"ratio\": {:?}, \"control\": {:?}}}",
                workload.name, a_cyc, b_cyc, a_ns, b_ns, ratio, control).unwrap();
        }
    }
    json.push_str("\n  ]\n}\n");
    if let Some(parent) = out.parent() { std::fs::create_dir_all(parent).unwrap(); }
    std::fs::write(&out, json).unwrap();
    println!("raw results: {}", out.display());
}
