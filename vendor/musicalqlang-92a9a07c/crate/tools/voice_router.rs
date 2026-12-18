use musicalqlang::{
    backend::{EVENT_CAPACITY, MAX_FRAMES},
    host::{Event, Instance},
    ir::{Program, Type},
};

pub const LAST_TOKEN: u32 = 16_777_215;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    pub voice: usize,
    pub id: u64,
    pub token: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    On { id: u64, pitch: f32, velocity: f32 },
    Off { id: u64 },
    Finished(Handle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteError {
    Layout,
    InvalidNote,
    DuplicateId,
    Timeline,
    Capacity,
    Native(i32),
}

#[derive(Clone, Copy, Debug)]
pub struct Batch {
    values: [Event; 4],
    len: usize,
    pub handle: Option<Handle>,
}

impl Batch {
    fn empty() -> Self {
        Self {
            values: [Event::default(); 4],
            len: 0,
            handle: None,
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.values[..self.len]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    id: u64,
    token: u32,
    held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Router<const N: usize> {
    indices: [[u32; 4]; N],
    slots: [Slot; N],
    order: [usize; N],
}

impl<const N: usize> Router<N> {
    pub fn from_program(program: &Program, group: &str) -> Result<Self, RouteError> {
        if N == 0 || N > 128 {
            return Err(RouteError::Layout);
        }
        let group = program
            .voices
            .iter()
            .find(|g| g.name == group)
            .ok_or(RouteError::Layout)?;
        if group.notes.len() != N {
            return Err(RouteError::Layout);
        }
        let mut indices = [[0; 4]; N];
        for (voice, notes) in group.notes.iter().enumerate() {
            if notes.len() != 4 {
                return Err(RouteError::Layout);
            }
            for (field, (name, default)) in [
                ("pitch", 69.0),
                ("velocity", 0.0),
                ("off_id", 0.0),
                ("on_id", 0.0),
            ]
            .iter()
            .enumerate()
            {
                let index = notes
                    .iter()
                    .copied()
                    .find(|i| {
                        program
                            .params
                            .get(*i)
                            .is_some_and(|slot| slot.name.rsplit('.').next() == Some(name))
                    })
                    .ok_or(RouteError::Layout)?;
                let slot = &program.params[index];
                if slot.initial.ty() != Type::F32 || f32::from_bits(slot.initial.bits()) != *default
                {
                    return Err(RouteError::Layout);
                }
                indices[voice][field] = index as u32;
            }
        }
        Ok(Self {
            indices,
            slots: [Slot {
                id: 0,
                token: 0,
                held: false,
            }; N],
            order: std::array::from_fn(|i| i),
        })
    }

    pub fn assignment(&self, voice: usize) -> Option<(Handle, bool)> {
        let slot = self.slots.get(voice)?;
        (slot.id != 0).then_some((
            Handle {
                voice,
                id: slot.id,
                token: slot.token,
            },
            slot.held,
        ))
    }

    pub fn route(&mut self, action: Action, offset: u32) -> Result<Batch, RouteError> {
        let mut batch = Batch::empty();
        match action {
            Action::On {
                id,
                pitch,
                velocity,
            } => {
                if id == 0
                    || !pitch.is_finite()
                    || !velocity.is_finite()
                    || !(0.0..=127.0).contains(&pitch)
                    || !(0.0..=1.0).contains(&velocity)
                {
                    return Err(RouteError::InvalidNote);
                }
                if self.slots.iter().any(|slot| slot.id == id) {
                    return Err(RouteError::DuplicateId);
                }
                let voice = self
                    .slots
                    .iter()
                    .position(|slot| slot.id == 0)
                    .or_else(|| self.order.iter().copied().find(|i| !self.slots[*i].held))
                    .unwrap_or(self.order[0]);
                let token = if self.slots[voice].token == LAST_TOKEN {
                    1
                } else {
                    self.slots[voice].token + 1
                };
                self.slots[voice] = Slot {
                    id,
                    token,
                    held: true,
                };
                let position = self.order.iter().position(|i| *i == voice).unwrap();
                self.order[position..].rotate_left(1);
                let handle = Handle { voice, id, token };
                batch.handle = Some(handle);
                batch.len = 4;
                batch.values = std::array::from_fn(|i| Event {
                    offset,
                    index: self.indices[voice][i],
                    value: [pitch, velocity, 0.0, token as f32][i],
                });
            }
            Action::Off { id } => {
                if let Some(voice) = self
                    .slots
                    .iter()
                    .position(|slot| slot.id == id && slot.held)
                {
                    self.slots[voice].held = false;
                    batch.handle = self.assignment(voice).map(|x| x.0);
                    batch.len = 1;
                    batch.values[0] = Event {
                        offset,
                        index: self.indices[voice][2],
                        value: self.slots[voice].token as f32,
                    };
                }
            }
            Action::Finished(handle) => {
                if self.assignment(handle.voice) == Some((handle, false)) {
                    self.slots[handle.voice].id = 0;
                }
            }
        }
        Ok(batch)
    }

    pub fn clear(&mut self) -> [[Event; 4]; N] {
        self.slots = [Slot {
            id: 0,
            token: 0,
            held: false,
        }; N];
        self.order = std::array::from_fn(|i| i);
        std::array::from_fn(|voice| {
            std::array::from_fn(|i| Event {
                offset: 0,
                index: self.indices[voice][i],
                value: [69.0, 0.0, 0.0, 0.0][i],
            })
        })
    }
}

pub fn render_score<const N: usize>(
    instance: &mut Instance<'_>,
    router: &mut Router<N>,
    score: &[(u32, Action)],
    output: &mut [f32],
    block: usize,
) -> Result<(), RouteError> {
    if block == 0
        || block > MAX_FRAMES as usize
        || score
            .iter()
            .any(|(frame, _)| *frame as usize >= output.len())
        || score.windows(2).any(|s| s[0].0 > s[1].0)
    {
        return Err(RouteError::Timeline);
    }
    let mut cursor = 0;
    let mut events = [Event::default(); EVENT_CAPACITY as usize];
    for start in (0..output.len()).step_by(block) {
        let end = (start + block).min(output.len());
        let mut trial = *router;
        let mut count = 0;
        let mut next = cursor;
        while next < score.len() && (score[next].0 as usize) < end {
            let batch = trial.route(score[next].1, score[next].0 - start as u32)?;
            if count + batch.events().len() > events.len() {
                return Err(RouteError::Capacity);
            }
            events[count..count + batch.events().len()].copy_from_slice(batch.events());
            count += batch.events().len();
            next += 1;
        }
        let status = instance.process_events(None, &mut output[start..end], &events[..count]);
        if status != 0 {
            return Err(RouteError::Native(status));
        }
        *router = trial;
        cursor = next;
    }
    Ok(())
}
