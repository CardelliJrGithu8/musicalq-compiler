use crate::{checkpoint_library::PinnedModule, checkpoint_replay::PairedSession, checkpoint_state, score_store, session_store::{self, Session}, voice_router::Handle};
use musicalqlang::{ir::MAX_EXACT_STATE_BYTES, table_resource::sha256};
use std::{fs::File, io::Read, path::Path};

pub const MAX_HEADER: usize = 4096;
pub const RECORD_BYTES: usize = 20;
pub const MAX_BYTES: usize = MAX_HEADER + session_store::MAX_BYTES + MAX_EXACT_STATE_BYTES + 2 * score_store::MAX_ACTIONS * RECORD_BYTES;

#[derive(Clone)]
pub struct Checkpoint {
    library_sha256: String,
    session_bytes: Vec<u8>,
    frame: u32,
    maximum: u32,
    split: bool,
    words: Vec<u32>,
    assignments: Vec<(u32, Handle)>,
    completions: Vec<(u32, Handle)>,
}

pub fn is_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn decimal(value: &str, maximum: usize) -> Result<usize, String> {
    let parsed = score_store::decimal(value, maximum as u64)? as usize;
    if parsed.to_string() != value {
        return Err("checkpoint decimals must use canonical unsigned spelling".into());
    }
    Ok(parsed)
}

fn receipt_bytes(records: &[(u32, Handle)], bytes: &mut Vec<u8>) {
    for (frame, handle) in records {
        bytes.extend_from_slice(&frame.to_le_bytes());
        bytes.extend_from_slice(&(handle.voice as u32).to_le_bytes());
        bytes.extend_from_slice(&handle.id.to_le_bytes());
        bytes.extend_from_slice(&handle.token.to_le_bytes());
    }
}

fn receipts(bytes: &[u8]) -> Vec<(u32, Handle)> {
    bytes.chunks_exact(RECORD_BYTES).map(|row| {
        let frame = u32::from_le_bytes(row[0..4].try_into().unwrap());
        let voice = u32::from_le_bytes(row[4..8].try_into().unwrap()) as usize;
        let id = u64::from_le_bytes(row[8..16].try_into().unwrap());
        let token = u32::from_le_bytes(row[16..20].try_into().unwrap());
        (frame, Handle { voice, id, token })
    }).collect()
}

impl Checkpoint {
    pub fn capture(library: &PinnedModule, session_bytes: Vec<u8>, pair: &PairedSession<'_>) -> Result<Self, String> {
        let session = Session::parse(&session_bytes)?;
        if !pair.module_matches(library.module()) || sha256(&session.encode()) != pair.recipe_identity() {
            return Err("checkpoint capture library or recipe does not belong to the paired owner".into());
        }
        if pair.poisoned() {
            return Err("cannot persist a poisoned paired session".into());
        }
        let checkpoint = Self {
            library_sha256: library.sha256().into(), session_bytes, frame: pair.position(),
            maximum: pair.state_bits()[1], split: pair.split_events(), words: pair.state_bits().to_vec(),
            assignments: pair.assignments().to_vec(), completions: pair.completions().to_vec(),
        };
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    pub fn validate(&self) -> Result<Session, String> {
        if !is_digest(&self.library_sha256) || self.session_bytes.len() > session_store::MAX_BYTES
            || self.assignments.len() > score_store::MAX_ACTIONS || self.completions.len() > score_store::MAX_ACTIONS
        {
            return Err("checkpoint digest or section count is invalid".into());
        }
        let session = Session::parse(&self.session_bytes)?;
        checkpoint_state::validate(&session, self.frame, self.maximum, &self.words, &self.assignments, &self.completions)?;
        Ok(session)
    }

    pub fn restore<'a>(&self, library: &'a PinnedModule) -> Result<PairedSession<'a>, String> {
        if library.sha256() != self.library_sha256 {
            return Err("checkpoint requires different exact DLL bytes; migration is not implicit".into());
        }
        let session = self.validate()?;
        PairedSession::from_persistent(library.module(), &session, self.frame, self.maximum, self.split, &self.words, &self.assignments, &self.completions)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut payload = self.session_bytes.clone();
        for word in &self.words { payload.extend_from_slice(&word.to_le_bytes()); }
        receipt_bytes(&self.assignments, &mut payload);
        receipt_bytes(&self.completions, &mut payload);
        let prefix = format!("musicalq-session-checkpoint 1\nlibrary-sha256 {}\nframe {}\nmax-frames {}\ndispatch {}\nsession-bytes {}\nstate-words {}\nassignment-count {}\ncompletion-count {}\n", self.library_sha256, self.frame, self.maximum, if self.split { "split" } else { "native" }, self.session_bytes.len(), self.words.len(), self.assignments.len(), self.completions.len());
        let mut checked = prefix.as_bytes().to_vec();
        checked.extend_from_slice(b"payload\n");
        checked.extend_from_slice(&payload);
        let mut bytes = prefix.into_bytes();
        bytes.extend_from_slice(format!("content-sha256 {}\npayload\n", sha256(&checked)).as_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES { return Err("checkpoint exceeds the format domain".into()); }
        let marker = b"\npayload\n";
        let header_end = bytes.windows(marker.len()).take(MAX_HEADER).position(|window| window == marker).ok_or("checkpoint payload marker/header bound is invalid")?;
        if header_end + marker.len() > MAX_HEADER { return Err("checkpoint header exceeds its format domain".into()); }
        let header = std::str::from_utf8(&bytes[..header_end]).map_err(|error| error.to_string())?;
        if !header.is_ascii() || header.contains('\r') { return Err("checkpoint header must be ASCII LF".into()); }
        let lines: Vec<_> = header.split('\n').collect();
        if lines.len() != 10 || lines[0] != "musicalq-session-checkpoint 1" { return Err("checkpoint version/header is unsupported".into()); }
        let field = |index: usize, key: &str| -> Result<&str, String> {
            lines[index].strip_prefix(key).ok_or_else(|| format!("checkpoint expected ordered field {key}"))
        };
        let library_sha256 = field(1, "library-sha256 ")?.to_string();
        let frame = decimal(field(2, "frame ")?, 1_000_000)? as u32;
        let maximum = decimal(field(3, "max-frames ")?, 4096)? as u32;
        let split = match field(4, "dispatch ")? { "native" => false, "split" => true, _ => return Err("checkpoint dispatch is invalid".into()) };
        let session_bytes = decimal(field(5, "session-bytes ")?, session_store::MAX_BYTES)?;
        let state_words = decimal(field(6, "state-words ")?, MAX_EXACT_STATE_BYTES / 4)?;
        let assignment_count = decimal(field(7, "assignment-count ")?, score_store::MAX_ACTIONS)?;
        let completion_count = decimal(field(8, "completion-count ")?, score_store::MAX_ACTIONS)?;
        let content_digest = field(9, "content-sha256 ")?;
        if !is_digest(&library_sha256) || !is_digest(content_digest) { return Err("checkpoint digest spelling is invalid".into()); }
        let payload = &bytes[header_end + marker.len()..];
        let state_bytes = state_words.checked_mul(4).ok_or("checkpoint size overflow")?;
        let assignment_bytes = assignment_count.checked_mul(RECORD_BYTES).ok_or("checkpoint size overflow")?;
        let completion_bytes = completion_count.checked_mul(RECORD_BYTES).ok_or("checkpoint size overflow")?;
        let total = session_bytes.checked_add(state_bytes).and_then(|value| value.checked_add(assignment_bytes)).and_then(|value| value.checked_add(completion_bytes)).ok_or("checkpoint size overflow")?;
        if payload.len() != total { return Err("checkpoint payload lengths differ or contain trailing data".into()); }
        let mut checked = lines[..9].join("\n").into_bytes();
        checked.extend_from_slice(b"\npayload\n");
        checked.extend_from_slice(payload);
        if sha256(&checked) != content_digest { return Err("checkpoint content digest differs".into()); }
        let words = payload[session_bytes..session_bytes + state_bytes].chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
        let assignment_start = session_bytes + state_bytes;
        let completion_start = assignment_start + assignment_bytes;
        let checkpoint = Self { library_sha256, session_bytes: payload[..session_bytes].to_vec(), frame, maximum, split, words,
            assignments: receipts(&payload[assignment_start..completion_start]), completions: receipts(&payload[completion_start..]) };
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        if !file.metadata().map_err(|error| error.to_string())?.is_file() { return Err("checkpoint input must be a regular file".into()); }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        Self::parse(&bytes)
    }

    pub fn write_new(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        session_store::write_bytes_new(path, "audcheckpoint", &self.encode())
    }

    pub fn write_session_new(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        session_store::write_bytes_new(path, "audsession", &self.session_bytes)
    }

    pub fn library_sha256(&self) -> &str { &self.library_sha256 }
    pub fn frame(&self) -> u32 { self.frame }
    pub fn maximum(&self) -> u32 { self.maximum }
    pub fn split(&self) -> bool { self.split }
    pub fn words(&self) -> &[u32] { &self.words }
    pub fn assignments(&self) -> &[(u32, Handle)] { &self.assignments }
    pub fn completions(&self) -> &[(u32, Handle)] { &self.completions }
    pub fn session_bytes(&self) -> &[u8] { &self.session_bytes }
}
