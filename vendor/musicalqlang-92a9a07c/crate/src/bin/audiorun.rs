use musicalqlang::{
    accounting,
    host::{write_wav, write_wav_channels, Module},
    ir::MAX_CHANNELS,
};
use std::{env, path::Path};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn execute() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() < 2 || args.len() > 4 {
        return Err(
            "MusicalQLang offline host\nusage: audiorun TRUSTED_MODULE.dll OUTPUT.wav [SECONDS=3] [SAMPLE_RATE=48000]".into(),
        );
    }
    let seconds: f64 = args
        .get(2)
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| "invalid duration")?
        .unwrap_or(3.0);
    let sample_rate: u32 = args
        .get(3)
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| "invalid sample rate")?
        .unwrap_or(48000);
    if !seconds.is_finite()
        || seconds <= 0.0
        || seconds > 600.0
        || !(8000..=192000).contains(&sample_rate)
    {
        return Err("seconds must be in (0,600], sample rate in 8000..192000".into());
    }
    let frames = (seconds * sample_rate as f64).round() as usize;
    if frames == 0 {
        return Err(format!(
            "{seconds} s at {sample_rate} Hz rounds to zero frames; no WAV written"
        ));
    }
    let module = unsafe { Module::load(Path::new(&args[0]))? };
    let mut instance = module.instance(sample_rate as f32, 256)?;
    let (ins, outs) = instance.channels();
    if ins > 1 || outs != 1 {
        let mut channels = vec![vec![0.0f32; frames]; outs];
        let silence = [0.0f32; 256];
        let mut status = 0;
        accounting::begin();
        let mut start = 0;
        while start < frames {
            let end = (start + 256).min(frames);
            let inputs: [&[f32]; MAX_CHANNELS] = [&silence[..end - start]; MAX_CHANNELS];
            let mut views: [&mut [f32]; MAX_CHANNELS] = Default::default();
            for (view, channel) in views.iter_mut().zip(channels.iter_mut()) {
                *view = &mut channel[start..end];
            }
            status |= instance.process_channels(&inputs[..ins], &mut views[..outs]);
            start = end;
        }
        let (allocations, frees) = accounting::end();
        if status != 0 {
            return Err(format!("native process failed: {status}"));
        }
        if channels.iter().flatten().any(|v| !v.is_finite()) {
            return Err("render produced nonfinite values; no WAV written".into());
        }
        let interleaved: Vec<f32> = (0..frames).flat_map(|n| channels.iter().map(move |c| c[n])).collect();
        write_wav_channels(Path::new(&args[1]), &interleaved, outs as u16, sample_rate)?;
        println!("executed existing native module with no compiler invocation: {frames} frames, {outs} output channel{} -> {}; Rust processing allocations={allocations}, frees={frees}", if outs == 1 { "" } else { "s" }, args[1]);
        return Ok(());
    }
    let mut samples = vec![0.0; frames];
    let input = [0.0; 256];
    let mut status = 0;
    accounting::begin();
    for output in samples.chunks_mut(256) {
        status |= instance.process(Some(&input[..output.len()]), output);
    }
    let (allocations, frees) = accounting::end();
    if status != 0 {
        return Err(format!("native process failed: {status}"));
    }
    if samples.iter().any(|v| !v.is_finite()) {
        return Err("render produced nonfinite values; no WAV written".into());
    }
    write_wav(Path::new(&args[1]), &samples, sample_rate)?;
    println!("executed existing native module with no compiler invocation: {} frames -> {}; Rust processing allocations={allocations}, frees={frees}", samples.len(), args[1]);
    Ok(())
}

fn main() {
    if let Err(error) = execute() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
