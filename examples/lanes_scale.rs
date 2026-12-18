// How llvm and llvm-lanes scale with voice count: build time, mq_process_v1 frame and size, and the option set
// llvm-lanes had to fall back to. Deterministic apart from build time; needs no quiet machine.
// Usage: cargo run --release --example lanes_scale -- [poly|heavy] [counts, e.g. 4,8,16] [llvm-max-voices]
use musicalqcompiler::{artifact::{self, Backend}, compile, lanes::Options};
use std::time::Instant;

fn source(name: &str, count: usize) -> String {
    if name == "chain" {
        // `count` states in a shift chain, each scaled: frames grow with the resident state carried in the loop.
        let mut s = String::from("processor Chain {\n    input x: f32;\n    param g: f32 = 0.5;\n");
        for i in 0..count { s.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
        s.push_str(&format!("    output y: f32;\n    process {{\n        y = s{} * g + s0;\n        s0 <- x;\n", count - 1));
        for i in 1..count { s.push_str(&format!("        s{i} <- s{} * 0.999;\n", i - 1)); }
        return s + "    }\n}\n";
    }
    if let Some(shape) = name.strip_prefix("bank") {
        // bank{states}x{taps}: tests/lanes.rs's probe-test voice. State i mixes states i..i-taps+1, each weighted by the
        // voice's note times its own literal; states are resident and weights are hoisted per-voice vectors.
        let (states, taps) = shape.split_once('x').map(|(s, t)| (s.parse::<usize>().unwrap(), t.parse::<usize>().unwrap())).unwrap();
        let mut s = String::from("processor Bank {\n    note on: f32 = 0.0;\n    note k: f32 = 0.5;\n");
        for i in 0..states { s.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
        s.push_str(&format!("    output y: f32;\n    process {{\n        y = s{} * 0.25;\n        s0 <- s0 * k + on;\n", states - 1));
        for i in 1..states {
            let terms: Vec<String> = (0..taps.min(i + 1)).map(|j| format!("s{} * (k * {:.4})", i - j, 0.9 - (i * taps + j) as f64 * 0.0001)).collect();
            s.push_str(&format!("        s{i} <- {};\n", terms.join(" + ")));
        }
        return s + &format!("    }}\n}}\n\nprocessor Group {{\n    voices v: Bank[{count}];\n    output y: f32;\n    process {{\n        y = v();\n    }}\n}}\n");
    }
    let text = std::fs::read_to_string(format!("{}/tests/fixtures/lanes/{name}.aud", env!("CARGO_MANIFEST_DIR"))).unwrap();
    text.replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

/// (frame bytes from the first `sub rsp`, instructions, 16-byte stack accesses) of mq_process_v1.
fn kernel(disassembly: &str) -> (u64, usize, usize) {
    let body: Vec<&str> = disassembly.lines().skip_while(|l| !l.contains("<mq_process_v1>:")).skip(1)
        .take_while(|l| !l.trim().is_empty() && !l.contains(">:")).collect();
    let frame = body.iter().find_map(|l| l.split("sub\trsp, 0x").nth(1).and_then(|h| u64::from_str_radix(h.trim(), 16).ok())).unwrap_or(0);
    let stack16 = body.iter().filter(|l| l.contains("xmmword ptr [rsp")).count();
    (frame, body.len(), stack16)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "heavy".into());
    let counts: Vec<usize> = args.next().unwrap_or_else(|| "4,8,16,24,32".into()).split(',').map(|n| n.parse().unwrap()).collect();
    let llvm_max: usize = args.next().map(|n| n.parse().unwrap()).unwrap_or(16);
    let root = std::env::temp_dir().join("mqc-lanes-scale");
    println!("{:<10} {:<6} {:>7} {:>8} {:>8} {:>8} {:>9}  note", "program", "backend", "values", "frame", "instrs", "stack16", "build s");
    for count in counts {
        let plan = compile(&source(&name, count), None).unwrap();
        let mut backends = vec![("lanes", Backend::LlvmLanes(Options::ALL)), ("wide", Backend::LlvmLanes(Options::WIDE))];
        if count <= llvm_max { backends.insert(0, ("llvm", Backend::Llvm)); }
        for (label, backend) in backends {
            let dir = root.join(format!("{name}{count}-{label}"));
            let start = Instant::now();
            let built = artifact::build(&plan, backend, &dir, 3);
            let seconds = start.elapsed().as_secs_f64();
            let tag = format!("{name}{count}");
            match built {
                Ok(artifact) => {
                    let text = std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).unwrap();
                    let (frame, instructions, stack16) = kernel(&text);
                    let note = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).ok()
                        .and_then(|r| r.lines().next().filter(|l| l.starts_with("fallback")).map(str::to_owned)).unwrap_or_default();
                    println!("{tag:<10} {label:<6} {:>7} {frame:>8} {instructions:>8} {stack16:>8} {seconds:>9.1}  {note}", plan.values.len());
                }
                Err(error) => println!("{tag:<10} {label:<6} {:>7} {:>8} {:>8} {:>8} {seconds:>9.1}  {}", plan.values.len(), "refused", "", "", error.lines().next().unwrap_or("")),
            }
        }
    }
}
