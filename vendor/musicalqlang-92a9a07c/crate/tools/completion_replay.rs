use crate::{
    completion_score::{self, Bank, Prepared},
    completion_target::completion_lease::{Dispatch, Fault, Limits, Target},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preflight,
    Restore,
    Prefix,
    Render,
}
#[derive(Clone, Copy, Debug)]
pub struct Failure {
    pub phase: Phase,
    pub fault: Fault,
    pub position: u32,
    pub discarded: u32,
    pub bank: Option<completion_score::Failure>,
}
pub struct Replay<T: Target> {
    bank: Bank<T>,
    scratch: Vec<f32>,
    total: u32,
    rate: f32,
    discarded: u32,
}
impl<T: Target> Replay<T> {
    pub fn new(
        prepared: Prepared,
        targets: Vec<T>,
        rate: f32,
        dispatch: Dispatch,
        limits: Limits,
    ) -> Result<Self, Fault> {
        if !rate.is_finite() || !(8000.0..=192000.0).contains(&rate) {
            return Err(Fault::Bounds);
        }
        let (total, block) = prepared.bounds();
        Ok(Self {
            bank: Bank::new(prepared, targets, dispatch, limits)?,
            scratch: vec![0.0; block],
            total,
            rate,
            discarded: 0,
        })
    }
    pub fn bank(&self) -> &Bank<T> {
        &self.bank
    }
    pub fn position(&self) -> u32 {
        self.bank.position()
    }
    pub fn discarded(&self) -> u32 {
        self.discarded
    }
    fn failure(
        &self,
        phase: Phase,
        fault: Fault,
        bank: Option<completion_score::Failure>,
    ) -> Failure {
        Failure {
            phase,
            fault,
            position: self.position(),
            discarded: self.discarded,
            bank,
        }
    }
    pub fn seek(&mut self, target: u32) -> Result<(), Failure> {
        if target > self.total {
            return Err(self.failure(Phase::Preflight, Fault::Bounds, None));
        }
        self.discarded = 0;
        if let Err(failure) = self.bank.restart(self.rate) {
            return Err(self.failure(Phase::Restore, failure.fault, Some(failure)));
        }
        while self.position() < target {
            let count = ((target - self.position()) as usize).min(self.scratch.len());
            let result = self.bank.process(&mut self.scratch[..count]);
            self.discarded = self.position();
            if let Err(failure) = result {
                return Err(self.failure(Phase::Prefix, failure.fault, Some(failure)));
            }
        }
        Ok(())
    }
    pub fn process(&mut self, output: &mut [f32]) -> Result<(), Failure> {
        self.bank
            .process(output)
            .map_err(|failure| self.failure(Phase::Render, failure.fault, Some(failure)))
    }
}
