use musicalqlang::{compile, ir::Program, Error, Span};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const MAX_FILES: usize = 64;
pub const MAX_SET_BYTES: usize = 65536;
pub const MAX_SOURCE_BYTES: usize = 1000000;
pub const MAX_PATH_BYTES: usize = 1024;

pub struct Member {
    pub path: PathBuf,
    pub text: String,
    pub start: usize,
    pub end: usize,
}

pub struct Bundle {
    pub source: String,
    pub members: Vec<Member>,
    set_path: PathBuf,
}

fn readable_path(path: &Path) -> PathBuf {
    if cfg!(windows) {
        let value = path.to_string_lossy();
        if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = value.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_owned()
}

fn read_bounded(path: &Path, shown: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", shown.display()))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("{}: {e}", shown.display()))?;
    if !metadata.is_file() {
        return Err(format!("{}: expected a regular file", shown.display()));
    }
    if metadata.len() > limit as u64 {
        return Err(format!(
            "{}: exceeds {limit}-byte bound (not read)",
            shown.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", shown.display()))?;
    if bytes.len() > limit {
        return Err(format!(
            "{}: exceeds {limit}-byte read bound",
            shown.display()
        ));
    }
    Ok(bytes)
}

fn text(path: &Path, bytes: Vec<u8>) -> Result<String, String> {
    let source = String::from_utf8(bytes).map_err(|e| {
        format!(
            "{}: invalid UTF-8 at byte {}",
            path.display(),
            e.utf8_error().valid_up_to()
        )
    })?;
    let normalized = source.replace("\r\n", "\n");
    if let Some(start) = normalized.find('\r') {
        return Err(Error::new(
            Span {
                start,
                end: start + 1,
            },
            "bare CR is not allowed",
        )
        .diagnostic(&path.to_string_lossy(), &normalized));
    }
    Ok(normalized)
}

fn portable_path(path: &str) -> Result<(), &'static str> {
    if path.is_empty() || path.len() > MAX_PATH_BYTES {
        return Err("path must contain 1..1024 bytes");
    }
    if !path.ends_with(".aud") {
        return Err("member path must end with .aud");
    }
    if path
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '"' | '*' | '?' | '<' | '>' | '|'))
    {
        return Err("member path must be a literal portable relative path using /");
    }
    if path
        .split('/')
        .any(|c| c.is_empty() || c == "." || c == ".." || c.ends_with(['.', ' ']))
    {
        return Err("empty, dot, parent or trailing-dot/space path components are not allowed");
    }
    Ok(())
}

fn parse_member(path: &Path, source: &str) -> Result<(), String> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("musicalqlang-source-member".into())
            .stack_size(musicalqlang::COMPILE_STACK_BYTES)
            .spawn_scoped(scope, || musicalqlang::syntax::parse(source).map(|_| ()))
            .map_err(|e| format!("{}: cannot start member parser: {e}", path.display()))?;
        worker
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            .map_err(|e| e.diagnostic(&path.to_string_lossy(), source))
    })
}

impl Bundle {
    pub fn load(set: &Path) -> Result<Self, String> {
        if set.extension().and_then(|x| x.to_str()) != Some("audset") {
            return Err("source set must have .audset extension".into());
        }
        let canonical_set = set
            .canonicalize()
            .map_err(|e| format!("{}: {e}", set.display()))?;
        let root = canonical_set.parent().ok_or("source set has no parent")?;
        let display_root = readable_path(root);
        let manifest = text(set, read_bounded(&canonical_set, set, MAX_SET_BYTES)?)?;
        let mut lines = manifest
            .strip_prefix('\u{feff}')
            .unwrap_or(&manifest)
            .lines();
        if lines.next().map(str::trim) != Some("musicalq-sources 1") {
            return Err(format!("{}:1: expected musicalq-sources 1", set.display()));
        }
        let mut paths = Vec::new();
        for (index, line) in lines.enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let fail = |message: &str| format!("{}:{}: {message}", set.display(), index + 2);
            let line = line.trim_start();
            let Some(path) = line.strip_prefix("file ") else {
                return Err(fail(
                    "expected file PATH; only file PATH with one ASCII separator is supported",
                ));
            };
            portable_path(path).map_err(fail)?;
            if paths.len() == MAX_FILES {
                return Err(fail("source set exceeds 64-file bound"));
            }
            paths.push(path.to_owned());
        }
        if paths.is_empty() {
            return Err(format!("{}: source set has no files", set.display()));
        }
        let mut source = String::new();
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        let mut raw_bytes = 0usize;
        for relative in paths {
            let display_path = display_root.join(&relative);
            let path = root
                .join(&relative)
                .canonicalize()
                .map_err(|e| format!("{}: {e}", display_path.display()))?;
            if !path.starts_with(root) {
                return Err(format!(
                    "{}: member escapes source-set directory",
                    display_path.display()
                ));
            }
            if !seen.insert(path.clone()) {
                return Err(format!(
                    "{}: repeated canonical member",
                    display_path.display()
                ));
            }
            let bytes = read_bounded(&path, &display_path, MAX_SOURCE_BYTES - raw_bytes)?;
            raw_bytes += bytes.len();
            let mut member = text(&display_path, bytes)?;
            if !member.ends_with('\n') {
                member.push('\n');
            }
            if source.len() + member.len() > MAX_SOURCE_BYTES {
                return Err(format!(
                    "{}: assembled source exceeds 1000000-byte bound",
                    display_path.display()
                ));
            }
            parse_member(&display_path, &member)?;
            let start = source.len();
            source.push_str(&member);
            members.push(Member {
                path: display_path,
                text: member,
                start,
                end: source.len(),
            });
        }
        Ok(Self {
            source,
            members,
            set_path: set.to_owned(),
        })
    }

    pub fn diagnostic(&self, error: &Error) -> String {
        if error.span == Span::default() {
            return format!("{}: error: {}", self.set_path.display(), error.message);
        }
        let pos = error.span.start.min(self.source.len());
        let member = self
            .members
            .iter()
            .find(|m| pos >= m.start && pos < m.end)
            .unwrap_or_else(|| self.members.last().unwrap());
        let local = Error::new(
            Span {
                start: pos.saturating_sub(member.start).min(member.text.len()),
                end: error
                    .span
                    .end
                    .saturating_sub(member.start)
                    .min(member.text.len()),
            },
            &error.message,
        );
        local.diagnostic(&member.path.to_string_lossy(), &member.text)
    }

    pub fn validate(&self, entry: Option<&str>) -> Result<Program, String> {
        compile(&self.source, entry).map_err(|e| self.diagnostic(&e))
    }

    pub fn write_new(&self, output: &Path) -> Result<(), String> {
        self.write_created(output, |file| {
            file.write_all(self.source.as_bytes())
                .and_then(|_| file.sync_all())
        })
    }

    #[cfg(test)]
    pub fn write_with(
        &self,
        output: &Path,
        writer: impl FnOnce(&mut File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        self.write_created(output, writer)
    }

    fn write_created(
        &self,
        output: &Path,
        writer: impl FnOnce(&mut File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        write_source_new(output, writer)
    }
}

pub fn write_source_new(
    output: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    if output.extension().and_then(|x| x.to_str()) != Some("aud") {
        return Err("output must have .aud extension".into());
    }
    if output
        .file_name()
        .and_then(|x| x.to_str())
        .is_none_or(|x| x.contains(':'))
    {
        return Err(
            "output file name must be UTF-8 without a colon (alternate streams are not supported)"
                .into(),
        );
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| format!("{}: cannot create new output: {e}", output.display()))?;
    if let Err(error) = writer(&mut file) {
        drop(file);
        let cleanup = fs::remove_file(output);
        return Err(format!(
            "{}: output write failed: {error}; partial-file cleanup: {cleanup:?}",
            output.display()
        ));
    }
    Ok(())
}
