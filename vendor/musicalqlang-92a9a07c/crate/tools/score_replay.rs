use crate::{
    score_store::Score,
    tail_score::{Fault, TailScore},
    voice_router::Handle,
};
use musicalqlang::{host::Instance, ir::Program};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayFailure {
    pub position: u32,
    pub fault: Fault,
}
#[derive(Clone)]
pub struct ScoreReplay<const N: usize> {
    tail: TailScore<N>,
    scratch: Vec<f32>,
    total: u32,
    rate: f32,
}
impl<const N: usize> ScoreReplay<N> {
    pub fn prepare(
        score: &Score,
        program: &Program,
        total: u32,
        rate: f32,
        maximum: usize,
        capacity: usize,
    ) -> Result<Self, String> {
        if !rate.is_finite() || !(8000.0..=192000.0).contains(&rate) {
            return Err("replay sample rate must be finite in 8000..192000".into());
        }
        Ok(Self {
            tail: TailScore::prepare(score, program, total, maximum, capacity)?,
            scratch: vec![0.0; maximum],
            total,
            rate,
        })
    }
    pub fn position(&self) -> u32 {
        self.tail.position()
    }

    pub fn reconstruct_checkpoint(
        &self,
        position: u32,
        assignments: &[(u32, Handle)],
        completions: &[(u32, Handle)],
        initial_params: &[u32],
        native_words: &[u32],
    ) -> Result<(Self, Vec<u32>), String> {
        let (tail, expected) = self.tail.reconstruct_checkpoint(position, assignments, completions, initial_params, native_words)?;
        Ok((Self { tail, scratch: self.scratch.clone(), total: self.total, rate: self.rate }, expected))
    }
    pub fn remaining(&self) -> u32 {
        self.tail.remaining()
    }
    pub fn assignments(&self) -> &[(u32, Handle)] {
        self.tail.assignments()
    }
    pub fn completions(&self) -> &[(u32, Handle)] {
        self.tail.completions()
    }
    pub fn assignment(&self, voice: usize) -> Option<(Handle, bool)> {
        self.tail.assignment(voice)
    }
    pub fn event_slots(&self) -> usize {
        self.tail.event_slots()
    }
    pub fn poisoned(&self) -> bool {
        self.tail.poisoned()
    }
    pub fn seek(
        &mut self,
        instance: &mut Instance<'_>,
        target: u32,
        split: bool,
    ) -> Result<(), ReplayFailure> {
        if target > self.total {
            return Err(ReplayFailure {
                position: self.position(),
                fault: Fault::Bounds,
            });
        }
        self.tail
            .restart(instance, self.rate)
            .map_err(|fault| ReplayFailure {
                position: self.position(),
                fault,
            })?;
        while self.position() < target {
            let count = ((target - self.position()) as usize).min(self.scratch.len());
            if let Err(failure) = self
                .tail
                .process(instance, &mut self.scratch[..count], split)
            {
                return Err(ReplayFailure {
                    position: self.position(),
                    fault: failure.fault,
                });
            }
        }
        Ok(())
    }
    pub fn process(
        &mut self,
        instance: &mut Instance<'_>,
        output: &mut [f32],
        split: bool,
    ) -> Result<(), ReplayFailure> {
        self.tail
            .process(instance, output, split)
            .map_err(|failure| ReplayFailure {
                position: self.position(),
                fault: failure.fault,
            })
    }
}
