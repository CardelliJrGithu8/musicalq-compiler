use crate::{
    automation_store::Timeline,
    interpolation_session,
    prepared_interpolation::Policy,
    preset_store::Preset,
    streamed_interpolation::{Config as StreamConfig, Dispatch},
};
use musicalqlang::{compile, ir::Program, table_resource::sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

pub const MAX_SOURCE: usize = 1_000_000;
pub const MAX_HEADER: usize = 512 + 32 * 1024;
pub const MAX_BYTES: usize = MAX_HEADER
    + 2 * MAX_SOURCE
    + 2 * crate::automation_store::MAX_BYTES
    + crate::preset_store::MAX_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Input,
    Format,
    Source,
    Binding,
}

#[derive(Debug)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    pub source_range: Option<(usize, usize)>,
    pub source_sha256: Option<String>,
}
impl Error {
    fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            source_range: None,
            source_sha256: None,
        }
    }
    fn format(message: impl Into<String>) -> Self {
        Self::new(Kind::Format, message)
    }
    fn binding(message: impl Into<String>) -> Self {
        Self::new(Kind::Binding, message)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub rate: u32,
    pub block: u32,
    pub total: u32,
    pub dispatch: Dispatch,
}
impl Config {
    pub fn stream(self) -> StreamConfig {
        StreamConfig {
            sample_rate: self.rate,
            max_frames: self.block,
            dispatch: self.dispatch,
        }
    }
    pub fn dispatch_name(self) -> &'static str {
        if self.dispatch == Dispatch::Native {
            "native"
        } else {
            "split"
        }
    }
}

pub struct Recipe {
    entry: String,
    source: String,
    targets_text: String,
    durations_text: Option<String>,
    preset_text: Option<String>,
    policies: Vec<Policy>,
    config: Config,
    program: Program,
    targets: Timeline,
    durations: Option<Timeline>,
    preset: Option<Preset>,
}

fn text_bound(text: &str, maximum: usize, role: &str) -> Result<(), Error> {
    if text.is_empty() || text.len() > maximum {
        return Err(Error::format(format!(
            "{role} must be nonempty within {maximum} bytes"
        )));
    }
    Ok(())
}
fn decimal(text: &[u8], maximum: usize) -> Result<usize, Error> {
    if text.is_empty()
        || text.iter().any(|b| !b.is_ascii_digit())
        || (text.len() > 1 && text[0] == b'0')
    {
        return Err(Error::format("header decimal is not canonical"));
    }
    std::str::from_utf8(text)
        .unwrap()
        .parse::<usize>()
        .ok()
        .filter(|n| *n <= maximum)
        .ok_or_else(|| Error::format("header decimal is outside its field domain"))
}

impl Recipe {
    pub fn capture(
        source: String,
        targets_text: String,
        durations_text: Option<String>,
        preset_text: Option<String>,
        entry: Option<&str>,
        config: Config,
        mut policies: Vec<Policy>,
    ) -> Result<Self, Error> {
        text_bound(&source, MAX_SOURCE, "source")?;
        text_bound(&targets_text, crate::automation_store::MAX_BYTES, "targets")?;
        if let Some(text) = &durations_text {
            text_bound(text, crate::automation_store::MAX_BYTES, "durations")?;
        }
        if let Some(text) = &preset_text {
            text_bound(text, crate::preset_store::MAX_BYTES, "preset")?;
        }
        if policies.len() > 1024 {
            return Err(Error::binding("recipe exceeds 1024 policies"));
        }
        let program = compile(&source, entry).map_err(|e| Error {
            kind: Kind::Source,
            message: e.diagnostic("embedded interpolation source", &source),
            source_range: Some((e.span.start, e.span.end)),
            source_sha256: Some(sha256(source.as_bytes())),
        })?;
        text_bound(&program.name, source.len(), "processor name")?;
        let targets = Timeline::parse(&targets_text).map_err(Error::binding)?;
        let durations = durations_text
            .as_ref()
            .map(|text| Timeline::parse(text).map_err(Error::binding))
            .transpose()?;
        let preset = preset_text
            .as_ref()
            .map(|text| Preset::parse(text).map_err(Error::binding))
            .transpose()?;
        interpolation_session::validate_inputs(
            &program,
            &policies,
            config.stream(),
            preset.as_ref(),
            &targets,
            durations.as_ref(),
            config.total,
        )
        .map_err(Error::binding)?;
        policies.sort_by_key(|p| p.id);
        let recipe = Self {
            entry: program.name.clone(),
            source,
            targets_text,
            durations_text,
            preset_text,
            policies,
            config,
            program,
            targets,
            durations,
            preset,
        };
        if recipe.prefix().len() + 88 > MAX_HEADER {
            return Err(Error::format(
                "recipe header exceeds its policy-derived format domain",
            ));
        }
        Ok(recipe)
    }
    fn prefix(&self) -> String {
        let mut text=format!("musicalq-interpolation-session 1\nsample-rate {}\nmax-frames {}\ntotal-frames {}\ndispatch {}\nprocessor-bytes {}\nsource-bytes {}\ntargets-bytes {}\ndurations-bytes {}\npreset-bytes {}\npolicies {}\n",self.config.rate,self.config.block,self.config.total,self.config.dispatch_name(),self.entry.len(),self.source.len(),self.targets_text.len(),self.durations_text.as_ref().map_or(0,String::len),self.preset_text.as_ref().map_or(0,String::len),self.policies.len());
        for p in &self.policies {
            text.push_str(&format!("ramp {} {}\n", p.id, p.duration_frames));
        }
        text
    }
    fn payload(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for text in [
            Some(self.entry.as_str()),
            Some(self.source.as_str()),
            Some(self.targets_text.as_str()),
            self.durations_text.as_deref(),
            self.preset_text.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            bytes.extend_from_slice(text.as_bytes());
        }
        bytes
    }
    pub fn encode(&self) -> Vec<u8> {
        let prefix = self.prefix();
        let payload = self.payload();
        let mut covered = prefix.as_bytes().to_vec();
        covered.extend_from_slice(b"payload\n");
        covered.extend_from_slice(&payload);
        let mut bytes = prefix.into_bytes();
        bytes.extend_from_slice(
            format!("content-sha256 {}\npayload\n", sha256(&covered)).as_bytes(),
        );
        bytes.extend_from_slice(&payload);
        bytes
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::format(
                "recipe exceeds its derived format byte domain",
            ));
        }
        let mut at = 0;
        let mut lines = Vec::new();
        loop {
            let end = bytes[at..]
                .iter()
                .position(|b| *b == b'\n')
                .and_then(|n| at.checked_add(n))
                .ok_or_else(|| Error::format("recipe header is unterminated"))?;
            if end + 1 > MAX_HEADER {
                return Err(Error::format("recipe header exceeds its derived domain"));
            }
            let line = &bytes[at..end];
            if !line.is_ascii() || line.contains(&b'\r') {
                return Err(Error::format(
                    "recipe header requires canonical ASCII LF lines",
                ));
            }
            lines.push(line);
            at = end + 1;
            if line == b"payload" {
                break;
            }
        }
        if lines.len() < 13 || lines[0] != b"musicalq-interpolation-session 1" {
            return Err(Error::format("expected interpolation session version 1"));
        }
        let names = [
            "sample-rate",
            "max-frames",
            "total-frames",
            "dispatch",
            "processor-bytes",
            "source-bytes",
            "targets-bytes",
            "durations-bytes",
            "preset-bytes",
            "policies",
        ];
        let mut values = Vec::new();
        for (line, name) in lines[1..11].iter().zip(names) {
            let prefix = format!("{name} ");
            let value = line
                .strip_prefix(prefix.as_bytes())
                .filter(|v| !v.contains(&b' '))
                .ok_or_else(|| Error::format("missing, reordered or duplicate recipe field"))?;
            values.push(value);
        }
        let rate = decimal(values[0], 192000)? as u32;
        let block = decimal(values[1], 4096)? as u32;
        let total = decimal(values[2], 1_000_000)? as u32;
        let dispatch = match values[3] {
            b"native" => Dispatch::Native,
            b"split" => Dispatch::Split,
            _ => return Err(Error::format("invalid recipe dispatch")),
        };
        let maxima = [
            MAX_SOURCE,
            MAX_SOURCE,
            crate::automation_store::MAX_BYTES,
            crate::automation_store::MAX_BYTES,
            crate::preset_store::MAX_BYTES,
        ];
        let mut lengths = [0; 5];
        for (i, maximum) in maxima.into_iter().enumerate() {
            lengths[i] = decimal(values[4 + i], maximum)?;
        }
        if lengths[..3].contains(&0) || lengths[0] > lengths[1] {
            return Err(Error::format("required recipe section length is invalid"));
        }
        let count = decimal(values[9], 1024)?;
        if lines.len() != 13 + count {
            return Err(Error::format("recipe policy/header line count differs"));
        }
        let mut policies = Vec::with_capacity(count);
        let mut previous = None;
        for line in &lines[11..11 + count] {
            let p: Vec<_> = line.split(|b| *b == b' ').collect();
            if p.len() != 3 || p[0] != b"ramp" {
                return Err(Error::format("invalid recipe policy line"));
            }
            let id = decimal(p[1], i32::MAX as usize)? as u32;
            let duration_frames =
                decimal(p[2], crate::prepared_interpolation::MAX_DURATION as usize)? as u32;
            if previous.is_some_and(|old| old >= id) {
                return Err(Error::format(
                    "recipe policies must be strictly increasing unique IDs",
                ));
            }
            policies.push(Policy {
                id,
                duration_frames,
            });
            previous = Some(id);
        }
        let digest = lines[lines.len() - 2]
            .strip_prefix(b"content-sha256 ")
            .filter(|v| {
                v.len() == 64
                    && v.iter()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
            })
            .ok_or_else(|| Error::format("recipe digest spelling is invalid"))?;
        let payload = &bytes[at..];
        let expected = lengths
            .iter()
            .try_fold(0usize, |sum, n| sum.checked_add(*n))
            .ok_or_else(|| Error::format("recipe section length sum overflows"))?;
        if payload.len() != expected {
            return Err(Error::format(
                "recipe section lengths or trailing bytes differ",
            ));
        }
        let mut covered = Vec::new();
        for line in &lines[..lines.len() - 2] {
            covered.extend_from_slice(line);
            covered.push(b'\n');
        }
        covered.extend_from_slice(b"payload\n");
        covered.extend_from_slice(payload);
        if sha256(&covered).as_bytes() != digest {
            return Err(Error::format("recipe content checksum differs"));
        }
        let mut parts = Vec::new();
        let mut begin = 0;
        for length in lengths {
            let end = begin + length;
            let text = std::str::from_utf8(&payload[begin..end])
                .map_err(|_| Error::format("recipe payload section is not UTF-8"))?;
            parts.push(text.to_owned());
            begin = end;
        }
        let mut parts = parts.into_iter();
        let entry = parts.next().unwrap();
        let source = parts.next().unwrap();
        let targets = parts.next().unwrap();
        let durations = parts.next().filter(|s| !s.is_empty());
        let preset = parts.next().filter(|s| !s.is_empty());
        let recipe = Self::capture(
            source,
            targets,
            durations,
            preset,
            Some(&entry),
            Config {
                rate,
                block,
                total,
                dispatch,
            },
            policies,
        )?;
        if recipe.encode() != bytes {
            return Err(Error::format("recipe is not an exact canonical envelope"));
        }
        Ok(recipe)
    }
    pub fn load(path: &Path) -> Result<Self, Error> {
        Self::parse(&read_regular(path, MAX_BYTES)?)
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn entry(&self) -> &str {
        &self.entry
    }
    pub fn targets_text(&self) -> &str {
        &self.targets_text
    }
    pub fn durations_text(&self) -> Option<&str> {
        self.durations_text.as_deref()
    }
    pub fn preset_text(&self) -> Option<&str> {
        self.preset_text.as_deref()
    }
    pub fn config(&self) -> Config {
        self.config
    }
    pub fn policies(&self) -> &[Policy] {
        &self.policies
    }
    pub fn program(&self) -> &Program {
        &self.program
    }
    pub fn targets(&self) -> &Timeline {
        &self.targets
    }
    pub fn durations(&self) -> Option<&Timeline> {
        self.durations.as_ref()
    }
    pub fn preset(&self) -> Option<&Preset> {
        self.preset.as_ref()
    }
}

pub fn read_regular(path: &Path, maximum: usize) -> Result<Vec<u8>, Error> {
    let file = File::open(path)
        .map_err(|e| Error::new(Kind::Input, format!("{}: {e}", path.display())))?;
    let metadata = file
        .metadata()
        .map_err(|e| Error::new(Kind::Input, e.to_string()))?;
    if !metadata.is_file() || metadata.len() > maximum as u64 {
        return Err(Error::new(
            Kind::Input,
            format!(
                "{} must be a regular file within its {maximum}-byte format domain",
                path.display()
            ),
        ));
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::new(Kind::Input, e.to_string()))?;
    if bytes.len() > maximum {
        return Err(Error::new(Kind::Input, "input exceeds its format domain"));
    }
    Ok(bytes)
}

#[derive(Debug)]
pub struct PublicationError {
    pub created: bool,
    pub message: String,
}
fn publish(
    path: &Path,
    extension: &str,
    bytes: &[u8],
    writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
) -> Result<(), PublicationError> {
    let fail = |created, message| PublicationError { created, message };
    if path.extension().and_then(|s| s.to_str()) != Some(extension)
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.contains(':'))
    {
        return Err(fail(
            false,
            format!("fresh output requires .{extension} and a UTF-8 filename without colon"),
        ));
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let mut file = options.open(path).map_err(|e| {
        fail(
            false,
            format!("{}: cannot create new output: {e}", path.display()),
        )
    })?;
    writer(&mut file, bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| {
            fail(
                true,
                format!("owned partial output retained after write/sync failure: {e}"),
            )
        })?;
    file.seek(SeekFrom::Start(0)).map_err(|e| {
        fail(
            true,
            format!("owned output retained after readback seek failure: {e}"),
        )
    })?;
    let mut actual = Vec::new();
    (&mut file)
        .take(bytes.len() as u64 + 1)
        .read_to_end(&mut actual)
        .map_err(|e| {
            fail(
                true,
                format!("owned output retained after readback failure: {e}"),
            )
        })?;
    if actual != bytes {
        return Err(fail(
            true,
            "owned output retained after exact readback mismatch".into(),
        ));
    }
    Ok(())
}
pub fn write_new(path: &Path, extension: &str, bytes: &[u8]) -> Result<(), PublicationError> {
    publish(path, extension, bytes, |file, data| file.write_all(data))
}
#[cfg(test)]
pub fn injected_write(
    path: &Path,
    extension: &str,
    bytes: &[u8],
    writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
) -> Result<(), PublicationError> {
    publish(path, extension, bytes, writer)
}
