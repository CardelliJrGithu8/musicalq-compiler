use crate::{
    completion_target::completion_lease::{
        self as lease, Action, Adapter, Controller, Dispatch, Fault, Handle, Limits, Snapshot,
        Target, Transition,
    },
    score_store::Score,
    voice_router::Action as Note,
};
use musicalqlang::ir::Program;

pub struct Prepared {
    actions: Vec<(u32, Note)>,
    voices: usize,
    frames: u32,
    block: usize,
    controls: [u32; 2],
    parameters: u32,
    pitch: u32,
    velocity: u32,
    on_count: usize,
    sound_preset: Vec<(u32, u32)>,
    sound_records: Vec<(u32, u32, u32)>,
}
impl Prepared {
    pub fn new(
        program: &Program,
        score: &Score,
        frames: u32,
        block: usize,
    ) -> Result<Self, String> {
        program.verify().map_err(|e| e.to_string())?;
        let completion = program
            .completion
            .as_ref()
            .ok_or("source needs completion")?;
        if frames == 0 || frames > 1_000_000 || !(1..=4096).contains(&block) {
            return Err("frames must be 1..1000000 and block 1..4096".into());
        }
        if score.group() != format!("{}.instances", program.name) {
            return Err("score group must be the selected ENTRY.instances".into());
        }
        let find = |field: &str| {
            let name = format!("{}.{}", program.name, field);
            program
                .params
                .iter()
                .position(|p| p.name == name)
                .map(|v| v as u32)
                .ok_or_else(|| format!("missing root control {name}"))
        };
        let pitch = find("pitch")?;
        let velocity = find("velocity")?;
        let controls = [
            completion.on_parameter as u32,
            completion.off_parameter as u32,
        ];
        if pitch == velocity || controls.contains(&pitch) || controls.contains(&velocity) {
            return Err("pitch/velocity must be distinct ordinary controls".into());
        }
        let mut weighted = 0;
        let mut previous = None;
        let mut on_count = 0;
        for (frame, action) in score.actions() {
            if *frame >= frames {
                return Err("every action must fall within the render".into());
            }
            if previous != Some(*frame) {
                weighted = 0;
                previous = Some(*frame);
            }
            weighted += match action {
                Note::On { .. } => {
                    on_count += 1;
                    3
                }
                Note::Off { .. } => 1,
                Note::Finished(_) => return Err("completion scores refuse explicit finish".into()),
            };
            if weighted > lease::MAX_ACTIONS {
                return Err("frame exceeds 64 weighted lease actions".into());
            }
        }
        Ok(Self {
            actions: score.actions().to_vec(),
            voices: score.voices(),
            frames,
            block,
            controls,
            parameters: program.params.len() as u32,
            pitch,
            velocity,
            on_count,
            sound_preset: Vec::new(),
            sound_records: Vec::new(),
        })
    }
    pub fn with_sound(
        program: &Program,
        score: &Score,
        frames: u32,
        block: usize,
        preset: Vec<(u32, u32)>,
        records: Vec<(u32, u32, u32)>,
    ) -> Result<Self, String> {
        let mut result = Self::new(program, score, frames, block)?;
        let protected = [
            result.controls[0],
            result.controls[1],
            result.pitch,
            result.velocity,
        ];
        let required: std::collections::BTreeSet<_> = (0..result.parameters)
            .filter(|p| !protected.contains(p))
            .collect();
        let supplied: std::collections::BTreeSet<_> =
            preset.iter().map(|(index, _)| *index).collect();
        if required.is_empty() || supplied != required || supplied.len() != preset.len() {
            return Err("preset indices must match complete ordinary controls".into());
        }
        if records.len() > 16384 {
            return Err("sound timeline exceeds 16384 records".into());
        }
        let mut density = std::collections::BTreeMap::<u32, usize>::new();
        for &(frame, action) in &result.actions {
            *density.entry(frame).or_default() += match action {
                Note::On { .. } => 3,
                _ => 1,
            };
        }
        let mut previous = 0;
        for &(frame, index, _) in &records {
            if frame >= frames || frame < previous || !required.contains(&index) {
                return Err("sound event outside render/order/ordinary controls".into());
            }
            previous = frame;
            *density.entry(frame).or_default() += 1;
        }
        if density.values().any(|n| *n > lease::MAX_ACTIONS) {
            return Err("combined note/sound frame exceeds 64 actions".into());
        }
        result.sound_preset = preset;
        result.sound_records = records;
        Ok(result)
    }
    pub fn voices(&self) -> usize {
        self.voices
    }
    pub fn bounds(&self) -> (u32, usize) {
        (self.frames, self.block)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unprepared,
    Ready,
    Poisoned,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Prepare,
    Preset,
    Routing,
    Controls,
    Process,
}
#[derive(Clone, Copy, Debug, Default)]
struct ControlFrontier {
    instances: usize,
    writes: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct Failure {
    pub fault: Fault,
    pub frame: u32,
    pub action: usize,
    pub outputs: usize,
    pub instances: usize,
    pub reservations: usize,
    pub instance_failure: Option<lease::Failure>,
    pub phase: Phase,
    pub control_instances: usize,
    pub control_writes: u32,
    pub automation: usize,
}
impl Failure {
    fn controls(mut self, phase: Phase, frontier: ControlFrontier) -> Self {
        self.phase = phase;
        self.control_instances = frontier.instances;
        self.control_writes = frontier.writes;
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub frame: u32,
    pub id: u64,
    pub voice: usize,
    pub handle: Handle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retirement {
    pub frame: u32,
    pub id: u64,
    pub voice: usize,
    pub handle: Handle,
    pub words: [u32; 4],
}
#[derive(Clone, Copy)]
struct Slot {
    id: u64,
    handle: Handle,
    held: bool,
}

pub struct Bank<T: Target> {
    score: Prepared,
    adapters: Vec<Adapter<T>>,
    slots: Vec<Option<Slot>>,
    shadow: Vec<Option<u64>>,
    scratch: Vec<[Option<Action>; lease::MAX_ACTIONS]>,
    lengths: Vec<usize>,
    assignments: Vec<Assignment>,
    retirements: Vec<Retirement>,
    state: State,
    position: u32,
    next: usize,
    next_sound: usize,
    sound_scratch: [(u32, u32); lease::MAX_ACTIONS],
}
impl<T: Target> Bank<T> {
    pub fn new(
        score: Prepared,
        targets: Vec<T>,
        dispatch: Dispatch,
        limits: Limits,
    ) -> Result<Self, Fault> {
        if targets.len() != score.voices {
            return Err(Fault::Binding);
        }
        let admission = targets.first().ok_or(Fault::Binding)?.admission();
        if admission.controls != score.controls
            || admission.parameters != score.parameters
            || targets.iter().any(|t| t.admission() != admission)
        {
            return Err(Fault::Binding);
        }
        let mut controller = Controller::new(limits)?;
        let mut adapters = Vec::with_capacity(targets.len());
        for target in targets {
            adapters.push(Adapter::new(&mut controller, target, dispatch, limits)?);
        }
        let voices = score.voices;
        let on_count = score.on_count;
        Ok(Self {
            score,
            adapters,
            slots: vec![None; voices],
            shadow: vec![None; voices],
            scratch: vec![[None; lease::MAX_ACTIONS]; voices],
            lengths: vec![0; voices],
            assignments: Vec::with_capacity(on_count),
            retirements: Vec::with_capacity(on_count),
            state: State::Unprepared,
            position: 0,
            next: 0,
            next_sound: 0,
            sound_scratch: [(0, 0); lease::MAX_ACTIONS],
        })
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn position(&self) -> u32 {
        self.position
    }
    pub fn automation_count(&self) -> usize {
        self.next_sound
    }
    pub fn assignments(&self) -> &[Assignment] {
        &self.assignments
    }
    pub fn retirements(&self) -> &[Retirement] {
        &self.retirements
    }
    pub fn snapshot(&self, voice: usize) -> Option<Snapshot> {
        self.adapters.get(voice).map(Adapter::snapshot)
    }
    fn failure(
        &self,
        fault: Fault,
        outputs: usize,
        instances: usize,
        reservations: usize,
        instance_failure: Option<lease::Failure>,
    ) -> Failure {
        Failure {
            fault,
            frame: self.position,
            action: self.next,
            outputs,
            instances,
            reservations,
            instance_failure,
            phase: Phase::Process,
            control_instances: 0,
            control_writes: 0,
            automation: self.next_sound,
        }
    }
    pub fn restart(&mut self, rate: f32) -> Result<(), Failure> {
        self.state = State::Poisoned;
        for voice in 0..self.adapters.len() {
            if let Err(failure) = self.adapters[voice].recover(Transition::Prepare {
                sample_rate: rate,
                max_frames: 1,
            }) {
                return Err(self
                    .failure(failure.fault, 0, voice, 0, Some(failure))
                    .controls(Phase::Prepare, ControlFrontier::default()));
            }
        }
        let mut controls = ControlFrontier::default();
        if !self.score.sound_preset.is_empty() {
            for voice in 0..self.adapters.len() {
                match self.adapters[voice].configure(&self.score.sound_preset) {
                    Ok(success) => {
                        controls.instances += 1;
                        controls.writes += success.frontier.setters;
                    }
                    Err(failure) => {
                        controls.writes += failure.frontier.setters;
                        return Err(self
                            .failure(failure.fault, 0, self.adapters.len(), 0, Some(failure))
                            .controls(Phase::Preset, controls));
                    }
                }
            }
        }
        self.slots.fill(None);
        self.shadow.fill(None);
        self.assignments.clear();
        self.retirements.clear();
        self.position = 0;
        self.next = 0;
        self.next_sound = 0;
        self.state = State::Ready;
        Ok(())
    }
    fn push(&mut self, voice: usize, action: Action) {
        self.scratch[voice][self.lengths[voice]] = Some(action);
        self.lengths[voice] += 1;
    }
    pub fn process(&mut self, output: &mut [f32]) -> Result<(), Failure> {
        if self.state != State::Ready {
            return Err(self.failure(Fault::NotReady, 0, 0, 0, None));
        }
        if output.len() > self.score.block
            || output.len() > (self.score.frames - self.position) as usize
        {
            return Err(self.failure(Fault::Bounds, 0, 0, 0, None));
        }
        for written in 0..output.len() {
            let mut end = self.next;
            while self
                .score
                .actions
                .get(end)
                .is_some_and(|(f, _)| *f == self.position)
            {
                end += 1;
            }
            for (shadow, slot) in self.shadow.iter_mut().zip(&self.slots) {
                *shadow = slot.map(|s| s.id);
            }
            for index in self.next..end {
                match self.score.actions[index].1 {
                    Note::On { id, .. } => {
                        let Some(voice) = self.shadow.iter().position(Option::is_none) else {
                            self.state = State::Poisoned;
                            return Err(self
                                .failure(Fault::Lease, written, 0, 0, None)
                                .controls(Phase::Routing, ControlFrontier::default()));
                        };
                        self.shadow[voice] = Some(id);
                    }
                    Note::Off { .. } => {}
                    Note::Finished(_) => unreachable!(),
                }
            }
            let mut sound_end = self.next_sound;
            while self
                .score
                .sound_records
                .get(sound_end)
                .is_some_and(|(f, _, _)| *f == self.position)
            {
                sound_end += 1;
            }
            let sound_count = sound_end - self.next_sound;
            for (n, &(_, index, word)) in self.score.sound_records[self.next_sound..sound_end]
                .iter()
                .enumerate()
            {
                self.sound_scratch[n] = (index, word);
            }
            let mut controls = ControlFrontier::default();
            if sound_count > 0 {
                for voice in 0..self.adapters.len() {
                    match self.adapters[voice].configure(&self.sound_scratch[..sound_count]) {
                        Ok(success) => {
                            controls.instances += 1;
                            controls.writes += success.frontier.setters;
                        }
                        Err(failure) => {
                            controls.writes += failure.frontier.setters;
                            self.state = State::Poisoned;
                            return Err(self
                                .failure(failure.fault, written, 0, 0, Some(failure))
                                .controls(Phase::Controls, controls));
                        }
                    }
                }
            }
            self.lengths.fill(0);
            let mut reservations = 0;
            for index in self.next..end {
                match self.score.actions[index].1 {
                    Note::On {
                        id,
                        pitch,
                        velocity,
                    } => {
                        let voice = self.slots.iter().position(Option::is_none).unwrap();
                        let handle = match self.adapters[voice].begin_lease() {
                            Ok(h) => h,
                            Err(fault) => {
                                self.state = State::Poisoned;
                                return Err(self
                                    .failure(fault, written, 0, reservations, None)
                                    .controls(Phase::Routing, controls));
                            }
                        };
                        reservations += 1;
                        self.slots[voice] = Some(Slot {
                            id,
                            handle,
                            held: true,
                        });
                        self.assignments.push(Assignment {
                            frame: self.position,
                            id,
                            voice,
                            handle,
                        });
                        self.push(voice, Action::on(handle));
                        self.push(
                            voice,
                            Action::control(handle, self.score.pitch, pitch.to_bits()),
                        );
                        self.push(
                            voice,
                            Action::control(handle, self.score.velocity, velocity.to_bits()),
                        );
                    }
                    Note::Off { id } => {
                        if let Some(voice) = self
                            .slots
                            .iter()
                            .position(|s| s.is_some_and(|s| s.id == id && s.held))
                        {
                            let slot = self.slots[voice].as_mut().unwrap();
                            slot.held = false;
                            let handle = slot.handle;
                            self.push(voice, Action::off(handle));
                        }
                    }
                    Note::Finished(_) => unreachable!(),
                }
            }
            let mut mixed = 0.0f32;
            for voice in 0..self.adapters.len() {
                let mut actions = if self.lengths[voice] == 0 {
                    None
                } else {
                    Some([self.scratch[voice][0].unwrap(); lease::MAX_ACTIONS])
                };
                if let Some(actions) = &mut actions {
                    for (i, a) in actions.iter_mut().take(self.lengths[voice]).enumerate() {
                        *a = self.scratch[voice][i].unwrap();
                    }
                }
                let mut sample = 0.0;
                let success = match self.adapters[voice].step(
                    &mut sample,
                    actions.as_ref().map_or(&[], |a| &a[..self.lengths[voice]]),
                ) {
                    Ok(s) => s,
                    Err(failure) => {
                        self.state = State::Poisoned;
                        return Err(self
                            .failure(failure.fault, written, voice, reservations, Some(failure))
                            .controls(Phase::Process, controls));
                    }
                };
                if let Some(handle) = success.retired {
                    let slot = self.slots[voice].take().unwrap();
                    if slot.handle != handle {
                        self.state = State::Poisoned;
                        return Err(self
                            .failure(Fault::Provenance, written, voice + 1, reservations, None)
                            .controls(Phase::Process, controls));
                    }
                    self.retirements.push(Retirement {
                        frame: self.position,
                        id: slot.id,
                        voice,
                        handle,
                        words: success.receipt.unwrap().words(),
                    });
                }
                mixed += sample;
                if !mixed.is_finite() {
                    self.state = State::Poisoned;
                    return Err(self
                        .failure(Fault::Nonfinite, written, voice + 1, reservations, None)
                        .controls(Phase::Process, controls));
                }
            }
            output[written] = mixed;
            self.position += 1;
            self.next = end;
            self.next_sound = sound_end;
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn target_mut(&mut self, voice: usize) -> &mut T {
        self.adapters[voice].target_mut()
    }
}
