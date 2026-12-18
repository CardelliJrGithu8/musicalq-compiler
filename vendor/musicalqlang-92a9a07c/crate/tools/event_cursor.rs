use musicalqlang::host::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackError {
    BlockTooLarge,
    FrameOverflow,
    Native(i32),
}

#[derive(Clone)]
pub struct EventCursor {
    records: Vec<(u32, u32, u32)>,
    scratch: Vec<Event>,
    max_frames: u32,
    position: u64,
    next: usize,
}

impl EventCursor {
    pub fn new(
        events: &[(usize, u32, f32)],
        parameter_count: u32,
        max_frames: u32,
        capacity: usize,
    ) -> Result<Self, String> {
        if !(1..=4096).contains(&max_frames) || !(1..=4096).contains(&capacity) {
            return Err("callback frames and event capacity must be 1..4096".into());
        }
        if parameter_count > 1024 || events.len() > 16384 {
            return Err("prepared automation exceeds 1024 parameters or 16384 records".into());
        }
        let mut previous = 0usize;
        for &(frame, index, _) in events {
            if frame > u32::MAX as usize || frame < previous || index >= parameter_count {
                return Err("events require nondecreasing u32 frames and valid indices".into());
            }
            previous = frame;
        }
        let mut first = 0;
        let mut density = 0;
        for end in 0..events.len() {
            while events[end].0 - events[first].0 >= max_frames as usize {
                first += 1;
            }
            density = density.max(end - first + 1);
        }
        if density > capacity {
            return Err(format!("{density} events in a possible {max_frames}-frame callback exceed capacity {capacity}"));
        }
        Ok(Self {
            records: events
                .iter()
                .map(|&(f, i, v)| (f as u32, i, v.to_bits()))
                .collect(),
            scratch: vec![Event::default(); density],
            max_frames,
            position: 0,
            next: 0,
        })
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    pub fn remaining(&self) -> usize {
        self.records.len() - self.next
    }

    pub fn event_slots(&self) -> usize {
        self.scratch.len()
    }

    pub fn restart(&mut self) {
        self.position = 0;
        self.next = 0;
    }

    pub(crate) fn position_at(&mut self, frame: u32) {
        self.position = u64::from(frame);
        self.next = self.records.partition_point(|r| r.0 < frame);
    }

    pub fn process(
        &mut self,
        frames: u32,
        callback: impl FnOnce(&[Event]) -> i32,
    ) -> Result<(), PlaybackError> {
        if frames > self.max_frames {
            return Err(PlaybackError::BlockTooLarge);
        }
        let end = self
            .position
            .checked_add(u64::from(frames))
            .ok_or(PlaybackError::FrameOverflow)?;
        let mut next = self.next;
        while next < self.records.len() && u64::from(self.records[next].0) < end {
            let (frame, index, bits) = self.records[next];
            self.scratch[next - self.next] = Event {
                offset: (u64::from(frame) - self.position) as u32,
                index,
                value: f32::from_bits(bits),
            };
            next += 1;
        }
        let status = callback(&self.scratch[..next - self.next]);
        if status != 0 {
            return Err(PlaybackError::Native(status));
        }
        self.position = end;
        self.next = next;
        Ok(())
    }
}
