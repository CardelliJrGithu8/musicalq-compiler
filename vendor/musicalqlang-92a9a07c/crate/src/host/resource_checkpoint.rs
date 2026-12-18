use super::Instance;
use crate::backend::{MAGIC, MAX_FRAMES};
use crate::ir::{Program, Type};
use crate::rate_profile::NativeRateProfile;
use crate::table_resource::sha256;

pub(super) const VERSION: &str = "musicalq-native-resource-checkpoint 1";

pub(super) struct ResourceLayout {
    prefix: String,
    state_words: usize,
    state_tag: u32,
    exact_header: bool,
    bool_words: Vec<usize>,
    delay_words: Vec<(usize, u32)>,
}

impl ResourceLayout {
    pub(super) fn new(program: &Program, family: &str, ir: &str, image: &[u8], state_tag: u32) -> Self {
        let state_words = program.state_bytes() / 4;
        let prefix = format!("{VERSION}\nfamily {family}\nlibrary-sha256 {}\nlowering-sha256 {}\nstate-words {state_words}\n",
            sha256(image), sha256(ir.as_bytes()));
        let bool_words = program.states.iter().enumerate().filter(|(_, slot)| slot.initial.ty() == Type::Bool)
            .map(|(index, _)| program.header_words() + index).collect();
        let delay_words = program.delays.iter().enumerate().map(|(index, slot)| (program.write_index_word(index), slot.capacity)).collect();
        Self { prefix, state_words, state_tag, exact_header: program.header_words() == 5, bool_words, delay_words }
    }

    fn header(&self, lease: Option<&str>) -> String {
        format!("{}lease-sha256 {}\npayload\n", self.prefix, lease.unwrap_or("none"))
    }

    fn validate_words(&self, words: &[u32]) -> Result<(), String> {
        if words.len() != self.state_words || words[0] != MAGIC || words[3] != self.state_tag
            || (self.exact_header && words[4] as usize != 4 * words.len())
        {
            return Err("resource checkpoint native size or header differs".into());
        }
        if !(1..=MAX_FRAMES).contains(&words[1]) || !NativeRateProfile::NativeV1.contains_f32_bits(words[2]) {
            return Err("resource checkpoint frame capacity or sample rate is invalid".into());
        }
        if self.bool_words.iter().any(|&index| words[index] > 1)
            || self.delay_words.iter().any(|&(index, capacity)| words[index] >= capacity)
        {
            return Err("resource checkpoint bool or delay state is invalid".into());
        }
        Ok(())
    }

    pub(super) fn encode(&self, words: &[u32], lease: Option<&str>) -> Result<Vec<u8>, String> {
        self.validate_words(words)?;
        let mut bytes = self.header(lease).into_bytes();
        bytes.reserve(4 * words.len() + 64);
        for word in words { bytes.extend_from_slice(&word.to_le_bytes()); }
        let checksum = sha256(&bytes);
        bytes.extend_from_slice(checksum.as_bytes());
        Ok(bytes)
    }

    pub(super) fn decode(&self, bytes: &[u8], lease: Option<&str>) -> Result<Vec<u32>, String> {
        let header = self.header(lease);
        let payload_end = header.len() + 4 * self.state_words;
        if bytes.len() != payload_end + 64 || !bytes.starts_with(header.as_bytes()) {
            return Err("resource checkpoint image, lowering, layout or lease differs".into());
        }
        let (checked, digest) = bytes.split_at(payload_end);
        if digest != sha256(checked).as_bytes() {
            return Err("resource checkpoint content digest differs".into());
        }
        let words = checked[header.len()..].chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect::<Vec<_>>();
        self.validate_words(&words)?;
        Ok(words)
    }
}

pub(super) unsafe fn restore_validated(instance: &mut Instance<'_>, words: &[u32]) -> Result<(), String> {
    let checkpoint = unsafe { instance.import_checkpoint_words(words) }.map_err(|error| error.to_string())?;
    instance.restore_checkpoint(&checkpoint).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::ScratchSlot;

    #[test]
    fn j011_checkpoint_decode_checks_typed_words_after_the_content_digest() {
        let text = "processor P { state flag: bool = false; delay z: sample[3]; output y: sample; process { y = tap(z,1); z <- 0.0; flag <- !flag; } }";
        let mut p = crate::compile(text, None).unwrap();
        p.scratch.push(ScratchSlot { name: "P.mem".into(), owner: "P".into(), capacity: 2, span: Default::default() });
        p.verify().unwrap();
        let layout = ResourceLayout::new(&p, "scratch", "proof", b"native code fixture", 1234);
        let mut words = vec![0; p.state_bytes() / 4];
        words[..5].copy_from_slice(&[MAGIC, 9, 48000.0f32.to_bits(), 1234, p.state_bytes() as u32]);
        words[p.header_words()] = 1;
        words[p.scratch_word(0)..].copy_from_slice(&[0x80000001, 0x7fa09876]);
        let stored = layout.encode(&words, None).unwrap();
        assert_eq!(layout.decode(&stored, None).unwrap(), words);
        let mut corruption = stored.clone();
        let start = layout.header(None).len();
        corruption[start] ^= 1;
        assert_eq!(layout.decode(&corruption, None).unwrap_err(), "resource checkpoint content digest differs");
        for (index, value) in [(0, 0), (1, 0), (1, MAX_FRAMES + 1), (2, 0x7f800000), (3, 5678), (4, 60),
                                (p.header_words(), 2), (p.write_index_word(0), 3)] {
            let mut invalid = stored.clone();
            invalid[start + index*4..start + index*4 + 4].copy_from_slice(&value.to_le_bytes());
            let end = invalid.len() - 64;
            let new_digest = sha256(&invalid[..end]);
            invalid[end..].copy_from_slice(new_digest.as_bytes());
            assert!(layout.decode(&invalid, None).is_err(), "accepted word {index}={value}");
        }
        let wrong_image = ResourceLayout::new(&p, "scratch", "proof", b"other code fixture", 1234);
        assert!(wrong_image.decode(&stored, None).is_err());
        assert!(layout.decode(&stored[..stored.len()-1], None).is_err());
    }
}
