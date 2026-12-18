//! CL11 (Claude, 2026-11-11): render a multichannel program through its PUBLIC module, for the differential against
//! the language's own compiler. `audioc render` runs the internal kernel; this builds `--abi public
//! --public-storage ssa`, loads the DLL with the language's own host and calls `aud_process_channels` in blocks of
//! 4096 frames with silent inputs, as the language's `audioc render` does, then writes the interleaved float WAV.
//!
//! cl11_public_render SOURCE.aud OUT_DIR SECONDS OPT
//! Exit 0: OUT_DIR/public.wav written. Exit 3: the program has one channel (nothing to do here). Exit 1: refused.
use musicalqcompiler::{artifact::Backend, host::write_wav_channels, public::{self, Storage}};
use musicalqlang::host::Module;
use std::{path::Path, process::ExitCode};

fn run(arguments: &[String]) -> Result<ExitCode, String> {
    let [source, out, seconds, opt] = arguments else { return Err("usage: cl11_public_render SOURCE.aud OUT_DIR SECONDS OPT".into()) };
    let path = Path::new(source);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let program = musicalqcompiler::compile_program_file(&text, None, path, None)?;
    if program.mono() { println!("one channel"); return Ok(ExitCode::from(3)); }
    let seconds: f64 = seconds.parse().map_err(|_| "SECONDS must be a number")?;
    let opt: u8 = opt.parse().map_err(|_| "OPT must be 0 or 3")?;
    let out = Path::new(out);
    let image = public::build_with_options(&program, Backend::Llvm, out, opt, false, Storage::Ssa)?;
    let module = unsafe { Module::load(&image.dll)? };
    let mut instance = module.instance(48000.0, 4096)?;
    instance.check_identity(&program, &image.dll)?;
    let (inputs, outputs) = instance.channels();
    let frames = (seconds * 48000.0) as usize;
    let silence = vec![0.0f32; 4096];
    let mut rendered = vec![vec![0.0f32; frames]; outputs];
    let mut at = 0;
    while at < frames {
        let count = (frames - at).min(4096);
        let ins: Vec<&[f32]> = (0..inputs).map(|_| &silence[..count]).collect();
        let mut outs: Vec<&mut [f32]> = rendered.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
        let status = instance.process_channels(&ins, &mut outs);
        if status != 0 { return Err(format!("aud_process_channels returned {status} at frame {at}")); }
        at += count;
    }
    let wav = out.join("public.wav");
    write_wav_channels(&wav, &rendered, 48000)?;
    println!("public module: {frames} frames x {outputs} channels ({inputs} inputs) -> {}", wav.display());
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    run(&arguments).unwrap_or_else(|error| { eprintln!("refused: {error}"); ExitCode::from(1) })
}
