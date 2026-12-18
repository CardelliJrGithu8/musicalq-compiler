use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};

pub(crate) fn encode(samples: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    if rate == 0 || samples.iter().any(|v| !v.is_finite()) {
        return Err("WAV requires positive rate and finite samples".into());
    }
    let byte_rate = rate.checked_mul(4).ok_or("WAV byte rate exceeds bound")?;
    let bytes = u32::try_from(samples.len())
        .ok()
        .and_then(|n| n.checked_mul(4))
        .ok_or("WAV data exceeds bound")?;
    let riff = bytes.checked_add(48).ok_or("WAV RIFF exceeds bound")?;
    let mut data = Vec::with_capacity(bytes as usize + 56);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&riff.to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&3u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&rate.to_le_bytes());
    data.extend_from_slice(&byte_rate.to_le_bytes());
    data.extend_from_slice(&4u16.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    data.extend_from_slice(b"fact");
    data.extend_from_slice(&4u32.to_le_bytes());
    data.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for sample in samples {
        data.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(data)
}

fn write_created(
    path: &Path,
    data: &[u8],
    writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some("wav")
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err("fresh WAV output requires .wav and a UTF-8 filename without colon".into());
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: cannot create new WAV: {e}", path.display()))?;
    if let Err(error) = writer(&mut file, data) {
        drop(file);
        let cleanup = fs::remove_file(path);
        return Err(format!(
            "{}: WAV write failed: {error}; partial-file cleanup: {cleanup:?}",
            path.display()
        ));
    }
    Ok(())
}

pub fn write_new(path: &Path, samples: &[f32], rate: u32) -> Result<(), String> {
    write_new_channels(path, samples, 1, rate)
}

pub fn write_new_channels(
    path: &Path,
    samples: &[f32],
    channels: u16,
    rate: u32,
) -> Result<(), String> {
    let data = if channels == 1 {
        encode(samples, rate)?
    } else {
        if rate == 0 || samples.iter().any(|v| !v.is_finite()) {
            return Err("WAV requires positive rate and finite samples".into());
        }
        musicalqlang::host::encode_wav_channels(samples, channels, rate)?
    };
    write_created(path, &data, |file, data| {
        file.write_all(data).and_then(|_| file.sync_all())
    })
}

#[cfg(test)]
pub fn write_with(
    path: &Path,
    samples: &[f32],
    rate: u32,
    writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
) -> Result<(), String> {
    write_created(path, &encode(samples, rate)?, writer)
}
