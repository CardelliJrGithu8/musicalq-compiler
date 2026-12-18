use crate::{score_replay::ScoreReplay, score_store::Score};
use musicalqlang::{backend::EVENT_CAPACITY, compile, ir::Program};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MAX_SOURCE: usize = 1_000_000;
pub const MAX_HEADER: usize = 4096;
pub const MAX_V1_BYTES: usize = MAX_SOURCE + crate::score_store::MAX_BYTES + MAX_HEADER;
pub const MAX_BYTES: usize =
    MAX_V1_BYTES + crate::preset_store::MAX_BYTES + crate::automation_store::MAX_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub rate: u32,
    pub total: u32,
    pub start: u32,
    pub end: u32,
    pub block: u32,
}
impl Config {
    pub fn validate(self) -> Result<(), String> {
        if !(8000..=192000).contains(&self.rate)
            || !(1..=1_000_000).contains(&self.total)
            || !(1..=4096).contains(&self.block)
            || self.start >= self.end
            || self.end > self.total
        {
            return Err("session requires rate 8000..192000, total 1..1000000, block 1..4096 and 0 <= START < END <= TOTAL".into());
        }
        Ok(())
    }
}

pub fn read_text(path: &Path, maximum: usize) -> Result<String, String> {
    let bytes = read_bytes(path, maximum)?;
    String::from_utf8(bytes).map_err(|e| format!("{}: input is not UTF-8: {e}", path.display()))
}
pub(crate) fn read_bytes(path: &Path, maximum: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err(format!(
            "{}: input must be a regular file within {maximum} bytes",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err(format!("input exceeds {maximum} bytes"));
    }
    Ok(bytes)
}
pub fn fresh_path(path: &Path, extension: &str) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some(extension)
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err(format!(
            "fresh output needs .{extension} and a UTF-8 filename without colon"
        ));
    }
    if path.exists() {
        return Err("output already exists; choose a fresh output".into());
    }
    Ok(())
}
fn write_with<F>(path: &Path, extension: &str, writer: F) -> Result<(), String>
where
    F: FnOnce(&mut File) -> std::io::Result<()>,
{
    fresh_path(path, extension)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = writer(&mut file).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = result {
        return match fs::remove_file(path) {
            Ok(()) => Err(format!(
                "output write failed; partial file removed: {error}"
            )),
            Err(cleanup) => Err(format!(
                "output write failed: {error}; partial-file cleanup failed: {cleanup}"
            )),
        };
    }
    Ok(())
}

pub fn write_bytes_new(path: &Path, extension: &str, bytes: &[u8]) -> Result<(), String> {
    write_with(path, extension, |file| file.write_all(bytes))
}
#[cfg(test)]
pub fn injected_write<F>(path: &Path, extension: &str, writer: F) -> Result<(), String>
where
    F: FnOnce(&mut File) -> std::io::Result<()>,
{
    write_with(path, extension, writer)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    source: String,
    score: String,
    entry: String,
    config: Config,
    composition: Option<(String, String)>,
}
impl Session {
    pub fn capture(
        source: String,
        score: String,
        entry: Option<&str>,
        config: Config,
    ) -> Result<Self, String> {
        config.validate()?;
        if source.is_empty()
            || source.len() > MAX_SOURCE
            || score.is_empty()
            || score.len() > crate::score_store::MAX_BYTES
        {
            return Err(
                "session source/score sections must be nonempty and within their byte bounds"
                    .into(),
            );
        }
        let program = compile(&source, entry)
            .map_err(|e| e.diagnostic("embedded source section", &source))?;
        let score_value = Score::parse(&score)?;
        Self::validate_recipe(&program, &score_value, config)?;
        let session = Self {
            source,
            score,
            entry: program.name.clone(),
            config,
            composition: None,
        };
        if session.header().len() > MAX_HEADER
            || !session
                .entry
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
        {
            return Err("session processor/header is outside its ASCII bound".into());
        }
        Ok(session)
    }
    pub fn capture_composed(
        source: String,
        score: String,
        preset: String,
        timeline: String,
        entry: Option<&str>,
        config: Config,
    ) -> Result<Self, String> {
        if preset.is_empty() || timeline.is_empty() {
            return Err("v2 requires nonempty preset and automation sections".into());
        }
        let mut session = Self::capture(source, score, entry, config)?;
        let (program, score) = session.resolve()?;
        crate::session_controls::ControlPlan::prepare(
            &program,
            &score,
            &preset,
            &timeline,
            config.total,
            EVENT_CAPACITY as usize,
        )?;
        session.composition = Some((preset, timeline));
        if session.header().len() > MAX_HEADER {
            return Err("v2 header exceeds 4096 bytes".into());
        }
        Ok(session)
    }
    fn validate_recipe(program: &Program, score: &Score, config: Config) -> Result<(), String> {
        if score.voices() != 4 {
            return Err("score sessions support exactly four voices".into());
        }
        ScoreReplay::<4>::prepare(
            score,
            program,
            config.total,
            config.rate as f32,
            config.block as usize,
            EVENT_CAPACITY as usize,
        )?;
        Ok(())
    }
    pub fn resolve(&self) -> Result<(Program, Score), String> {
        let program = compile(&self.source, Some(&self.entry))
            .map_err(|e| e.diagnostic("embedded source section", &self.source))?;
        let score = Score::parse(&self.score)?;
        Self::validate_recipe(&program, &score, self.config)?;
        if let Some((preset, timeline)) = self.composition() {
            crate::session_controls::ControlPlan::prepare(
                &program,
                &score,
                preset,
                timeline,
                self.config.total,
                EVENT_CAPACITY as usize,
            )?;
        }
        Ok((program, score))
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn score_text(&self) -> &str {
        &self.score
    }
    pub fn entry(&self) -> &str {
        &self.entry
    }
    pub fn config(&self) -> Config {
        self.config
    }
    pub fn composition(&self) -> Option<(&str, &str)> {
        self.composition
            .as_ref()
            .map(|(p, t)| (p.as_str(), t.as_str()))
    }
    pub fn version(&self) -> u32 {
        if self.composition.is_some() {
            2
        } else {
            1
        }
    }
    fn header(&self) -> String {
        let c = self.config;
        let mut header = format!("musicalq-score-session {}\nprocessor {}\nsample-rate {}\ntotal-frames {}\nstart-frame {}\nend-frame {}\nblock-frames {}\nsource-bytes {}\nscore-bytes {}\n", self.version(), self.entry, c.rate, c.total, c.start, c.end, c.block, self.source.len(), self.score.len());
        if let Some((preset, timeline)) = self.composition() {
            header.push_str(&format!(
                "preset-bytes {}\nautomation-bytes {}\n",
                preset.len(),
                timeline.len()
            ));
        }
        header.push_str("payload\n");
        header
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.header().into_bytes();
        bytes.extend_from_slice(self.source.as_bytes());
        bytes.extend_from_slice(self.score.as_bytes());
        if let Some((preset, timeline)) = self.composition() {
            bytes.extend_from_slice(preset.as_bytes());
            bytes.extend_from_slice(timeline.as_bytes());
        }
        bytes
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err(format!("session exceeds {MAX_BYTES} bytes"));
        }
        let version = if bytes.starts_with(b"musicalq-score-session 1\n") {
            1
        } else if bytes.starts_with(b"musicalq-score-session 2\n") {
            2
        } else {
            return Err("expected score-session version 1 or 2 with ASCII LF header".into());
        };
        if version == 1 && bytes.len() > MAX_V1_BYTES {
            return Err("v1 session exceeds its byte limit".into());
        }
        let lines = if version == 1 { 10 } else { 12 };
        let mut count = 0;
        let header_end = bytes
            .iter()
            .take(MAX_HEADER)
            .position(|b| {
                if *b == b'\n' {
                    count += 1;
                }
                count == lines
            })
            .map(|i| i + 1)
            .ok_or("session header needs all ordered LF lines within 4096 bytes")?;
        let header = &bytes[..header_end];
        if !header.is_ascii() || header.contains(&b'\r') {
            return Err("session header requires ASCII LF without CR/BOM".into());
        }
        let fields: Vec<_> = std::str::from_utf8(header)
            .unwrap()
            .split_terminator('\n')
            .collect();
        if fields[lines - 1] != "payload" {
            return Err("expected ordered payload framing".into());
        }
        let field = |index: usize, key: &str| -> Result<&str, String> {
            fields[index]
                .strip_prefix(key)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("session field {index}: expected {key}VALUE"))
        };
        let entry = field(1, "processor ")?;
        let numeric = |index: usize, key: &str, maximum: usize| -> Result<usize, String> {
            crate::score_store::decimal(field(index, key)?, maximum as u64).map(|v| v as usize)
        };
        let config = Config {
            rate: numeric(2, "sample-rate ", 192000)? as u32,
            total: numeric(3, "total-frames ", 1_000_000)? as u32,
            start: numeric(4, "start-frame ", 1_000_000)? as u32,
            end: numeric(5, "end-frame ", 1_000_000)? as u32,
            block: numeric(6, "block-frames ", 4096)? as u32,
        };
        config.validate()?;
        let source_len = numeric(7, "source-bytes ", MAX_SOURCE)?;
        let score_len = numeric(8, "score-bytes ", crate::score_store::MAX_BYTES)?;
        let preset_len = if version == 2 {
            numeric(9, "preset-bytes ", crate::preset_store::MAX_BYTES)?
        } else {
            0
        };
        let timeline_len = if version == 2 {
            numeric(10, "automation-bytes ", crate::automation_store::MAX_BYTES)?
        } else {
            0
        };
        if source_len == 0
            || score_len == 0
            || (version == 2 && (preset_len == 0 || timeline_len == 0))
            || header_end + source_len + score_len + preset_len + timeline_len != bytes.len()
        {
            return Err("session has empty, truncated or trailing payload".into());
        }
        let source = std::str::from_utf8(&bytes[header_end..header_end + source_len])
            .map_err(|e| format!("source section is not UTF-8: {e}"))?;
        let score_end = header_end + source_len + score_len;
        let score = std::str::from_utf8(&bytes[header_end + source_len..score_end])
            .map_err(|e| format!("score section is not UTF-8: {e}"))?;
        if version == 1 {
            Self::capture(source.to_owned(), score.to_owned(), Some(entry), config)
        } else {
            let preset = std::str::from_utf8(&bytes[score_end..score_end + preset_len])
                .map_err(|e| format!("preset section is not UTF-8: {e}"))?;
            let timeline = std::str::from_utf8(&bytes[score_end + preset_len..])
                .map_err(|e| format!("automation section is not UTF-8: {e}"))?;
            Self::capture_composed(
                source.into(),
                score.into(),
                preset.into(),
                timeline.into(),
                Some(entry),
                config,
            )
        }
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() {
            return Err("session input must be a regular file".into());
        }
        let mut prefix = [0u8; 25];
        file.read_exact(&mut prefix).map_err(|e| e.to_string())?;
        let maximum = match &prefix {
            b"musicalq-score-session 1\n" => MAX_V1_BYTES,
            b"musicalq-score-session 2\n" => MAX_BYTES,
            _ => return Err("unsupported session version/header".into()),
        };
        if metadata.len() > maximum as u64 {
            return Err(format!("session exceeds {maximum} bytes"));
        }
        let mut bytes = prefix.to_vec();
        file.take((maximum + 1 - prefix.len()) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > maximum {
            return Err(format!("session exceeds {maximum} bytes"));
        }
        Self::parse(&bytes)
    }
    pub fn write_new(&self, path: &Path) -> Result<(), String> {
        let bytes = self.encode();
        write_with(path, "audsession", |file| file.write_all(&bytes))
    }
    pub fn write_source_new(&self, path: &Path) -> Result<(), String> {
        write_with(path, "aud", |file| file.write_all(self.source.as_bytes()))
    }
}
