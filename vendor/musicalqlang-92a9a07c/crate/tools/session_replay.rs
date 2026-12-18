use crate::{
    score_replay::{ReplayFailure, ScoreReplay},
    score_store::Score,
    session_controls::ControlPlan,
    session_store::Session,
    tail_score::{Fault, Step, TailScore},
    voice_router::Handle,
};
use musicalqlang::{
    backend::module_identity,
    host::{Event, Instance},
    ir::Program,
};

#[derive(Clone)]
pub enum SessionReplay {
    Defaults(ScoreReplay<4>),
    Composed(ComposedReplay),
}
impl SessionReplay {
    pub fn prepare(
        session: &Session,
        program: &Program,
        score: &Score,
        maximum: usize,
        capacity: usize,
    ) -> Result<Self, String> {
        let c = session.config();
        match session.composition() {
            None => Ok(Self::Defaults(ScoreReplay::<4>::prepare(
                score,
                program,
                c.total,
                c.rate as f32,
                maximum,
                capacity,
            )?)),
            Some((preset, timeline)) => {
                let plan =
                    ControlPlan::prepare(program, score, preset, timeline, c.total, capacity)?;
                Ok(Self::Composed(ComposedReplay {
                    scheduler: Scheduler {
                        tail: TailScore::<4>::prepare(score, program, c.total, maximum, capacity)?,
                        words: program.state_bytes() / 4,
                        identity: module_identity(program)?,
                        preset: plan.preset,
                        records: plan.records,
                        merged: vec![Event::default(); plan.slots],
                        next: 0,
                        poisoned: false,
                    },
                    discard: vec![0.0; maximum],
                    rate: c.rate as f32,
                    total: c.total,
                }))
            }
        }
    }
    pub fn position(&self) -> u32 {
        match self {
            Self::Defaults(r) => r.position(),
            Self::Composed(r) => r.scheduler.tail.position(),
        }
    }

    pub fn reconstruct_checkpoint(
        &self,
        position: u32,
        assignments: &[(u32, Handle)],
        completions: &[(u32, Handle)],
        initial_params: &[u32],
        native_words: &[u32],
    ) -> Result<(Self, Vec<u32>), String> {
        match self {
            Self::Defaults(replay) => {
                let (restored, expected) = replay.reconstruct_checkpoint(position, assignments, completions, initial_params, native_words)?;
                Ok((Self::Defaults(restored), expected))
            }
            Self::Composed(replay) => {
                let (tail, mut expected) = replay.scheduler.tail.reconstruct_checkpoint(position, assignments, completions, initial_params, native_words)?;
                let mut restored = replay.clone();
                restored.scheduler.tail = tail;
                restored.scheduler.next = restored.scheduler.records.partition_point(|row| row.0 < position);
                restored.scheduler.poisoned = false;
                for &(index, bits) in &restored.scheduler.preset {
                    *expected.get_mut(index as usize).ok_or("checkpoint preset index is invalid")? = bits;
                }
                for &(_, index, bits) in &restored.scheduler.records[..restored.scheduler.next] {
                    *expected.get_mut(index as usize).ok_or("checkpoint automation index is invalid")? = bits;
                }
                Ok((Self::Composed(restored), expected))
            }
        }
    }
    pub fn assignments(&self) -> &[(u32, Handle)] {
        match self {
            Self::Defaults(r) => r.assignments(),
            Self::Composed(r) => r.scheduler.tail.assignments(),
        }
    }
    pub fn completions(&self) -> &[(u32, Handle)] {
        match self {
            Self::Defaults(r) => r.completions(),
            Self::Composed(r) => r.scheduler.tail.completions(),
        }
    }
    pub fn assignment(&self, voice: usize) -> Option<(Handle, bool)> {
        match self {
            Self::Defaults(r) => r.assignment(voice),
            Self::Composed(r) => r.scheduler.tail.assignment(voice),
        }
    }
    pub fn poisoned(&self) -> bool {
        match self {
            Self::Defaults(r) => r.poisoned(),
            Self::Composed(r) => r.scheduler.poisoned || r.scheduler.tail.poisoned(),
        }
    }
    pub fn automation_count(&self) -> usize {
        match self {
            Self::Defaults(_) => 0,
            Self::Composed(r) => r.scheduler.next,
        }
    }
    pub fn event_slots(&self) -> usize {
        match self {
            Self::Defaults(r) => r.event_slots(),
            Self::Composed(r) => r.scheduler.merged.len(),
        }
    }
    pub fn seek(
        &mut self,
        instance: &mut Instance<'_>,
        target: u32,
        split: bool,
    ) -> Result<(), ReplayFailure> {
        match self {
            Self::Defaults(r) => r.seek(instance, target, split),
            Self::Composed(r) => {
                if target > r.total {
                    return Err(r.scheduler.failure(Fault::Bounds));
                }
                r.scheduler.restart(instance, r.rate)?;
                while r.scheduler.tail.position() < target {
                    let count =
                        ((target - r.scheduler.tail.position()) as usize).min(r.discard.len());
                    r.scheduler
                        .process(instance, &mut r.discard[..count], split)?;
                }
                Ok(())
            }
        }
    }
    pub fn process(
        &mut self,
        instance: &mut Instance<'_>,
        output: &mut [f32],
        split: bool,
    ) -> Result<(), ReplayFailure> {
        match self {
            Self::Defaults(r) => r.process(instance, output, split),
            Self::Composed(r) => r.scheduler.process(instance, output, split),
        }
    }
}
#[derive(Clone)]
pub struct ComposedReplay {
    scheduler: Scheduler,
    discard: Vec<f32>,
    rate: f32,
    total: u32,
}
#[derive(Clone)]
struct Scheduler {
    tail: TailScore<4>,
    words: usize,
    identity: u32,
    preset: Vec<(u32, u32)>,
    records: Vec<(u32, u32, u32)>,
    merged: Vec<Event>,
    next: usize,
    poisoned: bool,
}
impl Scheduler {
    fn failure(&self, fault: Fault) -> ReplayFailure {
        ReplayFailure {
            position: self.tail.position(),
            fault,
        }
    }
    fn matches(&self, instance: &Instance<'_>) -> bool {
        instance.state_bits().len() == self.words
            && instance.state_bits().get(3) == Some(&self.identity)
    }
    fn restart(&mut self, instance: &mut Instance<'_>, rate: f32) -> Result<(), ReplayFailure> {
        self.tail
            .restart(instance, rate)
            .map_err(|fault| self.failure(fault))?;
        self.next = 0;
        self.poisoned = false;
        for &(index, bits) in &self.preset {
            let status = instance.set_param(index, f32::from_bits(bits));
            if status != 0 {
                self.poisoned = true;
                return Err(self.failure(Fault::Native(status)));
            }
        }
        Ok(())
    }
    fn process(
        &mut self,
        instance: &mut Instance<'_>,
        output: &mut [f32],
        split: bool,
    ) -> Result<(), ReplayFailure> {
        if !self.matches(instance) {
            return Err(self.failure(Fault::Layout));
        }
        if self.poisoned {
            return Err(self.failure(Fault::Poisoned));
        }
        let mut frame = self.tail.position();
        let Self {
            tail,
            records,
            merged,
            next,
            words,
            identity,
            ..
        } = self;
        let result = tail.process_with(output, |binding, candidate, sample, notes| {
            let mut end = *next;
            while end < records.len() && records[end].0 == frame {
                end += 1;
            }
            let count = end - *next;
            if count + notes.len() > merged.len() {
                return Step::Rejected(Fault::Bounds);
            }
            for (event, &(_, index, bits)) in merged[..count].iter_mut().zip(&records[*next..end]) {
                *event = Event {
                    offset: 0,
                    index,
                    value: f32::from_bits(bits),
                };
            }
            merged[count..count + notes.len()].copy_from_slice(notes);
            let events = &merged[..count + notes.len()];
            let status = if events.is_empty() {
                instance.process(None, sample)
            } else if split {
                instance.process_events_by_splitting(None, sample, events)
            } else {
                instance.process_events(None, sample, events)
            };
            if status != 0 {
                return Step::Rejected(Fault::Native(status));
            }
            *next = end;
            frame += 1;
            if !sample[0].is_finite() {
                return Step::Committed(Err(Fault::Nonfinite));
            }
            if instance.state_bits().len() != *words
                || instance.state_bits().get(3) != Some(identity)
            {
                return Step::Committed(Err(Fault::Layout));
            }
            let mut completed = [false; 4];
            for voice in 0..4 {
                if let Some((handle, false)) = candidate.assignment(voice) {
                    match binding.completed(instance.state_bits(), handle) {
                        Ok(value) => completed[voice] = value,
                        Err(fault) => return Step::Committed(Err(fault)),
                    }
                }
            }
            Step::Committed(Ok(completed))
        });
        result.map_err(|failure| ReplayFailure {
            position: tail.position(),
            fault: failure.fault,
        })
    }
}
