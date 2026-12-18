use crate::{
    interpolation_checkpoint_store::{canonical, ceil_duration, Checkpoint, Expected},
    interpolation_session_store::Recipe,
    prepared_interpolation::{with_fp_environment, MAX_DURATION, RAMP},
    preset_store::parameter_ids,
    streamed_interpolation::{validate_setup, ControlWords, Dispatch, NativeWords, BRIDGE},
};
use musicalqlang::{
    backend::{module_identity, MAGIC, MAX_FRAMES},
    compile,
    ir::{Op, Program, Type},
    rate_profile::NativeRateProfile,
    table_resource::sha256,
    Span,
};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ACTIONS: usize = 8192;
pub const MAX_BYTES: usize = 64 + 64 * MAX_ACTIONS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Parameter(u32, u32),
    DropParameter(u32),
    AddParameter(u32),
    State(u32, u32),
    ConvertState(u32, u32, StateConversion),
    DropState(u32),
    DefaultState(u32),
    InitState(u32, u32),
    Delay(u32, u32),
    ResizeDelayRecent(u32, u32),
    ResampleDelay(u32, u32),
    DropDelay(u32),
    ClearDelay(u32),
    Ramp(u32, u32),
    DropRamp(u32),
    SettleRamp(u32),
}
impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Parameter(..) => "parameter",
            Self::DropParameter(..) => "drop-parameter",
            Self::AddParameter(..) => "add-parameter",
            Self::State(..) => "state",
            Self::ConvertState(_, _, StateConversion::I32ToF32) => "state-i32-to-f32",
            Self::ConvertState(_, _, StateConversion::F32ToI32) => "state-f32-to-i32",
            Self::DropState(..) => "drop-state",
            Self::DefaultState(..) => "default-state",
            Self::InitState(..) => "init-state",
            Self::Delay(..) => "delay",
            Self::ResizeDelayRecent(..) => "resize-delay-recent",
            Self::ResampleDelay(..) => "resample-delay-linear",
            Self::DropDelay(..) => "drop-delay",
            Self::ClearDelay(..) => "clear-delay",
            Self::Ramp(..) => "ramp",
            Self::DropRamp(..) => "drop-ramp",
            Self::SettleRamp(..) => "settle-ramp",
        }
    }
    fn line(&self) -> String {
        let key = self.name();
        match *self {
            Self::Parameter(a, b)
            | Self::State(a, b)
            | Self::ConvertState(a, b, _)
            | Self::Delay(a, b)
            | Self::ResizeDelayRecent(a, b)
            | Self::ResampleDelay(a, b)
            | Self::Ramp(a, b) => {
                format!("{key} {a} {b}")
            }
            Self::InitState(a, b) => format!("{key} {a} {b:08x}"),
            Self::DropParameter(a)
            | Self::AddParameter(a)
            | Self::DropState(a)
            | Self::DefaultState(a)
            | Self::DropDelay(a)
            | Self::ClearDelay(a)
            | Self::DropRamp(a)
            | Self::SettleRamp(a) => format!("{key} {a}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateConversion {
    I32ToF32,
    F32ToI32,
}

impl StateConversion {
    fn types(self) -> (Type, Type) {
        match self {
            Self::I32ToF32 => (Type::I32, Type::F32),
            Self::F32ToI32 => (Type::F32, Type::I32),
        }
    }

    fn apply(self, word: u32) -> Option<u32> {
        const SIGN: u32 = 0x8000_0000;
        const FRACTION: u32 = 0x007f_ffff;
        const IMPLICIT_BIT: u32 = 1 << 23;

        if word == 0 {
            return Some(0);
        }
        match self {
            Self::I32ToF32 => {
                let magnitude = (word as i32).unsigned_abs();
                let exponent = 31 - magnitude.leading_zeros();
                let significand = shift_exact(magnitude, 23 - exponent as i32)?;
                Some((word & SIGN) | ((exponent + 127) << 23) | (significand & FRACTION))
            }
            Self::F32ToI32 => {
                let exponent = ((word >> 23) & 0xff) as i32 - 127;
                if !(0..=31).contains(&exponent) {
                    return None;
                }
                let significand = IMPLICIT_BIT | (word & FRACTION);
                let magnitude = shift_exact(significand, exponent - 23)?;
                if word & SIGN != 0 {
                    (magnitude <= SIGN).then(|| 0u32.wrapping_sub(magnitude))
                } else {
                    (magnitude < SIGN).then_some(magnitude)
                }
            }
        }
    }
}

fn shift_exact(word: u32, shift: i32) -> Option<u32> {
    if shift >= 0 {
        Some(word << shift)
    } else {
        let right = shift.unsigned_abs();
        (word.trailing_zeros() >= right).then(|| word >> right)
    }
}

#[cfg(test)]
#[allow(deprecated)]
mod exact_state_words {
    use super::StateConversion;
    use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};

    #[test]
    fn typed_state_numeric_boundaries_are_independent_of_caller_mode() {
        struct Restore(u32);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe { _mm_setcsr(self.0) }
            }
        }
        let _restore = Restore(unsafe { _mm_getcsr() });
        unsafe { _mm_setcsr(0x1f80) };
        let mut int_words = vec![0, i32::MIN, i32::MAX, i32::MIN + 1, 16_777_218, -16_777_218];
        for shift in 0..31 {
            let power = 1_i32 << shift;
            for offset in -2..=2 {
                int_words.extend([power + offset, -power + offset]);
            }
        }
        let int_cases: Vec<_> = int_words
            .into_iter()
            .map(|value| {
                let encoded = value as f32;
                let expected = (f64::from(encoded) == f64::from(value)).then(|| encoded.to_bits());
                (value as u32, expected)
            })
            .collect();
        let mut float_cases = Vec::new();
        for exponent in 0..=255 {
            for significand in [
                0, 1, 2, 0x2a_0000, 0x3f_ffff, 0x40_0000, 0x7f_fffe, 0x7f_ffff,
            ] {
                for sign in [0, 0x8000_0000] {
                    let word = sign | (exponent << 23) | significand;
                    let decoded = f64::from(f32::from_bits(word));
                    let integer = i32::try_from(decoded as i64).ok();
                    let expected =
                        integer.filter(|value| word != 0x8000_0000 && f64::from(*value) == decoded);
                    float_cases.push((word, expected.map(|value| value as u32)));
                }
            }
        }
        for mode in [0x1f80, 0x1f81, 0x3fc0, 0x5f80, 0x7f80, 0xffc0] {
            unsafe { _mm_setcsr(mode) };
            for &(word, expected) in &int_cases {
                assert_eq!(
                    StateConversion::I32ToF32.apply(word),
                    expected,
                    "{word:08x}"
                );
            }
            for &(word, expected) in &float_cases {
                assert_eq!(
                    StateConversion::F32ToI32.apply(word),
                    expected,
                    "{word:08x}"
                );
            }
            assert_eq!(unsafe { _mm_getcsr() }, mode);
        }
        println!(
            "HI009_TYPED_STATE_WORDS integer_cases={} binary32_cases={} caller_modes=6",
            int_cases.len(),
            float_cases.len()
        );
    }
}

#[derive(Clone)]
pub struct Plan {
    dispatch: Dispatch,
    block_change: Option<(u32, u32)>,
    rate_change: Option<RateChange>,
    actions: Vec<Action>,
}

fn number(text: &str, maximum: u32) -> Result<u32, String> {
    if text.is_empty()
        || !text.bytes().all(|b| b.is_ascii_digit())
        || (text.len() > 1 && text.starts_with('0'))
    {
        return Err("migration decimal is not canonical".into());
    }
    text.parse::<u32>()
        .ok()
        .filter(|v| *v <= maximum)
        .ok_or_else(|| "migration decimal exceeds field domain".into())
}
fn hex(text: &str) -> Result<u32, String> {
    if text.len() != 8
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("migration state initializer needs eight lowercase hex digits".into());
    }
    u32::from_str_radix(text, 16).map_err(|e| e.to_string())
}

fn pair(
    line: &str,
    field: &str,
    range: std::ops::RangeInclusive<u32>,
    errors: (&str, &str),
) -> Result<(u32, u32), String> {
    let mut fields = line.split(' ');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some(name), Some(old), Some(new), None) if name == field => {
            let old = number(old, *range.end())?;
            let new = number(new, *range.end())?;
            if !range.contains(&old) || !range.contains(&new) || old == new {
                return Err(errors.1.into());
            }
            Ok((old, new))
        }
        _ => Err(errors.0.into()),
    }
}

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES
            || !bytes.is_ascii()
            || bytes.contains(&b'\r')
            || !bytes.ends_with(b"\n")
        {
            return Err("migration plan requires bounded ASCII LF with final LF".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let mut lines = text[..text.len() - 1].split('\n').peekable();
        let version = match lines.next() {
            Some("musicalq-interpolation-migration 1") => 1,
            Some("musicalq-interpolation-migration 2") => 2,
            Some("musicalq-interpolation-migration 3") => 3,
            Some("musicalq-interpolation-migration 4") => 4,
            Some("musicalq-interpolation-migration 5") => 5,
            _ => return Err("unsupported interpolation migration format".into()),
        };
        let dispatch = match lines.next() {
            Some("dispatch native") => Dispatch::Native,
            Some("dispatch split") => Dispatch::Split,
            _ => return Err("migration requires explicit native/split dispatch".into()),
        };
        let rate_change = if version == 3
            || (version == 4
                && lines
                    .peek()
                    .is_some_and(|line| line.starts_with("sample-rate ")))
        {
            let profile = NativeRateProfile::NativeV1;
            let (old, new) = pair(
                lines.next().unwrap_or_default(),
                "sample-rate",
                profile.minimum_hz()..=profile.maximum_hz(),
                (
                    if version == 3 {
                        "migration version 3 requires sample-rate OLD NEW"
                    } else {
                        "migration requires sample-rate OLD NEW"
                    },
                    "migration sample rates must be distinct native-v1 rates",
                ),
            )?;
            Some(RateChange { old, new })
        } else {
            None
        };
        let block_change = if version == 2
            || (version >= 3
                && lines
                    .peek()
                    .is_some_and(|line| line.starts_with("native-block ")))
        {
            Some(pair(
                lines.next().unwrap_or_default(),
                "native-block",
                1..=MAX_FRAMES,
                (
                    if version == 2 {
                        "migration version 2 requires native-block OLD NEW"
                    } else {
                        "migration requires native-block OLD NEW"
                    },
                    "migration native blocks must be different positive capacities",
                ),
            )?)
        } else {
            None
        };
        let first_action =
            3 + usize::from(rate_change.is_some()) + usize::from(block_change.is_some());
        let mut actions = Vec::new();
        for (line_number, line) in (first_action..).zip(lines) {
            if actions.len() == MAX_ACTIONS || line.is_empty() || line.len() > 64 {
                return Err(format!(
                    "migration line {line_number} exceeds format domain"
                ));
            }
            let p: Vec<_> = line.split(' ').collect();
            let id = |s: &str| number(s, i32::MAX as u32);
            let index = |s: &str| number(s, 1023);
            let action = match p.as_slice() {
                ["parameter", a, b] => Action::Parameter(id(a)?, id(b)?),
                ["drop-parameter", a] => Action::DropParameter(id(a)?),
                ["add-parameter", a] => Action::AddParameter(id(a)?),
                ["state", a, b] => Action::State(index(a)?, index(b)?),
                ["state-i32-to-f32", a, b] if version >= 4 => {
                    Action::ConvertState(index(a)?, index(b)?, StateConversion::I32ToF32)
                }
                ["state-f32-to-i32", a, b] if version >= 4 => {
                    Action::ConvertState(index(a)?, index(b)?, StateConversion::F32ToI32)
                }
                ["drop-state", a] => Action::DropState(index(a)?),
                ["default-state", a] => Action::DefaultState(index(a)?),
                ["init-state", a, b] => Action::InitState(index(a)?, hex(b)?),
                ["delay", a, b] => Action::Delay(index(a)?, index(b)?),
                ["resize-delay-recent", a, b] if version == 5 => {
                    Action::ResizeDelayRecent(index(a)?, index(b)?)
                }
                ["resample-delay-linear", a, b] if rate_change.is_some() => {
                    Action::ResampleDelay(index(a)?, index(b)?)
                }
                ["drop-delay", a] => Action::DropDelay(index(a)?),
                ["clear-delay", a] => Action::ClearDelay(index(a)?),
                ["ramp", a, b] => Action::Ramp(id(a)?, id(b)?),
                ["drop-ramp", a] => Action::DropRamp(id(a)?),
                ["settle-ramp", a] => Action::SettleRamp(id(a)?),
                _ => {
                    return Err(format!(
                        "migration line {line_number} has unknown operation or fields"
                    ))
                }
            };
            actions.push(action);
        }
        if version == 4 && !has_state_conversion(&actions) {
            return Err("migration version 4 requires a typed state conversion".into());
        }
        if version == 5 && !has_delay_resize(&actions) {
            return Err("migration version 5 requires a delay resize".into());
        }
        Ok(Self {
            dispatch,
            block_change,
            rate_change,
            actions,
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut lines: Vec<_> = self.actions.iter().map(Action::line).collect();
        lines.sort();
        let version = self.version();
        let mut text = format!(
            "musicalq-interpolation-migration {version}\ndispatch {}\n",
            if self.dispatch == Dispatch::Native {
                "native"
            } else {
                "split"
            }
        );
        if let Some((old, new)) = self.rate_change() {
            text.push_str(&format!("sample-rate {old} {new}\n"));
        }
        if let Some((old, new)) = self.block_change {
            text.push_str(&format!("native-block {old} {new}\n"));
        }
        for line in lines {
            text.push_str(&line);
            text.push('\n');
        }
        text.into_bytes()
    }

    pub(crate) fn version(&self) -> u8 {
        if has_delay_resize(&self.actions) {
            5
        } else if has_state_conversion(&self.actions) {
            4
        } else if self.rate_change.is_some() {
            3
        } else if self.block_change.is_some() {
            2
        } else {
            1
        }
    }
    pub fn block_change(&self) -> Option<(u32, u32)> {
        self.block_change
    }
    pub fn rate_change(&self) -> Option<(u32, u32)> {
        self.rate_change.map(|rate| (rate.old, rate.new))
    }

    pub(crate) fn clock_ratio(&self) -> Option<RateChange> {
        self.rate_change
    }

    pub(crate) fn with_migration_fp<T>(&self, operation: impl FnOnce() -> T) -> T {
        with_fp_environment(|| {
            #[cfg(target_arch = "x86_64")]
            if self.rate_change.is_some() {
                let nearest = 0x1f80u32;
                unsafe {
                    std::arch::asm!("ldmxcsr [{mode}]", mode=in(reg)&nearest, options(nostack,preserves_flags));
                }
            }
            operation()
        })
    }
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut result = BTreeMap::new();
        for action in &self.actions {
            *result.entry(action.name()).or_insert(0) += 1;
        }
        result
    }

    pub(crate) fn typed_state_counts(&self) -> (usize, usize) {
        let mut i32_to_f32 = 0;
        let mut f32_to_i32 = 0;
        for action in &self.actions {
            match action {
                Action::ConvertState(_, _, StateConversion::I32ToF32) => i32_to_f32 += 1,
                Action::ConvertState(_, _, StateConversion::F32ToI32) => f32_to_i32 += 1,
                _ => {}
            }
        }
        (i32_to_f32, f32_to_i32)
    }
}

fn has_state_conversion(actions: &[Action]) -> bool {
    actions
        .iter()
        .any(|action| matches!(action, Action::ConvertState(..)))
}

fn has_delay_resize(actions: &[Action]) -> bool {
    actions
        .iter()
        .any(|action| matches!(action, Action::ResizeDelayRecent(..)))
}

fn ring_word_at_age(words: &[u32], cursor: usize, age: usize) -> u32 {
    words[(cursor + words.len() - age) % words.len()]
}

#[derive(Clone, Copy)]
pub(crate) struct RateChange {
    old: u32,
    new: u32,
}

impl RateChange {
    fn rounded_frame(self, source: u64) -> u128 {
        let numerator = u128::from(source) * u128::from(self.new);
        let divisor = u128::from(self.old);
        let floor = numerator / divisor;
        let remainder = numerator % divisor;
        let round_up = remainder * 2 > divisor || (remainder * 2 == divisor && floor % 2 != 0);
        floor + u128::from(round_up)
    }

    fn frame(self, source: u32) -> Result<u32, String> {
        u32::try_from(self.rounded_frame(u64::from(source)))
            .map_err(|_| "migration rate-scaled frame exceeds u32".into())
    }

    pub(crate) fn queue_frame(self, source: u64) -> Result<u64, String> {
        u64::try_from(self.rounded_frame(source))
            .map_err(|_| "migration rate-scaled queue frame exceeds u64".into())
    }

    pub(crate) fn duration(self, raw: u32) -> Result<u32, String> {
        let effective = canonical(raw, true);
        if effective == 0 {
            return Ok(raw);
        }
        let frames =
            f64::from(f32::from_bits(effective)) * f64::from(self.new) / f64::from(self.old);
        if frames > f64::from(MAX_DURATION) {
            return Err("migration rate-scaled duration exceeds the native duration domain".into());
        }
        Ok((frames as f32).to_bits())
    }

    fn resample_ring(
        self,
        source: &[u32],
        cursor: usize,
        target: &mut [u32],
    ) -> Result<(), String> {
        let old_word = |age| ring_word_at_age(source, cursor, age);
        let divisor = u64::from(self.new);
        for (index, output) in target.iter_mut().rev().enumerate() {
            let age = (index as u64 + 1) * u64::from(self.old);
            if age <= divisor {
                *output = old_word(1);
            } else if age > source.len() as u64 * divisor {
                *output = 0;
            } else {
                let whole = (age / divisor) as usize;
                let remainder = age % divisor;
                let young = old_word(whole);
                if remainder == 0 {
                    *output = young;
                    continue;
                }
                let older = old_word(whole + 1);
                let a = f64::from(f32::from_bits(young));
                let b = f64::from(f32::from_bits(older));
                if !a.is_finite() || !b.is_finite() {
                    return Err("migration delay interpolation requires finite neighbors".into());
                }
                *output = if young == older {
                    young
                } else {
                    ((a + (b - a) * (remainder as f64 / divisor as f64)) as f32).to_bits()
                };
            }
        }
        Ok(())
    }
}

fn coverage(
    role: &str,
    old: BTreeSet<u32>,
    new: BTreeSet<u32>,
    copies: Vec<(u32, u32)>,
    drops: Vec<u32>,
    initialized: Vec<u32>,
) -> Result<BTreeMap<u32, u32>, String> {
    let mut old_seen = BTreeSet::new();
    let mut new_seen = BTreeSet::new();
    let mut mapped = BTreeMap::new();
    for (from, to) in copies {
        if !old.contains(&from)
            || !new.contains(&to)
            || !old_seen.insert(from)
            || !new_seen.insert(to)
        {
            return Err(format!(
                "migration {role} copy {from}->{to} is unknown or overlaps"
            ));
        }
        mapped.insert(from, to);
    }
    for id in drops {
        if !old.contains(&id) || !old_seen.insert(id) {
            return Err(format!("migration {role} drop {id} is unknown or overlaps"));
        }
    }
    for id in initialized {
        if !new.contains(&id) || !new_seen.insert(id) {
            return Err(format!(
                "migration {role} initialization {id} is unknown or overlaps"
            ));
        }
    }
    if old_seen != old || new_seen != new {
        return Err(format!(
            "migration {role} requires one explicit disposition for every old/new object"
        ));
    }
    Ok(mapped)
}
fn ordinals(count: usize) -> BTreeSet<u32> {
    (0..count as u32).collect()
}
fn check_timeline(
    role: &str,
    old: &[(u32, u32, u32)],
    new: &[(u32, u32, u32)],
    mapped: &BTreeMap<u32, u32>,
    convert: impl Fn(u32, u32) -> Result<(u32, u32), String>,
) -> Result<(), String> {
    let destinations: BTreeSet<_> = mapped.values().copied().collect();
    let mut expected = Vec::new();
    for &(frame, id, word) in old {
        if let Some(&to) = mapped.get(&id) {
            let (new_frame, new_word) = convert(frame, word)?;
            expected.push((new_frame, to, new_word));
        }
    }
    let actual: Vec<_> = new
        .iter()
        .filter(|r| destinations.contains(&r.1))
        .copied()
        .collect();
    if expected != actual {
        return Err(format!(
            "migration mapped {role} raw records or retained tie order differ"
        ));
    }
    Ok(())
}
fn header(p: &Program, rate: u32, block: u32) -> Result<Vec<u32>, String> {
    let mut words = vec![0; p.state_bytes() / 4];
    words[0] = MAGIC;
    words[1] = block;
    words[2] = (rate as f32).to_bits();
    words[3] = module_identity(p)?;
    if !p.delays.is_empty() {
        words[4] = p.state_bytes() as u32;
    }
    Ok(words)
}

pub unsafe fn migrate(
    old: &Checkpoint,
    new_bytes: &[u8],
    plan: &Plan,
    expected: Expected<'_>,
) -> Result<Checkpoint, String> {
    unsafe { migrate_with_detector_check(old, new_bytes, plan, expected, false) }
}

pub unsafe fn migrate_with_detector_check(
    old: &Checkpoint,
    new_bytes: &[u8],
    plan: &Plan,
    expected: Expected<'_>,
    check_detectors: bool,
) -> Result<Checkpoint, String> {
    plan.with_migration_fp(|| {
        let recipe = Recipe::parse(new_bytes).map_err(|e| e.to_string())?;
        if check_detectors {
            check_detector_copies(old.recipe().program(), recipe.program(), plan)?;
        }
        let result = migrate_words(
            old.recipe(),
            old.frame(),
            old.native_words(),
            None,
            &recipe,
            plan,
        )?;
        unsafe {
            Checkpoint::from_migration(
                new_bytes,
                result.frame,
                plan.dispatch,
                result.words,
                expected,
            )
        }
    })
}

pub(crate) struct StateMigration {
    pub(crate) frame: u32,
    pub(crate) words: NativeWords,
    pub(crate) controls: ControlWords,
    pub(crate) parameters: BTreeMap<u32, u32>,
    pub(crate) ramps: BTreeMap<u32, u32>,
    pub(crate) dispatch: Dispatch,
}

pub(crate) fn migrate_live_words(
    old_recipe: &Recipe,
    frame: u32,
    words: &NativeWords,
    controls: &ControlWords,
    recipe: &Recipe,
    plan: &Plan,
) -> Result<StateMigration, String> {
    migrate_words(old_recipe, frame, words, Some(controls), recipe, plan)
}

fn migrate_words(
    old_recipe: &Recipe,
    old_frame: u32,
    old_words: &NativeWords,
    live_controls: Option<&ControlWords>,
    recipe: &Recipe,
    plan: &Plan,
) -> Result<StateMigration, String> {
    let a = old_recipe.config();
    let b = recipe.config();
    let rate = plan.rate_change;
    let frame = if let Some(rate) = rate {
        if (rate.old, rate.new) != (a.rate, b.rate) {
            return Err("migration sample rate declaration differs from the pinned recipes".into());
        }
        if plan
            .block_change
            .map_or(a.block != b.block, |pair| pair != (a.block, b.block))
        {
            return Err(
                "migration native block declaration differs from the pinned recipes".into(),
            );
        }
        let frame = rate.frame(old_frame)?;
        if rate.frame(a.total)? != b.total
            || (frame == 0) != (old_frame == 0)
            || (frame == b.total) != (old_frame == a.total)
        {
            return Err("migration rate-scaled timeline or checkpoint boundary differs".into());
        }
        frame
    } else {
        if let Some(blocks) = plan.block_change {
            if blocks != (a.block, b.block) {
                return Err(
                    "migration native block declaration differs from the pinned recipes".into(),
                );
            }
            if (a.rate, a.total) != (b.rate, b.total) {
                return Err(
                    "block migration must preserve the sample rate and total timeline".into(),
                );
            }
        } else if (a.rate, a.block, a.total) != (b.rate, b.block, b.total) {
            return Err(
                "migration sample rate/native block/total must preserve the saved timebase".into(),
            );
        }
        old_frame
    };
    let convert_frame = |source| -> Result<u32, String> {
        let result = rate.map_or(Ok(source), |rate| rate.frame(source))?;
        if (source < old_frame) != (result < frame) {
            return Err("migration rounded event crosses the saved checkpoint frontier".into());
        }
        Ok(result)
    };
    let p = old_recipe.program();
    let q = recipe.program();
    let old_ids = parameter_ids(p)?;
    let new_ids = parameter_ids(q)?;
    let mut parameter_copies = Vec::new();
    let mut parameter_drops = Vec::new();
    let mut parameter_adds = Vec::new();
    let mut state_copies = Vec::new();
    let mut state_conversions = BTreeMap::new();
    let mut state_drops = Vec::new();
    let mut state_init = Vec::new();
    let mut state_defaults = Vec::new();
    let mut delay_copies = Vec::new();
    let mut resized = BTreeSet::new();
    let mut resampled = BTreeSet::new();
    let mut delay_drops = Vec::new();
    let mut delay_clear = Vec::new();
    let mut ramp_copies = Vec::new();
    let mut ramp_drops = Vec::new();
    let mut ramp_settle = Vec::new();
    for action in &plan.actions {
        match *action {
            Action::Parameter(a, b) => parameter_copies.push((a, b)),
            Action::DropParameter(a) => parameter_drops.push(a),
            Action::AddParameter(a) => parameter_adds.push(a),
            Action::State(a, b) => state_copies.push((a, b)),
            Action::ConvertState(a, b, conversion) => {
                state_copies.push((a, b));
                state_conversions.insert(a, conversion);
            }
            Action::DropState(a) => state_drops.push(a),
            Action::DefaultState(a) => state_defaults.push(a),
            Action::InitState(a, w) => state_init.push((a, w)),
            Action::Delay(a, b) => delay_copies.push((a, b)),
            Action::ResizeDelayRecent(a, b) => {
                delay_copies.push((a, b));
                resized.insert(a);
            }
            Action::ResampleDelay(a, b) => {
                delay_copies.push((a, b));
                resampled.insert(a);
            }
            Action::DropDelay(a) => delay_drops.push(a),
            Action::ClearDelay(a) => delay_clear.push(a),
            Action::Ramp(a, b) => ramp_copies.push((a, b)),
            Action::DropRamp(a) => ramp_drops.push(a),
            Action::SettleRamp(a) => ramp_settle.push(a),
        }
    }
    let parameters = coverage(
        "parameter",
        old_ids.keys().copied().collect(),
        new_ids.keys().copied().collect(),
        parameter_copies,
        parameter_drops,
        parameter_adds,
    )?;
    let states = coverage(
        "state",
        ordinals(p.states.len()),
        ordinals(q.states.len()),
        state_copies,
        state_drops,
        state_defaults
            .iter()
            .copied()
            .chain(state_init.iter().map(|r| r.0))
            .collect(),
    )?;
    let delays = coverage(
        "delay",
        ordinals(p.delays.len()),
        ordinals(q.delays.len()),
        delay_copies,
        delay_drops,
        delay_clear,
    )?;
    let ramps = coverage(
        "ramp",
        old_recipe.policies().iter().map(|p| p.id).collect(),
        recipe.policies().iter().map(|p| p.id).collect(),
        ramp_copies,
        ramp_drops,
        ramp_settle,
    )?;
    let old_setup = validate_setup(p, old_recipe.policies(), a.stream(), old_recipe.preset())?;
    let new_setup = validate_setup(q, recipe.policies(), b.stream(), recipe.preset())?;
    for (&from, &to) in &parameters {
        if old_setup.defaults[old_ids[&from] as usize] != new_setup.defaults[new_ids[&to] as usize]
        {
            return Err(format!(
                "migration parameter {from}->{to} raw initial anchor differs"
            ));
        }
    }
    if live_controls.is_none() {
        check_timeline(
            "targets",
            old_recipe.targets().records(),
            recipe.targets().records(),
            &parameters,
            |offset, value| Ok((convert_frame(offset)?, value)),
        )?;
    }
    let mut words = NativeWords {
        target: header(q, b.rate, b.block)?,
        ramps: Vec::new(),
    };
    for (&from, &to) in &states {
        let source_type = p.states[from as usize].initial.ty();
        let target_type = q.states[to as usize].initial.ty();
        let word = old_words.target[p.header_words() + from as usize];
        words.target[q.header_words() + to as usize] =
            if let Some(&conversion) = state_conversions.get(&from) {
                if (source_type, target_type) != conversion.types() {
                    return Err(format!(
                        "migration state {from}->{to} conversion types differ"
                    ));
                }
                conversion.apply(word).ok_or_else(|| {
                    format!("migration state {from}->{to} word {word:08x} cannot convert exactly")
                })?
            } else {
                if source_type != target_type {
                    return Err(format!("migration state {from}->{to} types differ"));
                }
                word
            };
    }
    for to in state_defaults {
        words.target[q.header_words() + to as usize] = q.states[to as usize].initial.bits();
    }
    for (to, value) in state_init {
        words.target[q.header_words() + to as usize] = value;
    }
    for (&from, &to) in &delays {
        let before = &p.delays[from as usize];
        let after = &q.delays[to as usize];
        let cursor = old_words.target[p.write_index_word(from as usize)];
        let start = p.ring_word(from as usize);
        let end = q.ring_word(to as usize);
        let source = &old_words.target[start..start + before.capacity as usize];
        let destination = &mut words.target[end..end + after.capacity as usize];
        if let Some(rate) = rate.filter(|_| resampled.contains(&from)) {
            rate.resample_ring(source, cursor as usize, destination)?;
        } else if resized.contains(&from) {
            if before.capacity == after.capacity {
                return Err(format!(
                    "migration delay {from}->{to} resize requires different capacities"
                ));
            }
            for (index, word) in destination.iter_mut().rev().take(source.len()).enumerate() {
                *word = ring_word_at_age(source, cursor as usize, index + 1);
            }
        } else if before.capacity != after.capacity {
            return Err(format!(
                "migration delay {from}->{to} capacities differ; use explicit drop/clear"
            ));
        } else {
            destination.copy_from_slice(source);
            words.target[q.write_index_word(to as usize)] = cursor;
        }
    }
    let mut targets = new_setup.defaults.clone();
    let mut durations = vec![0; targets.len()];
    for &(index, n) in new_setup.chosen.values() {
        durations[index as usize] = (n as f32).to_bits();
    }
    if let Some(raw) = live_controls {
        for (&from, &to) in &parameters {
            targets[new_ids[&to] as usize] = raw.targets[old_ids[&from] as usize];
        }
    } else {
        for (f, index, value) in recipe.targets().resolve(q)? {
            if f < frame as usize {
                targets[index as usize] = value.to_bits();
            }
        }
        if let Some(timeline) = recipe.durations() {
            for (f, index, value) in timeline.resolve(q)? {
                if f < frame as usize {
                    durations[index as usize] = value.to_bits();
                }
            }
        }
    }
    let old_bases: BTreeMap<_, _> = old_recipe
        .policies()
        .iter()
        .map(|p| (p.id, p.duration_frames))
        .collect();
    let new_bases: BTreeMap<_, _> = recipe
        .policies()
        .iter()
        .map(|p| (p.id, p.duration_frames))
        .collect();
    for (&from, &to) in &ramps {
        let old_base = old_bases[&from];
        let expected_base = rate.map_or(Ok(old_base), |rate| rate.frame(old_base))?;
        if parameters.get(&from) != Some(&to) || expected_base != new_bases[&to] {
            let policy = if rate.is_some() {
                "rate-scaled base policy"
            } else {
                "unchanged base policy"
            };
            return Err(format!(
                "migration ramp {from}->{to} requires the matching parameter transfer and {policy}"
            ));
        }
        if let Some(raw) = live_controls.filter(|_| frame != 0) {
            let word = raw.durations[old_ids[&from] as usize];
            durations[new_ids[&to] as usize] = rate.map_or(Ok(word), |rate| rate.duration(word))?;
        }
    }
    if live_controls.is_none() {
        check_timeline(
            "durations",
            old_recipe.durations().map_or(&[], |t| t.records()),
            recipe.durations().map_or(&[], |t| t.records()),
            &ramps,
            |offset, word| {
                Ok((
                    convert_frame(offset)?,
                    rate.map_or(Ok(word), |rate| rate.duration(word))?,
                ))
            },
        )?;
    }
    let inverse: BTreeMap<_, _> = ramps.iter().map(|(&a, &b)| (b, a)).collect();
    let old_ramp_indices: BTreeMap<_, _> = old_recipe
        .policies()
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id, i))
        .collect();
    let mut ramp_program = compile(&format!("{RAMP}\n{BRIDGE}"), Some("StreamedControlRamp"))
        .map_err(|e| e.to_string())?;
    ramp_program.eliminate_dead().map_err(|e| e.to_string())?;
    let start = q.header_words() + q.states.len();
    let committed = &mut words.target[start..start + targets.len()];
    committed.copy_from_slice(&targets);
    for policy in recipe.policies() {
        let index = new_ids[&policy.id] as usize;
        let native = if let Some(from) = inverse.get(&policy.id) {
            let mut native = old_words.ramps[old_ramp_indices[from]].clone();
            native[1] = b.block;
            if rate.is_some() {
                native[2] = (b.rate as f32).to_bits();
                if frame != 0 {
                    convert_ramp_progress(&mut native, canonical(durations[index], true))?;
                }
            }
            native
        } else {
            let mut native = header(&ramp_program, b.rate, b.block)?;
            if frame == 0 {
                let anchor = canonical(new_setup.defaults[index], false);
                native[4..].copy_from_slice(&[anchor, 0, anchor, 0, 0, anchor, 0]);
            } else {
                let target = canonical(targets[index], false);
                let duration = canonical(durations[index], true);
                native[4..].copy_from_slice(&[
                    target,
                    target,
                    target,
                    duration,
                    ceil_duration(duration),
                    target,
                    duration,
                ]);
            }
            native
        };
        if frame != 0 {
            committed[index] = native[4];
        }
        words.ramps.push(native);
    }
    Ok(StateMigration {
        frame,
        words,
        controls: ControlWords { targets, durations },
        parameters,
        ramps,
        dispatch: plan.dispatch,
    })
}

fn convert_ramp_progress(native: &mut [u32], duration: u32) -> Result<(), String> {
    let old_duration = native[7];
    let old_elapsed = native[8];
    let ceiling = ceil_duration(duration);
    native[8] = if old_elapsed >= ceil_duration(old_duration) {
        ceiling
    } else {
        if ceiling < 2 {
            return Err(
                "migration duration cannot represent an active ramp; use explicit drop/settle"
                    .into(),
            );
        }
        let ratio = f64::from(f32::from_bits(duration)) / f64::from(f32::from_bits(old_duration));
        ((f64::from(old_elapsed) * ratio).round_ties_even() as u32).clamp(1, ceiling - 1)
    };
    native[7] = duration;
    native[10] = duration;
    Ok(())
}

struct Detector {
    kind: &'static str,
    span: Span,
    operand: Option<String>,
}

fn detector_updates(
    program: &Program,
    parameter_id: impl Fn(u32) -> Option<u32>,
) -> BTreeMap<u32, Detector> {
    let detectors = program
        .writes
        .iter()
        .filter_map(|write| {
            let slot = &program.states[write.slot];
            let name = slot.name.strip_prefix(&slot.owner)?.strip_prefix('.')?;
            let kind = name.split_once('(')?.0;
            let kind = match kind {
                "changed" => "changed",
                "rising" => "rising",
                _ => return None,
            };
            Some((write.slot as u32, kind, slot.span, write.value))
        })
        .collect::<Vec<_>>();
    if detectors.is_empty() {
        return BTreeMap::new();
    }

    let mut operands: Vec<Option<String>> = Vec::with_capacity(program.nodes.len());
    for node in &program.nodes {
        let key = (|| {
            let dep = |id: usize| operands[id].as_deref();
            let op = match &node.op {
                Op::Constant(value) => format!("constant {:08x}", value.bits()),
                Op::Input(index) => format!("input {index} {}", program.inputs[*index as usize]),
                Op::Parameter(index) => {
                    format!("parameter {}", parameter_id(program.param_info.get(index)?.id?)?)
                }
                Op::Unary(op, a) => format!("unary {op} {}", dep(*a)?),
                Op::Binary(op, a, b) => format!("binary {op} {} {}", dep(*a)?, dep(*b)?),
                Op::Select(c, a, b) => format!("select {} {} {}", dep(*c)?, dep(*a)?, dep(*b)?),
                Op::ToF32(a) => format!("to-f32 {}", dep(*a)?),
                Op::HostTime(_)
                | Op::SampleRate
                | Op::State(_)
                | Op::Tap(..)
                | Op::SampleRead { .. }
                | Op::ScratchRead { .. }
                | Op::TableRead { .. }
                | Op::TableReadWrap { .. }
                | Op::TableLerpWrap { .. }
                | Op::TableCycle { .. } => return None,
            };
            Some(sha256(format!("musicalqlang/detector-operand/1 {:?} {op}", node.ty).as_bytes()))
        })();
        operands.push(key);
    }
    detectors
        .into_iter()
        .map(|(slot, kind, span, operand)| {
            (slot, Detector { kind, span, operand: operands[operand].clone() })
        })
        .collect()
}

fn check_detector_copies(old: &Program, new: &Program, plan: &Plan) -> Result<(), String> {
    let ids: BTreeMap<_, _> = plan.actions.iter().filter_map(|action| match *action {
        Action::Parameter(from, to) => Some((from, to)),
        _ => None,
    }).collect();
    let before = detector_updates(old, |id| ids.get(&id).copied());
    let after = detector_updates(new, Some);
    for action in &plan.actions {
        let (from, to) = match *action {
            Action::State(from, to) | Action::ConvertState(from, to, _) => (from, to),
            _ => continue,
        };
        match (before.get(&from), after.get(&to)) {
            (None, None) => (),
            (Some(a), Some(b))
                if a.kind == b.kind && a.operand.is_some() && a.operand == b.operand => (),
            _ => return Err(format!(
                "migration detector state {from}->{to} requires matching supported operands; inspect migration-layout --detector-operands or explicitly replace the history"
            )),
        }
    }
    Ok(())
}

pub fn layout(recipe: &Recipe) -> Result<String, String> {
    layout_with_detector_details(recipe, false)
}

pub fn layout_with_detector_details(recipe: &Recipe, detector_details: bool) -> Result<String, String> {
    let p = recipe.program();
    let ids = parameter_ids(p)?;
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let detectors = if detector_details { detector_updates(p, Some) } else { BTreeMap::new() };
    let parameters = p
        .params
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                "{{\"index\":{i},\"name\":{},\"stable_id\":{}}}",
                quote(&s.name),
                ids.iter().find(|(_, index)| **index == i as u32).unwrap().0
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let states = p
        .states
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let detector = detectors.get(&(i as u32)).map_or(String::new(), |d| {
                let operand = d.operand.as_deref().map_or_else(|| "null".into(), quote);
                format!(
                    ",\"detector\":{{\"kind\":{},\"source_range\":{{\"start\":{},\"end\":{}}},\"operand_sha256\":{operand}}}",
                    quote(d.kind), d.span.start, d.span.end,
                )
            });
            format!(
                "{{\"index\":{i},\"name\":{},\"type\":{}{detector}}}",
                quote(&s.name),
                quote(&format!("{:?}", s.initial.ty()).to_lowercase())
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let delays = p
        .delays
        .iter()
        .enumerate()
        .map(|(i, d)| {
            format!(
                "{{\"index\":{i},\"name\":{},\"capacity\":{}}}",
                quote(&d.name),
                d.capacity
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let ramps = recipe
        .policies()
        .iter()
        .map(|p| {
            format!(
                "{{\"stable_id\":{},\"duration_frames\":{}}}",
                p.id, p.duration_frames
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{{\"parameters\":[{parameters}],\"states\":[{states}],\"delays\":[{delays}],\"ramps\":[{ramps}]}}"))
}
