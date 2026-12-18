use crate::{
    score_replay::ReplayFailure,
    session_replay::SessionReplay,
    session_store::Session,
    voice_router::Handle,
};
use musicalqlang::{
    backend::EVENT_CAPACITY,
    host::{CheckpointError, Instance, InstanceCheckpoint, Module},
};
use std::{path::Path, rc::Rc};

pub struct PairedSession<'a> {
    instance: Instance<'a>,
    replay: SessionReplay,
    owner: Rc<()>,
    split: bool,
    recipe_identity: String,
}

pub struct SessionCheckpoint<'a> {
    native: InstanceCheckpoint<'a>,
    replay: SessionReplay,
    owner: Rc<()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointFault {
    OwnerMismatch,
    Poisoned,
    Native(CheckpointError),
}

impl std::fmt::Display for CheckpointFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OwnerMismatch => f.write_str("checkpoint belongs to a different paired session"),
            Self::Poisoned => f.write_str("cannot capture a poisoned paired session"),
            Self::Native(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CheckpointFault {}

impl SessionCheckpoint<'_> {
    pub fn position(&self) -> u32 {
        self.replay.position()
    }

    pub fn automation_count(&self) -> usize {
        self.replay.automation_count()
    }

    pub fn state_bytes(&self) -> usize {
        self.native.state_bytes()
    }
}

impl<'a> PairedSession<'a> {
    pub fn prepare(module: &'a Module, session: &Session, maximum: usize, force_split: bool) -> Result<Self, String> {
        let (program, score) = session.resolve()?;
        let capacity = module.event_requirements().map_or(EVENT_CAPACITY as usize, |requirements| requirements.capacity as usize);
        let mut replay = SessionReplay::prepare(session, &program, &score, maximum, capacity)?;
        let mut instance = module.instance(session.config().rate as f32, maximum as u32)?;
        instance.check_identity(&program, Path::new("<paired-session-module>"))?;
        let split = force_split || module.event_requirements().is_none();
        replay.seek(&mut instance, 0, split).map_err(|error| format!("paired session preparation failed: {error:?}"))?;
        let recipe_identity = musicalqlang::table_resource::sha256(&session.encode());
        Ok(Self { instance, replay, owner: Rc::new(()), split, recipe_identity })
    }

    pub fn from_persistent(
        module: &'a Module,
        session: &Session,
        frame: u32,
        maximum: u32,
        split: bool,
        words: &[u32],
        assignments: &[(u32, Handle)],
        completions: &[(u32, Handle)],
    ) -> Result<Self, String> {
        let validated = crate::checkpoint_state::validate(session, frame, maximum, words, assignments, completions)?;
        let mut pair = Self::prepare(module, session, maximum as usize, split)?;
        if pair.split != split {
            return Err("checkpoint native dispatch is unavailable in the loaded image".into());
        }
        pair.instance.check_identity(&validated.program, Path::new("<persistent-checkpoint-module>"))?;
        let native = unsafe { pair.instance.import_checkpoint_words(words) }.map_err(|error| error.to_string())?;
        pair.instance.restore_checkpoint(&native).map_err(|error| error.to_string())?;
        pair.replay = validated.replay;
        Ok(pair)
    }

    pub fn module_matches(&self, module: &Module) -> bool {
        self.instance.belongs_to(module)
    }

    pub fn recipe_identity(&self) -> &str {
        &self.recipe_identity
    }

    pub fn checkpoint(&self) -> Result<SessionCheckpoint<'a>, CheckpointFault> {
        if self.replay.poisoned() {
            return Err(CheckpointFault::Poisoned);
        }
        Ok(SessionCheckpoint {
            native: self.instance.checkpoint(),
            replay: self.replay.clone(),
            owner: Rc::clone(&self.owner),
        })
    }

    pub fn restore_checkpoint(&mut self, checkpoint: &SessionCheckpoint<'_>) -> Result<(), CheckpointFault> {
        if !Rc::ptr_eq(&self.owner, &checkpoint.owner) {
            return Err(CheckpointFault::OwnerMismatch);
        }
        let replacement = checkpoint.replay.clone();
        self.instance.restore_checkpoint(&checkpoint.native).map_err(CheckpointFault::Native)?;
        self.replay = replacement;
        Ok(())
    }

    pub fn process(&mut self, output: &mut [f32]) -> Result<(), ReplayFailure> {
        self.replay.process(&mut self.instance, output, self.split)
    }

    pub fn seek(&mut self, target: u32) -> Result<(), ReplayFailure> {
        self.replay.seek(&mut self.instance, target, self.split)
    }

    pub fn state_bits(&self) -> &[u32] {
        self.instance.state_bits()
    }

    pub fn position(&self) -> u32 {
        self.replay.position()
    }

    pub fn assignment(&self, voice: usize) -> Option<(Handle, bool)> {
        self.replay.assignment(voice)
    }

    pub fn assignments(&self) -> &[(u32, Handle)] {
        self.replay.assignments()
    }

    pub fn completions(&self) -> &[(u32, Handle)] {
        self.replay.completions()
    }

    pub fn automation_count(&self) -> usize {
        self.replay.automation_count()
    }

    pub fn poisoned(&self) -> bool {
        self.replay.poisoned()
    }

    pub fn event_slots(&self) -> usize {
        self.replay.event_slots()
    }

    pub fn split_events(&self) -> bool {
        self.split
    }
}
