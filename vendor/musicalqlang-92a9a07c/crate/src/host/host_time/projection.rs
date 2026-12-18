use super::HostTimeRow;

pub const TEMPO_VALID: u32 = 1 << 0;
pub const PLAYING_VALID: u32 = 1 << 1;
pub const PLAYING: u32 = 1 << 2;
pub const BEAT_VALID: u32 = 1 << 3;

const MAX_EXACT_DELTA: i64 = 1 << 53;
const BEAT_MIN: f64 = -2147483648.0;
const BEAT_END: f64 = 2147483648.0;
const PHASE_MAX: f32 = f32::from_bits(0x3f7fffff);
const MIN_NORMAL_BITS: u32 = 0x0080_0000;

struct NearestEven(u32);

impl NearestEven {
    fn enter() -> Self {
        let mut saved = 0u32;
        let selected = 0x1f80u32;
        unsafe {
            std::arch::asm!(
                "stmxcsr [{saved}]",
                "ldmxcsr [{selected}]",
                saved = in(reg) &mut saved,
                selected = in(reg) &selected,
                options(nostack, preserves_flags)
            );
        }
        Self(saved)
    }
}

impl Drop for NearestEven {
    fn drop(&mut self) {
        unsafe {
            std::arch::asm!("ldmxcsr [{saved}]", saved = in(reg) &self.0, options(nostack, preserves_flags));
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HostTimeSegment {
    pub anchor_frame: i64,
    pub anchor_beat: Option<f64>,
    pub bpm: Option<f64>,
    pub playing: Option<bool>,
    pub generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostTimeProjectionError {
    InvalidRate,
    FrameCapacity,
    InvalidRange,
}

fn beat_words(position: f64) -> Option<(i32, u32)> {
    if !(BEAT_MIN..BEAT_END).contains(&position) {
        return None;
    }
    let whole = position.floor();
    let fraction = ((position - whole) as f32).min(PHASE_MAX);
    let bits = fraction.to_bits();
    Some((whole as i32, if (bits & 0x7fff_ffff) < MIN_NORMAL_BITS { 0 } else { bits }))
}

pub(super) fn project(
    segment: HostTimeSegment,
    sample_rate: f32,
    first_frame: i64,
    words: &mut [HostTimeRow],
) -> Result<(), HostTimeProjectionError> {
    if words.is_empty() {
        return Ok(());
    }
    let _mode = NearestEven::enter();
    project_in_nearest_even(segment, sample_rate, first_frame, words)
}

#[inline(never)]
fn project_in_nearest_even(
    segment: HostTimeSegment,
    sample_rate: f32,
    first_frame: i64,
    words: &mut [HostTimeRow],
) -> Result<(), HostTimeProjectionError> {
    if !sample_rate.is_finite() || sample_rate <= 0.0 {
        return Err(HostTimeProjectionError::InvalidRate);
    }
    let offset = first_frame
        .checked_sub(segment.anchor_frame)
        .filter(|offset| *offset >= 0)
        .ok_or(HostTimeProjectionError::InvalidRange)?;
    let last_index = i64::try_from(words.len() - 1).map_err(|_| HostTimeProjectionError::InvalidRange)?;
    first_frame
        .checked_add(last_index)
        .ok_or(HostTimeProjectionError::InvalidRange)?;
    offset
        .checked_add(last_index)
        .filter(|last| *last <= MAX_EXACT_DELTA)
        .ok_or(HostTimeProjectionError::InvalidRange)?;

    let mut base = HostTimeRow {
        generation: segment.generation,
        ..HostTimeRow::default()
    };
    if let Some(playing) = segment.playing {
        base.flags |= PLAYING_VALID;
        if playing {
            base.flags |= PLAYING;
        }
    }
    let effective_bpm = segment.bpm.filter(|bpm| *bpm > 0.0 && (*bpm as f32).is_normal());
    if let Some(bpm) = effective_bpm {
        base.flags |= TEMPO_VALID;
        base.tempo_bits = (bpm as f32).to_bits();
    }
    let step = match segment.playing {
        Some(false) => Some(0.0),
        Some(true) => effective_bpm.map(|bpm| bpm / (60.0 * f64::from(sample_rate))),
        None => None,
    };

    for (index, word) in words.iter_mut().enumerate() {
        let delta = offset + index as i64;
        let position = segment.anchor_beat.and_then(|anchor| match (delta, step) {
            (0, _) => Some(anchor),
            (_, Some(step)) => Some(anchor + delta as f64 * step),
            _ => None,
        });
        *word = base;
        if let Some((beat, phase_bits)) = position.and_then(beat_words) {
            word.flags |= BEAT_VALID;
            word.beat = beat;
            word.phase_bits = phase_bits;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;
