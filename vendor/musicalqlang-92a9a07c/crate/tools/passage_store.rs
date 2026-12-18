use crate::completion_session_store::{self as store, Session};
use musicalqlang::table_resource::sha256;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};

pub const MAX_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    hash: String,
    bytes: usize,
    start: u32,
    end: u32,
}
fn session(bytes: &[u8]) -> Result<Session, String> {
    if !bytes.starts_with(b"musicalq-completion-session 1\n") {
        return Err("passage requires completion-session version1".into());
    }
    Session::parse(bytes)
}
impl Selection {
    pub fn capture(bytes: &[u8], start: u32, end: u32) -> Result<Self, String> {
        let value = session(bytes)?;
        if start >= end || end > value.config().frames {
            return Err("passage requires 0 <= START < END <= session total".into());
        }
        Ok(Self {
            hash: sha256(bytes),
            bytes: bytes.len(),
            start,
            end,
        })
    }
    pub fn bounds(&self) -> (u32, u32) {
        (self.start, self.end)
    }
    pub fn resolve(&self, bytes: &[u8]) -> Result<Session, String> {
        if bytes.len() != self.bytes || sha256(bytes) != self.hash {
            return Err("passage does not bind these exact session bytes".into());
        }
        let value = session(bytes)?;
        if self.end > value.config().frames {
            return Err("passage exceeds session total".into());
        }
        Ok(value)
    }
    pub fn encode(&self) -> Vec<u8> {
        format!("musicalq-completion-passage 1\nsession-sha256 {}\nsession-bytes {}\nstart-frame {}\nend-frame {}\nend\n",self.hash,self.bytes,self.start,self.end).into_bytes()
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES
            || !bytes.is_ascii()
            || bytes.contains(&b'\r')
            || !bytes.ends_with(b"\n")
        {
            return Err("passage requires bounded ASCII LF framing".into());
        }
        let fields: Vec<_> = std::str::from_utf8(bytes)
            .unwrap()
            .split_terminator('\n')
            .collect();
        if fields.len() != 6 || fields[0] != "musicalq-completion-passage 1" || fields[5] != "end" {
            return Err("expected six ordered passage version1 lines".into());
        }
        let field = |i: usize, key: &str| {
            fields[i]
                .strip_prefix(key)
                .ok_or_else(|| format!("expected {key}field"))
        };
        let hash = field(1, "session-sha256 ")?;
        if hash.len() != 64
            || !hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("passage hash requires64 lowercase hexadecimal digits".into());
        }
        let number = |i, key, max| -> Result<u64, String> {
            let value = field(i, key)?;
            if value.len() > 1 && value.starts_with('0') {
                return Err("passage decimals must be canonical".into());
            }
            crate::score_store::decimal(value, max)
        };
        let count = number(2, "session-bytes ", store::MAX_BYTES as u64)? as usize;
        let start = number(3, "start-frame ", 1_000_000)? as u32;
        let end = number(4, "end-frame ", 1_000_000)? as u32;
        if count == 0 || start >= end {
            return Err("empty passage/session extent".into());
        }
        Ok(Self {
            hash: hash.into(),
            bytes: count,
            start,
            end,
        })
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::parse(&store::read_bytes(path, MAX_BYTES)?)
    }
    pub fn write_new(&self, path: &Path) -> Result<(), String> {
        write_with(path, |f| f.write_all(&self.encode()))
    }
}
fn write_with(
    path: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some("audpassage")
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err("passage output requires .audpassage and UTF-8 filename without colon".into());
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = writer(&mut file).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result {
        let cleanup = fs::remove_file(path);
        return Err(format!(
            "passage write failed: {e}; partial cleanup: {cleanup:?}"
        ));
    }
    Ok(())
}
#[cfg(test)]
pub fn injected_write(
    path: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    write_with(path, writer)
}
