use crate::{
    prepared_interpolation::Policy,
    preset_store::{parameter_ids, Preset},
    streamed_interpolation::{
        self, Bridge, BridgePin, Config, Dispatch, ProcessStats, Stream, StreamCheckpoint,
    },
};
use musicalqlang::{
    host::{Event, Module},
    ir::Program,
};
use std::{
    cell::Cell,
    marker::PhantomData,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc,
    },
};

#[path = "live_interpolation_handoff.rs"]
pub mod handoff;
#[path = "live_interpolation_queue_store.rs"]
pub(crate) mod queue_store;

pub const PLANE_CAPACITY: usize = 4096;
pub const PACKET_BUDGET: usize = 8192;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub generation: u64,
    pub device_frame: u64,
    pub transport_frame: u64,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    pub frame: u64,
    pub id: u32,
    pub target: Option<u32>,
    pub duration: Option<u32>,
}

pub(crate) struct Pending {
    pub capacity: usize,
    pub last: Option<u64>,
    pub updates: Vec<Update>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishError {
    Disconnected,
    Poisoned,
    ClockBusy,
    Generation,
    Batch,
    EmptyUpdate,
    Id,
    Duration,
    Order,
    Full { available: usize },
    Sequence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Published {
    pub generation: u64,
    pub first_sequence: u64,
    pub next_sequence: u64,
    pub packets: usize,
}

struct Metadata {
    id: u32,
    index: u32,
    selected: bool,
}
struct Slot {
    generation: AtomicU64,
    frame: AtomicU64,
    index: AtomicU32,
    flags: AtomicU32,
    target: AtomicU32,
    duration: AtomicU32,
}
impl Slot {
    fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            frame: AtomicU64::new(0),
            index: AtomicU32::new(0),
            flags: AtomicU32::new(0),
            target: AtomicU32::new(0),
            duration: AtomicU32::new(0),
        }
    }
}

struct Shared {
    slots: Vec<Slot>,
    metadata: Vec<Metadata>,
    ids: Vec<u32>,
    head: AtomicU64,
    tail: AtomicU64,
    version: AtomicU64,
    generation: AtomicU64,
    device: AtomicU64,
    transport: AtomicU64,
    playing: AtomicBool,
    poison: AtomicBool,
    producer_closed: AtomicBool,
    consumer_closed: AtomicBool,
}
impl Shared {
    fn clock(&self) -> Result<Clock, PublishError> {
        for _ in 0..2 {
            let first = self.version.load(Ordering::SeqCst);
            if first & 1 != 0 {
                continue;
            }
            let clock = Clock {
                generation: self.generation.load(Ordering::SeqCst),
                device_frame: self.device.load(Ordering::SeqCst),
                transport_frame: self.transport.load(Ordering::SeqCst),
                playing: self.playing.load(Ordering::SeqCst),
            };
            if self.version.load(Ordering::SeqCst) == first {
                return Ok(clock);
            }
        }
        Err(PublishError::ClockBusy)
    }
    fn publish_clock(&self, clock: Clock, next_version: u64) {
        self.version.store(next_version - 1, Ordering::SeqCst);
        self.generation.store(clock.generation, Ordering::SeqCst);
        self.device.store(clock.device_frame, Ordering::SeqCst);
        self.transport
            .store(clock.transport_frame, Ordering::SeqCst);
        self.playing.store(clock.playing, Ordering::SeqCst);
        self.version.store(next_version, Ordering::SeqCst);
    }
}

pub struct Producer {
    shared: Arc<Shared>,
    head: u64,
    last: Option<u64>,
    generation: u64,
    single: PhantomData<Cell<()>>,
}

struct Prepared {
    head: u64,
    next: u64,
    last: Option<u64>,
    generation: u64,
    count: usize,
}

impl Producer {
    pub fn clock(&self) -> Result<Clock, PublishError> {
        self.shared.clock()
    }
    pub fn capacity(&self) -> usize {
        self.shared.slots.len()
    }
    pub fn queued_approx(&self) -> usize {
        let head = self.shared.head.load(Ordering::Acquire);
        let tail = self.shared.tail.load(Ordering::Acquire);
        head.saturating_sub(tail).min(self.capacity() as u64) as usize
    }
    fn prepare(&mut self, generation: u64, updates: &[Update]) -> Result<Prepared, PublishError> {
        if self.shared.consumer_closed.load(Ordering::Acquire) {
            return Err(PublishError::Disconnected);
        }
        if self.shared.poison.load(Ordering::Acquire) {
            return Err(PublishError::Poisoned);
        }
        let clock = self.clock()?;
        if generation != clock.generation {
            return Err(PublishError::Generation);
        }
        if updates.len() > PACKET_BUDGET {
            return Err(PublishError::Batch);
        }
        let mut last = if self.generation == generation {
            self.last
        } else {
            None
        };
        for update in updates {
            if update.target.is_none() && update.duration.is_none() {
                return Err(PublishError::EmptyUpdate);
            }
            let i = self
                .shared
                .metadata
                .binary_search_by_key(&update.id, |m| m.id)
                .map_err(|_| PublishError::Id)?;
            if update.duration.is_some() && !self.shared.metadata[i].selected {
                return Err(PublishError::Duration);
            }
            if last.is_some_and(|last| update.frame < last) {
                return Err(PublishError::Order);
            }
            last = Some(update.frame);
        }
        let next = self
            .head
            .checked_add(updates.len() as u64)
            .ok_or(PublishError::Sequence)?;
        let tail = self.shared.tail.load(Ordering::Acquire);
        let used = self.head - tail;
        let available = self.capacity() - used as usize;
        if updates.len() > available {
            return Err(PublishError::Full { available });
        }
        for (relative, update) in updates.iter().enumerate() {
            let slot = &self.shared.slots
                [((self.head + relative as u64) % self.capacity() as u64) as usize];
            let i = self
                .shared
                .metadata
                .binary_search_by_key(&update.id, |m| m.id)
                .unwrap();
            slot.generation.store(generation, Ordering::Relaxed);
            slot.frame.store(update.frame, Ordering::Relaxed);
            slot.index
                .store(self.shared.metadata[i].index, Ordering::Relaxed);
            slot.flags.store(
                u32::from(update.target.is_some()) | (u32::from(update.duration.is_some()) << 1),
                Ordering::Relaxed,
            );
            slot.target
                .store(update.target.unwrap_or(0), Ordering::Relaxed);
            slot.duration
                .store(update.duration.unwrap_or(0), Ordering::Relaxed);
        }
        if self.shared.generation.load(Ordering::SeqCst) != generation {
            return Err(PublishError::Generation);
        }
        Ok(Prepared {
            head: self.head,
            next,
            last,
            generation,
            count: updates.len(),
        })
    }
    fn commit(&mut self, prepared: Prepared) -> Published {
        if prepared.count != 0 {
            self.shared.head.store(prepared.next, Ordering::Release);
            self.head = prepared.next;
            self.last = prepared.last;
            self.generation = prepared.generation;
        }
        Published {
            generation: prepared.generation,
            first_sequence: prepared.head,
            next_sequence: prepared.next,
            packets: prepared.count,
        }
    }
    pub fn publish(
        &mut self,
        generation: u64,
        updates: &[Update],
    ) -> Result<Published, PublishError> {
        let prepared = self.prepare(generation, updates)?;
        Ok(self.commit(prepared))
    }
    fn restore_pending(&mut self, generation: u64, pending: &Pending) -> Result<(), PublishError> {
        for batch in pending.updates.chunks(PACKET_BUDGET) {
            self.publish(generation, batch)?;
        }
        self.generation = generation;
        self.last = pending.last;
        Ok(())
    }
    #[cfg(test)]
    pub fn test_hold(
        &mut self,
        generation: u64,
        updates: &[Update],
    ) -> Result<Held<'_>, PublishError> {
        let prepared = self.prepare(generation, updates)?;
        Ok(Held {
            producer: self,
            prepared,
        })
    }
}
impl Drop for Producer {
    fn drop(&mut self) {
        self.shared.producer_closed.store(true, Ordering::Release);
    }
}

#[cfg(test)]
pub struct Held<'a> {
    producer: &'a mut Producer,
    prepared: Prepared,
}
#[cfg(test)]
impl Held<'_> {
    pub fn commit(self) -> Published {
        self.producer.commit(self.prepared)
    }
}

pub struct Live<'a> {
    shared: Arc<Shared>,
    stream: Stream<'a>,
    initial: StreamCheckpoint<'a>,
    clock: Clock,
    version: u64,
    tail: u64,
    last_retired_frame: Option<u64>,
    inputs: usize,
    outputs: usize,
    targets: Vec<Event>,
    durations: Vec<Event>,
    applied_targets: usize,
    applied_durations: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Poisoned,
    DeviceStamp,
    Shape,
    Frames,
    Counter,
    Stream(streamed_interpolation::Error),
    Restore(streamed_interpolation::CheckpointFault),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub clock: Clock,
    pub frames: u32,
    pub native: ProcessStats,
    pub snapshot_head: u64,
    pub retired_sequence: u64,
    pub retired: u32,
    pub target_events: u32,
    pub duration_events: u32,
    pub stale: u32,
    pub late_packets: u32,
    pub late_planes: u32,
    pub deferred: bool,
    pub producer_closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restarted {
    pub clock: Clock,
    pub canceled: u64,
}

pub fn prepare<'a>(
    module: &'a Module,
    program: &Program,
    bridge: Option<(&'a Bridge, &BridgePin)>,
    policies: &[Policy],
    config: Config,
    preset: Option<&Preset>,
    capacity: usize,
) -> Result<(Producer, Live<'a>), String> {
    if capacity == 0
        || capacity
            .checked_mul(std::mem::size_of::<Slot>())
            .is_none_or(|n| n > isize::MAX as usize)
    {
        return Err("live queue capacity requires a positive representable allocation".into());
    }
    let setup = streamed_interpolation::validate_setup(program, policies, config, preset)?;
    let ids = if program.params.is_empty() {
        Default::default()
    } else {
        parameter_ids(program)?
    };
    let metadata: Vec<_> = ids
        .iter()
        .map(|(&id, &index)| Metadata {
            id,
            index,
            selected: setup.chosen.contains_key(&id),
        })
        .collect();
    let mut ids_by_index = vec![0; ids.len()];
    for (&id, &index) in &ids {
        ids_by_index[index as usize] = id;
    }
    let stream = if let Some(preset) = preset {
        Stream::from_preset(module, program, bridge, policies, config, preset)?
    } else {
        Stream::new(module, program, bridge, policies, config)?
    };
    let initial = stream.checkpoint().map_err(|e| e.to_string())?;
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(capacity)
        .map_err(|e| e.to_string())?;
    for _ in 0..capacity {
        slots.push(Slot::new());
    }
    let shared = Arc::new(Shared {
        slots,
        metadata,
        ids: ids_by_index,
        head: AtomicU64::new(0),
        tail: AtomicU64::new(0),
        version: AtomicU64::new(0),
        generation: AtomicU64::new(0),
        device: AtomicU64::new(0),
        transport: AtomicU64::new(0),
        playing: AtomicBool::new(true),
        poison: AtomicBool::new(false),
        producer_closed: AtomicBool::new(false),
        consumer_closed: AtomicBool::new(false),
    });
    let producer = Producer {
        shared: Arc::clone(&shared),
        head: 0,
        last: None,
        generation: 0,
        single: PhantomData,
    };
    let live = Live {
        shared,
        stream,
        initial,
        clock: Clock {
            playing: true,
            ..Clock::default()
        },
        version: 0,
        tail: 0,
        last_retired_frame: None,
        inputs: program.inputs.len(),
        outputs: program.outputs.len(),
        targets: vec![Event::default(); PLANE_CAPACITY],
        durations: vec![Event::default(); PLANE_CAPACITY],
        applied_targets: 0,
        applied_durations: 0,
    };
    Ok((producer, live))
}

impl Live<'_> {
    pub fn clock(&self) -> Clock {
        self.clock
    }
    pub fn capacity(&self) -> usize {
        self.shared.slots.len()
    }
    pub fn configured_max_frames(&self) -> u32 {
        self.stream.configured_max_frames()
    }
    pub fn dispatch(&self) -> Dispatch {
        self.stream.dispatch()
    }
    pub fn is_poisoned(&self) -> bool {
        self.stream.is_poisoned()
    }
    pub fn producer_closed(&self) -> bool {
        self.shared.producer_closed.load(Ordering::Acquire)
    }
    pub fn parameter_id(&self, index: u32) -> Option<u32> {
        self.shared.ids.get(index as usize).copied()
    }
    pub fn applied_events(&self) -> (&[Event], &[Event]) {
        (
            &self.targets[..self.applied_targets],
            &self.durations[..self.applied_durations],
        )
    }
    fn snapshot_pending(&self) -> Pending {
        let head = self.shared.head.load(Ordering::Acquire);
        let capacity = self.capacity();
        let mut updates = Vec::with_capacity((head - self.tail) as usize);
        for sequence in self.tail..head {
            let slot = &self.shared.slots[(sequence % capacity as u64) as usize];
            if slot.generation.load(Ordering::Relaxed) != self.clock.generation {
                continue;
            }
            let flags = slot.flags.load(Ordering::Relaxed);
            updates.push(Update {
                frame: slot.frame.load(Ordering::Relaxed),
                id: self.shared.ids[slot.index.load(Ordering::Relaxed) as usize],
                target: (flags & 1 != 0).then(|| slot.target.load(Ordering::Relaxed)),
                duration: (flags & 2 != 0).then(|| slot.duration.load(Ordering::Relaxed)),
            });
        }
        Pending {
            capacity,
            last: updates.last().map(|update| update.frame).or(self.last_retired_frame),
            updates,
        }
    }
    pub fn set_playing(&mut self, playing: bool) -> Result<Clock, Error> {
        if self.is_poisoned() {
            return Err(Error::Poisoned);
        }
        if self.clock.playing != playing {
            let version = self.version.checked_add(2).ok_or(Error::Counter)?;
            self.clock.playing = playing;
            self.shared.publish_clock(self.clock, version);
            self.version = version;
        }
        Ok(self.clock)
    }
    pub fn restart_at(&mut self, device_frame: u64, playing: bool) -> Result<Restarted, Error> {
        let version = self.version.checked_add(2).ok_or(Error::Counter)?;
        let generation = self.clock.generation.checked_add(1).ok_or(Error::Counter)?;
        let head = self.shared.head.load(Ordering::Acquire);
        if let Err(error) = self.stream.restore_checkpoint(&self.initial) {
            self.shared
                .poison
                .store(self.is_poisoned(), Ordering::Release);
            return Err(Error::Restore(error));
        }
        let canceled = head - self.tail;
        self.tail = head;
        self.last_retired_frame = None;
        self.shared.tail.store(head, Ordering::Release);
        self.clock = Clock {
            generation,
            device_frame,
            transport_frame: 0,
            playing,
        };
        self.shared.publish_clock(self.clock, version);
        self.version = version;
        self.shared.poison.store(false, Ordering::Release);
        self.applied_targets = 0;
        self.applied_durations = 0;
        Ok(Restarted {
            clock: self.clock,
            canceled,
        })
    }
    pub fn process_at(
        &mut self,
        device_frame: u64,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
    ) -> Result<Stats, Error> {
        self.applied_targets = 0;
        self.applied_durations = 0;
        if self.is_poisoned() {
            return Err(Error::Poisoned);
        }
        if device_frame != self.clock.device_frame {
            return Err(Error::DeviceStamp);
        }
        if inputs.len() != self.inputs || outputs.len() != self.outputs {
            return Err(Error::Shape);
        }
        let frames = outputs[0].len();
        if inputs.iter().any(|v| v.len() != frames) || outputs.iter().any(|v| v.len() != frames) {
            return Err(Error::Shape);
        }
        if frames > self.configured_max_frames() as usize {
            return Err(Error::Frames);
        }
        let mut stats = Stats {
            clock: self.clock,
            snapshot_head: self.tail,
            retired_sequence: self.tail,
            producer_closed: self.producer_closed(),
            ..Stats::default()
        };
        if frames == 0 {
            return Ok(stats);
        }
        let end_device = self
            .clock
            .device_frame
            .checked_add(frames as u64)
            .ok_or(Error::Counter)?;
        let end_transport = if self.clock.playing {
            self.clock
                .transport_frame
                .checked_add(frames as u64)
                .ok_or(Error::Counter)?
        } else {
            self.clock.transport_frame
        };
        let version = self.version.checked_add(2).ok_or(Error::Counter)?;
        stats.frames = frames as u32;
        if !self.clock.playing {
            for output in outputs {
                output.fill(0.0);
            }
            self.clock.device_frame = end_device;
            self.shared.publish_clock(self.clock, version);
            self.version = version;
            stats.clock = self.clock;
            return Ok(stats);
        }
        let head = self.shared.head.load(Ordering::Acquire);
        stats.snapshot_head = head;
        let mut next = self.tail;
        let mut last_retired_frame = self.last_retired_frame;
        let mut target_count = 0;
        let mut duration_count = 0;
        while next < head && next - self.tail < PACKET_BUDGET as u64 {
            let slot = &self.shared.slots[(next % self.capacity() as u64) as usize];
            if slot.generation.load(Ordering::Relaxed) != self.clock.generation {
                stats.stale += 1;
                next += 1;
                continue;
            }
            let frame = slot.frame.load(Ordering::Relaxed);
            if frame >= end_transport {
                break;
            }
            let flags = slot.flags.load(Ordering::Relaxed);
            let target = usize::from(flags & 1 != 0);
            let duration = usize::from(flags & 2 != 0);
            if target_count + target > PLANE_CAPACITY || duration_count + duration > PLANE_CAPACITY
            {
                break;
            }
            let offset = frame.saturating_sub(self.clock.transport_frame) as u32;
            if frame < self.clock.transport_frame {
                stats.late_packets += 1;
                stats.late_planes += (target + duration) as u32;
            }
            let index = slot.index.load(Ordering::Relaxed);
            if target != 0 {
                self.targets[target_count] = Event {
                    offset,
                    index,
                    value: f32::from_bits(slot.target.load(Ordering::Relaxed)),
                };
                target_count += 1;
            }
            if duration != 0 {
                self.durations[duration_count] = Event {
                    offset,
                    index,
                    value: f32::from_bits(slot.duration.load(Ordering::Relaxed)),
                };
                duration_count += 1;
            }
            last_retired_frame = Some(frame);
            next += 1;
        }
        if next < head {
            let slot = &self.shared.slots[(next % self.capacity() as u64) as usize];
            stats.deferred = slot.generation.load(Ordering::Relaxed) != self.clock.generation
                || slot.frame.load(Ordering::Relaxed) < end_transport;
        }
        stats.native = match self.stream.process_with_durations(
            inputs,
            outputs,
            &self.targets[..target_count],
            &self.durations[..duration_count],
        ) {
            Ok(value) => value,
            Err(error) => {
                self.shared
                    .poison
                    .store(self.is_poisoned(), Ordering::Release);
                return Err(Error::Stream(error));
            }
        };
        stats.retired = (next - self.tail) as u32;
        stats.target_events = target_count as u32;
        stats.duration_events = duration_count as u32;
        self.tail = next;
        self.last_retired_frame = last_retired_frame;
        self.shared.tail.store(next, Ordering::Release);
        self.clock.device_frame = end_device;
        self.clock.transport_frame = end_transport;
        self.shared.publish_clock(self.clock, version);
        self.version = version;
        self.applied_targets = target_count;
        self.applied_durations = duration_count;
        stats.clock = self.clock;
        stats.retired_sequence = next;
        Ok(stats)
    }
    #[cfg(test)]
    pub fn test_state(&self) -> (Vec<u32>, Vec<Vec<u32>>) {
        self.stream.test_state()
    }
    #[cfg(test)]
    pub fn test_fault(&mut self, value: Option<(usize, bool)>) {
        self.stream.test_fault(value);
    }
    #[cfg(test)]
    pub fn test_attempts(&self) -> usize {
        self.stream.test_attempts()
    }
    #[cfg(test)]
    pub fn test_sequences(&self) -> (u64, u64) {
        (
            self.shared.head.load(Ordering::Acquire),
            self.shared.tail.load(Ordering::Acquire),
        )
    }
    #[cfg(test)]
    pub fn test_version(&mut self, version: u64) {
        self.version = version;
        self.shared.version.store(version, Ordering::SeqCst);
    }
    #[cfg(test)]
    pub fn test_generation(&mut self, generation: u64) {
        self.clock.generation = generation;
        self.shared.generation.store(generation, Ordering::SeqCst);
    }
}
impl Drop for Live<'_> {
    fn drop(&mut self) {
        self.shared.consumer_closed.store(true, Ordering::Release);
    }
}

#[cfg(test)]
pub fn test_empty_sequence(producer: &mut Producer, live: &mut Live<'_>, sequence: u64) {
    assert!(Arc::ptr_eq(&producer.shared, &live.shared));
    assert_eq!(live.test_sequences().0, live.test_sequences().1);
    producer.head = sequence;
    live.tail = sequence;
    live.shared.head.store(sequence, Ordering::Release);
    live.shared.tail.store(sequence, Ordering::Release);
}
