use std::{fs::File, io::Read, path::Path};

pub const HEADER_BYTES: usize = 32;
pub const MAX_CHANNELS: u32 = 8;
pub const MIN_RATE: u32 = 8000;
pub const MAX_RATE: u32 = 192000;
pub const MAX_SECONDS: u64 = 600;

#[derive(Debug)]
pub struct Asset {
    pub channels: u32,
    pub sample_rate: u32,
    pub frames: u64,
    pub samples: Vec<f32>,
}

pub(crate) struct AssetHeader {
    pub channels: u32,
    pub sample_rate: u32,
    pub frames: u64,
    pub length: usize,
}

fn shape(bytes: &[u8]) -> Result<AssetHeader, String> {
    if bytes.len() < HEADER_BYTES || &bytes[..8] != b"MQAUDIO1" {
        return Err("decoded input requires the complete MQAUDIO1 header".into());
    }
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    if word(8) != 1 || word(20) != 0 {
        return Err("decoded input requires version 1 and reserved word zero".into());
    }
    let channels = word(12);
    let sample_rate = word(16);
    let frames = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
    if !(1..=MAX_CHANNELS).contains(&channels)
        || !(MIN_RATE..=MAX_RATE).contains(&sample_rate)
        || frames == 0
        || frames > MAX_SECONDS * u64::from(sample_rate)
    {
        return Err("decoded input requires 1..8 channels, rate 8000..192000 and positive frames through 600 seconds".into());
    }
    let length = frames
        .checked_mul(u64::from(channels))
        .and_then(|samples| samples.checked_mul(4))
        .and_then(|data| data.checked_add(HEADER_BYTES as u64))
        .and_then(|length| usize::try_from(length).ok())
        .ok_or("decoded input byte length exceeds the address domain")?;
    Ok(AssetHeader { channels, sample_rate, frames, length })
}

pub(crate) fn sample_bits(bytes: [u8; 4], index: usize) -> Result<u32, String> {
    let bits = u32::from_le_bytes(bytes);
    if bits & 0x7f80_0000 == 0x7f80_0000 {
        return Err(format!("decoded input sample {index} is not finite"));
    }
    Ok(bits)
}

pub fn decode(bytes: &[u8]) -> Result<Asset, String> {
    let AssetHeader { channels, sample_rate, frames, length } = shape(bytes)?;
    if bytes.len() != length {
        return Err(format!(
            "decoded input length differs: expected {length} bytes, received {}",
            bytes.len()
        ));
    }
    let count = (length - HEADER_BYTES) / 4;
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(count)
        .map_err(|error| format!("cannot allocate decoded input: {error}"))?;
    for (index, sample) in bytes[HEADER_BYTES..].as_chunks::<4>().0.iter().enumerate() {
        samples.push(f32::from_bits(sample_bits(*sample, index)?));
    }
    Ok(Asset {
        channels,
        sample_rate,
        frames,
        samples,
    })
}

pub(crate) fn open(path: &Path) -> Result<(File, [u8; HEADER_BYTES], AssetHeader), String> {
    let mut file = File::open(path)
        .map_err(|error| format!("{}: cannot open decoded input: {error}", path.display()))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("{}: decoded input metadata: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() < HEADER_BYTES as u64 {
        return Err("decoded input must be an ordinary file with a complete header".into());
    }
    let mut header = [0u8; HEADER_BYTES];
    file.read_exact(&mut header)
        .map_err(|error| format!("decoded input header: {error}"))?;
    let parsed = shape(&header)?;
    if metadata.len() != parsed.length as u64 {
        return Err(format!(
            "decoded input length differs: expected {} bytes, received {}",
            parsed.length,
            metadata.len()
        ));
    }
    Ok((file, header, parsed))
}

pub fn read(path: &Path) -> Result<(Asset, String), String> {
    let (file, header, parsed) = open(path)?;
    let length = parsed.length;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|error| format!("cannot allocate decoded input bytes: {error}"))?;
    bytes.extend_from_slice(&header);
    file.take((length - HEADER_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("decoded input payload: {error}"))?;
    let asset = decode(&bytes)?;
    Ok((asset, musicalqlang::table_resource::sha256(&bytes)))
}
