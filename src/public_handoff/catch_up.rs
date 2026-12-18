//! Off-callback replay of a bounded, committed callback tape.

use super::committed_tape::StereoReplayBlock;
use musicalqlang::host::{Event, Instance, InstanceCheckpoint, Module};

pub struct ReplaySeed<'image, 'saved> {
    pub module: &'image Module,
    pub checkpoint: &'saved InstanceCheckpoint<'image>,
}

pub struct ReplayBlock<'a> {
    pub start_frame: u64,
    pub frames: usize,
    pub input: Option<&'a [f32]>,
    pub events: &'a [Event],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParameterMapping {
    pub source: u32,
    pub target: u32,
}

pub struct ReplayPlan<'a, Block = ReplayBlock<'a>> {
    pub checkpoint_frame: u64,
    pub frontier_frame: u64,
    pub frame_budget: u64,
    pub sample_rate: f32,
    pub frame_capacity: u32,
    pub blocks: &'a [Block],
    pub parameter_mapping: &'a [ParameterMapping],
    pub frontier_source_words: &'a [u32],
}

pub type StereoReplayPlan<'a> = ReplayPlan<'a, StereoReplayBlock<'a>>;

struct BlockView<'a> {
    start_frame: u64,
    frames: usize,
    inputs: &'a [&'a [f32]],
    events: &'a [Event],
}

trait ReplaySpan {
    const OUTPUTS: u32;
    fn view(&self) -> BlockView<'_>;
}

impl ReplaySpan for ReplayBlock<'_> {
    const OUTPUTS: u32 = 1;

    fn view(&self) -> BlockView<'_> {
        BlockView {
            start_frame: self.start_frame,
            frames: self.frames,
            inputs: self.input.as_slice(),
            events: self.events,
        }
    }
}

impl ReplaySpan for StereoReplayBlock<'_> {
    const OUTPUTS: u32 = 2;

    fn view(&self) -> BlockView<'_> {
        BlockView {
            start_frame: self.start_frame,
            frames: self.frames,
            inputs: &self.inputs,
            events: self.events,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayOwner {
    Source,
    Target,
}

#[derive(Debug, Eq, PartialEq)]
pub enum CatchUpError {
    Contract,
    FrameBudget,
    TapePosition {
        block: usize,
    },
    BlockShape {
        block: usize,
    },
    InvalidEvent {
        block: usize,
        event: usize,
    },
    ParameterMapping,
    UnmappedParameter {
        block: usize,
        event: usize,
    },
    Prepare {
        owner: ReplayOwner,
        detail: String,
    },
    Checkpoint {
        owner: ReplayOwner,
    },
    Process {
        owner: ReplayOwner,
        block: usize,
        status: i32,
    },
    SourceDiverged,
}

/// Prepare a new target only when source replay reproduces the exact live
/// frontier. The caller supplies a trusted tape of successfully committed
/// source blocks and the admitted mapping. This function owns its replay
/// instances and discard buffer. Invoke it off the callback path.
pub fn prepare_catch_up<'target>(
    source: ReplaySeed<'_, '_>,
    target: ReplaySeed<'target, '_>,
    plan: &ReplayPlan<'_>,
) -> Result<Instance<'target>, CatchUpError> {
    prepare_verified(source, target, plan)
}

/// Prepare a target through the two-input, two-output planar event ABI.
pub fn prepare_stereo_catch_up<'target>(
    source: ReplaySeed<'_, '_>,
    target: ReplaySeed<'target, '_>,
    plan: &StereoReplayPlan<'_>,
) -> Result<Instance<'target>, CatchUpError> {
    prepare_verified(source, target, plan)
}

fn prepare_verified<'target, B: ReplaySpan>(
    source: ReplaySeed<'_, '_>,
    target: ReplaySeed<'target, '_>,
    plan: &ReplayPlan<'_, B>,
) -> Result<Instance<'target>, CatchUpError> {
    let mapped = check_tape(source.module, target.module, plan)?;
    let mut discard = [Vec::new(), Vec::new()];
    for lane in &mut discard[..B::OUTPUTS as usize] {
        lane.resize(plan.frame_capacity as usize, 0.0);
    }
    let mut probe = prepare(source, plan, ReplayOwner::Source)?;
    replay(
        &mut probe,
        plan.blocks,
        plan.blocks.iter().map(|block| block.view().events),
        &mut discard,
        ReplayOwner::Source,
    )?;
    if probe.state_bits() != plan.frontier_source_words {
        return Err(CatchUpError::SourceDiverged);
    }
    let mut candidate = prepare(target, plan, ReplayOwner::Target)?;
    replay(
        &mut candidate,
        plan.blocks,
        mapped.iter().map(Vec::as_slice),
        &mut discard,
        ReplayOwner::Target,
    )?;
    Ok(candidate)
}

fn check_tape<B: ReplaySpan>(
    source: &Module,
    target: &Module,
    plan: &ReplayPlan<'_, B>,
) -> Result<Vec<Vec<Event>>, CatchUpError> {
    let old = source.requirements();
    let new = target.requirements();
    let (Some(old_events), Some(new_events)) =
        (source.event_requirements(), target.event_requirements())
    else {
        return Err(CatchUpError::Contract);
    };
    let input_count_matches = if B::OUTPUTS == 1 {
        old.input_count <= 1
    } else {
        old.input_count == 2
    };
    if old.input_count != new.input_count
        || !input_count_matches
        || old.output_count != B::OUTPUTS
        || new.output_count != B::OUTPUTS
        || plan.frame_capacity == 0
        || plan.frame_capacity > old.max_frames.min(new.max_frames)
        || !plan.sample_rate.is_finite()
        || plan.frontier_source_words.len() != old.state_bytes as usize / 4
    {
        return Err(CatchUpError::Contract);
    }
    let Some(distance) = plan.frontier_frame.checked_sub(plan.checkpoint_frame) else {
        return Err(CatchUpError::TapePosition { block: 0 });
    };
    if distance > plan.frame_budget {
        return Err(CatchUpError::FrameBudget);
    }
    let mut indices = vec![None; old.parameter_count as usize];
    let mut target_claimed = vec![false; new.parameter_count as usize];
    for mapping in plan.parameter_mapping {
        let (Some(origin), Some(claimed)) = (
            indices.get_mut(mapping.source as usize),
            target_claimed.get_mut(mapping.target as usize),
        ) else {
            return Err(CatchUpError::ParameterMapping);
        };
        if origin.is_some() || *claimed {
            return Err(CatchUpError::ParameterMapping);
        }
        *origin = Some(mapping.target);
        *claimed = true;
    }

    let mut mapped = Vec::new();
    let mut position = plan.checkpoint_frame;
    for (index, block) in plan.blocks.iter().enumerate() {
        let block = block.view();
        if block.start_frame != position {
            return Err(CatchUpError::TapePosition { block: index });
        }
        if block.frames == 0
            || block.frames > plan.frame_capacity as usize
            || block.events.len() > old_events.capacity.min(new_events.capacity) as usize
            || block.inputs.len() != old.input_count as usize
            || block.inputs.iter().any(|lane| lane.len() != block.frames)
        {
            return Err(CatchUpError::BlockShape { block: index });
        }
        let Some(end) = position.checked_add(block.frames as u64) else {
            return Err(CatchUpError::TapePosition { block: index });
        };
        if end > plan.frontier_frame {
            return Err(CatchUpError::TapePosition { block: index });
        }
        let mut events = Vec::with_capacity(block.events.len());
        let mut previous = 0;
        for (number, event) in block.events.iter().enumerate() {
            if event.offset < previous
                || event.offset as usize >= block.frames
                || event.index >= old.parameter_count
            {
                return Err(CatchUpError::InvalidEvent {
                    block: index,
                    event: number,
                });
            }
            let Some(mapped_index) = indices[event.index as usize] else {
                return Err(CatchUpError::UnmappedParameter {
                    block: index,
                    event: number,
                });
            };
            events.push(Event {
                index: mapped_index,
                ..*event
            });
            previous = event.offset;
        }
        mapped.push(events);
        position = end;
    }
    if position != plan.frontier_frame {
        return Err(CatchUpError::TapePosition {
            block: plan.blocks.len(),
        });
    }
    Ok(mapped)
}

fn prepare<'image, B>(
    seed: ReplaySeed<'image, '_>,
    plan: &ReplayPlan<'_, B>,
    owner: ReplayOwner,
) -> Result<Instance<'image>, CatchUpError> {
    if seed.checkpoint.max_frames() != plan.frame_capacity {
        return Err(CatchUpError::Checkpoint { owner });
    }
    let mut instance = seed
        .module
        .instance(plan.sample_rate, plan.frame_capacity)
        .map_err(|detail| CatchUpError::Prepare { owner, detail })?;
    instance
        .restore_checkpoint(seed.checkpoint)
        .map_err(|_| CatchUpError::Checkpoint { owner })?;
    if instance.state_bits()[2] != plan.sample_rate.to_bits() {
        return Err(CatchUpError::Checkpoint { owner });
    }
    Ok(instance)
}

fn replay<'events, B: ReplaySpan>(
    instance: &mut Instance<'_>,
    blocks: &[B],
    events: impl Iterator<Item = &'events [Event]>,
    discard: &mut [Vec<f32>; 2],
    owner: ReplayOwner,
) -> Result<(), CatchUpError> {
    for (index, (block, events)) in blocks.iter().zip(events).enumerate() {
        let block = block.view();
        let [left, right] = discard;
        let status = if B::OUTPUTS == 1 {
            instance.process_events(
                block.inputs.first().copied(),
                &mut left[..block.frames],
                events,
            )
        } else {
            instance.process_channels_events(
                block.inputs,
                &mut [&mut left[..block.frames], &mut right[..block.frames]],
                events,
            )
        };
        if status != 0 {
            return Err(CatchUpError::Process {
                owner,
                block: index,
                status,
            });
        }
    }
    Ok(())
}
