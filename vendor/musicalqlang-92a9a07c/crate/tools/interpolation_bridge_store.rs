use crate::streamed_interpolation::BridgePin;
use musicalqlang::table_resource::sha256;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MAX_HEADER: usize = 512;
pub const MAX_IMAGE: usize = 16_777_216;
pub const MAX_BYTES: usize = MAX_HEADER + MAX_IMAGE;

pub fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub struct Capsule {
    bytes: Vec<u8>,
    offset: usize,
    pin: BridgePin,
    digest: String,
}
impl Capsule {
    pub fn parse(bytes: Vec<u8>, expected: &str, ramp: &str, bridge: &str) -> Result<Self, String> {
        if !is_digest(expected) {
            return Err("capsule requires a canonical independently retained SHA-256".into());
        }
        if bytes.len() > MAX_BYTES || sha256(&bytes) != expected {
            return Err("complete capsule identity/format bound differs".into());
        }
        let end = bytes[..bytes.len().min(MAX_HEADER)]
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .ok_or("capsule header separator missing or too large")?;
        let offset = end + 2;
        if offset > MAX_HEADER {
            return Err("capsule header exceeds format bound".into());
        }
        let header =
            std::str::from_utf8(&bytes[..end]).map_err(|_| "capsule header must be ASCII")?;
        if header
            .bytes()
            .any(|b| b == b'\r' || b == 0 || !b.is_ascii())
        {
            return Err("capsule header requires ASCII LF records".into());
        }
        let lines: Vec<_> = header.split('\n').collect();
        if lines.len() != 5 || lines[0] != "musicalq-ramp-bridge 1" {
            return Err("capsule magic/version/field count differs".into());
        }
        let mut values = Vec::new();
        for (key, line) in [
            "ramp-sha256",
            "bridge-sha256",
            "image-sha256",
            "image-bytes",
        ]
        .iter()
        .zip(&lines[1..])
        {
            let (value_key, value) = line
                .split_once(' ')
                .ok_or("capsule field needs one separator")?;
            if value_key != *key || value.contains(' ') {
                return Err("capsule field order/spelling differs".into());
            }
            values.push(value);
        }
        if values[..3].iter().any(|v| !is_digest(v)) {
            return Err("capsule digest spelling differs".into());
        }
        if values[0] != ramp || values[1] != bridge {
            return Err("capsule source pins differ from canonical bridge".into());
        }
        if values[3].is_empty() || !values[3].bytes().all(|b| b.is_ascii_digit()) {
            return Err("capsule image length must be canonical decimal".into());
        }
        let length: usize = values[3]
            .parse()
            .map_err(|_| "capsule image length exceeds format bound")?;
        if !(1..=MAX_IMAGE).contains(&length)
            || length.to_string() != values[3]
            || bytes.len() - offset != length
        {
            return Err("capsule image length/spelling/payload differs".into());
        }
        if sha256(&bytes[offset..]) != values[2] {
            return Err("capsule image pin differs".into());
        }
        let pin = BridgePin {
            ramp_sha256: values[0].into(),
            bridge_sha256: values[1].into(),
            image_sha256: values[2].into(),
        };
        Ok(Self {
            bytes,
            offset,
            pin,
            digest: expected.into(),
        })
    }
    pub fn load(path: &Path, expected: &str, ramp: &str, bridge: &str) -> Result<Self, String> {
        if !is_digest(expected) {
            return Err("capsule requires a canonical independently retained SHA-256".into());
        }
        let file = File::open(path).map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
            return Err("capsule must be a regular file within format bounds".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Self::parse(bytes, expected, ramp, bridge)
    }
    pub fn image(&self) -> &[u8] {
        &self.bytes[self.offset..]
    }
    pub fn pin(&self) -> &BridgePin {
        &self.pin
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

pub(crate) fn encode(pin: &BridgePin, image: &[u8]) -> Result<Vec<u8>, String> {
    if !(1..=MAX_IMAGE).contains(&image.len())
        || ![&pin.ramp_sha256, &pin.bridge_sha256, &pin.image_sha256]
            .iter()
            .all(|v| is_digest(v))
        || sha256(image) != pin.image_sha256
    {
        return Err("canonical capsule image/pin format differs".into());
    }
    let mut bytes=format!("musicalq-ramp-bridge 1\nramp-sha256 {}\nbridge-sha256 {}\nimage-sha256 {}\nimage-bytes {}\n\n",pin.ramp_sha256,pin.bridge_sha256,pin.image_sha256,image.len()).into_bytes();
    if bytes.len() > MAX_HEADER {
        return Err("capsule header exceeds format bound".into());
    }
    bytes.extend_from_slice(image);
    Ok(bytes)
}
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<String, String> {
    if path.extension().and_then(|s| s.to_str()) != Some("audramp")
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err("fresh capsule needs .audramp and a UTF-8 filename without colon".into());
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let cleanup = fs::remove_file(path);
        return Err(format!(
            "capsule write failed: {error}; owned partial cleanup: {cleanup:?}"
        ));
    }
    drop(file);
    if fs::read(path).map_err(|e| e.to_string())? != bytes {
        return Err("capsule publication readback differs".into());
    }
    Ok(sha256(bytes))
}
