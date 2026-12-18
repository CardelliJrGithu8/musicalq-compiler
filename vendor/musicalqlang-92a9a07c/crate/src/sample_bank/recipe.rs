use super::{PreparedSampleBank, PreparedSampleLease, SampleBankError};
use std::fmt::Write;

const VERSION: &str = "musicalq-sample-lease 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleLeaseRecipeError {
    Format,
    Shape,
    Extent,
    BankMismatch,
    LeaseMismatch,
    Binding(SampleBankError),
}

impl PreparedSampleLease {
    pub fn recipe_bytes(&self) -> Result<Vec<u8>, SampleLeaseRecipeError> {
        if self.lanes().is_empty() {
            return Err(SampleLeaseRecipeError::Shape);
        }
        let mut text = format!("{VERSION}\nbank-sha256 {}\nlanes {}\n", self.bank().digest(), self.lanes().len());
        for channel in self.lanes() {
            writeln!(text, "channel {channel}").unwrap();
        }
        writeln!(text, "lease-sha256 {}", self.digest()).unwrap();
        Ok(text.into_bytes())
    }
}

impl PreparedSampleBank {
    pub fn bind_recorded_recipe(&self, recipe: &[u8]) -> Result<PreparedSampleLease, SampleLeaseRecipeError> {
        self.bind_recipe_with_shape(recipe, None)
    }

    pub fn bind_recipe(&self, recipe: &[u8], expected_lanes: u32) -> Result<PreparedSampleLease, SampleLeaseRecipeError> {
        self.bind_recipe_with_shape(recipe, Some(expected_lanes))
    }

    fn bind_recipe_with_shape(&self, recipe: &[u8], expected_lanes: Option<u32>) -> Result<PreparedSampleLease, SampleLeaseRecipeError> {
        use SampleLeaseRecipeError::*;
        let mut lines = recipe_lines(recipe)?;
        let bank_hash = parse_digest(lines.next(), "bank-sha256 ")?;
        let lane_count = parse_word(lines.next(), "lanes ")?;
        if lane_count == 0 || expected_lanes.is_some_and(|expected| lane_count != expected) {
            return Err(Shape);
        }
        if bank_hash != self.digest() {
            return Err(BankMismatch);
        }
        let count = usize::try_from(lane_count).map_err(|_| Extent)?;
        if lines.clone().count().checked_sub(1) != Some(count) {
            return Err(Format);
        }
        let mut channels = Vec::new();
        channels.try_reserve_exact(count).map_err(|_| Extent)?;
        for line in lines.by_ref().take(count) {
            channels.push(parse_word(Some(line), "channel ")?);
        }
        let lease_hash = parse_digest(lines.next(), "lease-sha256 ")?;
        let lease = self.bind(&channels).map_err(Binding)?;
        if lease_hash != lease.digest() {
            return Err(LeaseMismatch);
        }
        Ok(lease)
    }
}

fn recipe_lines(recipe: &[u8]) -> Result<std::str::Split<'_, char>, SampleLeaseRecipeError> {
    use SampleLeaseRecipeError::Format;
    let text = std::str::from_utf8(recipe).map_err(|_| Format)?.strip_suffix('\n').ok_or(Format)?;
    let mut lines = text.split('\n');
    if lines.next() != Some(VERSION) {
        return Err(Format);
    }
    Ok(lines)
}

fn parse_word(line: Option<&str>, key: &str) -> Result<u32, SampleLeaseRecipeError> {
    let value = line.and_then(|line| line.strip_prefix(key)).ok_or(SampleLeaseRecipeError::Format)?;
    if value.is_empty() || (value.len() > 1 && value.starts_with('0')) ||
        !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(SampleLeaseRecipeError::Format);
    }
    value.parse().map_err(|_| SampleLeaseRecipeError::Format)
}

fn parse_digest<'a>(line: Option<&'a str>, key: &str) -> Result<&'a str, SampleLeaseRecipeError> {
    let value = line.and_then(|line| line.strip_prefix(key)).ok_or(SampleLeaseRecipeError::Format)?;
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(SampleLeaseRecipeError::Format);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{PreparedSampleBank, SampleBankError, SampleLeaseRecipeError::*};

    const BANK: &str = "56f2dd5e2bbbabbc591f3e6cbd21588a0759e0eb972904a55d31a7404e266ce2";
    const REPEATED: &str = "a73e1851d61867cdb810539b438e7887b5289eb9f72b435cc56a837b2f00fff8";

    fn bank(sample_rate: f64, first: u32) -> PreparedSampleBank {
        PreparedSampleBank::prepare(sample_rate, 3, 2,
            vec![first, 0x3f800000, 0x40000000, 0x40800000, 0x40a00000, 0x40c00000]).unwrap()
    }

    #[test]
    fn canonical_round_trip_rebinds_independent_exact_words_and_repeated_channels() {
        let source = bank(44100.0, 0x80000000);
        let copy = bank(44100.0, 0x80000000);
        assert_ne!(source.channel(1).unwrap().as_ptr(), copy.channel(1).unwrap().as_ptr());
        let original = source.bind(&[1, 1]).unwrap();
        let record = original.recipe_bytes().unwrap();
        assert_eq!(record, format!("musicalq-sample-lease 1\nbank-sha256 {BANK}\nlanes 2\nchannel 1\nchannel 1\nlease-sha256 {REPEATED}\n").as_bytes());
        let restored = copy.bind_recipe(&record, 2).unwrap();
        assert_eq!(restored.digest(), REPEATED);
        assert_eq!(restored.lanes(), &[1, 1]);
        assert_eq!(restored.channel(0).unwrap().as_ptr(), restored.channel(1).unwrap().as_ptr());
        assert_eq!(restored.recipe_bytes().unwrap(), record);
        assert_eq!(bank(48000.0, 0x80000000).bind_recipe(&record, 2).err(), Some(BankMismatch));
        assert_eq!(bank(44100.0, 0).bind_recipe(&record, 2).err(), Some(BankMismatch));
        assert_eq!(copy.bind_recipe(&record, 1).err(), Some(Shape));
        assert_eq!(copy.bind(&[]).unwrap().recipe_bytes(), Err(Shape));
    }

    #[test]
    fn canonical_parser_refuses_nontyped_and_mismatched_records() {
        let bank = bank(44100.0, 0x80000000);
        let valid = String::from_utf8(bank.bind(&[0, 1]).unwrap().recipe_bytes().unwrap()).unwrap();
        for format in [valid.trim_end().to_owned(), format!("{valid}\n"), format!("{valid}extra\n"),
            format!("\u{feff}{valid}"), valid.replace('\n', "\r\n"), valid.replacen("lease 1", "lease 2", 1),
            valid.replacen("lanes 2", "lanes 02", 1), valid.replacen("lanes 2", "lanes 4294967296", 1),
            valid.replacen("channel 0", "channel +0", 1), valid.replacen("channel 0", "channel 4294967296", 1),
            valid.replacen("channel 0\n", "", 1), valid.replacen(BANK, &BANK.to_uppercase(), 1)] {
            assert_eq!(bank.bind_recipe(format.as_bytes(), 2).err(), Some(Format));
        }
        let enormous = valid.replacen("lanes 2", "lanes 4294967295", 1);
        assert_eq!(bank.bind_recipe(enormous.as_bytes(), u32::MAX).err(), Some(Format));
        let wrong_channel = valid.replacen("channel 1", "channel 2", 1);
        assert_eq!(bank.bind_recipe(wrong_channel.as_bytes(), 2).err(), Some(Binding(SampleBankError::Channel { lane: 1, channel: 2 })));
        let duplicate_channel = valid.replacen("channel 0", "channel 1", 1);
        assert_eq!(bank.bind_recipe(duplicate_channel.as_bytes(), 2).err(), Some(LeaseMismatch));
        let reordered = bank.bind(&[1, 0]).unwrap();
        assert_eq!(bank.bind_recipe(&reordered.recipe_bytes().unwrap(), 2).unwrap().lanes(), &[1, 0]);
    }
}
