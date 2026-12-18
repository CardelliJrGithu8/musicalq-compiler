use musicalqlang::ir::Program;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MAX_BYTES: usize = 65536;
pub const MAX_PARAMETERS: usize = 1024;

#[cfg(windows)]
pub fn same_file_identity(a: &Path, b: &Path) -> Result<bool, String> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};

    #[repr(C)]
    #[derive(Default, PartialEq, Eq)]
    struct FileId {
        volume: u64,
        id: [u8; 16],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut c_void,
            size: u32,
        ) -> i32;
    }
    fn open(path: &Path) -> Result<Option<File>, String> {
        match File::open(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!(
                "{}: cannot check preset alias: {e}",
                path.display()
            )),
        }
    }
    fn identity(file: &File, path: &Path) -> Result<FileId, String> {
        let mut info = FileId::default();
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                18,
                &mut info as *mut FileId as *mut c_void,
                std::mem::size_of::<FileId>() as u32,
            )
        };
        if ok == 0 {
            return Err(format!(
                "{}: cannot query preset file identity: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        Ok(info)
    }
    match (open(a)?, open(b)?) {
        (Some(a_file), Some(b_file)) => Ok(identity(&a_file, a)? == identity(&b_file, b)?),
        _ => Ok(false),
    }
}

#[cfg(not(windows))]
pub fn same_file_identity(_a: &Path, _b: &Path) -> Result<bool, String> {
    Err("preset render alias protection requires Windows".into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    words: BTreeMap<u32, u32>,
}

#[derive(Default)]
pub struct Migration {
    pub mappings: Vec<(u32, u32)>,
    pub dropped: Vec<u32>,
    pub initialized: Vec<(u32, u32)>,
    pub defaults: Vec<u32>,
}

pub(crate) fn parameter_ids(program: &Program) -> Result<BTreeMap<u32, u32>, String> {
    program.verify().map_err(|e| e.to_string())?;
    if program.params.is_empty() {
        return Err("presets require at least one explicitly identified parameter".into());
    }
    let mut ids = BTreeMap::new();
    for (index, slot) in program.params.iter().enumerate() {
        let id = program
            .param_info
            .get(&index)
            .and_then(|info| info.id)
            .ok_or_else(|| format!("parameter '{}' has no explicit stable id", slot.name))?;
        if id > i32::MAX as u32 || ids.insert(id, index as u32).is_some() {
            return Err(format!("invalid or duplicate stable id {id}"));
        }
    }
    Ok(ids)
}

impl Preset {
    pub fn migrate(&self, old: &Program, new: &Program, plan: &Migration) -> Result<Self, String> {
        self.resolve(old)?;
        let new_ids = parameter_ids(new)?;
        let mut mappings = BTreeMap::new();
        for &(from, to) in &plan.mappings {
            if !self.words.contains_key(&from) {
                return Err(format!("unknown old stable id {from} in --map"));
            }
            if !new_ids.contains_key(&to) {
                return Err(format!("unknown new stable id {to} in --map"));
            }
            if mappings.insert(from, to).is_some() {
                return Err(format!("duplicate mapping for old stable id {from}"));
            }
        }
        let mut dropped = BTreeSet::new();
        for &id in &plan.dropped {
            if !self.words.contains_key(&id) {
                return Err(format!("unknown old stable id {id} in --drop"));
            }
            if !dropped.insert(id) {
                return Err(format!("duplicate drop for old stable id {id}"));
            }
            if mappings.contains_key(&id) {
                return Err(format!("old stable id {id} cannot be mapped and dropped"));
            }
        }
        let mut initialized = BTreeMap::new();
        for &(id, bits) in &plan.initialized {
            if !new_ids.contains_key(&id) {
                return Err(format!("unknown new stable id {id} in --init"));
            }
            if initialized.insert(id, bits).is_some() {
                return Err(format!("duplicate initializer for new stable id {id}"));
            }
        }
        for &id in &plan.defaults {
            let index = *new_ids
                .get(&id)
                .ok_or_else(|| format!("unknown new stable id {id} in --default"))?;
            if initialized
                .insert(id, new.params[index as usize].initial.bits())
                .is_some()
            {
                return Err(format!("duplicate initializer for new stable id {id}"));
            }
        }
        let mut words = BTreeMap::new();
        for (&old_id, &bits) in &self.words {
            if dropped.contains(&old_id) {
                continue;
            }
            let id = *mappings.get(&old_id).unwrap_or(&old_id);
            if !new_ids.contains_key(&id) {
                return Err(format!(
                    "removed old stable id {old_id} needs --map or --drop"
                ));
            }
            if words.insert(id, bits).is_some() {
                return Err(format!("multiple old values target new stable id {id}"));
            }
        }
        for (id, bits) in initialized {
            if words.insert(id, bits).is_some() {
                return Err(format!("new stable id {id} already receives an old value"));
            }
        }
        let missing: Vec<u32> = new_ids
            .keys()
            .filter(|id| !words.contains_key(id))
            .copied()
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "new stable ids need --init or --default: {missing:?}"
            ));
        }
        Ok(Self { words })
    }

    pub fn capture(program: &Program, overrides: &[(u32, u32)]) -> Result<Self, String> {
        let ids = parameter_ids(program)?;
        let mut words: BTreeMap<u32, u32> = ids
            .iter()
            .map(|(id, index)| (*id, program.params[*index as usize].initial.bits()))
            .collect();
        for (id, bits) in overrides {
            let value = words
                .get_mut(id)
                .ok_or_else(|| format!("unknown stable parameter id {id}"))?;
            *value = *bits;
        }
        Ok(Self { words })
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("preset exceeds {MAX_BYTES} bytes"));
        }
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\r' && text.as_bytes().get(index + 1) != Some(&b'\n') {
                let line = text[..index].bytes().filter(|b| *b == b'\n').count() + 1;
                return Err(format!("line {line}: bare carriage return is not allowed"));
            }
        }
        let mut lines = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line));
        if lines.next() != Some("musicalq-preset 1") {
            return Err("line 1: expected musicalq-preset 1".into());
        }
        let mut words = BTreeMap::new();
        for (offset, line) in lines.enumerate() {
            let number = offset + 2;
            let fields: Vec<&str> = line.split([' ', '\t']).filter(|s| !s.is_empty()).collect();
            if fields.is_empty() {
                continue;
            }
            if fields.len() != 3 || fields[0] != "param" {
                return Err(format!("line {number}: expected param ID HEXBITS"));
            }
            if words.len() == MAX_PARAMETERS {
                return Err(format!(
                    "line {number}: preset exceeds {MAX_PARAMETERS} parameters"
                ));
            }
            if !fields[1].bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "line {number}: stable id must be decimal in 0..2147483647"
                ));
            }
            let id: u32 = fields[1]
                .parse()
                .ok()
                .filter(|id| *id <= i32::MAX as u32)
                .ok_or_else(|| {
                    format!("line {number}: stable id must be decimal in 0..2147483647")
                })?;
            if fields[2].len() != 8 || !fields[2].bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "line {number}: value must be exactly eight hexadecimal f32 bits"
                ));
            }
            let bits = u32::from_str_radix(fields[2], 16).map_err(|e| e.to_string())?;
            if words.insert(id, bits).is_some() {
                return Err(format!("line {number}: duplicate stable parameter id {id}"));
            }
        }
        if words.is_empty() {
            return Err("preset has no parameters".into());
        }
        Ok(Self { words })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let read = || -> Result<Self, String> {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let metadata = file.metadata().map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                return Err("preset input must be a regular file".into());
            }
            if metadata.len() > MAX_BYTES as u64 {
                return Err(format!("preset exceeds {MAX_BYTES} bytes"));
            }
            let mut bytes = Vec::new();
            file.take(MAX_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > MAX_BYTES {
                return Err(format!("preset exceeds {MAX_BYTES} bytes"));
            }
            let text =
                std::str::from_utf8(&bytes).map_err(|e| format!("preset is not UTF-8: {e}"))?;
            Self::parse(text)
        };
        read().map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn encode(&self) -> String {
        let mut text = String::from("musicalq-preset 1\n");
        for (id, bits) in &self.words {
            text.push_str(&format!("param {id} {bits:08x}\n"));
        }
        text
    }

    pub fn resolve(&self, program: &Program) -> Result<Vec<(u32, f32)>, String> {
        let ids = parameter_ids(program)?;
        let missing: Vec<u32> = ids
            .keys()
            .filter(|id| !self.words.contains_key(id))
            .copied()
            .collect();
        let unknown: Vec<u32> = self
            .words
            .keys()
            .filter(|id| !ids.contains_key(id))
            .copied()
            .collect();
        if !missing.is_empty() || !unknown.is_empty() {
            return Err(format!(
                "preset stable ids do not match '{}': missing {missing:?}; unknown {unknown:?}",
                program.name
            ));
        }
        Ok(self
            .words
            .iter()
            .map(|(id, bits)| (ids[id], f32::from_bits(*bits)))
            .collect())
    }

    pub fn write_new(&self, path: &Path) -> Result<(), String> {
        self.write_created(path, |file| {
            file.write_all(self.encode().as_bytes())
                .and_then(|_| file.sync_all())
        })
    }

    #[cfg(test)]
    pub fn write_with(
        &self,
        path: &Path,
        writer: impl FnOnce(&mut File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        self.write_created(path, writer)
    }

    fn write_created(
        &self,
        path: &Path,
        writer: impl FnOnce(&mut File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        if path.extension().and_then(|s| s.to_str()) != Some("audpreset")
            || path
                .file_name()
                .and_then(|s| s.to_str())
                .is_none_or(|s| s.contains(':'))
        {
            return Err("preset output needs .audpreset and a UTF-8 filename without colon".into());
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("{}: cannot create new preset: {e}", path.display()))?;
        if let Err(error) = writer(&mut file) {
            drop(file);
            let cleanup = fs::remove_file(path);
            return Err(format!(
                "{}: preset write failed: {error}; partial-file cleanup: {cleanup:?}",
                path.display()
            ));
        }
        Ok(())
    }
}
