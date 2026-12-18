//! Bounded, read-only WAV input for offline mono rendering.
//!
//! Only little-endian RIFF/WAVE, one channel at 48 kHz, and either signed
//! 16-bit PCM or 32-bit IEEE float are accepted. At most 60 seconds of audio
//! and 16 MiB of file data may be read. Unknown chunks are skipped, including
//! their RIFF padding. Truncated, duplicate, inconsistent and unsupported
//! chunks, non-finite float samples, and bytes outside the declared RIFF
//! extent are rejected. This module does not resample, mix, or write files.

use std::{fs::File, io::Read, path::Path};

/// Maximum accepted number of mono samples: 60 seconds at 48 kHz.
pub const MAX_FRAMES: usize = 60 * 48_000;
/// Maximum whole-file size, including metadata and padding.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Read and decode a regular WAV file without modifying it.
///
/// The format and size limits are the same as [`decode_mono_48k`]. Errors
/// include the input path. This is an offline operation and is not intended
/// for an audio callback.
pub fn read_mono_48k(path: &Path) -> Result<Vec<f32>, String> {
    fn read(path: &Path) -> Result<Vec<f32>, String> {
        let file = File::open(path).map_err(|e| format!("cannot open WAV: {e}"))?;
        let metadata = file.metadata().map_err(|e| format!("cannot stat WAV: {e}"))?;
        if !metadata.is_file() {
            return Err("WAV input must be a regular file".into());
        }
        let length = usize::try_from(metadata.len()).map_err(|_| "WAV file is too large")?;
        if length > MAX_FILE_BYTES {
            return Err("WAV file exceeds the 16 MiB limit".into());
        }
        let mut data = Vec::new();
        data.try_reserve_exact(length).map_err(|_| "cannot allocate WAV input")?;
        file.take((MAX_FILE_BYTES + 1) as u64)
            .read_to_end(&mut data)
            .map_err(|e| format!("cannot read WAV: {e}"))?;
        if data.len() != length {
            return Err("WAV size changed while reading".into());
        }
        decode_mono_48k(&data)
    }
    read(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Decode a complete bounded mono 48 kHz RIFF/WAVE byte slice.
///
/// PCM16 maps -32768 to -1.0 and 32767 to 32767/32768. Finite float32
/// values are preserved without clipping. A valid empty data chunk returns an
/// empty vector. The RIFF extent must equal the complete input slice; at most
/// one `fmt ` and one `data` chunk are accepted, in either order. The `fmt `
/// payload must be 16 bytes or 18 bytes with a zero-length extension.
pub fn decode_mono_48k(bytes: &[u8]) -> Result<Vec<f32>, String> {
    fn u16_at(bytes: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
    }
    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
    }

    if bytes.len() > MAX_FILE_BYTES {
        return Err("WAV file exceeds the 16 MiB limit".into());
    }
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("expected a complete little-endian RIFF/WAVE header".into());
    }
    let declared = usize::try_from(u32_at(bytes, 4)).map_err(|_| "invalid RIFF length")?;
    if declared.checked_add(8) != Some(bytes.len()) {
        return Err("RIFF length does not match the complete file".into());
    }

    let mut fmt: Option<&[u8]> = None;
    let mut audio: Option<&[u8]> = None;
    let mut cursor = 12usize;
    while cursor < bytes.len() {
        let header_end = cursor.checked_add(8).ok_or("WAV chunk header overflow")?;
        if header_end > bytes.len() {
            return Err("truncated WAV chunk header".into());
        }
        let size = usize::try_from(u32_at(bytes, cursor + 4)).map_err(|_| "invalid WAV chunk length")?;
        let end = header_end.checked_add(size).ok_or("WAV chunk length overflow")?;
        let padded_end = end.checked_add(size & 1).ok_or("WAV chunk padding overflow")?;
        if padded_end > bytes.len() {
            return Err("truncated WAV chunk or padding".into());
        }
        let payload = &bytes[header_end..end];
        match &bytes[cursor..cursor + 4] {
            b"fmt " => {
                if fmt.replace(payload).is_some() { return Err("duplicate WAV format chunk".into()); }
            }
            b"data" => {
                if audio.replace(payload).is_some() { return Err("duplicate WAV data chunk".into()); }
            }
            _ => {}
        }
        cursor = padded_end;
    }

    let fmt = fmt.ok_or("missing WAV format chunk")?;
    let audio = audio.ok_or("missing WAV data chunk")?;
    if fmt.len() != 16 && !(fmt.len() == 18 && u16_at(fmt, 16) == 0) {
        return Err("unsupported WAV format extension".into());
    }
    let format = u16_at(fmt, 0);
    let channels = u16_at(fmt, 2);
    let rate = u32_at(fmt, 4);
    let byte_rate = u32_at(fmt, 8);
    let alignment = u16_at(fmt, 12);
    let bits = u16_at(fmt, 14);
    let width = match (format, bits) {
        (1, 16) => 2usize,
        (3, 32) => 4usize,
        _ => return Err("WAV must use PCM16 or IEEE float32".into()),
    };
    if channels != 1 || rate != 48_000 {
        return Err("WAV must be mono at 48000 Hz".into());
    }
    if usize::from(alignment) != width || byte_rate != 48_000 * width as u32 {
        return Err("inconsistent WAV block alignment or byte rate".into());
    }
    if audio.len() % width != 0 {
        return Err("WAV data ends within a sample".into());
    }
    let frames = audio.len() / width;
    if frames > MAX_FRAMES {
        return Err("WAV exceeds the 60-second frame limit".into());
    }
    let mut samples = Vec::new();
    samples.try_reserve_exact(frames).map_err(|_| "cannot allocate WAV samples")?;
    for chunk in audio.chunks_exact(width) {
        let sample = if format == 1 {
            f32::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0
        } else {
            f32::from_bits(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        };
        if !sample.is_finite() {
            return Err("WAV contains a non-finite float sample".into());
        }
        samples.push(sample);
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn format(tag: u16, bits: u16) -> Vec<u8> {
        let width = bits / 8;
        let mut value = Vec::new();
        value.extend_from_slice(&tag.to_le_bytes());
        value.extend_from_slice(&1u16.to_le_bytes());
        value.extend_from_slice(&48_000u32.to_le_bytes());
        value.extend_from_slice(&(48_000u32 * u32::from(width)).to_le_bytes());
        value.extend_from_slice(&width.to_le_bytes());
        value.extend_from_slice(&bits.to_le_bytes());
        value
    }

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(id);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 != 0 { out.push(0); }
        out
    }

    fn wave(chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        for chunk in chunks { out.extend_from_slice(chunk); }
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        out
    }

    fn valid(tag: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        wave(&[chunk(b"fmt ", &format(tag, bits)), chunk(b"data", data)])
    }

    #[test]
    fn pcm16_maps_signed_endpoints_and_zero_exactly() {
        let data = [-32768i16, -1, 0, 1, 32767]
            .iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
        assert_eq!(decode_mono_48k(&valid(1, 16, &data)).unwrap(),
                   [-1.0, -1.0 / 32768.0, 0.0, 1.0 / 32768.0, 32767.0 / 32768.0]);
    }

    #[test]
    fn float32_preserves_finite_bits_including_signed_zero_and_values_above_one() {
        let words = [0u32, 0x8000_0000, 0x3f00_0000, 0x4000_0000, 0x0000_0001];
        let data = words.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
        let actual = decode_mono_48k(&valid(3, 32, &data)).unwrap();
        assert_eq!(actual.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), words);
    }

    #[test]
    fn accepts_odd_unknown_chunks_and_data_before_format() {
        let mut extended_fmt = format(1, 16);
        extended_fmt.extend_from_slice(&0u16.to_le_bytes());
        let bytes = wave(&[chunk(b"JUNK", &[7, 8, 9]), chunk(b"data", &1i16.to_le_bytes()),
                           chunk(b"LIST", &[1]), chunk(b"fmt ", &extended_fmt)]);
        assert_eq!(decode_mono_48k(&bytes).unwrap(), [1.0 / 32768.0]);
        assert!(decode_mono_48k(&valid(1, 16, &[])).unwrap().is_empty());
    }

    #[test]
    fn rejects_duplicate_or_missing_required_chunks() {
        let fmt = chunk(b"fmt ", &format(1, 16));
        let data = chunk(b"data", &[0, 0]);
        for bytes in [wave(&[fmt.clone(), fmt.clone(), data.clone()]),
                      wave(&[fmt.clone(), data.clone(), data.clone()]),
                      wave(&[fmt]), wave(&[data])] {
            assert!(decode_mono_48k(&bytes).is_err());
        }
    }

    #[test]
    fn rejects_bad_riff_extent_truncated_headers_payloads_and_padding() {
        let good = valid(1, 16, &[0, 0]);
        for size in 0..good.len() { assert!(decode_mono_48k(&good[..size]).is_err()); }
        let mut trailing = good.clone(); trailing.push(0);
        assert!(decode_mono_48k(&trailing).is_err());
        let mut huge_chunk = good.clone(); huge_chunk[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_mono_48k(&huge_chunk).is_err());
        let mut no_padding = wave(&[chunk(b"JUNK", &[1])]);
        no_padding.pop();
        let size = (no_padding.len() - 8) as u32;
        no_padding[4..8].copy_from_slice(&size.to_le_bytes());
        assert!(decode_mono_48k(&no_padding).is_err());
    }

    #[test]
    fn rejects_channel_rate_format_and_inconsistent_fields() {
        let data = chunk(b"data", &[0, 0]);
        for (offset, bytes) in [
            (0, 7u16.to_le_bytes().to_vec()), (2, 2u16.to_le_bytes().to_vec()),
            (4, 44_100u32.to_le_bytes().to_vec()), (8, 1u32.to_le_bytes().to_vec()),
            (12, 4u16.to_le_bytes().to_vec()), (14, 24u16.to_le_bytes().to_vec()),
        ] {
            let mut fmt = format(1, 16);
            fmt[offset..offset + bytes.len()].copy_from_slice(&bytes);
            assert!(decode_mono_48k(&wave(&[chunk(b"fmt ", &fmt), data.clone()])).is_err());
        }
        let mut extended = format(1, 16); extended.extend_from_slice(&1u16.to_le_bytes());
        assert!(decode_mono_48k(&wave(&[chunk(b"fmt ", &extended), data])).is_err());
        assert!(decode_mono_48k(&valid(1, 16, &[0])).is_err());
    }

    #[test]
    fn rejects_every_nonfinite_float_kind() {
        for word in [0x7f80_0000u32, 0xff80_0000, 0x7fc0_0000, 0x7f80_0001] {
            assert!(decode_mono_48k(&valid(3, 32, &word.to_le_bytes())).is_err());
        }
    }

    #[test]
    fn enforces_frame_and_file_bounds() {
        assert_eq!(decode_mono_48k(&valid(1, 16, &vec![0; MAX_FRAMES * 2])).unwrap().len(), MAX_FRAMES);
        assert!(decode_mono_48k(&valid(1, 16, &vec![0; (MAX_FRAMES + 1) * 2])).is_err());
        assert!(decode_mono_48k(&vec![0; MAX_FILE_BYTES + 1]).is_err());
    }

    #[test]
    fn reads_file_without_modifying_it_and_reports_the_input_path() {
        let name = format!("musicalq-wav-test-{}-{}", std::process::id(),
                           std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let path = std::env::temp_dir().join(name);
        let bytes = valid(3, 32, &0.5f32.to_le_bytes());
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
        file.write_all(&bytes).unwrap(); drop(file);
        assert_eq!(read_mono_48k(&path).unwrap(), [0.5]);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(&path).unwrap();
        assert!(read_mono_48k(&path).unwrap_err().contains(&path.display().to_string()));
    }
}
