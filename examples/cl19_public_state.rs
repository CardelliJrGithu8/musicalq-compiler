//! CL19 (Claude, 2026-11-15): `cl14_public_state` through the public TABLE factories (`public::build_tables`,
//! `llvm_lanes::build_public_tables`), so that a ONE-CHANNEL program with tables can be compared with the language's own
//! module. Everything else is that tool, word for word; its own header follows.
//!
//! CL14 (Claude, 2026-11-12): compare this compiler's public module of a ONE-CHANNEL program that has ring delays
//! with the LANGUAGE's own module of the same program, both loaded by the language's host and run over the same
//! blocks: every output sample, and then every word of the two instances' state (header, state slots, parameters,
//! delay write indexes and delay histories). The state comparison holds only if the state has the language's
//! layout, which is what CL14 claims for these programs.
//!
//! cl14_public_state SOURCE.aud OUT_DIR SECONDS OPT LANGUAGE_MODULE.dll llvm|lanes plain|events
//! `events`: both modules are driven through `aud_process_events`, with the same generated parameter events.
//! A program with an input is fed the same generated noise on both sides; blocks have varying lengths.
//! Exit 0: equal. Exit 2: different (the first difference is printed). Exit 3: several channels (CL12's tool).
//! Exit 5: `events` asked and the language's module has no event pair. Exit 1: refused.
use musicalqcompiler::{artifact::Backend, public};
use musicalqlang::host::{Event, Module};
use std::{path::Path, process::ExitCode};

/// xorshift32: the same sequence on every run.
struct Random(u32);
impl Random {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 }
    /// A sample in [-1, 1), with an exact zero now and then.
    fn sample(&mut self) -> f32 { let word = self.next(); if word % 61 == 0 { 0.0 } else { (word >> 8) as f32 / 8_388_608.0 - 1.0 } }
}

fn run(arguments: &[String]) -> Result<ExitCode, String> {
    let [source, out, seconds, opt, language, body, mode] = arguments else {
        return Err("usage: cl14_public_state SOURCE.aud OUT_DIR SECONDS OPT LANGUAGE_MODULE.dll llvm|lanes plain|events".into())
    };
    let lanes = match body.as_str() { "llvm" => false, "lanes" => true, _ => return Err("the body is llvm or lanes".into()) };
    let events = match mode.as_str() { "plain" => false, "events" => true, _ => return Err("the mode is plain or events".into()) };
    let path = Path::new(source);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let program = musicalqcompiler::compile_program_file(&text, None, path, None)?;
    if !program.mono() { println!("several channels"); return Ok(ExitCode::from(3)); }
    let seconds: f64 = seconds.parse().map_err(|_| "SECONDS must be a number")?;
    let opt: u8 = opt.parse().map_err(|_| "OPT must be 0 or 3")?;
    let theirs = unsafe { Module::load(Path::new(language))? };
    if events && theirs.event_requirements().is_none() { println!("the language's module has no event pair"); return Ok(ExitCode::from(5)); }
    let image = if lanes {
        musicalqcompiler::llvm_lanes::build_public_tables(&program, musicalqcompiler::lanes::Options::ALL, Path::new(out), opt, events, public::LlvmOptions::default())?
    } else { public::build_tables(&program, Backend::Llvm, Path::new(out), opt, events, public::LlvmOptions::default())? };
    let ours = unsafe { Module::load(&image.dll)? };
    let mut a = ours.instance(48000.0, 4096)?;
    let mut b = theirs.instance(48000.0, 4096)?;
    a.check_identity(&program, &image.dll)?;
    b.check_identity(&program, Path::new(language))?;
    let has_input = program.has_input();
    let parameters = program.params.len();
    let first_parameter = program.header_words() + program.states.len();
    // The prepared states must already be equal.
    if a.state_bits() != b.state_bits() { println!("DIFFERENT prepared state"); return Ok(ExitCode::from(2)); }
    let defaults: Vec<f32> = (0..parameters).map(|index| f32::from_bits(a.state_bits()[first_parameter + index])).collect();
    let frames = (seconds * 48000.0) as usize;
    let mut random = Random(0x1234_5678);
    let lengths = [4096usize, 1, 777, 4096, 64, 2048, 3];
    let (mut at, mut turn, mut samples, mut sent) = (0, 0, 0usize, 0usize);
    while at < frames {
        let count = lengths[turn % lengths.len()].min(frames - at);
        turn += 1;
        let input: Vec<f32> = (0..count).map(|_| random.sample()).collect();
        // Up to three events per block, in frame order, each moving one parameter to between half its default and
        // its default.
        let mut list: Vec<Event> = Vec::new();
        if events && parameters > 0 {
            let mut offsets: Vec<u32> = (0..random.next() % 4).map(|_| random.next() % count as u32).collect();
            offsets.sort_unstable();
            for offset in offsets {
                let index = random.next() % parameters as u32;
                let value = defaults[index as usize] * (0.5 + (random.next() >> 8) as f32 / 33_554_432.0);
                list.push(Event { offset, index, value });
            }
            sent += list.len();
        }
        let (mut one, mut two) = (vec![0.0f32; count], vec![0.0f32; count]);
        let given = has_input.then_some(&input[..]);
        let (status, other) = if events { (a.process_events(given, &mut one, &list), b.process_events(given, &mut two, &list)) }
            else { (a.process(given, &mut one), b.process(given, &mut two)) };
        if status != 0 || other != 0 { return Err(format!("process returned {status} and {other} at frame {at}")); }
        for frame in 0..count {
            let (x, y) = (one[frame], two[frame]);
            // NaNs of different payload count as equal, as in the sample differential.
            if x.to_bits() != y.to_bits() && !(x.is_nan() && y.is_nan()) {
                println!("DIFFERENT sample: frame {} holds {:#010x}, the language's {:#010x}", at + frame, x.to_bits(), y.to_bits());
                return Ok(ExitCode::from(2));
            }
            samples += 1;
        }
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
    println!("EQUAL: {samples} samples, {sent} events and all {} state words after every one of {turn} blocks", a.state_bits().len());
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    run(&arguments).unwrap_or_else(|error| { eprintln!("refused: {error}"); ExitCode::from(1) })
}
