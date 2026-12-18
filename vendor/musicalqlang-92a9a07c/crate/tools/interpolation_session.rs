use crate::{
    automation_store::Timeline,
    event_cursor::{EventCursor, PlaybackError},
    interpolation_durations,
    prepared_interpolation::Policy,
    preset_store::Preset,
    streamed_interpolation::{
        self, Bridge, BridgePin, CheckpointFault, Config, ProcessStats, Stream, StreamCheckpoint,
    },
};
use musicalqlang::{host::Module, ir::Program};
use std::rc::Rc;

pub struct Session<'a> {
    owner: Rc<()>,
    stream: Stream<'a>,
    targets: EventCursor,
    durations: EventCursor,
    initial: StreamCheckpoint<'a>,
    total: u32,
}

pub struct SessionCheckpoint<'a> {
    owner: Rc<()>,
    stream: StreamCheckpoint<'a>,
    targets: EventCursor,
    durations: EventCursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Horizon,
    Stream(streamed_interpolation::Error),
    Cursor(PlaybackError),
}

impl SessionCheckpoint<'_> {
    pub fn position(&self) -> u64 {
        self.targets.position()
    }
    pub fn state_bytes(&self) -> usize {
        self.stream.state_bytes()
    }
}

pub(crate) fn validate_inputs(
    program: &Program,
    policies: &[Policy],
    config: Config,
    preset: Option<&Preset>,
    targets: &Timeline,
    durations: Option<&Timeline>,
    total: u32,
) -> Result<(EventCursor, EventCursor), String> {
    if !(1..=1_000_000).contains(&total) {
        return Err("interpolation session total must be 1..1000000 frames".into());
    }
    let target_records = targets.resolve(program)?;
    if target_records.iter().any(|r| r.0 >= total as usize) {
        return Err("target event is outside the session horizon".into());
    }
    let duration_records = if let Some(timeline) = durations {
        interpolation_durations::resolve(program, timeline, policies.iter().map(|p| p.id), total)?
    } else {
        Vec::new()
    };
    let targets = EventCursor::new(
        &target_records,
        program.params.len() as u32,
        config.max_frames,
        4096,
    )?;
    let durations = EventCursor::new(
        &duration_records,
        program.params.len() as u32,
        config.max_frames,
        4096,
    )?;
    streamed_interpolation::validate_setup(program, policies, config, preset)?;
    Ok((targets, durations))
}

impl<'a> Session<'a> {
    pub fn prepare(
        module: &'a Module,
        program: &Program,
        bridge: Option<(&'a Bridge, &BridgePin)>,
        policies: &[Policy],
        config: Config,
        preset: Option<&Preset>,
        targets: &Timeline,
        durations: Option<&Timeline>,
        total: u32,
    ) -> Result<Self, String> {
        let (targets, durations) =
            validate_inputs(program, policies, config, preset, targets, durations, total)?;
        let stream = if let Some(preset) = preset {
            Stream::from_preset(module, program, bridge, policies, config, preset)?
        } else {
            Stream::new(module, program, bridge, policies, config)?
        };
        let initial = stream.checkpoint().map_err(|e| e.to_string())?;
        Ok(Self {
            owner: Rc::new(()),
            stream,
            targets,
            durations,
            initial,
            total,
        })
    }

    pub fn process(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
    ) -> Result<ProcessStats, Error> {
        if self.stream.is_poisoned() {
            return Err(Error::Stream(streamed_interpolation::Error::Poisoned));
        }
        let Some(first) = outputs.first() else {
            return Err(Error::Stream(streamed_interpolation::Error::Input(
                streamed_interpolation::InputError::Shape,
            )));
        };
        let frames = u32::try_from(first.len()).map_err(|_| Error::Horizon)?;
        if self.position() + u64::from(frames) > u64::from(self.total) {
            return Err(Error::Horizon);
        }
        let mut stream_failure = None;
        let mut cursor_failure = None;
        let mut stats = ProcessStats::default();
        let result = self.durations.process(frames, |durations| {
            let result = self.targets.process(frames, |targets| {
                match self
                    .stream
                    .process_with_durations(inputs, outputs, targets, durations)
                {
                    Ok(value) => {
                        stats = value;
                        0
                    }
                    Err(error) => {
                        stream_failure = Some(error);
                        1
                    }
                }
            });
            match result {
                Ok(()) => 0,
                Err(error) => {
                    cursor_failure = Some(error);
                    1
                }
            }
        });
        if let Some(error) = stream_failure {
            return Err(Error::Stream(error));
        }
        if let Some(error) = cursor_failure {
            return Err(Error::Cursor(error));
        }
        result.map_err(Error::Cursor)?;
        Ok(stats)
    }

    pub fn checkpoint(&self) -> Result<SessionCheckpoint<'a>, CheckpointFault> {
        Ok(SessionCheckpoint {
            stream: self.stream.checkpoint()?,
            owner: Rc::clone(&self.owner),
            targets: self.targets.clone(),
            durations: self.durations.clone(),
        })
    }

    pub fn restore_checkpoint(
        &mut self,
        checkpoint: &SessionCheckpoint<'_>,
    ) -> Result<(), CheckpointFault> {
        if !Rc::ptr_eq(&self.owner, &checkpoint.owner) {
            return Err(CheckpointFault::OwnerMismatch);
        }
        let targets = checkpoint.targets.clone();
        let durations = checkpoint.durations.clone();
        self.stream.restore_checkpoint(&checkpoint.stream)?;
        self.targets = targets;
        self.durations = durations;
        Ok(())
    }

    pub fn rewind(&mut self) -> Result<(), CheckpointFault> {
        self.stream.restore_checkpoint(&self.initial)?;
        self.targets.restart();
        self.durations.restart();
        Ok(())
    }

    pub fn dispatch(&self) -> streamed_interpolation::Dispatch {
        self.stream.dispatch()
    }

    pub fn export_native_words(
        &self,
    ) -> Result<streamed_interpolation::NativeWords, CheckpointFault> {
        self.stream.export_native_words()
    }

    pub(crate) unsafe fn import_native_words(
        mut self,
        frame: u32,
        words: &streamed_interpolation::NativeWords,
        host: &streamed_interpolation::RestoredHost,
        dispatch: streamed_interpolation::Dispatch,
    ) -> Result<Self, String> {
        if frame > self.total {
            return Err("checkpoint frame exceeds prepared session".into());
        }
        unsafe { self.stream.import_native_words(words, host, dispatch) }?;
        self.targets.position_at(frame);
        self.durations.position_at(frame);
        Ok(self)
    }
    pub fn prepared_stream_buffer_bytes(&self) -> usize {
        self.stream.prepared_buffer_bytes()
    }
    pub fn cursor_event_slots(&self) -> (usize, usize) {
        (self.targets.event_slots(), self.durations.event_slots())
    }
    pub fn position(&self) -> u64 {
        self.targets.position()
    }
    pub fn total(&self) -> u32 {
        self.total
    }
    pub fn remaining_targets(&self) -> usize {
        self.targets.remaining()
    }
    pub fn remaining_durations(&self) -> usize {
        self.durations.remaining()
    }
    pub fn configured_max_frames(&self) -> u32 {
        self.stream.configured_max_frames()
    }
    pub fn is_poisoned(&self) -> bool {
        self.stream.is_poisoned()
    }

    #[cfg(test)]
    pub fn test_state(&self) -> (Vec<u32>, Vec<Vec<u32>>) {
        self.stream.test_state()
    }
    #[cfg(test)]
    pub fn test_fault(&mut self, fault: Option<(usize, bool)>) {
        self.stream.test_fault(fault)
    }
    #[cfg(test)]
    pub fn test_attempts(&self) -> usize {
        self.stream.test_attempts()
    }
    #[cfg(test)]
    pub fn test_capacity(&mut self, capacity: usize) {
        self.stream.test_capacity(capacity)
    }
}
