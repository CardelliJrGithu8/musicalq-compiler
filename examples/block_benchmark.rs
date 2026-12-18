use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile, host::{ExecutionMode, Instance}, plan::Plan, reference::{equivalent, Evaluator}, Result, LANGUAGE_REVISION};
use std::{fmt::Write, fs, hint::black_box, path::{Path, PathBuf}, process::Command, time::{Instant, SystemTime, UNIX_EPOCH}};

const RATE: f32 = 48000.0;
const CORRECTNESS_CALLS: usize = 16;
const FRAME_SIZES: [usize; 4] = [7, 63, 127, 4096];

struct Config { pairs: usize, rounds: usize, warmup: usize, directory: PathBuf }
struct Sample { round: usize, pair: usize, first_a: bool, a_ns: u64, b_ns: u64 }

fn config() -> Result<Config> {
    let mut result = Config { pairs: 256, rounds: 3, warmup: 64,
        directory: Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C003/benchmark") };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("missing value after {flag}"))?;
        match flag.as_str() {
            "--pairs" => result.pairs = value.parse().map_err(|_| "invalid --pairs")?,
            "--rounds" => result.rounds = value.parse().map_err(|_| "invalid --rounds")?,
            "--warmup" => result.warmup = value.parse().map_err(|_| "invalid --warmup")?,
            "--out" => result.directory = PathBuf::from(value),
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    if !(16..=1024).contains(&result.pairs) || !(1..=5).contains(&result.rounds) || !(1..=512).contains(&result.warmup) {
        return Err("bounds: --pairs 16..1024, --rounds 1..5, --warmup 1..512".into());
    }
    Ok(result)
}

fn quoted(value: &str) -> String {
    let mut s = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => s.push_str("\\\""), '\\' => s.push_str("\\\\"), '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"), '\t' => s.push_str("\\t"),
            ch if ch < ' ' => write!(s, "\\u{:04x}", ch as u32).unwrap(),
            _ => s.push(ch),
        }
    }
    s.push('"');
    s
}

fn identity(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

fn version(executable: &Path) -> Result<String> {
    let result = Command::new(executable).arg("--version").output().map_err(|e| e.to_string())?;
    if !result.status.success() { return Err(format!("version query failed: {}", executable.display())); }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn summary(mut values: Vec<f64>) -> String {
    if values.is_empty() { return "null".into(); }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let median = if n % 2 == 0 { (values[n / 2 - 1] + values[n / 2]) / 2.0 } else { values[n / 2] };
    let percentile = |p: usize| values[(n * p).div_ceil(100).saturating_sub(1)];
    format!("{{\"count\":{n},\"median\":{median:.6},\"p95\":{:.6},\"p99\":{:.6},\"max\":{:.6}}}", percentile(95), percentile(99), values[n - 1])
}

fn instance(artifact: &Artifact, mode: ExecutionMode) -> Result<Instance> {
    let mut module = unsafe { Instance::load_prepared(&artifact.dll, &artifact.plan, RATE, 4096)? };
    module.set_execution_mode(mode);
    Ok(module)
}

fn input(plan: &Plan, frames: usize) -> Vec<f32> {
    if !plan.has_input { return Vec::new(); }
    let mut seed = 0x839e_5731u32;
    (0..frames).map(|_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) as f32 / 16777216.0) * 2.0 - 1.0
    }).collect()
}

fn correctness(artifact: &Artifact, input: &[f32], frames: usize) -> Result<usize> {
    let mut tick = instance(artifact, ExecutionMode::Tick)?;
    let mut block = instance(artifact, ExecutionMode::Block)?;
    let mut model = Evaluator::new(&artifact.plan);
    let mut tick_output = vec![0.0; frames];
    let mut block_output = vec![0.0; frames];
    for callback in 0..CORRECTNESS_CALLS {
        tick.process(input, &mut tick_output).map_err(|e| e.to_string())?;
        block.process(input, &mut block_output).map_err(|e| e.to_string())?;
        for frame in 0..frames {
            let x = if artifact.plan.has_input { input[frame] } else { 0.0 };
            let expected = model.tick(&artifact.plan, x, RATE);
            if !equivalent(tick_output[frame], expected) || !equivalent(block_output[frame], expected) {
                return Err(format!("correctness mismatch before timing at callback {callback}, frame {frame}"));
            }
        }
        for ((a, b), expected) in tick.state().iter().zip(block.state()).zip(model.state()) {
            if !equivalent(f32::from_bits(*a), *expected) || !equivalent(f32::from_bits(*b), *expected) {
                return Err(format!("state mismatch before timing at callback {callback}"));
            }
        }
    }
    Ok(CORRECTNESS_CALLS * frames)
}

fn timed(module: &mut Instance, input: &[f32], output: &mut [f32]) -> Result<u64> {
    let start = Instant::now();
    let result = module.process(black_box(input), black_box(output));
    let elapsed = start.elapsed().as_nanos();
    result.map_err(|e| e.to_string())?;
    u64::try_from(elapsed).map_err(|_| "timer overflow".into())
}

fn comparison(artifact: &Artifact, input: &[f32], frames: usize, modes: (ExecutionMode, ExecutionMode), name: &str, cfg: &Config) -> Result<String> {
    let mut a = instance(artifact, modes.0)?;
    let mut b = instance(artifact, modes.1)?;
    let mut out_a = vec![0.0; frames];
    let mut out_b = vec![0.0; frames];
    let mut records = Vec::with_capacity(cfg.pairs * cfg.rounds);
    for round in 0..cfg.rounds {
        for pair in 0..cfg.warmup {
            a.reset(); b.reset();
            if (pair + round) % 2 == 0 {
                a.process(input, &mut out_a).map_err(|e| e.to_string())?;
                b.process(input, &mut out_b).map_err(|e| e.to_string())?;
            } else {
                b.process(input, &mut out_b).map_err(|e| e.to_string())?;
                a.process(input, &mut out_a).map_err(|e| e.to_string())?;
            }
        }
        for pair in 0..cfg.pairs {
            a.reset(); b.reset();
            let first_a = (pair + round) % 2 == 0;
            let (a_ns, b_ns) = if first_a {
                (timed(&mut a, input, &mut out_a)?, timed(&mut b, input, &mut out_b)?)
            } else {
                let b_ns = timed(&mut b, input, &mut out_b)?;
                (timed(&mut a, input, &mut out_a)?, b_ns)
            };
            black_box((&out_a, &out_b, a.state(), b.state()));
            records.push(Sample { round, pair, first_a, a_ns, b_ns });
        }
    }
    let name_mode = |mode| match mode { ExecutionMode::Tick => "tick", ExecutionMode::Block => "block" };
    let mut text = format!("{{\"name\":{},\"arm_a\":{},\"arm_b\":{},\"a_callback_ns\":{},\"b_callback_ns\":{},\"paired_b_over_a\":{},\"zero_a_ns_count\":{},\"samples\":[",
        quoted(name), quoted(name_mode(modes.0)), quoted(name_mode(modes.1)),
        summary(records.iter().map(|v| v.a_ns as f64).collect()), summary(records.iter().map(|v| v.b_ns as f64).collect()),
        summary(records.iter().filter(|v| v.a_ns != 0).map(|v| v.b_ns as f64 / v.a_ns as f64).collect()),
        records.iter().filter(|v| v.a_ns == 0).count());
    for (i, sample) in records.iter().enumerate() {
        if i != 0 { text.push(','); }
        write!(text, "{{\"round\":{},\"pair\":{},\"first\":\"{}\",\"a_ns\":{},\"b_ns\":{}}}",
            sample.round, sample.pair, if sample.first_a { "a" } else { "b" }, sample.a_ns, sample.b_ns).unwrap();
    }
    text.push_str("]}");
    Ok(text)
}

fn run() -> Result<()> {
    let cfg = config()?;
    fs::create_dir_all(&cfg.directory).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let unix_seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let rustc_version = version(Path::new("rustc"))?;
    let clang_version = version(&artifact::tool("clang"))?;
    let clock_samples: Vec<u64> = (0..1024).map(|_| {
        let start = Instant::now(); black_box(()); start.elapsed().as_nanos() as u64
    }).collect();
    let cpu = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unavailable".into());
    let mut text = format!("{{\n\"schema\":1,\"started_unix_seconds\":{unix_seconds},\"compiler\":\"musicalqcompiler-{}\",\"language_revision\":{},\"rustc_version\":{},\"clang_version\":{},\"os\":{},\"arch\":{},\"processor_identifier\":{},\"logical_processors_env\":{},\"timer\":\"std::time::Instant; unadjusted per-callback elapsed ns\",\"sample_rate_hz\":48000,\"numerical_policy\":\"strict-f32-ftz-daz-0x9fc0\",\"pairs_per_round\":{},\"rounds\":{},\"warmup_pairs_per_round\":{},\"reset_policy\":\"both states reset outside clock before every pair; parameters remain defaults\",\"events_per_callback\":0,\"percentiles\":\"median averages middle two; p95/p99 nearest rank\",\"affinity\":\"unchanged\",\"thread_priority\":\"unchanged\",\"clock_control_summary_ns\":{},\"clock_control_ns\":[",
        env!("CARGO_PKG_VERSION"), quoted(LANGUAGE_REVISION), quoted(&rustc_version), quoted(&clang_version), quoted(std::env::consts::OS), quoted(std::env::consts::ARCH), quoted(&cpu), quoted(&std::env::var("NUMBER_OF_PROCESSORS").unwrap_or_else(|_| "unavailable".into())),
        cfg.pairs, cfg.rounds, cfg.warmup, summary(clock_samples.iter().map(|v| *v as f64).collect()));
    for (i, value) in clock_samples.iter().enumerate() { if i != 0 { text.push(','); } write!(text, "{value}").unwrap(); }
    text.push_str("],\"identity_hash\":\"FNV-1a-64 noncryptographic; no cryptographic identity claimed\",\"cases\":[\n");
    let workloads = [("gain", include_str!("gain.aud")), ("decay", include_str!("decay.aud")), ("recurrence", include_str!("recurrence.aud"))];
    let mut first_case = true;
    let mut verified_outputs = 0;
    for (workload, source) in workloads {
        let plan = compile(source, None)?;
        for backend in [Backend::Native, Backend::Llvm] {
            let artifact = artifact::build(&plan, backend, &cfg.directory.join(workload).join(backend.name()), 3)?;
            let dll_bytes = fs::read(&artifact.dll).map_err(|e| e.to_string())?;
            for frames in FRAME_SIZES {
                let input = input(&plan, frames);
                let checked = correctness(&artifact, &input, frames)?;
                verified_outputs += checked;
                println!("{workload} {} {frames} frames: {checked} outputs verified before timing", backend.name());
                if !first_case { text.push_str(",\n"); }
                first_case = false;
                write!(text, "{{\"workload\":{},\"backend\":{},\"llvm_opt\":3,\"frames\":{frames},\"plan_values\":{},\"source_fnv1a64\":{},\"input_fnv1a64\":{},\"dll\":{},\"dll_fnv1a64\":{},\"correctness_callbacks\":{CORRECTNESS_CALLS},\"verified_output_frames_per_arm\":{checked},\"comparisons\":[",
                    quoted(workload), quoted(backend.name()), plan.values.len(), quoted(&identity(source.as_bytes())),
                    quoted(&identity(&input.iter().flat_map(|v| v.to_bits().to_le_bytes()).collect::<Vec<_>>())),
                    quoted(&artifact.dll.display().to_string()), quoted(&identity(&dll_bytes))).unwrap();
                let comparisons = [(ExecutionMode::Tick, ExecutionMode::Block, "tick-block"),
                    (ExecutionMode::Tick, ExecutionMode::Tick, "tick-tick-control"),
                    (ExecutionMode::Block, ExecutionMode::Block, "block-block-control")];
                for (i, (a, b, name)) in comparisons.into_iter().enumerate() {
                    if i != 0 { text.push(','); }
                    text.push_str(&comparison(&artifact, &input, frames, (a, b), name, &cfg)?);
                }
                text.push_str("]}");
            }
        }
    }
    write!(text, "\n],\"verified_output_frames_per_arm_total\":{verified_outputs},\"run_elapsed_seconds\":{:.6}}}\n", started.elapsed().as_secs_f64()).unwrap();
    let result = cfg.directory.join("results.json");
    fs::write(&result, text).map_err(|e| e.to_string())?;
    println!("Saved raw callback timings: {}", result.display());
    println!("Run elapsed {:.3} s; interpretation requires A/A controls and C003 experiment limits", started.elapsed().as_secs_f64());
    Ok(())
}

fn main() {
    if let Err(error) = run() { eprintln!("benchmark rejected: {error}"); std::process::exit(1); }
}
