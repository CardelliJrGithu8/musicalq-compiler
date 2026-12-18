use crate::{audio_asset, output, session_store};
use musicalqlang::sample_bank::PreparedSampleBank;
use musicalqlang::{host::resource_session::ResourceSession, ir::MAX_EXACT_STATE_BYTES};
use std::{io::Read, path::Path};

const MAX_RECIPE_BYTES: u64 = 256 + u32::MAX as u64 * "channel 4294967295\n".len() as u64;
const MAX_CHECKPOINT_BYTES: usize = MAX_EXACT_STATE_BYTES + 512;
const MAX_SESSION_BYTES: u64 = MAX_RECIPE_BYTES + MAX_CHECKPOINT_BYTES as u64 + 256;
const HELP: &str = "audiosession resource-pack ASSET LEASE CHECKPOINT NEW.audsession\naudiosession resource-check SESSION ASSET\naudiosession resource-capture SOURCE ASSET NEW.audsession {--channels C0,C1 | --lane-bindings NAME=CHANNEL,NAME=CHANNEL} --sample-rate HZ --frames N --build-dir NEW_DIR [--capacity N] [--automation FILE]\naudiosession resource-play SOURCE SESSION ASSET NEW.wav --frames N --build-dir NEW_DIR\nCapture and play accept [--input FILE.mqaudio] [--block N] [--processor NAME] [--source-root DIR] [--lowering hoisted|per-frame] [--llvm-opt 0|3] [--no-audio-opt]. ASSET and input are decoded MQAUDIO1 files. Channel numbers are zero based. --channels follows the selected source lane order. --lane-bindings uses the exact source_lanes names from audioc interface --format json --interface-version 3.";

pub(crate) fn is_command(command: &str) -> bool {
    matches!(
        command,
        "resource-pack" | "resource-check" | "resource-help" | "resource-play" | "resource-capture"
    )
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [command] if command == "resource-help" => println!("{HELP}"),
        [command, asset, recipe, checkpoint, destination] if command == "resource-pack" => {
            let path = Path::new(destination);
            output(path, "audsession", &[asset, recipe, checkpoint])?;
            let recipe = read_wire(recipe, MAX_RECIPE_BYTES)?;
            let checkpoint =
                session_store::read_bytes(Path::new(checkpoint), MAX_CHECKPOINT_BYTES)?;
            let bank = prepare_asset(Path::new(asset))?;
            let lease = bank
                .bind_recorded_recipe(&recipe)
                .map_err(|error| format!("sample lease recipe: {error:?}"))?;
            let bytes = ResourceSession::pack(&lease, &checkpoint)?;
            session_store::write_bytes_new(path, "audsession", &bytes)?;
        }
        [command, file, asset] if command == "resource-check" => {
            let bytes = read_session(file)?;
            let session = ResourceSession::parse(&bytes)?;
            let bank = prepare_asset(Path::new(asset))?;
            let lease = session.bind_bank(&bank)?;
            println!(
                "{{\"schema\":\"musicalqlang.resource-session-check/1\",\"status\":\"ok\",\"family\":\"{}\",\"bank_sha256\":\"{}\",\"lease_sha256\":\"{}\",\"library_sha256\":\"{}\",\"lanes\":{},\"native_image_verified\":false}}",
                session.family(),
                bank.digest(),
                lease.digest(),
                session.library_digest(),
                lease.lanes().len(),
            );
        }
        [command, rest @ ..] if command == "resource-play" => crate::resource_play::run(rest)?,
        [command, rest @ ..] if command == "resource-capture" => {
            crate::resource_play::capture(rest)?
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

pub(super) fn read_session(path: &str) -> Result<Vec<u8>, String> {
    read_wire(path, MAX_SESSION_BYTES)
}

fn read_wire(path: &str, maximum: u64) -> Result<Vec<u8>, String> {
    session_store::read_bytes(Path::new(path), maximum.min(isize::MAX as u64) as usize)
}

pub(super) fn prepare_asset(path: &Path) -> Result<PreparedSampleBank, String> {
    let (mut file, _, asset) = audio_asset::open(path)?;
    let channels = asset.channels as usize;
    let frames =
        u32::try_from(asset.frames).map_err(|_| "sample asset frames exceed the bank extent")?;
    let frame_count = frames as usize;
    let bytes_per_frame = channels * 4;
    let sample_count = (asset.length - audio_asset::HEADER_BYTES) / 4;
    let mut words = Vec::new();
    words
        .try_reserve_exact(sample_count)
        .map_err(|error| format!("sample bank allocation: {error}"))?;
    words.resize(sample_count, 0);
    const BLOCK: usize = 1024;
    let mut buffer = [0; BLOCK * audio_asset::MAX_CHANNELS as usize * 4];
    for first in (0..frame_count).step_by(BLOCK) {
        let frames_read = (frame_count - first).min(BLOCK);
        let block = &mut buffer[..frames_read * bytes_per_frame];
        file.read_exact(block)
            .map_err(|error| format!("decoded input payload: {error}"))?;
        for (offset, frame) in block.chunks_exact(bytes_per_frame).enumerate() {
            let index = first + offset;
            for (channel, sample) in frame.as_chunks::<4>().0.iter().enumerate() {
                words[channel * frame_count + index] =
                    audio_asset::sample_bits(*sample, index * channels + channel)?;
            }
        }
    }
    if file.read(&mut [0]).map_err(|error| format!("decoded input payload: {error}"))? != 0 {
        return Err(format!("decoded input length differs: expected {} bytes", asset.length));
    }
    PreparedSampleBank::prepare(f64::from(asset.sample_rate), frames, asset.channels, words)
        .map_err(|error| format!("sample bank: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    fn directory(name: &str) -> PathBuf {
        let parent = std::env::var_os("MQ_J011_STREAM_FIXTURES")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = parent.join(format!("mq-bank-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    fn asset(channels: u32, frames: u64, words: impl IntoIterator<Item = u32>) -> Vec<u8> {
        let mut bytes = b"MQAUDIO1".to_vec();
        for word in [1, channels, 44100, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&frames.to_le_bytes());
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn streamed_sample_bank_retains_planar_order_and_word_bits_across_blocks() {
        let path = directory("order");
        for channels in 1..=8 {
            let frames = 2049;
            let sample_word = |frame: u32, channel: u32| {
                if frame == 1024 && channel == 0 {
                    (-0.0f32).to_bits()
                } else {
                    ((frame * 8 + channel + 1) as f32).to_bits()
                }
            };
            let interleaved = (0..frames).flat_map(|f| (0..channels).map(move |c| sample_word(f, c)));
            let file = path.join(format!("{channels}.mqa"));
            fs::write(&file, asset(channels, frames.into(), interleaved)).unwrap();
            let bank = prepare_asset(&file).unwrap();
            assert_eq!((bank.sample_rate(), bank.frames(), bank.channels()), (44100.0, frames, channels));
            for channel in 0..channels {
                let expected: Vec<_> = (0..frames).map(|frame| sample_word(frame, channel)).collect();
                assert_eq!(bank.channel(channel), Some(expected.as_slice()));
            }
        }
    }

    #[test]
    fn streamed_sample_bank_refuses_bad_extent_nonfinite_and_subnormal_words() {
        let path = directory("refuse");
        for (name, bytes, message) in [
            ("short", asset(2, 2, [0, 0, 0]), "decoded input length differs"),
            ("trailing", asset(2, 1, [0, 0, 0]), "decoded input length differs"),
            ("nonfinite", asset(2, 2, [0, 0, 0, 0x7f80_0000]), "decoded input sample 3 is not finite"),
            ("subnormal", asset(2, 2, [0, 1, 0, 0]), "sample bank: Word { index: 2 }"),
        ] {
            let file = path.join(format!("{name}.mqa"));
            fs::write(&file, bytes).unwrap();
            assert!(matches!(prepare_asset(&file), Err(error) if error.contains(message)), "{name}");
        }
    }
}
