//! Exact-owned output archival. Emission keeps its original paths and gates.
//! This protects recoverable prior bytes; it is not a bundle/crash transaction.
use crate::Result;
use std::{fs::{self, File, OpenOptions}, io::Write, path::{Path, PathBuf}};

const SUFFIXES: &[&str] = &["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt",
    "disassembly.txt", "ll", "optimized.ll", "bin", "s", "allocation.txt", "allocation.json", "program.txt",
    "object-diagnostics.json", "compact.txt", "lib", "exp", "source.aud", "wav", "build-state.json",
    // Claude's llvm-lanes plan and attempt record (CL06 review, m5).
    "lanes.txt"];
const REQUIRED: &[&str] = &["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt", "disassembly.txt"];

pub(crate) fn logged<T>(emission: Result<T>, logging: Result<()>) -> Result<T> {
    match (emission, logging) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(format!("cannot retain commands log: {error}")),
        (Err(error), Err(logging)) => Err(format!("{error}; cannot retain commands log: {logging}")),
    }
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() { match c {
        '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
        c if c <= '\u{1f}' => { use std::fmt::Write; write!(out, "\\u{:04x}", c as u32).unwrap(); },
        c => out.push(c),
    } }
    out.push('"'); out
}
fn normal(path: &Path, directory: bool) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            #[cfg(windows)]
            { use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 { return Err(format!("output namespace contains a reparse point: {}", path.display())); } }
            if meta.file_type().is_symlink() || if directory { !meta.is_dir() } else { !meta.is_file() } {
                return Err(format!("output namespace has an unexpected file type: {}", path.display()));
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}
fn directory(path: &Path) -> Result<()> {
    if !normal(path, true)? { fs::create_dir(path).map_err(|e| format!("{}: {e}", path.display()))?; }
    normal(path, true)?; Ok(())
}
struct Lock { path: PathBuf, file: Option<File> }
impl Drop for Lock { fn drop(&mut self) { self.file.take(); let _ = fs::remove_file(&self.path); } }

pub(crate) struct Output {
    root: PathBuf, stem: String, history: String, attempt: u64, archive: PathBuf,
    phase: &'static str, root_started: bool, emission_started: bool, active: bool, _lock: Lock,
}
impl Output {
    pub(crate) fn begin(root: &Path, stem: &str) -> Result<Self> {
        if stem.is_empty() || !stem.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-'|b'_')) {
            return Err("invalid compiler output stem".into());
        }
        normal(root, true)?;
        let internal_table = matches!(stem, crate::artifact::NATIVE_ALLOCATED_TABLE_STEM | crate::artifact::NATIVE_SCRATCH_TABLE_STEM);
        let with_map = internal_table || stem == "public-native" || stem == crate::public::NATIVE_STEREO_TABLE_STEM;
        let owned: Vec<_> = SUFFIXES.iter().copied().chain(with_map.then_some("map"))
            .chain(internal_table.then_some("table-audit.json"))
            .map(|suffix| root.join(format!("{stem}.{suffix}"))).collect();
        for path in &owned { normal(path, false)?; }
        let history_root = root.join(".musicalq-history"); normal(&history_root, true)?;
        let family = history_root.join(stem); normal(&family, true)?;
        let lock_path = root.join(format!(".{stem}.build-lock"));
        let lock_file = OpenOptions::new().write(true).create_new(true).open(&lock_path)
            .map_err(|e| format!("output family busy or lock unavailable at {}: {e}; no emission started", lock_path.display()))?;
        let mut lock = Lock { path: lock_path, file: Some(lock_file) };
        writeln!(lock.file.as_mut().unwrap(), "compiler-artifact pid={}", std::process::id()).map_err(|e| e.to_string())?;
        directory(&history_root)?; directory(&family)?;
        let mut maximum = 0u64;
        for entry in fs::read_dir(&family).map_err(|e| e.to_string())? {
            let name = entry.map_err(|e| e.to_string())?.file_name();
            if let Some(n) = name.to_str().and_then(|s| s.strip_prefix("attempt-")).and_then(|s| s.parse::<u64>().ok()) { maximum = maximum.max(n); }
        }
        let attempt = maximum.checked_add(1).ok_or("output attempt counter overflow")?;
        let archive = family.join(format!("attempt-{attempt:06}"));
        fs::create_dir(&archive).map_err(|e| format!("cannot reserve output attempt {}: {e}", archive.display()))?;
        let history = format!(".musicalq-history/{stem}/attempt-{attempt:06}");
        let mut output = Self { root: root.into(), stem: stem.into(), history, attempt, archive,
            phase: "preparation", root_started: false, emission_started: false, active: true, _lock: lock };
        let preparation = (|| -> Result<()> {
            output.receipt("started", None, true)?;
            let previous = output.archive.join("previous"); fs::create_dir(&previous).map_err(|e| e.to_string())?;
            let mut present = Vec::new();
            for path in &owned {
                if normal(path, false)? {
                    let target = previous.join(path.file_name().unwrap());
                    // The reserved destination is new. Never overwrite history.
                    let mut destination = OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| e.to_string())?;
                    let data = fs::read(path).map_err(|e| format!("cannot snapshot {}: {e}", path.display()))?;
                    destination.write_all(&data).map_err(|e| e.to_string())?; drop(destination);
                    if fs::read(&target).map_err(|e| e.to_string())? != data { return Err("output snapshot verification failed".into()); }
                    present.push(path.clone());
                }
            }
            for path in &present {
                if fs::read(path).map_err(|e| e.to_string())? != fs::read(previous.join(path.file_name().unwrap())).map_err(|e| e.to_string())? {
                    return Err("output changed during snapshot; no emission started".into());
                }
            }
            fs::write(output.archive.join("previous-files.txt"), present.iter().map(|p| format!("{}\n", p.file_name().unwrap().to_string_lossy())).collect::<String>()).map_err(|e| e.to_string())?;
            // Declare replacement before clearing. DLL is first in SUFFIXES:
            // a locked prior DLL prevents all payload clearing/emission.
            output.root_started = true;
            output.receipt("started", None, true)?;
            for path in present {
                if path != output.state_path() { fs::remove_file(&path).map_err(|e| format!("cannot clear owned output {}: {e}", path.display()))?; }
            }
            output.emission_started = true; output.phase = "emission";
            output.receipt("started", None, true)
        })();
        if let Err(error) = preparation { return Err(output.reject(error)); }
        Ok(output)
    }
    fn state_path(&self) -> PathBuf { self.root.join(format!("{}.build-state.json", self.stem)) }
    fn receipt_text(&self, status: &str, error: Option<&str>, cleanup_complete: bool) -> String {
        let text = format!("{{\n  \"schema\":1,\n  \"scope\":\"compiler-artifact\",\n  \"status\":{},\n  \"phase\":{},\n  \"stem\":{},\n  \"attempt\":{},\n  \"history\":{},\n  \"error\":{},\n  \"cleanup_complete\":{},\n  \"root_started\":{}\n}}\n", quote(status), quote(self.phase), quote(&self.stem), self.attempt, quote(&self.history), error.map_or_else(|| "null".into(), quote), cleanup_complete, self.root_started);
        text
    }
    fn receipt(&self, status: &str, error: Option<&str>, cleanup_complete: bool) -> Result<()> {
        let text = self.receipt_text(status, error, cleanup_complete);
        fs::write(self.archive.join("result.json"), &text).map_err(|e| format!("cannot record output attempt: {e}"))?;
        if self.root_started { fs::write(self.state_path(), text).map_err(|e| format!("cannot record current output state: {e}"))?; }
        Ok(())
    }
    fn reject(&mut self, mut error: String) -> String {
        let mut complete = self.emission_started || !self.root_started;
        if self.emission_started {
            let rejected = self.archive.join("rejected");
            if let Err(e) = fs::create_dir(&rejected) { complete = false; error.push_str(&format!("; cannot create quarantine: {e}")); }
            else {
                for suffix in ["dll", "metadata.json"] {
                    let path = self.root.join(format!("{}.{suffix}", self.stem));
                    match normal(&path, false) {
                        Ok(false) => (),
                        Ok(true) => if let Err(e) = fs::rename(&path, rejected.join(path.file_name().unwrap())) {
                            complete = false; error.push_str(&format!("; cannot quarantine {}: {e}", path.display()));
                        },
                        Err(e) => { complete = false; error.push_str(&format!("; {e}")); },
                    }
                }
            }
        }
        if let Err(e) = self.receipt("rejected", Some(&error), complete) {
            error.push_str(&format!("; {e}"));
            // A root-state failure must not leave the available attempt receipt
            // claiming that rejection bookkeeping completed successfully.
            let text = self.receipt_text("rejected", Some(&error), false);
            if let Err(e) = fs::write(self.archive.join("result.json"), text) {
                error.push_str(&format!("; cannot retain rejection receipt: {e}"));
            }
        }
        self.active = false;
        format!("{error}; compiler output attempt rejected; see {}", self.archive.join("result.json").display())
    }
    pub(crate) fn finish<T>(mut self, result: Result<T>) -> Result<T> {
        let result = result.and_then(|value| {
            self.phase = "finalize";
            for suffix in REQUIRED {
                if !normal(&self.root.join(format!("{}.{suffix}", self.stem)), false)? { return Err(format!("accepted output missing {suffix}")); }
            }
            self.receipt("accepted", None, true)?;
            Ok(value)
        });
        match result { Ok(value) => { self.active = false; Ok(value) }, Err(error) => Err(self.reject(error)) }
    }
}
impl Drop for Output { fn drop(&mut self) { if self.active { self.reject("output attempt abandoned before completion".into()); } } }

#[cfg(test)]
#[path = "../tests/support/output_guard.rs"]
mod tests;
