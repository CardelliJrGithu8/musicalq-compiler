use super::{
    queue_store::{QueueCheckpoint, MAX_QUEUE},
    Clock, Error, Live, Producer, PublishError, Published, Shared, Stats, Update,
};
use crate::{
    checkpoint_library::PinnedModule,
    interpolation_checkpoint_store::{Checkpoint, Expected},
    interpolation_migration::{self, Plan},
    interpolation_session::Session,
    interpolation_session_store::Recipe,
    streamed_interpolation::{Bridge, BridgePin, Dispatch},
};
use musicalqlang::{host::Event, ir::MAX_CHANNELS, table_resource::sha256};
use std::sync::{atomic::Ordering, Arc, Weak};

#[derive(Clone, Copy)]
pub struct Endpoint<'a> {
    pub recipe_bytes: &'a [u8],
    pub pins: Expected<'a>,
    pub target: &'a PinnedModule,
    pub bridge: Option<(&'a Bridge, &'a BridgePin)>,
}

pub struct BoundLive<'a> {
    live: Live<'a>,
    recipe: Recipe,
    endpoint: Endpoint<'a>,
    history_matches: bool,
}

#[derive(Clone, Copy)]
pub enum SeekInput<'a> {
    Silence,
    Planar(&'a [&'a [f32]]),
}

pub struct Prepared<'a> {
    source: Weak<Shared>,
    source_clock: Clock,
    source_version: u64,
    destination: BoundLive<'a>,
    producer: Producer,
    checkpoint_sha256: String,
}

pub(crate) struct StagedSeek<'a>(Prepared<'a>, u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitError {
    Empty,
    ForeignOwner,
    StaleBoundary,
}

pub struct Retired<'a> {
    _owner: BoundLive<'a>,
}

pub struct Activation<'a> {
    pub producer: Producer,
    pub retired: Retired<'a>,
    pub source: Clock,
    pub destination: Clock,
    pub canceled_visible: u64,
    pub checkpoint_sha256: String,
}

impl Prepared<'_> {
    pub fn clock(&self) -> Clock {
        self.destination.clock()
    }

    pub fn configured_max_frames(&self) -> u32 {
        self.destination.live.configured_max_frames()
    }

    pub fn prime(&mut self, updates: &[Update]) -> Result<Published, PublishError> {
        self.producer
            .publish(self.destination.clock().generation, updates)
    }
}

impl<'a> BoundLive<'a> {
    pub fn prepare(endpoint: Endpoint<'a>, capacity: usize) -> Result<(Producer, Self), String> {
        let recipe = Recipe::parse(endpoint.recipe_bytes).map_err(|error| error.to_string())?;
        if sha256(endpoint.recipe_bytes) != endpoint.pins.recipe
            || endpoint.target.sha256() != endpoint.pins.target
        {
            return Err("live endpoint recipe or target pin differs".into());
        }
        let capsule = endpoint
            .bridge
            .map(|(bridge, _)| bridge.capsule_digest())
            .transpose()?;
        if capsule.as_deref() != endpoint.pins.bridge
            || recipe.policies().is_empty() != capsule.is_none()
        {
            return Err("live endpoint requires the exact capsule for selected controls".into());
        }
        let (producer, live) = super::prepare(
            endpoint.target.module(),
            recipe.program(),
            endpoint.bridge,
            recipe.policies(),
            recipe.config().stream(),
            recipe.preset(),
            capacity,
        )?;
        Ok((
            producer,
            Self {
                live,
                recipe,
                endpoint,
                history_matches: true,
            },
        ))
    }

    pub fn clock(&self) -> Clock {
        self.live.clock()
    }

    pub fn resume(
        endpoint: Endpoint<'a>,
        checkpoint: &Checkpoint,
        device_start: u64,
        capacity: usize,
    ) -> Result<(Producer, Self), String> {
        if !endpoint.pins.matches(checkpoint) {
            return Err("live checkpoint identities differ from the selected endpoint".into());
        }
        let remaining = checkpoint.recipe().config().total - checkpoint.frame();
        device_start
            .checked_add(u64::from(remaining))
            .ok_or("resumed device frame would overflow")?;
        let (producer, mut owner) = Self::prepare(endpoint, capacity)?;
        owner.restore_checkpoint(checkpoint, device_start, 0, true)?;
        Ok((producer, owner))
    }

    fn restore_checkpoint(
        &mut self,
        checkpoint: &Checkpoint,
        device_start: u64,
        generation: u64,
        playing: bool,
    ) -> Result<(), String> {
        unsafe { checkpoint.restore_stream(&mut self.live.stream) }?;
        self.set_restored_clock(checkpoint.frame(), device_start, generation, playing);
        Ok(())
    }

    fn set_restored_clock(
        &mut self,
        frame: u32,
        device_start: u64,
        generation: u64,
        playing: bool,
    ) {
        let clock = Clock {
            generation,
            device_frame: device_start,
            transport_frame: u64::from(frame),
            playing,
        };
        self.live.clock = clock;
        self.live.version = 2;
        self.live.shared.publish_clock(clock, 2);
    }

    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    pub fn dispatch(&self) -> Dispatch {
        self.live.dispatch()
    }

    pub fn is_poisoned(&self) -> bool {
        self.live.is_poisoned()
    }

    pub fn set_playing(&mut self, playing: bool) -> Result<Clock, Error> {
        self.live.set_playing(playing)
    }

    pub fn process_at(
        &mut self,
        device_frame: u64,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
    ) -> Result<Stats, Error> {
        let start = self.clock();
        if start.playing
            && outputs.first().is_some_and(|channel| {
                channel.len() as u64 > u64::from(self.recipe.config().total) - start.transport_frame
            })
        {
            return Err(Error::Frames);
        }
        let stats = self.live.process_at(device_frame, inputs, outputs)?;
        if self.history_matches && start.playing && stats.frames != 0 {
            let (targets, durations) = self.live.applied_events();
            let offsets = (start.transport_frame, stats.clock.transport_frame);
            self.history_matches = stats.late_packets == 0
                && matches_history(
                    &self.live,
                    self.recipe.targets().records(),
                    targets,
                    offsets,
                )
                && matches_history(
                    &self.live,
                    self.recipe
                        .durations()
                        .map_or(&[], |timeline| timeline.records()),
                    durations,
                    offsets,
                );
        }
        Ok(stats)
    }

    pub fn capture(&self) -> Result<Checkpoint, String> {
        if !self.history_matches {
            return Err("live applied automation differs from the pinned recipe history".into());
        }
        let frame =
            u32::try_from(self.clock().transport_frame).map_err(|error| error.to_string())?;
        let words = self
            .live
            .stream
            .export_native_words()
            .map_err(|error| error.to_string())?;
        unsafe {
            Checkpoint::from_migration(
                self.endpoint.recipe_bytes,
                frame,
                self.dispatch(),
                words,
                self.endpoint.pins,
            )
        }
    }

    pub(crate) fn capture_queue(&self) -> Result<QueueCheckpoint, String> {
        if self.live.capacity() > MAX_QUEUE {
            return Err("live queue exceeds checkpoint capacity".into());
        }
        let words = self
            .live
            .stream
            .export_native_words()
            .map_err(|error| error.to_string())?;
        QueueCheckpoint::capture(
            self.endpoint.recipe_bytes.to_vec(),
            self.endpoint.pins,
            self.clock(),
            self.dispatch(),
            words,
            self.live.stream.export_control_words(),
            self.live.snapshot_pending(),
        )
    }

    pub(crate) fn resume_queue(
        endpoint: Endpoint<'a>,
        checkpoint: &QueueCheckpoint,
        device_start: u64,
    ) -> Result<(Producer, Self), String> {
        if !checkpoint.matches(endpoint.pins) {
            return Err("live queue checkpoint identities differ from the endpoint".into());
        }
        let saved = checkpoint.clock;
        let generation = saved
            .generation
            .checked_add(1)
            .ok_or("live queue generation exhausted")?;
        let frame = saved.transport_frame as u32;
        let remaining = checkpoint.recipe().config().total - frame;
        device_start
            .checked_add(u64::from(remaining))
            .ok_or("live queue device frame would overflow")?;
        let (mut producer, mut owner) = Self::prepare(endpoint, checkpoint.pending.capacity)?;
        unsafe {
            owner.live.stream.import_native_words(
                &checkpoint.words,
                &checkpoint.host,
                checkpoint.dispatch,
            )
        }?;
        owner.set_restored_clock(frame, device_start, generation, saved.playing);
        producer
            .restore_pending(generation, &checkpoint.pending)
            .map_err(|error| format!("restore pending live packets: {error:?}"))?;
        if checkpoint.pending.updates.is_empty() {
            owner.live.last_retired_frame = checkpoint.pending.last;
        }
        owner.history_matches = frame == 0;
        Ok((producer, owner))
    }

    pub fn prepare_handoff(
        &self,
        endpoint: Endpoint<'a>,
        plan: &Plan,
        device_start: u64,
        capacity: usize,
    ) -> Result<Prepared<'a>, String> {
        let source_clock = self.clock();
        let generation = source_clock
            .generation
            .checked_add(1)
            .ok_or("live generation exhausted")?;
        let source_checkpoint = self.capture()?;
        let (producer, mut destination) = Self::prepare(endpoint, capacity)?;
        if (self.live.inputs, self.live.outputs)
            != (destination.live.inputs, destination.live.outputs)
        {
            return Err("live handoff channel shape differs".into());
        }
        let checkpoint = unsafe {
            interpolation_migration::migrate(
                &source_checkpoint,
                destination.endpoint.recipe_bytes,
                plan,
                destination.endpoint.pins,
            )
        }?;
        destination.restore_checkpoint(
            &checkpoint,
            device_start,
            generation,
            source_clock.playing,
        )?;
        Ok(self.prepared(destination, producer, &checkpoint))
    }

    pub fn prepare_seek(
        &self,
        frame: u32,
        anchor: Option<&Checkpoint>,
        input: SeekInput<'_>,
        capacity: usize,
    ) -> Result<Prepared<'a>, String> {
        let staged = self.stage_seek(frame, anchor, input, capacity)?;
        self.bind_seek(staged)
    }

    pub(crate) fn stage_seek(
        &self,
        frame: u32,
        anchor: Option<&Checkpoint>,
        input: SeekInput<'_>,
        capacity: usize,
    ) -> Result<StagedSeek<'a>, String> {
        let endpoint = self.endpoint;
        let recipe = &self.recipe;
        let config = recipe.config();
        let start = anchor.map_or(0, Checkpoint::frame);
        if frame > config.total || start > frame {
            return Err("seek requires an anchor at or before a frame in the recipe".into());
        }
        if anchor.is_some_and(|saved| {
            !endpoint.pins.matches(saved) || saved.dispatch() != self.dispatch()
        }) {
            return Err("seek anchor identities or actual dispatch differ".into());
        }
        self.check_seek_boundary(frame)?;
        let input_count = recipe.program().inputs.len();
        let output_count = recipe.program().outputs.len();
        let replay = (frame - start) as usize;
        if let SeekInput::Planar(planes) = input {
            if planes.len() != input_count || planes.iter().any(|plane| plane.len() != replay) {
                return Err("seek input planes must exactly cover the replay interval".into());
            }
        }

        let (producer, mut destination) = Self::prepare(endpoint, capacity)?;
        let replayed;
        let checkpoint = match anchor {
            Some(saved) if replay == 0 => saved,
            _ => {
                let mut session = if let Some(saved) = anchor {
                    unsafe { saved.resume(endpoint.target.module(), endpoint.bridge) }?
                } else {
                    Session::prepare(
                        endpoint.target.module(),
                        recipe.program(),
                        endpoint.bridge,
                        recipe.policies(),
                        config.stream(),
                        recipe.preset(),
                        recipe.targets(),
                        recipe.durations(),
                        config.total,
                    )?
                };
                let block = replay.min(config.block as usize);
                let silence = vec![0.0; block];
                let mut audio = vec![vec![0.0; block]; output_count];
                let mut offset = 0;
                while offset < replay {
                    let end = (offset + block).min(replay);
                    let count = end - offset;
                    let mut inputs = [&silence[..count]; MAX_CHANNELS];
                    if let SeekInput::Planar(planes) = input {
                        for (view, plane) in inputs.iter_mut().zip(planes) {
                            *view = &plane[offset..end];
                        }
                    }
                    let mut outputs: [&mut [f32]; MAX_CHANNELS] = Default::default();
                    for (view, plane) in outputs.iter_mut().zip(&mut audio) {
                        *view = &mut plane[..count];
                    }
                    session
                        .process(&inputs[..input_count], &mut outputs[..output_count])
                        .map_err(|error| {
                            format!(
                                "seek replay at frame {}: {error:?}",
                                start as usize + offset
                            )
                        })?;
                    offset = end;
                }
                replayed =
                    unsafe { Checkpoint::capture(endpoint.recipe_bytes, &session, endpoint.pins) }?;
                &replayed
            }
        };
        unsafe { checkpoint.restore_stream(&mut destination.live.stream) }?;
        Ok(StagedSeek(
            self.prepared(destination, producer, checkpoint),
            frame,
        ))
    }

    fn check_seek_boundary(&self, frame: u32) -> Result<u64, String> {
        let clock = self.clock();
        let generation = clock
            .generation
            .checked_add(1)
            .ok_or("live generation exhausted")?;
        clock
            .device_frame
            .checked_add(u64::from(self.recipe.config().total - frame))
            .ok_or("seek device frame would overflow")?;
        if self.is_poisoned() {
            return Err("cannot seek a poisoned live owner".into());
        }
        Ok(generation)
    }

    pub(crate) fn bind_seek(&self, staged: StagedSeek<'a>) -> Result<Prepared<'a>, String> {
        let StagedSeek(mut candidate, frame) = staged;
        let clock = self.clock();
        if candidate.source.as_ptr() != Arc::as_ptr(&self.live.shared)
            || candidate.source_clock.generation != clock.generation
        {
            return Err("seek candidate owner or generation differs".into());
        }
        let generation = self.check_seek_boundary(frame)?;
        candidate.source_clock = clock;
        candidate.source_version = self.live.version;
        candidate.destination.set_restored_clock(
            frame,
            clock.device_frame,
            generation,
            clock.playing,
        );
        Ok(candidate)
    }

    fn prepared(
        &self,
        destination: BoundLive<'a>,
        producer: Producer,
        checkpoint: &Checkpoint,
    ) -> Prepared<'a> {
        Prepared {
            source: Arc::downgrade(&self.live.shared),
            source_clock: self.clock(),
            source_version: self.live.version,
            destination,
            producer,
            checkpoint_sha256: sha256(&checkpoint.encode()),
        }
    }

    pub fn commit_handoff(
        &mut self,
        candidate: &mut Option<Prepared<'a>>,
    ) -> Result<Activation<'a>, CommitError> {
        let pending = candidate.as_ref().ok_or(CommitError::Empty)?;
        if pending.source.as_ptr() != Arc::as_ptr(&self.live.shared) {
            return Err(CommitError::ForeignOwner);
        }
        if self.clock() != pending.source_clock
            || self.live.version != pending.source_version
            || self.is_poisoned()
        {
            return Err(CommitError::StaleBoundary);
        }
        let prepared = candidate.take().unwrap();
        self.live
            .shared
            .consumer_closed
            .store(true, Ordering::Release);
        let canceled_visible = self.live.shared.head.load(Ordering::Acquire) - self.live.tail;
        let previous = std::mem::replace(self, prepared.destination);
        Ok(Activation {
            producer: prepared.producer,
            source: prepared.source_clock,
            destination: self.clock(),
            canceled_visible,
            checkpoint_sha256: prepared.checkpoint_sha256,
            retired: Retired { _owner: previous },
        })
    }
}

fn matches_history(
    live: &Live<'_>,
    records: &[(u32, u32, u32)],
    events: &[Event],
    range: (u64, u64),
) -> bool {
    let start = records.partition_point(|&(frame, _, _)| u64::from(frame) < range.0);
    let end = records.partition_point(|&(frame, _, _)| u64::from(frame) < range.1);
    let expected = &records[start..end];
    expected.len() == events.len()
        && expected
            .iter()
            .zip(events)
            .all(|(&(frame, id, word), event)| {
                range.0 + u64::from(event.offset) == u64::from(frame)
                    && live.parameter_id(event.index) == Some(id)
                    && event.value.to_bits() == word
            })
}
