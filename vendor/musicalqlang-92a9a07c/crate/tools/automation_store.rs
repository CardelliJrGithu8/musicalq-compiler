use crate::preset_store::parameter_ids;
use musicalqlang::ir::Program;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const MAX_BYTES: usize = 1_048_576;
pub const MAX_EVENTS: usize = 16_384;
pub const MAX_PARAMETERS: usize = 1024;
pub const MAX_ACTIONS: usize = 3072;

#[derive(Default)]
pub struct Migration {
    pub mappings: Vec<(u32, u32)>,
    pub dropped: Vec<u32>,
    pub added: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timeline {
    ids: BTreeSet<u32>,
    records: Vec<(u32, u32, u32)>,
}

pub fn decimal(text: &str, maximum: u32) -> Result<u32, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("expected unsigned decimal in 0..{maximum}"));
    }
    text.parse::<u32>()
        .ok()
        .filter(|x| *x <= maximum)
        .ok_or_else(|| format!("expected unsigned decimal in 0..{maximum}"))
}

impl Timeline {
    pub fn migrate(&self, old: &Program, new: &Program, plan: &Migration) -> Result<Self, String> {
        if plan.mappings.len() > MAX_ACTIONS
            || plan.dropped.len() > MAX_ACTIONS - plan.mappings.len()
            || plan.added.len() > MAX_ACTIONS - plan.mappings.len() - plan.dropped.len()
        {
            return Err(format!("migration exceeds {MAX_ACTIONS} actions"));
        }
        self.resolve(old)?;
        let new_ids = parameter_ids(new)?;
        let mut mappings = BTreeMap::new();
        for &(from, to) in &plan.mappings {
            if !self.ids.contains(&from) {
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
            if !self.ids.contains(&id) {
                return Err(format!("unknown old stable id {id} in --drop"));
            }
            if !dropped.insert(id) {
                return Err(format!("duplicate drop for old stable id {id}"));
            }
            if mappings.contains_key(&id) {
                return Err(format!("old stable id {id} cannot be mapped and dropped"));
            }
        }
        let mut assigned = BTreeSet::new();
        let mut transfers = BTreeMap::new();
        for &old_id in &self.ids {
            if dropped.contains(&old_id) {
                continue;
            }
            let destination = *mappings.get(&old_id).unwrap_or(&old_id);
            if !new_ids.contains_key(&destination) {
                return Err(format!(
                    "removed old stable id {old_id} needs --map or --drop"
                ));
            }
            if !assigned.insert(destination) {
                return Err(format!(
                    "multiple old IDs target new stable id {destination}"
                ));
            }
            transfers.insert(old_id, destination);
        }
        let mut additions = BTreeSet::new();
        for &id in &plan.added {
            if !new_ids.contains_key(&id) {
                return Err(format!("unknown new stable id {id} in --add"));
            }
            if !additions.insert(id) {
                return Err(format!("duplicate addition for new stable id {id}"));
            }
            if !assigned.insert(id) {
                return Err(format!(
                    "new stable id {id} already receives an old timeline"
                ));
            }
        }
        let missing: Vec<_> = new_ids.keys().filter(|id| !assigned.contains(id)).collect();
        if !missing.is_empty() {
            return Err(format!("new stable ids {missing:?} need explicit --add"));
        }
        let records: Vec<_> = self
            .records
            .iter()
            .filter_map(|&(frame, id, bits)| {
                transfers
                    .get(&id)
                    .map(|destination| (frame, *destination, bits))
            })
            .collect();
        Self::capture(new, &records)
    }

    pub fn capture(program: &Program, records: &[(u32, u32, u32)]) -> Result<Self, String> {
        let ids: BTreeSet<_> = parameter_ids(program)?.keys().copied().collect();
        if records.len() > MAX_EVENTS {
            return Err(format!("automation exceeds {MAX_EVENTS} events"));
        }
        for (_, id, _) in records {
            if !ids.contains(id) {
                return Err(format!("unknown stable parameter id {id}"));
            }
        }
        let mut records = records.to_vec();
        records.sort_by_key(|(frame, _, _)| *frame);
        Ok(Self { ids, records })
    }

    pub fn records(&self) -> &[(u32, u32, u32)] {
        &self.records
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("automation exceeds {MAX_BYTES} bytes"));
        }
        for (offset, byte) in text.bytes().enumerate() {
            if byte == b'\r' && text.as_bytes().get(offset + 1) != Some(&b'\n') {
                let line = text[..offset].bytes().filter(|b| *b == b'\n').count() + 1;
                return Err(format!("line {line}: bare carriage return is not allowed"));
            }
        }
        let mut lines = text.split('\n').map(|s| s.strip_suffix('\r').unwrap_or(s));
        if lines.next() != Some("musicalq-automation 1") {
            return Err("line 1: expected musicalq-automation 1 (UTF-8 without BOM)".into());
        }
        let mut ids = BTreeSet::new();
        let mut records = Vec::new();
        for (offset, line) in lines.enumerate() {
            let number = offset + 2;
            let fields: Vec<_> = line.split([' ', '\t']).filter(|x| !x.is_empty()).collect();
            if fields.is_empty() {
                continue;
            }
            let error = |message: String| format!("line {number}: {message}");
            match fields.as_slice() {
                ["param", id] => {
                    if !records.is_empty() {
                        return Err(error("parameter declarations must precede events".into()));
                    }
                    if ids.len() == MAX_PARAMETERS {
                        return Err(error(format!(
                            "automation exceeds {MAX_PARAMETERS} parameters"
                        )));
                    }
                    let id = decimal(id, i32::MAX as u32).map_err(error)?;
                    if !ids.insert(id) {
                        return Err(error(format!("duplicate stable id {id}")));
                    }
                }
                ["event", frame, id, bits] => {
                    if records.len() == MAX_EVENTS {
                        return Err(error(format!("automation exceeds {MAX_EVENTS} events")));
                    }
                    let frame = decimal(frame, u32::MAX).map_err(error)?;
                    let id = decimal(id, i32::MAX as u32).map_err(error)?;
                    if !ids.contains(&id) {
                        return Err(error(format!("event uses undeclared stable id {id}")));
                    }
                    if bits.len() != 8 || !bits.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(error(
                            "event requires exactly eight hexadecimal word digits".into(),
                        ));
                    }
                    let bits = u32::from_str_radix(bits, 16)
                        .map_err(|_| error("invalid raw word".into()))?;
                    if records
                        .last()
                        .is_some_and(|(previous, _, _)| *previous > frame)
                    {
                        return Err(error("event frames must be nondecreasing".into()));
                    }
                    records.push((frame, id, bits));
                }
                _ => return Err(error("expected param ID or event FRAME ID HEXBITS".into())),
            }
        }
        if ids.is_empty() {
            return Err("automation requires at least one declared stable id".into());
        }
        Ok(Self { ids, records })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let read = || -> Result<Self, String> {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let metadata = file.metadata().map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                return Err("automation input must be a regular file".into());
            }
            if metadata.len() > MAX_BYTES as u64 {
                return Err(format!("automation exceeds {MAX_BYTES} bytes"));
            }
            let mut bytes = Vec::new();
            file.take(MAX_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > MAX_BYTES {
                return Err(format!("automation exceeds {MAX_BYTES} bytes"));
            }
            let text =
                std::str::from_utf8(&bytes).map_err(|e| format!("automation is not UTF-8: {e}"))?;
            Self::parse(text)
        };
        read().map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn encode(&self) -> String {
        let mut result = String::from("musicalq-automation 1\n");
        for id in &self.ids {
            result.push_str(&format!("param {id}\n"));
        }
        for (frame, id, bits) in &self.records {
            result.push_str(&format!("event {frame} {id} {bits:08x}\n"));
        }
        result
    }

    pub fn resolve(&self, program: &Program) -> Result<Vec<(usize, u32, f32)>, String> {
        let ids = parameter_ids(program)?;
        let required: BTreeSet<_> = ids.keys().copied().collect();
        if self.ids != required {
            let missing: Vec<_> = required.difference(&self.ids).collect();
            let unknown: Vec<_> = self.ids.difference(&required).collect();
            return Err(format!(
                "automation stable ids do not match '{}': missing {missing:?}; unknown {unknown:?}",
                program.name
            ));
        }
        Ok(self
            .records
            .iter()
            .map(|(frame, id, bits)| (*frame as usize, ids[id], f32::from_bits(*bits)))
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
        if path.extension().and_then(|s| s.to_str()) != Some("audautomation")
            || path
                .file_name()
                .and_then(|s| s.to_str())
                .is_none_or(|s| s.contains(':'))
        {
            return Err(
                "automation output needs .audautomation and a UTF-8 filename without colon".into(),
            );
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("{}: cannot create new automation: {e}", path.display()))?;
        if let Err(error) = writer(&mut file) {
            drop(file);
            let cleanup = fs::remove_file(path);
            return Err(format!(
                "{}: automation write failed: {error}; partial-file cleanup: {cleanup:?}",
                path.display()
            ));
        }
        Ok(())
    }
}
