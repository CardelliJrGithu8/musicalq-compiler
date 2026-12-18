use crate::table_resource::{admitted, sha256, Sha256};
use std::sync::Arc;

mod recipe;
pub use recipe::SampleLeaseRecipeError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleBankError {
    SampleRate,
    Shape,
    Extent,
    Word { index: usize },
    Channel { lane: usize, channel: u32 },
}

struct Bank {
    sample_rate: f64,
    frames: u32,
    channels: u32,
    words: Box<[u32]>,
    digest: String,
}

#[derive(Clone)]
pub struct PreparedSampleBank(Arc<Bank>);

impl PreparedSampleBank {
    pub fn prepare(sample_rate: f64, frames: u32, channels: u32, words: Vec<u32>) -> Result<Self, SampleBankError> {
        if !sample_rate.is_normal() || sample_rate <= 0.0 {
            return Err(SampleBankError::SampleRate);
        }
        if frames == 0 || frames > i32::MAX as u32 || channels == 0 {
            return Err(SampleBankError::Shape);
        }
        let count = (frames as usize).checked_mul(channels as usize).ok_or(SampleBankError::Extent)?;
        let domain = b"musicalq-prepared-sample-bank-v1\0";
        count.checked_mul(4).and_then(|bytes| bytes.checked_add(domain.len() + 16))
            .filter(|&bytes| bytes <= isize::MAX as usize).ok_or(SampleBankError::Extent)?;
        if words.len() != count {
            return Err(SampleBankError::Extent);
        }
        if let Some(index) = words.iter().position(|&word| !admitted(word)) {
            return Err(SampleBankError::Word { index });
        }
        let mut hash = Sha256::new();
        hash.update(domain);
        hash.update(&sample_rate.to_bits().to_le_bytes());
        hash.update(&frames.to_le_bytes());
        hash.update(&channels.to_le_bytes());
        let mut encoded = [0; 4096];
        for chunk in words.chunks(encoded.len() / 4) {
            for (target, word) in encoded.chunks_exact_mut(4).zip(chunk) {
                target.copy_from_slice(&word.to_le_bytes());
            }
            hash.update(&encoded[..chunk.len() * 4]);
        }
        let digest = hash.finish();
        Ok(Self(Arc::new(Bank { sample_rate, frames, channels, words: words.into_boxed_slice(), digest })))
    }

    pub fn sample_rate(&self) -> f64 { self.0.sample_rate }
    pub fn frames(&self) -> u32 { self.0.frames }
    pub fn channels(&self) -> u32 { self.0.channels }
    pub fn digest(&self) -> &str { &self.0.digest }

    pub fn channel(&self, channel: u32) -> Option<&[u32]> {
        if channel >= self.channels() { return None; }
        let frames = self.frames() as usize;
        let start = channel as usize * frames;
        Some(&self.0.words[start..start + frames])
    }

    pub fn bind(&self, channels: &[u32]) -> Result<PreparedSampleLease, SampleBankError> {
        for (lane, &channel) in channels.iter().enumerate() {
            if channel >= self.channels() {
                return Err(SampleBankError::Channel { lane, channel });
            }
        }
        let lane_count = u32::try_from(channels.len()).map_err(|_| SampleBankError::Extent)?;
        let domain = b"musicalq-prepared-sample-lease-v1\0";
        let capacity = channels.len().checked_mul(4).and_then(|bytes| bytes.checked_add(domain.len() + 68))
            .filter(|&bytes| bytes <= isize::MAX as usize).ok_or(SampleBankError::Extent)?;
        let mut encoded = Vec::with_capacity(capacity);
        encoded.extend_from_slice(domain);
        encoded.extend_from_slice(self.digest().as_bytes());
        encoded.extend_from_slice(&lane_count.to_le_bytes());
        for channel in channels {
            encoded.extend_from_slice(&channel.to_le_bytes());
        }
        Ok(PreparedSampleLease { bank: self.clone(), channels: channels.into(), digest: sha256(&encoded) })
    }
}

pub struct PreparedSampleLease {
    bank: PreparedSampleBank,
    channels: Box<[u32]>,
    digest: String,
}

impl PreparedSampleLease {
    pub fn bank(&self) -> &PreparedSampleBank { &self.bank }
    pub fn lanes(&self) -> &[u32] { &self.channels }
    pub fn digest(&self) -> &str { &self.digest }

    pub fn channel(&self, lane: usize) -> Option<&[u32]> {
        self.channels.get(lane).and_then(|&channel| self.bank.channel(channel))
    }
}

#[cfg(test)]
mod tests {
    use super::{PreparedSampleBank, SampleBankError};
    use crate::table_resource::{read, read_wrap};

    #[test]
    fn j011_preserves_exact_prepared_words_and_provenance() {
        let bank = PreparedSampleBank::prepare(48000.0, 2, 1, vec![0x80000000, 0x3f800000]).unwrap();
        assert_eq!(bank.digest(), "e7fa0c6ecd61b69faf7edf4e88f2ca8a857a48e7a8da231eb36ca7b715da6a6c");
        assert_eq!((bank.sample_rate(), bank.frames(), bank.channels()), (48000.0, 2, 1));
        assert_eq!(read(bank.channel(0).unwrap(), i32::MIN), 0x80000000);
        assert_eq!(read_wrap(bank.channel(0).unwrap(), -1), 0x3f800000);
        assert_eq!(bank.channel(1), None);
        let different_rate = PreparedSampleBank::prepare(48000.5, 2, 1, vec![0x80000000, 0x3f800000]).unwrap();
        assert_ne!(bank.digest(), different_rate.digest());
    }

    #[test]
    fn j011_ordered_lanes_keep_shared_backing_alive_and_bind_identity() {
        let data = vec![0x80000000, 0x3f800000, 0x40000000, 0x40400000];
        let bank = PreparedSampleBank::prepare(44100.0, 2, 2, data.clone()).unwrap();
        let equal = PreparedSampleBank::prepare(44100.0, 2, 2, data).unwrap();
        let lease = bank.bind(&[1, 0, 1]).unwrap();
        let equivalent = equal.bind(&[1, 0, 1]).unwrap();
        assert_eq!(lease.digest(), equivalent.digest());
        assert_ne!(lease.channel(0).unwrap().as_ptr(), equivalent.channel(0).unwrap().as_ptr());
        assert_eq!(lease.channel(2).unwrap().as_ptr(), lease.channel(0).unwrap().as_ptr());
        assert_ne!(lease.digest(), bank.bind(&[0, 1, 1]).unwrap().digest());
        drop(bank);
        assert_eq!(lease.lanes(), &[1, 0, 1]);
        assert_eq!(lease.channel(0), Some(&[0x40000000, 0x40400000][..]));
        assert_eq!(lease.channel(1), Some(&[0x80000000, 0x3f800000][..]));
        assert_eq!(lease.channel(3), None);
    }

    #[test]
    fn j011_refuses_malformed_banks_and_unknown_channel_bindings() {
        let prepare = PreparedSampleBank::prepare;
        assert_eq!(prepare(f64::NAN, 1, 1, vec![0]).err(), Some(SampleBankError::SampleRate));
        assert_eq!(prepare(48000.0, 0, 1, vec![]).err(), Some(SampleBankError::Shape));
        assert_eq!(prepare(48000.0, i32::MAX as u32, u32::MAX, vec![0]).err(), Some(SampleBankError::Extent));
        assert_eq!(prepare(48000.0, 2, 2, vec![0]).err(), Some(SampleBankError::Extent));
        for word in [0x80000001, 0x7fc00000, 0x7f800000] {
            assert_eq!(prepare(48000.0, 2, 1, vec![0, word]).err(), Some(SampleBankError::Word { index: 1 }));
        }
        let bank = prepare(48000.0, 1, 1, vec![0]).unwrap();
        assert_eq!(bank.bind(&[0, 1]).err(), Some(SampleBankError::Channel { lane: 1, channel: 1 }));
    }
}
