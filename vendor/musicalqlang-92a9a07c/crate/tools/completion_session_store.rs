use crate::{completion_controls::Sound, completion_score::Prepared, score_store::Score};
use musicalqlang::{
    backend::CompletionBackend,
    compile,
    ir::Program,
    source_modules::{
        load_module, ProvidedSource, ProviderError, ProviderErrorKind, SourceProvider, MAX_IMPORTS,
        MAX_SOURCE_BYTES,
    },
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MAX_HEADER: usize = 4096;
pub const MAX_ARCHIVE: usize = 2_097_152;
pub const MAX_BYTES: usize = MAX_HEADER
    + MAX_ARCHIVE
    + MAX_SOURCE_BYTES
    + crate::score_store::MAX_BYTES
    + crate::preset_store::MAX_BYTES
    + crate::automation_store::MAX_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub rate: u32,
    pub frames: u32,
    pub block: usize,
    pub split: bool,
}
impl Config {
    pub fn validate(self) -> Result<(), String> {
        if !(8000..=192000).contains(&self.rate)
            || !(1..=1_000_000).contains(&self.frames)
            || !(1..=4096).contains(&self.block)
        {
            return Err("rate must be 8000..192000, frames 1..1000000, block 1..4096".into());
        }
        Ok(())
    }
}

fn error(message: impl Into<String>) -> ProviderError {
    ProviderError {
        kind: ProviderErrorKind::InvalidPath,
        message: message.into(),
    }
}
fn logical_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 240
        && name.is_ascii()
        && !name
            .bytes()
            .any(|b| b < 0x20 || b == 0x7f || b"\\:*?\"<>|".contains(&b))
        && name.to_ascii_lowercase().ends_with(".aud")
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}
fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .enumerate()
            .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
}

struct Recording<'a, P: SourceProvider + ?Sized> {
    provider: &'a P,
    records: RefCell<BTreeMap<String, ProvidedSource>>,
}
impl<P: SourceProvider + ?Sized> SourceProvider for Recording<'_, P> {
    fn read(&self, request: &str, max: usize) -> Result<ProvidedSource, ProviderError> {
        let provided = self.provider.read(request, max)?;
        if !logical_name(request) || !logical_name(&provided.canonical_id) {
            return Err(error(
                "session source names must be normalized relative .aud paths",
            ));
        }
        if provided.bytes.is_empty() || provided.bytes.len() > max {
            return Err(error(
                "archived source must be nonempty and within its read bound",
            ));
        }
        let mut records = self.records.borrow_mut();
        if let Some(prior) = records.get(request) {
            if prior.canonical_id != provided.canonical_id || prior.bytes != provided.bytes {
                return Err(error("inconsistent repeated session source request"));
            }
            return Ok(provided);
        }
        let size = 4
            + records
                .iter()
                .map(|(key, value)| 12 + key.len() + value.canonical_id.len() + value.bytes.len())
                .sum::<usize>()
            + 12
            + request.len()
            + provided.canonical_id.len()
            + provided.bytes.len();
        if records.len() >= MAX_IMPORTS + 1 || size > MAX_ARCHIVE {
            return Err(error("archive exceeds bounded capture storage"));
        }
        records.insert(request.into(), provided.clone());
        Ok(provided)
    }
}
struct ArchiveProvider {
    records: BTreeMap<String, ProvidedSource>,
    seen: RefCell<BTreeSet<String>>,
}
impl SourceProvider for ArchiveProvider {
    fn read(&self, request: &str, max: usize) -> Result<ProvidedSource, ProviderError> {
        let record = self
            .records
            .get(request)
            .ok_or_else(|| error("missing archived source"))?;
        if record.bytes.len() > max {
            return Err(error("archived source exceeds provider bound"));
        }
        self.seen.borrow_mut().insert(request.into());
        Ok(record.clone())
    }
}
fn archive_encode(records: &BTreeMap<String, ProvidedSource>) -> Result<Vec<u8>, String> {
    if records.is_empty() || records.len() > MAX_IMPORTS + 1 {
        return Err("archive record count outside 1..4097".into());
    }
    let mut out = (records.len() as u32).to_le_bytes().to_vec();
    for (request, record) in records {
        for bytes in [
            request.as_bytes(),
            record.canonical_id.as_bytes(),
            &record.bytes,
        ] {
            if bytes.len() > MAX_SOURCE_BYTES {
                return Err("archive field exceeds byte bound".into());
            }
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        if out.len() > MAX_ARCHIVE {
            return Err("archive exceeds 2097152 bytes".into());
        }
    }
    Ok(out)
}
fn archive_parse(bytes: &[u8]) -> Result<ArchiveProvider, String> {
    if bytes.len() > MAX_ARCHIVE {
        return Err("archive exceeds byte bound".into());
    }
    fn number(bytes: &[u8], pos: &mut usize) -> Result<usize, String> {
        let value = bytes
            .get(*pos..*pos + 4)
            .ok_or("truncated archive length")?;
        *pos += 4;
        Ok(u32::from_le_bytes(value.try_into().unwrap()) as usize)
    }
    fn field<'a>(bytes: &'a [u8], pos: &mut usize, max: usize) -> Result<&'a [u8], String> {
        let n = number(bytes, pos)?;
        if n == 0 || n > max {
            return Err("archive field length outside bound".into());
        }
        let value = bytes.get(*pos..*pos + n).ok_or("truncated archive field")?;
        *pos += n;
        Ok(value)
    }
    let mut pos = 0;
    let n = number(bytes, &mut pos)?;
    if !(1..=MAX_IMPORTS + 1).contains(&n) {
        return Err("archive record count outside bound".into());
    }
    let mut records = BTreeMap::new();
    let mut previous = String::new();
    for _ in 0..n {
        let request =
            std::str::from_utf8(field(bytes, &mut pos, 240)?).map_err(|e| e.to_string())?;
        let canonical =
            std::str::from_utf8(field(bytes, &mut pos, 240)?).map_err(|e| e.to_string())?;
        if !logical_name(request) || !logical_name(canonical) || request <= previous.as_str() {
            return Err("archive names must be normalized, ordered and unique".into());
        }
        let raw = field(bytes, &mut pos, MAX_SOURCE_BYTES)?;
        std::str::from_utf8(raw).map_err(|e| format!("archive source is not UTF-8: {e}"))?;
        records.insert(
            request.into(),
            ProvidedSource {
                canonical_id: canonical.into(),
                display_path: format!("session:{canonical}"),
                bytes: raw.to_vec(),
            },
        );
        previous = request.into();
    }
    if pos != bytes.len() {
        return Err("trailing archive bytes".into());
    }
    Ok(ArchiveProvider {
        records,
        seen: RefCell::new(BTreeSet::new()),
    })
}

pub fn read_bytes(path: &Path, maximum: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err("input must be a bounded regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err("input exceeds byte bound".into());
    }
    Ok(bytes)
}
pub fn read_text(path: &Path, maximum: usize) -> Result<String, String> {
    String::from_utf8(read_bytes(path, maximum)?).map_err(|e| e.to_string())
}
fn write_with(
    path: &Path,
    extension: &str,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some(extension)
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err(format!(
            "output requires .{extension} and a UTF-8 filename without colon"
        ));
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
            "write failed: {e}; partial-file cleanup: {cleanup:?}"
        ));
    }
    Ok(())
}
#[cfg(test)]
pub fn injected_write(
    path: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    write_with(path, "audcsession", writer)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    root: String,
    selection: Option<String>,
    entry: String,
    source: String,
    score: String,
    sound: Option<(String, String)>,
    archive: Vec<u8>,
    config: Config,
}
impl Session {
    pub fn capture<P: SourceProvider + ?Sized>(
        provider: &P,
        root: &str,
        selection: Option<&str>,
        score: String,
        sound: Option<(String, String)>,
        config: Config,
    ) -> Result<Self, String> {
        config.validate()?;
        if score.is_empty()
            || score.len() > crate::score_store::MAX_BYTES
            || sound.as_ref().is_some_and(|(p, a)| {
                p.is_empty()
                    || a.is_empty()
                    || p.len() > crate::preset_store::MAX_BYTES
                    || a.len() > crate::automation_store::MAX_BYTES
            })
        {
            return Err("capture score/sound sections must be paired and bounded".into());
        }
        let recording = Recording {
            provider,
            records: RefCell::new(BTreeMap::new()),
        };
        let bundle = load_module(&recording, root).map_err(|e| e.diagnostic())?;
        let compilation = bundle.compile(selection).map_err(|e| e.diagnostic())?;
        compilation
            .validate_dependencies()
            .map_err(|e| e.diagnostic())?;
        let session = Self {
            root: root.into(),
            selection: selection.map(str::to_owned),
            entry: compilation.program.name.clone(),
            source: bundle.flattened(selection).map_err(|e| e.diagnostic())?,
            score,
            sound,
            archive: archive_encode(&recording.records.into_inner())?,
            config,
        };
        session.resolve(None)?;
        Ok(session)
    }
    fn validate(&self) -> Result<(), String> {
        self.config.validate()?;
        if !logical_name(&self.root)
            || !identifier(&self.entry)
            || self
                .selection
                .as_ref()
                .is_some_and(|s| !s.split('.').all(identifier))
            || self.source.is_empty()
            || self.source.len() > MAX_SOURCE_BYTES
            || self.score.is_empty()
            || self.score.len() > crate::score_store::MAX_BYTES
            || self.archive.is_empty()
            || self.archive.len() > MAX_ARCHIVE
            || self.header().len() > MAX_HEADER
        {
            return Err("session names/sections/header exceed bounds".into());
        }
        if let Some((p, a)) = &self.sound {
            if p.is_empty()
                || p.len() > crate::preset_store::MAX_BYTES
                || a.is_empty()
                || a.len() > crate::automation_store::MAX_BYTES
            {
                return Err("session sound sections must be paired and bounded".into());
            }
        }
        Ok(())
    }
    pub fn resolve(&self, block: Option<usize>) -> Result<(Program, Score, Prepared), String> {
        self.validate()?;
        let archive = archive_parse(&self.archive)?;
        let bundle = load_module(&archive, &self.root).map_err(|e| e.diagnostic())?;
        if archive.seen.borrow().len() != archive.records.len() {
            return Err("archive has unused source records".into());
        }
        let original = bundle
            .compile(self.selection.as_deref())
            .map_err(|e| e.diagnostic())?;
        original
            .validate_dependencies()
            .map_err(|e| e.diagnostic())?;
        let flat = bundle
            .flattened(self.selection.as_deref())
            .map_err(|e| e.diagnostic())?;
        if flat != self.source || original.program.name != self.entry {
            return Err("archived graph/selected entry does not match flattened source".into());
        }
        let program = compile(&self.source, Some(&self.entry))
            .map_err(|e| e.diagnostic("session flattened source", &self.source))?;
        let backend = CompletionBackend {
            hoisted: true,
            events: true,
        };
        if backend.lower(&program)? != backend.lower(&original.program)? {
            return Err("archived and flattened completion programs differ".into());
        }
        let score = Score::parse(&self.score)?;
        let prepared = match &self.sound {
            Some((p, a)) => {
                let sound = Sound::prepare(&program, p, a)?;
                Prepared::with_sound(
                    &program,
                    &score,
                    self.config.frames,
                    block.unwrap_or(self.config.block),
                    sound.preset,
                    sound.records,
                )?
            }
            None => Prepared::new(
                &program,
                &score,
                self.config.frames,
                block.unwrap_or(self.config.block),
            )?,
        };
        Ok((program, score, prepared))
    }
    pub fn config(&self) -> Config {
        self.config
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn score_text(&self) -> &str {
        &self.score
    }
    pub fn sound(&self) -> Option<(&str, &str)> {
        self.sound.as_ref().map(|(p, a)| (p.as_str(), a.as_str()))
    }
    pub fn archive(&self) -> &[u8] {
        &self.archive
    }
    pub fn entry(&self) -> &str {
        &self.entry
    }
    fn header(&self) -> String {
        let (p, a) = self
            .sound()
            .map(|(p, a)| (p.len(), a.len()))
            .unwrap_or((0, 0));
        format!("musicalq-completion-session 1\nroot {}\nselection {}\nprocessor {}\nsample-rate {}\ntotal-frames {}\nblock-frames {}\ndispatch {}\nsource-bytes {}\nscore-bytes {}\npreset-bytes {}\nautomation-bytes {}\narchive-bytes {}\npayload\n",
            self.root, self.selection.as_deref().unwrap_or("-"), self.entry,
            self.config.rate, self.config.frames, self.config.block,
            if self.config.split { "split" } else { "events" }, self.source.len(),
            self.score.len(), p, a, self.archive.len())
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.header().into_bytes();
        bytes.extend_from_slice(self.source.as_bytes());
        bytes.extend_from_slice(self.score.as_bytes());
        if let Some((p, a)) = self.sound() {
            bytes.extend_from_slice(p.as_bytes());
            bytes.extend_from_slice(a.as_bytes());
        }
        bytes.extend_from_slice(&self.archive);
        bytes
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("session exceeds byte bound".into());
        }
        let mut lines = 0;
        let end = bytes
            .iter()
            .take(MAX_HEADER)
            .position(|b| {
                if *b == b'\n' {
                    lines += 1;
                }
                lines == 14
            })
            .map(|p| p + 1)
            .ok_or("session requires fourteen bounded ordered header lines")?;
        let header = &bytes[..end];
        if !header.is_ascii() || header.contains(&b'\r') {
            return Err("session header requires ASCII LF without CR/BOM".into());
        }
        let fields: Vec<_> = std::str::from_utf8(header)
            .unwrap()
            .split_terminator('\n')
            .collect();
        if fields[0] != "musicalq-completion-session 1" || fields[13] != "payload" {
            return Err("expected completion session version1 and payload framing".into());
        }
        let field = |i: usize, key: &str| {
            fields[i]
                .strip_prefix(key)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("expected ordered {key}field"))
        };
        let number = |i, key, max| {
            crate::score_store::decimal(field(i, key)?, max as u64).map(|v| v as usize)
        };
        let config = Config {
            rate: number(4, "sample-rate ", 192000)? as u32,
            frames: number(5, "total-frames ", 1_000_000)? as u32,
            block: number(6, "block-frames ", 4096)?,
            split: match field(7, "dispatch ")? {
                "events" => false,
                "split" => true,
                _ => return Err("unknown dispatch".into()),
            },
        };
        let sizes = [
            number(8, "source-bytes ", MAX_SOURCE_BYTES)?,
            number(9, "score-bytes ", crate::score_store::MAX_BYTES)?,
            number(10, "preset-bytes ", crate::preset_store::MAX_BYTES)?,
            number(11, "automation-bytes ", crate::automation_store::MAX_BYTES)?,
            number(12, "archive-bytes ", MAX_ARCHIVE)?,
        ];
        if sizes[0] == 0
            || sizes[1] == 0
            || sizes[4] == 0
            || (sizes[2] == 0) != (sizes[3] == 0)
            || end + sizes.iter().sum::<usize>() != bytes.len()
        {
            return Err("empty, unpaired, truncated or trailing session sections".into());
        }
        let mut pos = end;
        let mut sections = Vec::new();
        for n in &sizes[..4] {
            sections.push(
                std::str::from_utf8(&bytes[pos..pos + n])
                    .map_err(|e| e.to_string())?
                    .to_owned(),
            );
            pos += n;
        }
        let session = Self {
            root: field(1, "root ")?.into(),
            selection: match field(2, "selection ")? {
                "-" => None,
                s => Some(s.into()),
            },
            entry: field(3, "processor ")?.into(),
            source: sections[0].clone(),
            score: sections[1].clone(),
            sound: if sizes[2] == 0 {
                None
            } else {
                Some((sections[2].clone(), sections[3].clone()))
            },
            archive: bytes[pos..].to_vec(),
            config,
        };
        session.resolve(None)?;
        Ok(session)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::parse(&read_bytes(path, MAX_BYTES)?)
    }
    pub fn write_new(&self, path: &Path) -> Result<(), String> {
        write_with(path, "audcsession", |f| f.write_all(&self.encode()))
    }
    pub fn source_new(&self, path: &Path) -> Result<(), String> {
        write_with(path, "aud", |f| f.write_all(self.source.as_bytes()))
    }
}
