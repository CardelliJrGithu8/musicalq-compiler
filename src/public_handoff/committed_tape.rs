//! Preallocated collection of committed audio blocks for off-callback replay.

use super::catch_up::ReplayBlock;
use musicalqlang::host::{Event, Instance, Module};
use std::ops::{Range, RangeInclusive};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TapeBudget {
    pub frames: usize,
    pub blocks: usize,
    pub events: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TapeError {
    UnsupportedSource,
    Allocation,
    OwnerMismatch,
    Uncommitted { status: i32 },
    Position,
    BlockShape,
    Event,
    FrameBudget,
    BlockBudget,
    EventBudget,
    Incomplete,
}

pub struct TapeRecorder<'source>(Recorder<'source>);

pub struct StereoTapeRecorder<'source>(Recorder<'source>);

pub struct StereoReplayBlock<'a> {
    pub start_frame: u64,
    pub frames: usize,
    pub inputs: [&'a [f32]; 2],
    pub events: &'a [Event],
}

struct Recorder<'source> {
    source: &'source Module,
    data: TapeData,
    failure: Option<TapeError>,
}

pub struct CommittedTape<'source> {
    source: &'source Module,
    data: OwnedTape,
}

pub struct CommittedStereoTape<'source> {
    source: &'source Module,
    data: OwnedTape,
}

pub(super) struct OwnedTape(TapeData);

struct StoredBlock {
    start_frame: u64,
    frames: usize,
    input: Range<usize>,
    events: Range<usize>,
}

struct TapeData {
    checkpoint_frame: u64,
    frontier_frame: u64,
    last_frame: u64,
    budget: TapeBudget,
    input_count: usize,
    max_frames: usize,
    event_capacity: usize,
    parameter_count: u32,
    blocks: Vec<StoredBlock>,
    inputs: [Vec<f32>; 2],
    events: Vec<Event>,
}

impl<'source> TapeRecorder<'source> {
    /// Allocate all recording storage before entering the callback path.
    pub fn new(
        source: &'source Module,
        checkpoint_frame: u64,
        budget: TapeBudget,
    ) -> Result<Self, TapeError> {
        Recorder::new(source, checkpoint_frame, budget, 0..=1, 1).map(Self)
    }

    /// Record the actual successful mono source dispatch. A rejected block
    /// leaves the stored prefix intact and invalidates the tape.
    pub fn record_after_callback(
        &mut self,
        source: &Instance<'_>,
        status: i32,
        block: ReplayBlock<'_>,
    ) -> Result<(), TapeError> {
        self.0.record(
            source,
            status,
            block.start_frame,
            block.frames,
            block.input.as_slice(),
            block.events,
        )
    }

    /// Seal between callbacks at the captured frontier.
    pub fn seal(self, frontier_frame: u64) -> Result<CommittedTape<'source>, TapeError> {
        let (source, data) = self.0.finish(frontier_frame)?;
        Ok(CommittedTape { source, data })
    }
}

impl<'source> StereoTapeRecorder<'source> {
    /// Allocate both planar input lanes before entering the callback path.
    pub fn new(
        source: &'source Module,
        checkpoint_frame: u64,
        budget: TapeBudget,
    ) -> Result<Self, TapeError> {
        Recorder::new(source, checkpoint_frame, budget, 2..=2, 2).map(Self)
    }

    /// Record both input lanes of the actual successful stereo dispatch in
    /// channel order. Refusal preserves the stored prefix and poisons the tape.
    pub fn record_after_callback(
        &mut self,
        source: &Instance<'_>,
        status: i32,
        block: StereoReplayBlock<'_>,
    ) -> Result<(), TapeError> {
        self.0.record(
            source,
            status,
            block.start_frame,
            block.frames,
            &block.inputs,
            block.events,
        )
    }

    pub fn seal(self, frontier_frame: u64) -> Result<CommittedStereoTape<'source>, TapeError> {
        let (source, data) = self.0.finish(frontier_frame)?;
        Ok(CommittedStereoTape { source, data })
    }
}

impl<'source> Recorder<'source> {
    fn new(
        source: &'source Module,
        checkpoint_frame: u64,
        budget: TapeBudget,
        inputs: RangeInclusive<u32>,
        outputs: u32,
    ) -> Result<Self, TapeError> {
        let requirements = source.requirements();
        let Some(events) = source.event_requirements() else {
            return Err(TapeError::UnsupportedSource);
        };
        if !inputs.contains(&requirements.input_count) || requirements.output_count != outputs {
            return Err(TapeError::UnsupportedSource);
        }
        let data = TapeData::allocate(
            checkpoint_frame,
            budget,
            requirements.input_count as usize,
            requirements.max_frames as usize,
            events.capacity as usize,
            requirements.parameter_count,
        )?;
        Ok(Self {
            source,
            data,
            failure: None,
        })
    }

    fn record(
        &mut self,
        source: &Instance<'_>,
        status: i32,
        start_frame: u64,
        frames: usize,
        inputs: &[&[f32]],
        events: &[Event],
    ) -> Result<(), TapeError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = if !source.belongs_to(self.source) {
            Err(TapeError::OwnerMismatch)
        } else if status != 0 {
            Err(TapeError::Uncommitted { status })
        } else {
            self.data.append(start_frame, frames, inputs, events)
        };
        self.failure = result.as_ref().err().copied();
        result
    }

    fn finish(self, frontier_frame: u64) -> Result<(&'source Module, OwnedTape), TapeError> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if frontier_frame != self.data.frontier_frame {
            return Err(TapeError::Incomplete);
        }
        Ok((self.source, OwnedTape(self.data)))
    }
}

impl<'source> CommittedTape<'source> {
    pub fn source(&self) -> &'source Module {
        self.source
    }

    pub fn checkpoint_frame(&self) -> u64 {
        self.data.checkpoint_frame()
    }

    pub fn frontier_frame(&self) -> u64 {
        self.data.frontier_frame()
    }

    pub fn blocks(&self) -> impl ExactSizeIterator<Item = ReplayBlock<'_>> {
        self.data.blocks()
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(super) fn into_owned(self) -> OwnedTape {
        self.data
    }
}

impl<'source> CommittedStereoTape<'source> {
    pub fn source(&self) -> &'source Module {
        self.source
    }

    pub fn checkpoint_frame(&self) -> u64 {
        self.data.checkpoint_frame()
    }

    pub fn frontier_frame(&self) -> u64 {
        self.data.frontier_frame()
    }

    pub fn blocks(&self) -> impl ExactSizeIterator<Item = StereoReplayBlock<'_>> {
        self.data.stereo_blocks()
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(super) fn into_owned(self) -> OwnedTape {
        self.data
    }
}

impl OwnedTape {
    pub(super) fn stereo_blocks(&self) -> impl ExactSizeIterator<Item = StereoReplayBlock<'_>> {
        let data = &self.0;
        data.blocks.iter().map(|block| StereoReplayBlock {
            start_frame: block.start_frame,
            frames: block.frames,
            inputs: std::array::from_fn(|lane| &data.inputs[lane][block.input.clone()]),
            events: &data.events[block.events.clone()],
        })
    }

    pub(super) fn checkpoint_frame(&self) -> u64 {
        self.0.checkpoint_frame
    }

    pub(super) fn frontier_frame(&self) -> u64 {
        self.0.frontier_frame
    }

    pub(super) fn blocks(&self) -> impl ExactSizeIterator<Item = ReplayBlock<'_>> {
        self.0.blocks.iter().map(|block| ReplayBlock {
            start_frame: block.start_frame,
            frames: block.frames,
            input: (self.0.input_count == 1).then(|| &self.0.inputs[0][block.input.clone()]),
            events: &self.0.events[block.events.clone()],
        })
    }
}

impl TapeData {
    fn allocate(
        frame: u64,
        budget: TapeBudget,
        input_count: usize,
        max_frames: usize,
        event_capacity: usize,
        parameter_count: u32,
    ) -> Result<Self, TapeError> {
        let last_frame = frame
            .checked_add(budget.frames as u64)
            .ok_or(TapeError::FrameBudget)?;
        let mut blocks = Vec::new();
        let mut inputs = [Vec::new(), Vec::new()];
        let mut events = Vec::new();
        blocks
            .try_reserve_exact(budget.blocks)
            .map_err(|_| TapeError::Allocation)?;
        for lane in &mut inputs[..input_count] {
            lane.try_reserve_exact(budget.frames)
                .map_err(|_| TapeError::Allocation)?;
        }
        events
            .try_reserve_exact(budget.events)
            .map_err(|_| TapeError::Allocation)?;
        Ok(Self {
            checkpoint_frame: frame,
            frontier_frame: frame,
            last_frame,
            budget,
            input_count,
            max_frames,
            event_capacity,
            parameter_count,
            blocks,
            inputs,
            events,
        })
    }

    fn append(
        &mut self,
        start_frame: u64,
        frames: usize,
        inputs: &[&[f32]],
        events: &[Event],
    ) -> Result<(), TapeError> {
        if start_frame != self.frontier_frame {
            return Err(TapeError::Position);
        }
        if frames == 0
            || frames > self.max_frames
            || inputs.len() != self.input_count
            || inputs.iter().any(|lane| lane.len() != frames)
        {
            return Err(TapeError::BlockShape);
        }
        let end = start_frame
            .checked_add(frames as u64)
            .ok_or(TapeError::FrameBudget)?;
        if end > self.last_frame {
            return Err(TapeError::FrameBudget);
        }
        if self.blocks.len() == self.budget.blocks {
            return Err(TapeError::BlockBudget);
        }
        if events.len() > self.event_capacity
            || events.len() > self.budget.events - self.events.len()
        {
            return Err(TapeError::EventBudget);
        }
        let mut previous = 0;
        for event in events {
            if event.offset < previous
                || event.offset as usize >= frames
                || event.index >= self.parameter_count
            {
                return Err(TapeError::Event);
            }
            previous = event.offset;
        }
        let start = self.inputs[0].len();
        for (lane, samples) in self.inputs.iter_mut().zip(inputs) {
            lane.extend_from_slice(samples);
        }
        let input = start..self.inputs[0].len();
        let event_start = self.events.len();
        self.events.extend_from_slice(events);
        self.blocks.push(StoredBlock {
            start_frame,
            frames,
            input,
            events: event_start..self.events.len(),
        });
        self.frontier_frame = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_mono_words_and_event_order_survive_caller_buffer_reuse() {
        let mut tape = TapeData::allocate(
            7,
            TapeBudget {
                frames: 3,
                blocks: 1,
                events: 2,
            },
            1,
            64,
            4,
            1,
        )
        .unwrap();
        let mut input = [f32::from_bits(0xffc0_0001), -0.0, f32::from_bits(1)];
        let mut events = [
            Event {
                offset: 1,
                index: 0,
                value: 0.25,
            },
            Event {
                offset: 1,
                index: 0,
                value: 0.5,
            },
        ];
        let capacities = (
            tape.blocks.capacity(),
            tape.inputs[0].capacity(),
            tape.events.capacity(),
        );
        tape.append(7, 3, &[&input], &events).unwrap();
        input.fill(1.0);
        events[1].value = 1.0;
        assert_eq!(input, [1.0; 3]);
        assert_eq!(events[1].value, 1.0);
        assert_eq!(
            tape.inputs[0]
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>(),
            [0xffc0_0001, 0x8000_0000, 1]
        );
        assert_eq!(
            tape.events
                .iter()
                .map(|event| event.value)
                .collect::<Vec<_>>(),
            [0.25, 0.5]
        );
        assert_eq!(
            (
                tape.blocks.capacity(),
                tape.inputs[0].capacity(),
                tape.events.capacity()
            ),
            capacities
        );
        assert_eq!(tape.frontier_frame, 10);
    }

    #[test]
    fn budgets_and_bad_events_leave_the_stored_prefix_intact() {
        let budget = TapeBudget {
            frames: 3,
            blocks: 2,
            events: 1,
        };
        let mut tape = TapeData::allocate(7, budget, 1, 64, 4, 1).unwrap();
        let event = Event {
            offset: 0,
            index: 0,
            value: 0.25,
        };
        tape.append(7, 1, &[&[1.0]], &[event]).unwrap();
        assert_eq!(
            tape.append(8, 3, &[&[2.0; 3]], &[]),
            Err(TapeError::FrameBudget)
        );
        assert_eq!(
            tape.append(8, 1, &[&[2.0]], &[event]),
            Err(TapeError::EventBudget)
        );
        assert_eq!((tape.frontier_frame, tape.blocks.len()), (8, 1));
        assert_eq!(tape.inputs[0], [1.0]);
        assert_eq!(tape.events, [event]);

        let mut tape = TapeData::allocate(7, budget, 0, 64, 4, 1).unwrap();
        assert_eq!(
            tape.append(7, 1, &[], &[Event { offset: 1, ..event }]),
            Err(TapeError::Event)
        );
        assert!(tape.blocks.is_empty() && tape.events.is_empty() && tape.frontier_frame == 7);
    }

    #[test]
    fn a_short_final_lane_preserves_both_input_prefixes_and_the_event_tape() {
        let mut tape = TapeData::allocate(
            3,
            TapeBudget {
                frames: 4,
                blocks: 2,
                events: 2,
            },
            2,
            64,
            4,
            1,
        )
        .unwrap();
        let reserved = tape.inputs.each_ref().map(Vec::capacity);
        let left = [f32::from_bits(0xffc0_0005), -0.0];
        let right = [f32::from_bits(1), 0.0];
        let event = Event {
            offset: 1,
            index: 0,
            value: 0.25,
        };
        tape.append(3, 2, &[&left, &right], &[event]).unwrap();
        assert_eq!(
            tape.append(5, 2, &[&[1.0, 2.0], &[3.0]], &[]),
            Err(TapeError::BlockShape)
        );
        assert_eq!((tape.frontier_frame, tape.blocks.len()), (5, 1));
        assert_eq!(tape.blocks[0].input, 0..2);
        assert_eq!(tape.events, [event]);
        assert_eq!(tape.inputs.each_ref().map(Vec::capacity), reserved);
        for (stored, expected) in tape.inputs.iter().zip([left, right]) {
            assert!(stored
                .iter()
                .map(|x| x.to_bits())
                .eq(expected.map(f32::to_bits)));
        }
    }
}
