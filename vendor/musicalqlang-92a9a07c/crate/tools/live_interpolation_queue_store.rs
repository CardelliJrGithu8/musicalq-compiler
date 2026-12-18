use super::{Clock, Pending, Update};
use crate::{
    interpolation_checkpoint_store::{expected_pins, restore_live_controls, Expected},
    interpolation_migration::{migrate_live_words, Plan},
    interpolation_session_store::{self, Recipe},
    preset_store::parameter_ids,
    streamed_interpolation::{ControlWords, Dispatch, NativeWords, RestoredHost},
};
use musicalqlang::{ir::MAX_PARAMS, table_resource::sha256};

const MAGIC: &[u8; 8] = b"MQLIVE\x01\0";
const PREFIX: usize = 8 + 3 * 64 + 4 * 8 + 3 * 4 + 3;
const PACKET_BYTES: usize = 24;
pub(crate) const MAX_QUEUE: usize = 32768;
pub(crate) const MAX_BYTES: usize = PREFIX
    + interpolation_session_store::MAX_BYTES
    + musicalqlang::ir::MAX_EXACT_STATE_BYTES
    + MAX_PARAMS * (44 + 8)
    + MAX_QUEUE * PACKET_BYTES
    + 64;

pub(crate) struct QueueCheckpoint {
    recipe: Recipe,
    recipe_bytes: Vec<u8>,
    recipe_sha256: String,
    target_sha256: String,
    bridge_sha256: Option<String>,
    pub(super) clock: Clock,
    pub(super) dispatch: Dispatch,
    pub(super) words: NativeWords,
    controls: ControlWords,
    pub(super) host: RestoredHost,
    pub(super) pending: Pending,
}

impl QueueCheckpoint {
    pub(super) fn capture(
        recipe_bytes: Vec<u8>,
        pins: Expected<'_>,
        clock: Clock,
        dispatch: Dispatch,
        words: NativeWords,
        controls: ControlWords,
        pending: Pending,
    ) -> Result<Self, String> {
        let recipe = Recipe::parse(&recipe_bytes).map_err(|error| error.to_string())?;
        Self::new(
            recipe,
            recipe_bytes,
            pins,
            clock,
            dispatch,
            words,
            controls,
            pending,
        )
    }

    fn new(
        recipe: Recipe,
        recipe_bytes: Vec<u8>,
        pins: Expected<'_>,
        clock: Clock,
        dispatch: Dispatch,
        words: NativeWords,
        controls: ControlWords,
        pending: Pending,
    ) -> Result<Self, String> {
        expected_pins(&pins, !recipe.policies().is_empty())?;
        if sha256(&recipe_bytes) != pins.recipe {
            return Err("live checkpoint recipe pin differs".into());
        }
        if clock.transport_frame > u64::from(recipe.config().total)
            || (recipe.config().dispatch == Dispatch::Split && dispatch != Dispatch::Split)
        {
            return Err("live checkpoint transport or actual dispatch differs from recipe".into());
        }
        validate_pending(&recipe, clock.transport_frame, &pending)?;
        let host = restore_live_controls(&recipe, clock.transport_frame as u32, &words, &controls)?;
        Ok(Self {
            recipe,
            recipe_bytes,
            recipe_sha256: pins.recipe.into(),
            target_sha256: pins.target.into(),
            bridge_sha256: pins.bridge.map(str::to_string),
            clock,
            dispatch,
            words,
            controls,
            host,
            pending,
        })
    }

    pub(crate) fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    pub(crate) fn recipe_bytes(&self) -> &[u8] {
        &self.recipe_bytes
    }

    pub(crate) fn clock(&self) -> Clock {
        self.clock
    }

    pub(crate) fn queued(&self) -> usize {
        self.pending.updates.len()
    }

    pub(crate) fn capacity(&self) -> usize {
        self.pending.capacity
    }

    pub(crate) fn migrate(
        &self,
        recipe_bytes: Vec<u8>,
        pins: Expected<'_>,
        plan: &Plan,
    ) -> Result<Self, String> {
        plan.with_migration_fp(|| self.migrate_inner(recipe_bytes, pins, plan))
    }

    fn migrate_inner(
        &self,
        recipe_bytes: Vec<u8>,
        pins: Expected<'_>,
        plan: &Plan,
    ) -> Result<Self, String> {
        if self.clock.generation == u64::MAX {
            return Err("live queue generation exhausted".into());
        }
        let recipe = Recipe::parse(&recipe_bytes).map_err(|error| error.to_string())?;
        let state = migrate_live_words(
            &self.recipe,
            self.clock.transport_frame as u32,
            &self.words,
            &self.controls,
            &recipe,
            plan,
        )?;
        let rate = plan.clock_ratio();
        let transport = u64::from(state.frame);
        let convert_frame = |source| -> Result<u64, String> {
            let Some(rate) = rate else { return Ok(source) };
            let frame = rate.queue_frame(source)?;
            if (source < self.clock.transport_frame) != (frame < transport) {
                return Err("rounded queue frame crosses the saved transport frontier".into());
            }
            if (source < u64::from(self.recipe.config().total))
                != (frame < u64::from(recipe.config().total))
            {
                return Err("rounded queue frame crosses the recipe horizon".into());
            }
            Ok(frame)
        };
        let mut updates = Vec::with_capacity(self.queued());
        for (index, &update) in self.pending.updates.iter().enumerate() {
            let Some(&id) = state.parameters.get(&update.id) else {
                return Err(format!(
                    "pending packet {index} has no parameter transfer for ID {}",
                    update.id
                ));
            };
            if update.duration.is_some() && state.ramps.get(&update.id) != Some(&id) {
                return Err(format!(
                    "pending packet {index} has no ramp transfer for ID {}",
                    update.id
                ));
            }
            let duration = match (rate, update.duration) {
                (Some(rate), Some(word)) => Some(rate.duration(word)?),
                (_, duration) => duration,
            };
            let frame = convert_frame(update.frame)?;
            updates.push(Update {
                id,
                frame,
                duration,
                ..update
            });
        }
        let last = match updates.last() {
            Some(last) => Some(last.frame),
            None => self.pending.last.map(convert_frame).transpose()?,
        };
        Self::new(
            recipe,
            recipe_bytes,
            pins,
            Clock {
                transport_frame: transport,
                device_frame: if rate.is_some() {
                    0
                } else {
                    self.clock.device_frame
                },
                ..self.clock
            },
            state.dispatch,
            state.words,
            state.controls,
            Pending {
                capacity: self.pending.capacity,
                last,
                updates,
            },
        )
    }

    pub(super) fn matches(&self, pins: Expected<'_>) -> bool {
        self.recipe_sha256 == pins.recipe
            && self.target_sha256 == pins.target
            && self.bridge_sha256.as_deref() == pins.bridge
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(self.recipe_sha256.as_bytes());
        bytes.extend_from_slice(self.target_sha256.as_bytes());
        bytes.extend_from_slice(
            self.bridge_sha256
                .as_deref()
                .map_or(&[0; 64], str::as_bytes),
        );
        for word in [
            self.clock.generation,
            self.clock.device_frame,
            self.clock.transport_frame,
            self.pending.last.unwrap_or(0),
        ] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for size in [
            self.recipe_bytes.len(),
            self.pending.capacity,
            self.pending.updates.len(),
        ] {
            bytes.extend_from_slice(&(size as u32).to_le_bytes());
        }
        bytes.extend_from_slice(&[
            u8::from(self.clock.playing),
            u8::from(self.dispatch == Dispatch::Split),
            u8::from(self.pending.last.is_some()),
        ]);
        bytes.extend_from_slice(&self.recipe_bytes);
        for word in self
            .words
            .target
            .iter()
            .chain(self.words.ramps.iter().flatten())
            .chain(&self.controls.targets)
            .chain(&self.controls.durations)
        {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for update in &self.pending.updates {
            bytes.extend_from_slice(&update.frame.to_le_bytes());
            bytes.extend_from_slice(&update.id.to_le_bytes());
            let flags =
                u32::from(update.target.is_some()) | (u32::from(update.duration.is_some()) << 1);
            for word in [
                flags,
                update.target.unwrap_or(0),
                update.duration.unwrap_or(0),
            ] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        bytes.extend_from_slice(sha256(&bytes).as_bytes());
        bytes
    }

    pub(crate) fn parse(bytes: &[u8], pins: Expected<'_>) -> Result<Self, String> {
        if !(PREFIX + 64..=MAX_BYTES).contains(&bytes.len()) {
            return Err("live checkpoint length exceeds its format domain".into());
        }
        let (mut body, checksum) = bytes.split_at(bytes.len() - 64);
        if sha256(body).as_bytes() != checksum {
            return Err("live checkpoint content checksum differs".into());
        }
        if &take::<8>(&mut body)? != MAGIC {
            return Err("unsupported live checkpoint format".into());
        }
        if take::<64>(&mut body)? != pins.recipe.as_bytes()
            || take::<64>(&mut body)? != pins.target.as_bytes()
            || take::<64>(&mut body)?.as_slice() != pins.bridge.map_or(&[0; 64][..], str::as_bytes)
        {
            return Err("live checkpoint identities differ from trusted pins".into());
        }
        let generation = u64::from_le_bytes(take(&mut body)?);
        let device_frame = u64::from_le_bytes(take(&mut body)?);
        let transport_frame = u64::from_le_bytes(take(&mut body)?);
        let watermark = u64::from_le_bytes(take(&mut body)?);
        let recipe_len = u32::from_le_bytes(take(&mut body)?) as usize;
        let capacity = u32::from_le_bytes(take(&mut body)?) as usize;
        let count = u32::from_le_bytes(take(&mut body)?) as usize;
        let [playing, dispatch, has_watermark] = take(&mut body)?;
        if playing > 1
            || dispatch > 1
            || has_watermark > 1
            || (has_watermark == 0 && watermark != 0)
            || !(1..=MAX_QUEUE).contains(&capacity)
            || count > capacity
            || recipe_len > interpolation_session_store::MAX_BYTES
        {
            return Err("live checkpoint header contains an invalid value".into());
        }
        let (recipe_bytes, payload) = body
            .split_at_checked(recipe_len)
            .ok_or("live checkpoint recipe is truncated")?;
        body = payload;
        let recipe = Recipe::parse(recipe_bytes).map_err(|error| error.to_string())?;
        let state_bytes = recipe.program().state_bytes();
        let ramps = recipe.policies().len();
        let params = recipe.program().params.len();
        if body.len() != state_bytes + ramps * 44 + params * 8 + count * PACKET_BYTES {
            return Err("live checkpoint payload length differs from typed shape".into());
        }
        let native_words = NativeWords {
            target: words(&mut body, state_bytes / 4)?,
            ramps: (0..ramps)
                .map(|_| words(&mut body, 11))
                .collect::<Result<_, _>>()?,
        };
        let controls = ControlWords {
            targets: words(&mut body, params)?,
            durations: words(&mut body, params)?,
        };
        let mut updates = Vec::with_capacity(count);
        for _ in 0..count {
            let frame = u64::from_le_bytes(take(&mut body)?);
            let id = u32::from_le_bytes(take(&mut body)?);
            let flags = u32::from_le_bytes(take(&mut body)?);
            let target = u32::from_le_bytes(take(&mut body)?);
            let duration = u32::from_le_bytes(take(&mut body)?);
            if !(1..=3).contains(&flags)
                || (flags & 1 == 0 && target != 0)
                || (flags & 2 == 0 && duration != 0)
            {
                return Err("live checkpoint packet flags or absent words differ".into());
            }
            updates.push(Update {
                frame,
                id,
                target: (flags & 1 != 0).then_some(target),
                duration: (flags & 2 != 0).then_some(duration),
            });
        }
        Self::new(
            recipe,
            recipe_bytes.to_vec(),
            pins,
            Clock {
                generation,
                device_frame,
                transport_frame,
                playing: playing != 0,
            },
            if dispatch == 0 {
                Dispatch::Native
            } else {
                Dispatch::Split
            },
            native_words,
            controls,
            Pending {
                capacity,
                last: (has_watermark != 0).then_some(watermark),
                updates,
            },
        )
    }
}

fn validate_pending(recipe: &Recipe, transport: u64, pending: &Pending) -> Result<(), String> {
    if !(1..=MAX_QUEUE).contains(&pending.capacity) || pending.updates.len() > pending.capacity {
        return Err("live checkpoint queue capacity or count is out of range".into());
    }
    if let Some(last) = pending.updates.last() {
        if pending.last != Some(last.frame) {
            return Err("live checkpoint queue watermark differs from its last packet".into());
        }
    } else if pending.last.is_some_and(|last| last >= transport) {
        return Err("live checkpoint retired watermark must precede transport".into());
    }
    let ids = if recipe.program().params.is_empty() {
        Default::default()
    } else {
        parameter_ids(recipe.program())?
    };
    let selected: std::collections::BTreeSet<_> = recipe.policies().iter().map(|p| p.id).collect();
    let mut previous = None;
    for update in &pending.updates {
        if previous.is_some_and(|previous| update.frame < previous)
            || !ids.contains_key(&update.id)
            || (update.target.is_none() && update.duration.is_none())
            || (update.duration.is_some() && !selected.contains(&update.id))
        {
            return Err("live checkpoint packet order, stable ID or control plane differs".into());
        }
        previous = Some(update.frame);
    }
    Ok(())
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], String> {
    let (field, rest) = bytes
        .split_first_chunk()
        .ok_or("live checkpoint field is truncated")?;
    *bytes = rest;
    Ok(*field)
}

fn words(bytes: &mut &[u8], count: usize) -> Result<Vec<u32>, String> {
    (0..count)
        .map(|_| Ok(u32::from_le_bytes(take(bytes)?)))
        .collect()
}
