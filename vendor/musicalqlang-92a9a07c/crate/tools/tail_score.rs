use crate::{
    score_store::Score,
    voice_router::{Action, Handle, Router, LAST_TOKEN},
};
use musicalqlang::{
    backend::{module_identity, EVENT_CAPACITY, MAX_FRAMES},
    host::{Event, Instance},
    ir::{Program, Value},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Bounds,
    Layout,
    Native(i32),
    Route,
    Protocol,
    Nonfinite,
    Poisoned,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub completed: usize,
    pub fault: Fault,
}
#[derive(Clone, Copy, Debug)]
pub enum Step<const N: usize> {
    Rejected(Fault),
    Committed(Result<[bool; N], Fault>),
}

#[derive(Clone, Copy)]
pub struct Binding<const N: usize> {
    words: usize,
    identity: u32,
    indices: [[usize; 5]; N],
}
impl<const N: usize> Binding<N> {
    pub fn new(program: &Program, group: &str) -> Result<Self, String> {
        musicalqlang::backend::admit_mono(program)?;
        program.verify().map_err(|e| e.to_string())?;
        Router::<N>::from_program(program, group)
            .map_err(|e| format!("tail voice layout: {e:?}"))?;
        if program.has_input() {
            return Err("tail adapter requires a generator".into());
        }
        let group = program
            .voices
            .iter()
            .find(|g| g.name == group)
            .ok_or("missing group")?;
        let mut indices = [[0; 5]; N];
        for (v, voice) in group.voices.iter().enumerate() {
            for (field, (suffix, initial)) in [
                ("quiet", Value::Bool(true)),
                ("seen_on", Value::F32(0.0)),
                ("seen_off", Value::F32(0.0)),
            ]
            .into_iter()
            .enumerate()
            {
                let name = format!("{}.{suffix}", voice.owner);
                let index = program
                    .states
                    .iter()
                    .position(|s| s.name == name)
                    .ok_or_else(|| format!("missing completion state {name}"))?;
                let state = &program.states[index];
                if state.owner != voice.owner
                    || !voice.states.contains(&index)
                    || state.initial.ty() != initial.ty()
                    || state.initial.bits() != initial.bits()
                {
                    return Err(format!("wrong completion state type/default/owner: {name}"));
                }
                indices[v][field] = program.header_words() + index;
            }
            for (field, suffix) in ["on_id", "off_id"].into_iter().enumerate() {
                let index = group.notes[v]
                    .iter()
                    .copied()
                    .find(|i| program.params[*i].name.rsplit('.').next() == Some(suffix))
                    .ok_or("missing note control")?;
                indices[v][3 + field] = program.header_words() + program.states.len() + index;
            }
        }
        Ok(Self {
            words: program.state_bytes() / 4,
            identity: module_identity(program)?,
            indices,
        })
    }
    fn matches(&self, words: &[u32]) -> bool {
        words.len() == self.words && words.get(3) == Some(&self.identity)
    }
    pub fn completed(&self, words: &[u32], handle: Handle) -> Result<bool, Fault> {
        if !self.matches(words) || handle.voice >= N {
            return Err(Fault::Layout);
        }
        if handle.id == 0 || handle.token == 0 || handle.token > LAST_TOKEN {
            return Err(Fault::Protocol);
        }
        let [quiet, seen_on, seen_off, on, off] = self.indices[handle.voice];
        if words[quiet] > 1 {
            return Err(Fault::Protocol);
        }
        let token = (handle.token as f32).to_bits();
        Ok(words[quiet] == 1
            && [seen_on, seen_off, on, off]
                .iter()
                .all(|i| words[*i] == token))
    }
}

pub struct TailScore<const N: usize> {
    binding: Binding<N>,
    router: Router<N>,
    actions: Vec<(u32, Action)>,
    events: Vec<Event>,
    handles: Vec<Handle>,
    assignments: Vec<(u32, Handle)>,
    completions: Vec<(u32, Handle)>,
    next: usize,
    position: u32,
    total: u32,
    max_frames: usize,
    poisoned: bool,
}

impl<const N: usize> Clone for TailScore<N> {
    fn clone(&self) -> Self {
        let mut assignments = Vec::with_capacity(self.assignments.capacity());
        assignments.extend_from_slice(&self.assignments);
        let mut completions = Vec::with_capacity(self.completions.capacity());
        completions.extend_from_slice(&self.completions);
        Self {
            binding: self.binding,
            router: self.router,
            actions: self.actions.clone(),
            events: self.events.clone(),
            handles: self.handles.clone(),
            assignments,
            completions,
            next: self.next,
            position: self.position,
            total: self.total,
            max_frames: self.max_frames,
            poisoned: self.poisoned,
        }
    }
}

impl<const N: usize> TailScore<N> {
    pub fn prepare(
        score: &Score,
        program: &Program,
        total: u32,
        max_frames: usize,
        capacity: usize,
    ) -> Result<Self, String> {
        if total == 0
            || total > 1_000_000
            || max_frames == 0
            || max_frames > MAX_FRAMES as usize
            || capacity == 0
            || capacity > EVENT_CAPACITY as usize
        {
            return Err("tail render/frame/capacity bounds".into());
        }
        if score.voices() != N {
            return Err("tail voice count differs".into());
        }
        let binding = Binding::<N>::new(program, score.group())?;
        let router = Router::<N>::from_program(program, score.group())
            .map_err(|e| format!("tail router: {e:?}"))?;
        let mut on_count = 0;
        let mut last = None;
        let mut count = 0;
        for &(frame, action) in score.actions() {
            if frame >= total {
                return Err("tail action is outside render".into());
            }
            if last != Some(frame) {
                count = 0;
                last = Some(frame);
            }
            count += match action {
                Action::On { .. } => {
                    on_count += 1;
                    4
                }
                Action::Off { .. } => 1,
                Action::Finished(_) => {
                    return Err("tail adapter refuses explicit finish actions".into())
                }
            };
            if count > capacity {
                return Err("tail per-frame event density exceeds capacity".into());
            }
        }
        Ok(Self {
            binding,
            router,
            actions: score.actions().to_vec(),
            events: vec![Event::default(); capacity],
            handles: vec![
                Handle {
                    voice: 0,
                    id: 0,
                    token: 0
                };
                capacity / 4
            ],
            assignments: Vec::with_capacity(on_count),
            completions: Vec::with_capacity(on_count),
            next: 0,
            position: 0,
            total,
            max_frames,
            poisoned: false,
        })
    }
    pub fn position(&self) -> u32 {
        self.position
    }

    pub fn reconstruct_checkpoint(
        &self,
        position: u32,
        assignments: &[(u32, Handle)],
        completions: &[(u32, Handle)],
        initial_params: &[u32],
        native_words: &[u32],
    ) -> Result<(Self, Vec<u32>), String> {
        if position > self.total || !self.binding.matches(native_words) {
            return Err("checkpoint frame or native binding differs from the prepared score".into());
        }
        if assignments.len() > self.assignments.capacity() || completions.len() > assignments.len() {
            return Err("checkpoint receipt count exceeds the prepared score".into());
        }
        if completions.iter().any(|(frame, handle)| *frame >= position || handle.voice >= N)
            || completions.windows(2).any(|pair| (pair[0].0, pair[0].1.voice) >= (pair[1].0, pair[1].1.voice))
        {
            return Err("checkpoint completion receipts are out of order or bounds".into());
        }
        let mut router = self.router;
        router.clear();
        let mut expected = initial_params.to_vec();
        let (mut action, mut assigned, mut retired) = (0, 0, 0);
        loop {
            let next_action = self.actions.get(action).filter(|row| row.0 < position).map(|row| row.0);
            let next_completion = completions.get(retired).map(|row| row.0);
            let Some(frame) = next_action.into_iter().chain(next_completion).min() else { break; };
            while self.actions.get(action).is_some_and(|row| row.0 == frame && row.0 < position) {
                let score_action = self.actions[action].1;
                let batch = router.route(score_action, 0).map_err(|error| format!("checkpoint score route: {error:?}"))?;
                if matches!(score_action, Action::On { .. }) {
                    let handle = batch.handle.ok_or("checkpoint route omitted an On handle")?;
                    if assignments.get(assigned) != Some(&(frame, handle)) {
                        return Err("checkpoint assignments differ from canonical score routing".into());
                    }
                    assigned += 1;
                }
                for event in batch.events() {
                    let word = expected.get_mut(event.index as usize).ok_or("checkpoint note parameter index is invalid")?;
                    *word = event.value.to_bits();
                }
                action += 1;
            }
            while completions.get(retired).is_some_and(|row| row.0 == frame) {
                let handle = completions[retired].1;
                if router.assignment(handle.voice) != Some((handle, false)) {
                    return Err("checkpoint completion does not name a released current handle".into());
                }
                router.route(Action::Finished(handle), 0).map_err(|error| format!("checkpoint completion route: {error:?}"))?;
                retired += 1;
            }
        }
        if assigned != assignments.len() || retired != completions.len() {
            return Err("checkpoint contains extra receipts".into());
        }
        for voice in 0..N {
            if let Some((handle, false)) = router.assignment(voice) {
                if self.binding.completed(native_words, handle).map_err(|error| format!("checkpoint completion binding: {error:?}"))? {
                    return Err("checkpoint retains a released handle already reported complete".into());
                }
            }
        }
        let mut restored = self.clone();
        restored.router = router;
        restored.next = action;
        restored.position = position;
        restored.poisoned = false;
        restored.assignments.clear();
        restored.assignments.extend_from_slice(assignments);
        restored.completions.clear();
        restored.completions.extend_from_slice(completions);
        Ok((restored, expected))
    }
    pub fn remaining(&self) -> u32 {
        self.total - self.position
    }
    pub fn assignments(&self) -> &[(u32, Handle)] {
        &self.assignments
    }
    pub fn completions(&self) -> &[(u32, Handle)] {
        &self.completions
    }
    pub fn assignment(&self, voice: usize) -> Option<(Handle, bool)> {
        self.router.assignment(voice)
    }
    pub fn event_slots(&self) -> usize {
        self.events.len()
    }
    pub fn poisoned(&self) -> bool {
        self.poisoned
    }
    pub fn process(
        &mut self,
        instance: &mut Instance<'_>,
        output: &mut [f32],
        split: bool,
    ) -> Result<(), Failure> {
        if !self.binding.matches(instance.state_bits()) {
            return Err(Failure {
                completed: 0,
                fault: Fault::Layout,
            });
        }
        self.process_with(output, |binding, candidate, sample, events| {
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
            if !sample[0].is_finite() {
                return Step::Committed(Err(Fault::Nonfinite));
            }
            let mut completed = [false; N];
            for voice in 0..N {
                if let Some((handle, false)) = candidate.assignment(voice) {
                    match binding.completed(instance.state_bits(), handle) {
                        Ok(value) => completed[voice] = value,
                        Err(fault) => return Step::Committed(Err(fault)),
                    }
                }
            }
            Step::Committed(Ok(completed))
        })
    }
    pub fn process_with(
        &mut self,
        output: &mut [f32],
        mut call: impl FnMut(&Binding<N>, &Router<N>, &mut [f32], &[Event]) -> Step<N>,
    ) -> Result<(), Failure> {
        let fail = |completed, fault| Failure { completed, fault };
        if self.poisoned {
            return Err(fail(0, Fault::Poisoned));
        }
        if output.len() > self.max_frames || output.len() > self.remaining() as usize {
            return Err(fail(0, Fault::Bounds));
        }
        for local in 0..output.len() {
            let frame = self.position;
            let mut candidate = self.router;
            let mut end = self.next;
            let mut len = 0;
            let mut handles = 0;
            while end < self.actions.len() && self.actions[end].0 == frame {
                let batch = candidate
                    .route(self.actions[end].1, 0)
                    .map_err(|_| fail(local, Fault::Route))?;
                if len + batch.events().len() > self.events.len() {
                    return Err(fail(local, Fault::Bounds));
                }
                self.events[len..len + batch.events().len()].copy_from_slice(batch.events());
                if matches!(self.actions[end].1, Action::On { .. }) {
                    self.handles[handles] = batch.handle.unwrap();
                    handles += 1;
                }
                len += batch.events().len();
                end += 1;
            }
            let completed = match call(
                &self.binding,
                &candidate,
                &mut output[local..local + 1],
                &self.events[..len],
            ) {
                Step::Rejected(fault) => return Err(fail(local, fault)),
                Step::Committed(value) => value,
            };
            for &handle in &self.handles[..handles] {
                self.assignments.push((frame, handle));
            }
            self.router = candidate;
            self.next = end;
            self.position += 1;
            if !output[local].is_finite() {
                self.poisoned = true;
                return Err(fail(local + 1, Fault::Nonfinite));
            }
            let completed = match completed {
                Ok(value) => value,
                Err(fault) => {
                    self.poisoned = true;
                    return Err(fail(local + 1, fault));
                }
            };
            for voice in 0..N {
                if let Some((handle, false)) = self.router.assignment(voice) {
                    if completed[voice] {
                        self.router
                            .route(Action::Finished(handle), 0)
                            .map_err(|_| fail(local + 1, Fault::Route))?;
                        self.completions.push((frame, handle));
                    }
                }
            }
        }
        Ok(())
    }
    pub fn restart(&mut self, instance: &mut Instance<'_>, rate: f32) -> Result<(), Fault> {
        if !self.binding.matches(instance.state_bits()) {
            return Err(Fault::Layout);
        }
        let status = instance.prepare(rate, self.max_frames as u32);
        if status != 0 {
            return Err(Fault::Native(status));
        }
        self.router.clear();
        self.next = 0;
        self.position = 0;
        self.assignments.clear();
        self.completions.clear();
        self.poisoned = false;
        Ok(())
    }
}
