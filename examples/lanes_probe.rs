// Claude's quick cost probe: per-frame cost of a source program on each backend, notes held on.
// Usage: cargo run --release --example lanes_probe -- SOURCE.aud [block] [seconds]
use musicalqcompiler::{artifact::{self, Backend}, compile, host::Instance};
use std::{hint::black_box, path::PathBuf, time::Instant};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().expect("source"));
    let block: usize = args.next().map(|v| v.parse().unwrap()).unwrap_or(256);
    let seconds: f64 = args.next().map(|v| v.parse().unwrap()).unwrap_or(2.0);
    unsafe { SetThreadAffinityMask(GetCurrentThread(), 1 << 4); }
    let source = std::fs::read_to_string(&path).unwrap();
    let plan = compile(&source, None).unwrap();
    println!("{}: {} values, {} states, {} parameters", plan.name, plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len());
    let out = std::env::temp_dir().join("mqc-lanes-probe");
    let frames = (48000.0 * seconds) as usize / block * block;
    let mut reference: Option<Vec<f32>> = None;
    use musicalqcompiler::lanes::Options;
    let ablations = [Options::ALL, Options { lanes: false, ..Options::ALL }, Options { resident: false, ..Options::ALL },
        Options { hoist: false, ..Options::ALL }, Options::with(true, false, false, false), Options { skip: false, ..Options::ALL }];
    let mut backends: Vec<(Backend, u8)> = vec![(Backend::Llvm, 3)];
    backends.extend(ablations.iter().map(|o| (Backend::LlvmLanes(*o), 3)));
    backends.extend([(Backend::Native, 3), (Backend::NativeAllocated, 3)]);
    for (k, (backend, opt)) in backends.into_iter().enumerate() {
        let artifact = artifact::build(&plan, backend, &out.join(format!("{k}-{}-{opt}", backend.name())), opt).unwrap();
        if let Backend::LlvmLanes(options) = backend {
            let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
            println!("  [{}] {}", options.name(), report.lines().filter(|l| !l.starts_with("class") && !l.starts_with("lane state")).collect::<Vec<_>>().join(" | "));
        }
        let mut best = f64::INFINITY;
        let mut rendered = Vec::new();
        for round in 0..5 {
            let mut instance = unsafe { Instance::load_prepared(&artifact.dll, &plan, 48000.0, 4096).unwrap() };
            for (i, p) in instance.parameters_mut().iter_mut().enumerate() {
                // poly.aud-style notes: on, off, pitch, velocity per voice, then shared parameters.
                if plan.parameter_initial.len() > 8 && i < plan.parameter_initial.len() - 5 {
                    let voice = i / 4;
                    *p = match i % 4 { 0 => 1.0, 1 => 0.0, 2 => 110.0 * (1.0 + voice as f32 * 0.37), _ => 0.5 };
                }
            }
            let input = vec![0.0f32; block];
            let mut output = vec![0.0f32; block];
            let mut all = Vec::with_capacity(frames);
            let start = Instant::now();
            for _ in 0..frames / block {
                instance.process(&input, &mut output).unwrap();
                black_box(&output);
                if round == 0 { all.extend_from_slice(&output); }
            }
            let ns = start.elapsed().as_nanos() as f64 / frames as f64;
            if round == 0 { rendered = all; } else { best = best.min(ns); }
        }
        let peak = rendered.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let same = match &reference { None => { reference = Some(rendered.clone()); "reference".to_owned() }
            Some(r) => format!("bit-equal={}", r.iter().zip(&rendered).all(|(a, b)| a.to_bits() == b.to_bits())) };
        println!("{:>17} O{opt} block {block}: {best:8.2} ns/frame  ({:.2}% of a core at 48 kHz)  peak {peak:.4} {same}",
            backend.name(), best * 48000.0 / 1e7);
    }
}
