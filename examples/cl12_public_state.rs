//! CL12 (Claude, 2026-11-11): compare this compiler's public module with the LANGUAGE's own module of the same
//! program, both loaded by the language's host and run over the same blocks: every output sample of every channel,
//! and then every word of the two instances' state (header, state slots, parameters, delay write indexes and delay
//! histories). The second comparison holds only if the state has the language's layout, which is what CL12 claims.
//!
//! cl12_public_state SOURCE.aud OUT_DIR SECONDS OPT LANGUAGE_MODULE.dll [llvm|lanes]
//! CL13: the last argument picks the public module's body: the `llvm` block (the default) or the `llvm-lanes` kernel.
//! Exit 0: equal. Exit 2: different (the first difference is printed). Exit 3: one channel. Exit 1: refused.
use musicalqcompiler::{artifact::Backend, public::{self, Storage}};
use musicalqlang::host::Module;
use std::{path::Path, process::ExitCode};

fn run(arguments: &[String]) -> Result<ExitCode, String> {
    let (arguments, lanes) = match arguments {
        [rest @ .., backend] if backend == "lanes" => (rest, true),
        [rest @ .., backend] if backend == "llvm" => (rest, false),
        all => (all, false),
    };
    let [source, out, seconds, opt, language] = arguments else { return Err("usage: cl12_public_state SOURCE.aud OUT_DIR SECONDS OPT LANGUAGE_MODULE.dll [llvm|lanes]".into()) };
    let path = Path::new(source);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let program = musicalqcompiler::compile_program_file(&text, None, path, None)?;
    if program.mono() { println!("one channel"); return Ok(ExitCode::from(3)); }
    let seconds: f64 = seconds.parse().map_err(|_| "SECONDS must be a number")?;
    let opt: u8 = opt.parse().map_err(|_| "OPT must be 0 or 3")?;
    let image = if lanes {
        musicalqcompiler::llvm_lanes::build_public(&program, musicalqcompiler::lanes::Options::ALL, Path::new(out), opt, false, public::LlvmOptions::default())?
    } else { public::build_with_options(&program, Backend::Llvm, Path::new(out), opt, false, Storage::Ssa)? };
    let ours = unsafe { Module::load(&image.dll)? };
    let theirs = unsafe { Module::load(Path::new(language))? };
    let mut a = ours.instance(48000.0, 4096)?;
    let mut b = theirs.instance(48000.0, 4096)?;
    a.check_identity(&program, &image.dll)?;
    b.check_identity(&program, Path::new(language))?;
    if a.channels() != b.channels() { return Err(format!("channel counts differ: {:?} and {:?}", a.channels(), b.channels())); }
    let (inputs, outputs) = a.channels();
    let frames = (seconds * 48000.0) as usize;
    let silence = vec![0.0f32; 4096];
    let (mut at, mut samples) = (0, 0usize);
    // The prepared states must already be equal.
    if a.state_bits() != b.state_bits() { println!("DIFFERENT prepared state"); return Ok(ExitCode::from(2)); }
    while at < frames {
        let count = (frames - at).min(4096);
        let ins: Vec<&[f32]> = (0..inputs).map(|_| &silence[..count]).collect();
        let mut one = vec![vec![0.0f32; count]; outputs];
        let mut two = vec![vec![0.0f32; count]; outputs];
        let status = a.process_channels(&ins, &mut one.iter_mut().map(|channel| channel.as_mut_slice()).collect::<Vec<_>>());
        let other = b.process_channels(&ins, &mut two.iter_mut().map(|channel| channel.as_mut_slice()).collect::<Vec<_>>());
        if status != 0 || other != 0 { return Err(format!("process returned {status} and {other} at frame {at}")); }
        for channel in 0..outputs { for frame in 0..count {
            let (x, y) = (one[channel][frame], two[channel][frame]);
            // NaNs of different payload count as equal, as in the sample differential.
            if x.to_bits() != y.to_bits() && !(x.is_nan() && y.is_nan()) {
                println!("DIFFERENT sample: channel {channel} frame {} holds {:#010x}, the language's {:#010x}", at + frame, x.to_bits(), y.to_bits());
                return Ok(ExitCode::from(2));
            }
            samples += 1;
        }}
        at += count;
        // The whole state after every block: header, state slots, parameters, write indexes, histories.
        if let Some(word) = (0..a.state_bits().len().max(b.state_bits().len())).find(|word| a.state_bits().get(*word) != b.state_bits().get(*word)) {
            let is_nan = |bits: Option<&u32>| bits.is_some_and(|bits| f32::from_bits(*bits).is_nan());
            if !(is_nan(a.state_bits().get(word)) && is_nan(b.state_bits().get(word))) {
                println!("DIFFERENT state word {word} after {at} frames: {:?}, the language's {:?}", a.state_bits().get(word), b.state_bits().get(word));
                return Ok(ExitCode::from(2));
            }
        }
    }
    println!("EQUAL: {samples} samples in {outputs} channels and all {} state words after every block of {frames} frames", a.state_bits().len());
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    run(&arguments).unwrap_or_else(|error| { eprintln!("refused: {error}"); ExitCode::from(1) })
}
