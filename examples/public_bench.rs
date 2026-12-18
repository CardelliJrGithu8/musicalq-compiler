// CL06 timing: public `aud` modules, Codex's best public path (A: SSA llvm with interned literals, C016, and recomputed
// copy-out pointers, C018) against public llvm-lanes (B, the same wrapper option), driven through the
// language's pinned public host as a plug-in host would (`aud_process` per block, no events). Same protocol as
// lanes_bench: both run at the same time on two pinned cores, swapped every round, with an A/A control pair; thread
// CPU cycles (QueryThreadCycleTime) and wall time per frame; outputs checked equal before any timing.
// Workloads that public llvm refuses are timed against nothing and reported as lanes alone.
// Usage: cargo run --release --example public_bench -- [--rounds N] [--seconds S] [--cores A,B] [--out FILE] [--only a,b]
use musicalqcompiler::{artifact::Backend, lanes::Options, llvm_lanes, public::{self, LlvmOptions, Storage}};
use musicalqlang::host::Module;
use std::{fmt::Write, hint::black_box, path::{Path, PathBuf}, sync::{Arc, Barrier}, time::Instant};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
}

fn cycles() -> u64 { let mut c = 0; unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c); } c }

/// `stride` note parameters per voice (on, off, pitch[, velocity]), the first `active` voices played; 0 for none.
struct Workload { name: String, source: String, active: usize, stride: usize }

fn fixture(name: &str) -> String { std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lanes").join(format!("{name}.aud"))).unwrap() }
fn voices(source: &str, from: usize, to: usize) -> String { source.replace(&format!("voices v: Voice[{from}];"), &format!("voices v: Voice[{to}];")) }

fn notes(instance: &mut musicalqlang::host::Instance<'_>, workload: &Workload) {
    for voice in 0..workload.active as u32 {
        let base = workload.stride as u32 * voice;
        assert_eq!(instance.set_param(base, 1.0), 0);
        if workload.stride >= 3 { assert_eq!(instance.set_param(base + 2, 110.0 * (1.0 + voice as f32 * 0.37)), 0); }
        if workload.stride == 4 { assert_eq!(instance.set_param(base + 3, 0.5), 0); }
    }
}

/// Renders `frames` in `block`-frame calls through the host; returns the output words and cycles and ns per frame.
fn render(module: &Module, workload: &Workload, block: usize, frames: usize, warm: bool) -> (Vec<u32>, f64, f64) {
    let mut instance = module.instance(48000.0, block as u32).unwrap();
    notes(&mut instance, workload);
    let input: Vec<f32> = (0..block).map(|i| ((i * 7919) % 2003) as f32 / 1001.0 - 1.0).collect();
    let mut output = vec![0.0f32; block];
    let has_input = module.requirements().input_count == 1;
    if warm { for _ in 0..(4096 / block).max(1) { instance.process(has_input.then_some(&input[..]), &mut output); } instance = module.instance(48000.0, block as u32).unwrap(); notes(&mut instance, workload); }
    let mut words = Vec::with_capacity(frames);
    let (c0, t0) = (cycles(), Instant::now());
    for _ in 0..frames / block {
        assert_eq!(instance.process(has_input.then_some(&input[..]), &mut output), 0);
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
fn pair(left: &Path, right: &Path, workload: &Workload, block: usize, frames: usize, cores: (usize, usize)) -> (f64, f64) {
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let run = |dll: &Path, core: usize, barrier: Arc<Barrier>| {
            assert_ne!(unsafe { SetThreadAffinityMask(GetCurrentThread(), 1 << core) }, 0, "pinning to core {core} failed");
            assert_ne!(unsafe { SetThreadPriority(GetCurrentThread(), 2) }, 0, "thread priority failed");
            let module = unsafe { Module::load(dll).unwrap() };
            render(&module, workload, block, 4096.min(frames), true);
            barrier.wait();
            render(&module, workload, block, frames, false).1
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
    let (mut rounds, mut seconds, mut cores, mut out, mut only) = (8usize, 0.5f64, (4usize, 12usize), PathBuf::from("artifacts/development-CL06/public-bench.json"), Vec::<String>::new());
    while let Some(flag) = args.next() {
        let value = args.next().expect("flag value");
        match flag.as_str() {
            "--rounds" => rounds = value.parse().unwrap(),
            "--seconds" => seconds = value.parse().unwrap(),
            "--cores" => { let (a, b) = value.split_once(',').unwrap(); cores = (a.parse().unwrap(), b.parse().unwrap()); }
            "--out" => out = PathBuf::from(value),
            "--only" => only = value.split(',').map(str::to_owned).collect(),
            _ => panic!("unknown flag {flag}"),
        }
    }
    let mut workloads = vec![
        Workload { name: "poly8".into(), source: fixture("poly"), active: 8, stride: 4 },
        Workload { name: "synth".into(), source: fixture("synth"), active: 0, stride: 0 },
        Workload { name: "sweep3".into(), source: fixture("sweep"), active: 0, stride: 0 },
        Workload { name: "pad4".into(), source: voices(&fixture("pad"), 8, 4), active: 4, stride: 3 },
        Workload { name: "wah".into(), source: fixture("wah"), active: 0, stride: 0 },
    ];
    for n in [4usize, 8, 16] { workloads.push(Workload { name: format!("heavy{n}"), source: voices(&fixture("heavy"), 8, n), active: n, stride: 4 }); }
    for n in [8usize, 16] { workloads.push(Workload { name: format!("pad{n}"), source: voices(&fixture("pad"), 8, n), active: n, stride: 3 }); }
    workloads.push(Workload { name: "poly16".into(), source: voices(&fixture("poly"), 8, 16), active: 16, stride: 4 });
    let root = std::env::temp_dir().join("mqc-public-bench");
    let mut json = format!("{{\n  \"protocol\": \"public aud modules through the pinned host; simultaneous pinned pairs, cores swapped per round, llvm/llvm control\",\n  \"cores\": [{}, {}], \"rounds\": {rounds}, \"seconds\": {seconds},\n  \"results\": [", cores.0, cores.1);
    let mut first = true;
    for workload in workloads.iter().filter(|w| only.is_empty() || only.contains(&w.name)) {
        let program = musicalqlang::compile(&workload.source, None).unwrap();
        // Both modules recompute their copy-out pointers; Codex's also interns its literals (llvm-lanes keeps its own).
        let wrapper = LlvmOptions { recompute_copy_pointers: true, ..LlvmOptions::default() };
        let lanes = llvm_lanes::build_public(&program, Options::ALL, &root.join(format!("{}-lanes", workload.name)), 3, false, wrapper).unwrap();
        let best = LlvmOptions { literals: musicalqcompiler::llvm::Literals::Interned, recompute_copy_pointers: true };
        let llvm = public::build_with_llvm_options(&program, Backend::Llvm, &root.join(format!("{}-llvm", workload.name)), 3, false, Storage::Ssa, best);
        let stack = |dll: &Path| { let m = std::fs::read_to_string(dll.with_extension("metadata.json")).unwrap();
            m.split("\"actual_maximum_stack_bytes\":").nth(1).map(|s| s[..s.find(|c: char| !c.is_ascii_digit()).unwrap()].to_owned()).unwrap_or_default() };
        println!("{:>8}: stack, Codex's best path {} bytes, llvm-lanes {} bytes", workload.name,
            llvm.as_ref().map(|a| stack(&a.dll)).unwrap_or_else(|e| format!("refused ({})", e.lines().next().unwrap_or("").chars().take(60).collect::<String>())), stack(&lanes.dll));
        for block in [32usize, 64, 256] {
            let frames = ((48000.0 * seconds) as usize / block).max(1) * block;
            let lane_module = unsafe { Module::load(&lanes.dll).unwrap() };
            let (actual, _, _) = render(&lane_module, workload, block, frames.min(48000), false);
            assert!(actual.iter().any(|w| w & 0x7fff_ffff != 0), "{}: silent", workload.name);
            let Ok(llvm) = &llvm else {
                // No public llvm module to compare with: lanes alone, still on a pinned core.
                let mut alone = Vec::new();
                for _ in 0..rounds { let (x, y) = pair(&lanes.dll, &lanes.dll, workload, block, frames, cores); alone.extend([x, y]); }
                let c = median(alone);
                println!("{:>8} block {block:>4}: public llvm refuses it | lanes {:7.0} cyc", workload.name, c);
                if !first { json.push_str(","); } first = false;
                write!(json, "\n    {{\"workload\": \"{}\", \"block\": {block}, \"llvm\": null, \"lanes_cycles_per_frame\": {c:?}}}", workload.name).unwrap();
                continue;
            };
            let llvm_module = unsafe { Module::load(&llvm.dll).unwrap() };
            let (expected, _, _) = render(&llvm_module, workload, block, frames.min(48000), false);
            assert!(same(&expected, &actual), "{} block {block}: outputs differ; no timing", workload.name);
            let (mut ratio, mut control, mut a_c, mut b_c) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for round in 0..rounds {
                let swapped = round % 2 == 1;
                let (l, r) = if swapped { pair(&lanes.dll, &llvm.dll, workload, block, frames, cores) } else { pair(&llvm.dll, &lanes.dll, workload, block, frames, cores) };
                let (a, b) = if swapped { (r, l) } else { (l, r) };
                ratio.push(b / a); a_c.push(a); b_c.push(b);
                let (x, y) = pair(&llvm.dll, &llvm.dll, workload, block, frames, if swapped { (cores.1, cores.0) } else { cores });
                control.push(y / x);
            }
            let range = |v: &[f64]| (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(0.0, f64::max));
            let ((lo, hi), (clo, chi)) = (range(&ratio), range(&control));
            println!("{:>8} block {block:>4}: llvm {:7.0} cyc | lanes {:7.0} cyc | lanes/llvm median {:.3} [{lo:.3}, {hi:.3}] | control {:.3} [{clo:.3}, {chi:.3}]",
                workload.name, median(a_c.clone()), median(b_c.clone()), median(ratio.clone()), median(control.clone()));
            if !first { json.push_str(","); } first = false;
            write!(json, "\n    {{\"workload\": \"{}\", \"block\": {block}, \"llvm_cycles_per_frame\": {a_c:?}, \"lanes_cycles_per_frame\": {b_c:?}, \"ratio\": {ratio:?}, \"control\": {control:?}}}", workload.name).unwrap();
        }
    }
    json.push_str("\n  ]\n}\n");
    if let Some(parent) = out.parent() { std::fs::create_dir_all(parent).unwrap(); }
    std::fs::write(&out, json).unwrap();
    println!("raw results: {}", out.display());
}
