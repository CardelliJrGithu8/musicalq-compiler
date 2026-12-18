#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleScratchError {
    Capacity,
    Allocation,
}

pub struct PreparedSampleScratch {
    words: Box<[u32]>,
}

impl PreparedSampleScratch {
    pub fn prepare(frames: u32) -> Result<Self, SampleScratchError> {
        if !(1..=i32::MAX as u32).contains(&frames) {
            return Err(SampleScratchError::Capacity);
        }
        let mut words = Vec::new();
        words.try_reserve_exact(frames as usize).map_err(|_| SampleScratchError::Allocation)?;
        words.resize(frames as usize, 0);
        Ok(Self { words: words.into_boxed_slice() })
    }

    pub fn reset(&mut self) { self.words.fill(0); }

    pub fn words(&self) -> &[u32] { &self.words }

    pub fn tick(&mut self, active: bool) -> Option<SampleScratchTick<'_>> {
        active.then_some(SampleScratchTick { words: &mut self.words })
    }
}

pub struct SampleScratchTick<'a> {
    words: &'a mut [u32],
}

impl SampleScratchTick<'_> {
    pub fn read(&self, index: i32) -> u32 {
        crate::table_resource::read(self.words, index)
    }

    pub fn commit(self, store: Option<(i32, u32)>) {
        if let Some((index, word)) = store {
            let index = index.clamp(0, self.words.len() as i32 - 1) as usize;
            self.words[index] = word;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PreparedSampleScratch, SampleScratchError};

    #[test]
    fn j011_scratch_reads_pre_tick_values_and_commits_one_word() {
        let mut scratch = PreparedSampleScratch::prepare(2).unwrap();
        let first = scratch.tick(true).unwrap();
        assert_eq!([first.read(i32::MIN), first.read(i32::MAX)], [0, 0]);
        first.commit(Some((i32::MIN, 0x80000001)));
        let second = scratch.tick(true).unwrap();
        assert_eq!([second.read(i32::MIN), second.read(i32::MAX)], [0x80000001, 0]);
        second.commit(Some((i32::MAX, 0x7fc01001)));
        let third = scratch.tick(true).unwrap();
        assert_eq!([third.read(0), third.read(1)], [0x80000001, 0x7fc01001]);
        third.commit(None);
        assert_eq!(scratch.words(), &[0x80000001, 0x7fc01001]);
    }

    #[test]
    fn j011_scratch_rest_and_uncommitted_ticks_hold_instance_words() {
        let mut scratch = PreparedSampleScratch::prepare(1).unwrap();
        let other = PreparedSampleScratch::prepare(1).unwrap();
        scratch.tick(true).unwrap().commit(Some((i32::MAX, 0x80000000)));
        assert!(scratch.tick(false).is_none());
        assert_eq!(scratch.tick(true).unwrap().read(-1), 0x80000000);
        assert_eq!(scratch.words(), &[0x80000000]);
        assert_eq!(other.words(), &[0]);
        scratch.reset();
        assert_eq!(scratch.words(), &[0]);
    }

    #[test]
    fn j011_scratch_refuses_unrepresentable_lengths() {
        for count in [0, i32::MAX as u32 + 1, u32::MAX] {
            assert_eq!(PreparedSampleScratch::prepare(count).err(), Some(SampleScratchError::Capacity));
        }
    }
}
