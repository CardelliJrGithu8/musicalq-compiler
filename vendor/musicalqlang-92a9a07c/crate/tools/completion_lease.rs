use musicalqlang::host::{CompletionRecord, Event};
use std::sync::atomic::{AtomicU64, Ordering};

pub const LAST_TOKEN: u32 = 16_777_215;
pub const MAX_ACTIONS: usize = 64;
static NEXT_SESSION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Binding,
    Bounds,
    Provenance,
    Lease,
    Exhausted,
    NotReady,
    Poisoned,
    Native(i32),
    Protocol,
    Nonfinite,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unprepared,
    Ready,
    Poisoned,
    Released,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    NativeEvents,
    Split,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub tokens: u32,
    pub leases: u64,
    pub epochs: u64,
    pub incarnations: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            tokens: LAST_TOKEN,
            leases: u64::MAX,
            epochs: u64::MAX,
            incarnations: u64::MAX,
        }
    }
}
impl Limits {
    fn valid(self) -> bool {
        self.tokens > 0
            && self.tokens <= LAST_TOKEN
            && self.leases > 0
            && self.epochs > 0
            && self.incarnations > 0
    }
}
pub fn next_serial(value: u64, limit: u64) -> Result<u64, Fault> {
    value
        .checked_add(1)
        .filter(|next| *next <= limit)
        .ok_or(Fault::Exhausted)
}
pub fn token_word(token: u32) -> Result<u32, Fault> {
    if (1..=LAST_TOKEN).contains(&token) {
        Ok((token as f32).to_bits())
    } else {
        Err(Fault::Lease)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admission {
    pub module: [u8; 32],
    pub controls: [u32; 2],
    pub parameters: u32,
    pub events: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub session: u64,
    pub incarnation: u64,
    pub module: [u8; 32],
    pub epoch: u64,
    pub lease: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    provenance: Provenance,
    token: u32,
}
impl Handle {
    pub fn provenance(self) -> Provenance {
        self.provenance
    }
    pub fn token(self) -> u32 {
        self.token
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    On,
    Off,
    Control { index: u32, word: u32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    handle: Handle,
    kind: Kind,
}
impl Action {
    pub fn on(handle: Handle) -> Self {
        Self {
            handle,
            kind: Kind::On,
        }
    }
    pub fn off(handle: Handle) -> Self {
        Self {
            handle,
            kind: Kind::Off,
        }
    }
    pub fn control(handle: Handle, index: u32, word: u32) -> Self {
        Self {
            handle,
            kind: Kind::Control { index, word },
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedAction {
    pub offset: usize,
    pub action: Action,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub sample: u64,
    pub action: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartialAction {
    pub cursor: u64,
    pub successful_writes: u32,
    pub total_writes: u32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frontier {
    pub setters: u32,
    pub actions: u32,
    pub samples: u32,
    pub audio: u32,
    pub partial: Option<PartialAction>,
    pub lifecycle: bool,
    pub clears: u8,
    pub unknown: bool,
}
impl Frontier {
    fn effected(self) -> bool {
        self.setters != 0
            || self.actions != 0
            || self.samples != 0
            || self.lifecycle
            || self.unknown
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub fault: Fault,
    pub committed: bool,
    pub cursor: Cursor,
    pub frontier: Frontier,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lease {
    handle: Handle,
    held: bool,
    started: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipt {
    handle: Option<Handle>,
    cursor: Cursor,
    revision: u64,
    record: CompletionRecord,
}
impl Receipt {
    pub fn handle(self) -> Option<Handle> {
        self.handle
    }
    pub fn cursor(self) -> Cursor {
        self.cursor
    }
    pub fn words(self) -> [u32; 4] {
        self.record.words()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Success {
    pub cursor: Cursor,
    pub frontier: Frontier,
    pub retired: Option<Handle>,
    pub receipt: Option<Receipt>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub state: State,
    pub epoch: u64,
    pub incarnation: u64,
    pub cursor: Cursor,
    pub issued_tokens: u32,
    pub issued_leases: u64,
    pub current: Option<Handle>,
    pub held: bool,
    pub started: bool,
    pub revision: u64,
}
#[derive(Clone, Copy, Debug)]
pub enum Transition {
    Prepare { sample_rate: f32, max_frames: u32 },
    Reset,
}

pub unsafe trait Target {
    fn admission(&self) -> Admission;
    fn prepare(&mut self, sample_rate: f32, max_frames: u32) -> Result<i32, ()>;
    fn reset(&mut self) -> Result<i32, ()>;
    fn release(&mut self) -> Result<i32, ()>;
    fn set(&mut self, index: u32, word: u32) -> Result<i32, ()>;
    fn process(&mut self, output: &mut f32) -> Result<i32, ()>;
    fn process_events(&mut self, output: &mut f32, events: &[Event]) -> Result<i32, ()>;
    fn read(&mut self) -> Result<CompletionRecord, Fault>;
}

pub struct Controller {
    session: u64,
    incarnations: u64,
    limit: u64,
}
impl Controller {
    pub fn new(limits: Limits) -> Result<Self, Fault> {
        if !limits.valid() {
            return Err(Fault::Bounds);
        }
        let session = NEXT_SESSION
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .map_err(|_| Fault::Exhausted)?
            + 1;
        Ok(Self {
            session,
            incarnations: 0,
            limit: limits.incarnations,
        })
    }
}

pub struct Adapter<T: Target> {
    target: T,
    admission: Admission,
    session: u64,
    incarnation: u64,
    epoch: u64,
    limits: Limits,
    state: State,
    current: Option<Lease>,
    tokens: u32,
    leases: u64,
    cursor: Cursor,
    revision: u64,
    last: Option<Receipt>,
    dispatch: Dispatch,
}
impl<T: Target> Adapter<T> {
    pub fn new(
        controller: &mut Controller,
        target: T,
        dispatch: Dispatch,
        limits: Limits,
    ) -> Result<Self, Fault> {
        let admission = target.admission();
        if !limits.valid()
            || admission.controls[0] == admission.controls[1]
            || admission
                .controls
                .iter()
                .any(|index| *index >= admission.parameters)
            || (dispatch == Dispatch::NativeEvents && !admission.events)
        {
            return Err(Fault::Binding);
        }
        let incarnation = next_serial(
            controller.incarnations,
            controller.limit.min(limits.incarnations),
        )?;
        controller.incarnations = incarnation;
        Ok(Self {
            target,
            admission,
            session: controller.session,
            incarnation,
            epoch: 0,
            limits,
            state: State::Unprepared,
            current: None,
            tokens: 0,
            leases: 0,
            cursor: Cursor::default(),
            revision: 0,
            last: None,
            dispatch,
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            state: self.state,
            epoch: self.epoch,
            incarnation: self.incarnation,
            cursor: self.cursor,
            issued_tokens: self.tokens,
            issued_leases: self.leases,
            current: self.current.map(|l| l.handle),
            held: self.current.is_some_and(|l| l.held),
            started: self.current.is_some_and(|l| l.started),
            revision: self.revision,
        }
    }
    pub fn last_receipt(&self) -> Option<Receipt> {
        self.last
    }
    pub fn receipt_is_current(&self, receipt: Receipt) -> bool {
        self.state == State::Ready
            && self
                .current
                .is_some_and(|l| Some(l.handle) == receipt.handle)
            && receipt.cursor == self.cursor
            && receipt.revision == self.revision
            && self.last == Some(receipt)
    }
    fn ready(&self) -> Result<(), Fault> {
        if self.target.admission() != self.admission {
            Err(Fault::Binding)
        } else if self.state == State::Poisoned {
            Err(Fault::Poisoned)
        } else if self.state != State::Ready {
            Err(Fault::NotReady)
        } else {
            Ok(())
        }
    }
    fn failure(&mut self, fault: Fault, frontier: Frontier) -> Failure {
        let committed = frontier.effected();
        if committed {
            self.state = State::Poisoned;
            self.last = None;
        }
        Failure {
            fault,
            committed,
            cursor: self.cursor,
            frontier,
        }
    }
    fn status(&mut self, result: Result<i32, ()>, mut frontier: Frontier) -> Result<(), Failure> {
        match result {
            Ok(0) => Ok(()),
            Ok(status) => Err(self.failure(Fault::Native(status), frontier)),
            Err(()) => {
                frontier.unknown = true;
                Err(self.failure(Fault::Unknown, frontier))
            }
        }
    }
    pub fn configure(&mut self, writes: &[(u32, u32)]) -> Result<Success, Failure> {
        let mut frontier = Frontier::default();
        self.ready()
            .map_err(|fault| self.failure(fault, frontier))?;
        if writes.len() > 1024 || self.revision.checked_add(writes.len() as u64).is_none() {
            return Err(self.failure(Fault::Bounds, frontier));
        }
        if writes.iter().any(|(index, _)| {
            *index >= self.admission.parameters || self.admission.controls.contains(index)
        }) {
            return Err(self.failure(Fault::Binding, frontier));
        }
        for &(index, word) in writes {
            let result = self.target.set(index, word);
            self.status(result, frontier)?;
            frontier.setters += 1;
            self.revision += 1;
            self.last = None;
        }
        Ok(Success {
            cursor: self.cursor,
            frontier,
            retired: None,
            receipt: None,
        })
    }
    pub fn begin_lease(&mut self) -> Result<Handle, Fault> {
        self.ready()?;
        if self.current.is_some() {
            return Err(Fault::Lease);
        }
        let token = self
            .tokens
            .checked_add(1)
            .filter(|next| *next <= self.limits.tokens)
            .ok_or(Fault::Exhausted)?;
        let serial = next_serial(self.leases, self.limits.leases)?;
        let handle = Handle {
            provenance: Provenance {
                session: self.session,
                incarnation: self.incarnation,
                module: self.admission.module,
                epoch: self.epoch,
                lease: serial,
            },
            token,
        };
        self.tokens = token;
        self.leases = serial;
        self.current = Some(Lease {
            handle,
            held: true,
            started: false,
        });
        self.last = None;
        Ok(handle)
    }
    pub fn recover(&mut self, transition: Transition) -> Result<Success, Failure> {
        let mut frontier = Frontier::default();
        if self.target.admission() != self.admission {
            return Err(self.failure(Fault::Binding, frontier));
        }
        let next = next_serial(self.epoch, self.limits.epochs)
            .map_err(|fault| self.failure(fault, frontier))?;
        if self.revision.checked_add(3).is_none() {
            return Err(self.failure(Fault::Exhausted, frontier));
        }
        let status = match transition {
            Transition::Prepare {
                sample_rate,
                max_frames,
            } => self.target.prepare(sample_rate, max_frames),
            Transition::Reset => self.target.reset(),
        };
        self.status(status, frontier)?;
        frontier.lifecycle = true;
        self.epoch = next;
        self.current = None;
        self.last = None;
        self.cursor = Cursor::default();
        self.state = State::Poisoned;
        self.revision += 1;
        for (k, index) in self.admission.controls.into_iter().enumerate() {
            let result = self.target.set(index, 0);
            self.status(result, frontier)?;
            frontier.setters += 1;
            frontier.clears |= 1 << k;
            self.revision += 1;
        }
        self.tokens = 0;
        self.state = State::Ready;
        Ok(Success {
            cursor: self.cursor,
            frontier,
            retired: None,
            receipt: None,
        })
    }
    pub fn release(&mut self) -> Result<Success, Failure> {
        let frontier = Frontier::default();
        if self.target.admission() != self.admission {
            return Err(self.failure(Fault::Binding, frontier));
        }
        let result = self.target.release();
        self.status(result, frontier)?;
        self.state = State::Released;
        self.current = None;
        self.last = None;
        Ok(Success {
            cursor: self.cursor,
            frontier: Frontier {
                lifecycle: true,
                ..frontier
            },
            retired: None,
            receipt: None,
        })
    }
    fn apply_shadow(&self, mut lease: Lease, action: Action) -> Result<Lease, Fault> {
        if action.handle != lease.handle {
            return Err(Fault::Provenance);
        }
        match action.kind {
            Kind::On if !lease.started => {
                lease.started = true;
                lease.held = true;
            }
            Kind::Off if lease.started && lease.held => {
                lease.held = false;
            }
            Kind::Control { index, .. }
                if lease.started
                    && index < self.admission.parameters
                    && !self.admission.controls.contains(&index) => {}
            _ => return Err(Fault::Lease),
        }
        Ok(lease)
    }
    fn writes(&self, action: Action) -> ([Event; 2], usize) {
        let mut result = [Event::default(); 2];
        let count = match action.kind {
            Kind::On => {
                result[0] = Event {
                    offset: 0,
                    index: self.admission.controls[1],
                    value: 0.0,
                };
                result[1] = Event {
                    offset: 0,
                    index: self.admission.controls[0],
                    value: f32::from_bits(token_word(action.handle.token).unwrap()),
                };
                2
            }
            Kind::Off => {
                result[0] = Event {
                    offset: 0,
                    index: self.admission.controls[1],
                    value: f32::from_bits(token_word(action.handle.token).unwrap()),
                };
                1
            }
            Kind::Control { index, word } => {
                result[0] = Event {
                    offset: 0,
                    index,
                    value: f32::from_bits(word),
                };
                1
            }
        };
        (result, count)
    }
    pub fn render(
        &mut self,
        output: &mut [f32],
        actions: &[TimedAction],
    ) -> Result<Success, Failure> {
        let mut frontier = Frontier::default();
        self.ready()
            .map_err(|fault| self.failure(fault, frontier))?;
        if output.len() > 4096
            || actions.len() > MAX_ACTIONS
            || self
                .cursor
                .sample
                .checked_add(output.len() as u64)
                .is_none()
            || self
                .cursor
                .action
                .checked_add(actions.len() as u64)
                .is_none()
            || self
                .revision
                .checked_add((2 * actions.len() + output.len()) as u64)
                .is_none()
        {
            return Err(self.failure(Fault::Bounds, frontier));
        }
        let mut previous = 0;
        let mut shadow = self.current;
        for action in actions {
            if action.offset >= output.len() || action.offset < previous {
                return Err(self.failure(Fault::Bounds, frontier));
            }
            let lease = shadow.ok_or_else(|| self.failure(Fault::Provenance, frontier))?;
            shadow = Some(
                self.apply_shadow(lease, action.action)
                    .map_err(|fault| self.failure(fault, frontier))?,
            );
            previous = action.offset;
        }
        let mut next = 0;
        let mut retired = None;
        let mut receipt = None;
        for (frame, sample) in output.iter_mut().enumerate() {
            let end = actions[next..]
                .iter()
                .position(|action| action.offset != frame)
                .map_or(actions.len(), |count| next + count);
            let mut local = self.current;
            for action in &actions[next..end] {
                let lease = local.ok_or_else(|| self.failure(Fault::Provenance, frontier))?;
                local = Some(
                    self.apply_shadow(lease, action.action)
                        .map_err(|fault| self.failure(fault, frontier))?,
                );
            }
            if self.dispatch == Dispatch::NativeEvents {
                let mut events = [Event::default(); 2 * MAX_ACTIONS];
                let mut count = 0;
                for action in &actions[next..end] {
                    let (writes, length) = self.writes(action.action);
                    events[count..count + length].copy_from_slice(&writes[..length]);
                    count += length;
                }
                let result = self.target.process_events(sample, &events[..count]);
                self.status(result, frontier)?;
                self.current = local;
                self.cursor.action += (end - next) as u64;
                frontier.actions += (end - next) as u32;
            } else {
                for action in &actions[next..end] {
                    let (writes, length) = self.writes(action.action);
                    for (index, write) in writes[..length].iter().enumerate() {
                        frontier.partial = Some(PartialAction {
                            cursor: self.cursor.action,
                            successful_writes: index as u32,
                            total_writes: length as u32,
                        });
                        let result = self.target.set(write.index, write.value.to_bits());
                        self.status(result, frontier)?;
                        frontier.setters += 1;
                        frontier.partial.as_mut().unwrap().successful_writes += 1;
                        self.revision += 1;
                        self.last = None;
                    }
                    self.current = Some(
                        self.apply_shadow(self.current.unwrap(), action.action)
                            .unwrap(),
                    );
                    self.cursor.action += 1;
                    frontier.actions += 1;
                    frontier.partial = None;
                }
                let result = self.target.process(sample);
                self.status(result, frontier)?;
            }
            next = end;
            self.cursor.sample += 1;
            frontier.samples += 1;
            frontier.audio += 1;
            self.revision += 1;
            self.last = None;
            if !sample.is_finite() {
                return Err(self.failure(Fault::Nonfinite, frontier));
            }
            let report = self
                .target
                .read()
                .map_err(|fault| self.failure(fault, frontier))?;
            if !matches!(report.flags, 1 | 3) || report.reserved != 0 {
                return Err(self.failure(Fault::Protocol, frontier));
            }
            let current = self.current;
            let fresh = Receipt {
                handle: current.map(|lease| lease.handle),
                cursor: self.cursor,
                revision: self.revision,
                record: report,
            };
            self.last = Some(fresh);
            receipt = Some(fresh);
            if let Some(lease) = current {
                let expected = token_word(lease.handle.token).unwrap();
                if lease.started
                    && !lease.held
                    && report.flags == 3
                    && report.on_token_bits == expected
                    && report.off_token_bits == expected
                {
                    retired = Some(lease.handle);
                    self.current = None;
                }
            }
        }
        Ok(Success {
            cursor: self.cursor,
            frontier,
            retired,
            receipt,
        })
    }
    pub fn step(&mut self, output: &mut f32, actions: &[Action]) -> Result<Success, Failure> {
        if actions.len() > MAX_ACTIONS {
            return Err(self.failure(Fault::Bounds, Frontier::default()));
        }
        let mut timed = [TimedAction {
            offset: 0,
            action: Action {
                handle: Handle {
                    provenance: Provenance {
                        session: 0,
                        incarnation: 0,
                        module: [0; 32],
                        epoch: 0,
                        lease: 0,
                    },
                    token: 0,
                },
                kind: Kind::Off,
            },
        }; MAX_ACTIONS];
        for (index, action) in actions.iter().enumerate() {
            timed[index].action = *action;
        }
        self.render(std::slice::from_mut(output), &timed[..actions.len()])
    }
    #[cfg(test)]
    pub fn target_mut(&mut self) -> &mut T {
        &mut self.target
    }
}
