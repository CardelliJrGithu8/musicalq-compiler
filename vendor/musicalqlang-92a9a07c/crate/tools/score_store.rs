use crate::{
    event_cursor::EventCursor,
    voice_router::{Action, Handle, Router, LAST_TOKEN},
};
use musicalqlang::ir::Program;
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

pub const MAX_BYTES: usize = 1_048_576;
pub const MAX_ACTIONS: usize = 4096;

pub struct Score {
    group: String,
    voices: usize,
    actions: Vec<(u32, Action)>,
}

pub struct PreparedScore {
    pub cursor: EventCursor,
    assignments: Vec<(u32, Handle)>,
}

pub fn decimal(text: &str, maximum: u64) -> Result<u64, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("expected unsigned decimal in 0..{maximum}"));
    }
    text.parse::<u64>()
        .ok()
        .filter(|n| *n <= maximum)
        .ok_or_else(|| format!("expected unsigned decimal in 0..{maximum}"))
}

fn id(text: &str) -> Result<u64, String> {
    decimal(text, u64::MAX).and_then(|n| {
        if n == 0 {
            Err("note ID must be nonzero".into())
        } else {
            Ok(n)
        }
    })
}

fn value(text: &str, maximum: f32) -> Result<f32, String> {
    text.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && (0.0..=maximum).contains(n))
        .ok_or_else(|| format!("expected finite binary32 value in 0..{maximum}"))
}

impl Score {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("score exceeds {MAX_BYTES} bytes"));
        }
        for (i, byte) in text.bytes().enumerate() {
            if byte == b'\r' && text.as_bytes().get(i + 1) != Some(&b'\n') {
                return Err("score refuses bare carriage return".into());
            }
        }
        let mut lines = text.split('\n').map(|s| s.strip_suffix('\r').unwrap_or(s));
        if lines.next() != Some("musicalq-score 1") {
            return Err("line 1: expected musicalq-score 1 (UTF-8 without BOM)".into());
        }
        let group_line: Vec<_> = lines
            .next()
            .unwrap_or("")
            .split_ascii_whitespace()
            .collect();
        let ["group", group] = group_line.as_slice() else {
            return Err("line 2: expected group ENTRY.GROUP".into());
        };
        if group.len() > 256
            || !group.contains('.')
            || !group.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().enumerate().all(|(i, b)| {
                        b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit())
                    })
            })
        {
            return Err("line 2: group needs dotted ASCII identifiers within 256 bytes".into());
        }
        let voice_line: Vec<_> = lines
            .next()
            .unwrap_or("")
            .split_ascii_whitespace()
            .collect();
        let ["voices", voices] = voice_line.as_slice() else {
            return Err("line 3: expected voices N".into());
        };
        let voices = decimal(voices, 128).map_err(|e| format!("line 3: {e}"))? as usize;
        if voices == 0 {
            return Err("line 3: voices must be 1..128".into());
        }
        let mut actions = Vec::new();
        let mut ended = false;
        let mut on_ids = BTreeSet::new();
        for (offset, line) in lines.enumerate() {
            let number = offset + 4;
            let fields: Vec<_> = line.split([' ', '\t']).filter(|s| !s.is_empty()).collect();
            if fields.is_empty() {
                continue;
            }
            let error = |message: String| format!("line {number}: {message}");
            if ended {
                return Err(error("only blank lines may follow end".into()));
            }
            if fields == ["end"] {
                ended = true;
                continue;
            }
            if actions.len() == MAX_ACTIONS {
                return Err(error(format!("score exceeds {MAX_ACTIONS} actions")));
            }
            let (frame,action) = match fields.as_slice() {
                ["on",frame,note,pitch,velocity] => {
                    let note = id(note).map_err(error)?;
                    if !on_ids.insert(note) {return Err(error("on ID is reused within the score".into()));}
                    (decimal(frame,u32::MAX as u64).map_err(error)? as u32,Action::On{id:note,pitch:value(pitch,127.0).map_err(error)?,velocity:value(velocity,1.0).map_err(error)?})
                }
                ["off",frame,note] => (decimal(frame,u32::MAX as u64).map_err(error)? as u32,Action::Off{id:id(note).map_err(error)?}),
                ["finish",frame,voice,note,token] => {
                    let voice = decimal(voice,voices as u64-1).map_err(error)? as usize;
                    let token = decimal(token,LAST_TOKEN as u64).map_err(error)? as u32;
                    if token == 0 {return Err(error("finish token must be 1..16777215".into()));}
                    (decimal(frame,u32::MAX as u64).map_err(error)? as u32,Action::Finished(Handle{voice,id:id(note).map_err(error)?,token}))
                }
                _ => return Err(error("expected on FRAME ID PITCH VELOCITY, off FRAME ID, finish FRAME VOICE ID TOKEN or end".into())),
            };
            if actions.last().is_some_and(|(last, _)| *last > frame) {
                return Err(error("action frames must be nondecreasing".into()));
            }
            actions.push((frame, action));
        }
        if !ended {
            return Err("score needs final end".into());
        }
        Ok(Self {
            group: (*group).to_owned(),
            voices,
            actions,
        })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return Err("score must be a bounded regular file".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        Self::parse(text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn voices(&self) -> usize {
        self.voices
    }
    pub fn actions(&self) -> &[(u32, Action)] {
        &self.actions
    }
    pub fn group(&self) -> &str {
        &self.group
    }

    pub fn prepare<const N: usize>(
        &self,
        program: &Program,
        max_frames: u32,
        capacity: usize,
    ) -> Result<PreparedScore, String> {
        program.verify().map_err(|e| e.to_string())?;
        if self.voices != N {
            return Err("score voice count differs from prepared adapter".into());
        }
        let mut router = Router::<N>::from_program(program, &self.group)
            .map_err(|e| format!("score voice layout: {e:?}"))?;
        let mut events = Vec::new();
        let mut assignments = Vec::new();
        for &(frame, action) in &self.actions {
            let batch = router
                .route(action, frame)
                .map_err(|e| format!("score action at frame {frame}: {e:?}"))?;
            if let Action::On { .. } = action {
                assignments.push((frame, batch.handle.unwrap()));
            }
            events.extend(
                batch
                    .events()
                    .iter()
                    .map(|e| (frame as usize, e.index, e.value)),
            );
        }
        let cursor = EventCursor::new(&events, program.params.len() as u32, max_frames, capacity)?;
        Ok(PreparedScore {
            cursor,
            assignments,
        })
    }
}

impl PreparedScore {
    pub fn assignments(&self) -> &[(u32, Handle)] {
        &self.assignments
    }
}
