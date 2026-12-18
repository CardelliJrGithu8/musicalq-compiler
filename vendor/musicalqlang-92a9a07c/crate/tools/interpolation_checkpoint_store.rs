use crate::{
    interpolation_session::Session,
    interpolation_session_store::{self, Recipe},
    prepared_interpolation::{with_fp_environment, RAMP},
    streamed_interpolation::{
        self, Bridge, BridgePin, ControlWords, Dispatch, NativeWords, RestoredHost, RestoredRamp,
        BRIDGE,
    },
};
use musicalqlang::{
    backend::{module_identity, MAGIC},
    compile,
    host::Module,
    ir::{Program, Type, MAX_EXACT_STATE_BYTES},
    table_resource::sha256,
};
use std::path::Path;

pub const MAX_HEADER: usize = 4096;
pub const MAX_BYTES: usize =
    MAX_HEADER + interpolation_session_store::MAX_BYTES + MAX_EXACT_STATE_BYTES + 1024 * 44;

#[derive(Clone, Copy)]
pub struct Expected<'a> {
    pub recipe: &'a str,
    pub target: &'a str,
    pub bridge: Option<&'a str>,
}

impl Expected<'_> {
    pub(crate) fn matches(self, checkpoint: &Checkpoint) -> bool {
        self.recipe == checkpoint.recipe_sha256()
            && self.target == checkpoint.target_sha256()
            && self.bridge == checkpoint.bridge_sha256()
    }
}

pub struct Checkpoint {
    recipe: Recipe,
    recipe_bytes: Vec<u8>,
    recipe_sha: String,
    target_sha: String,
    bridge_sha: Option<String>,
    frame: u32,
    dispatch: Dispatch,
    words: NativeWords,
    host: RestoredHost,
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn expected_pins(expected: &Expected<'_>, selected: bool) -> Result<(), String> {
    if !digest(expected.recipe)
        || !digest(expected.target)
        || expected.bridge.is_some_and(|h| !digest(h))
        || selected != expected.bridge.is_some()
    {
        return Err("checkpoint requires canonical trusted recipe/target pins and a bridge pin exactly when selected".into());
    }
    Ok(())
}

pub(crate) fn canonical(word: u32, duration: bool) -> u32 {
    let mag = word & 0x7fff_ffff;
    if mag < 0x0080_0000 || mag >= 0x7f80_0000 || (duration && word >> 31 != 0) {
        0
    } else if duration {
        mag.min(0x4b80_0000)
    } else {
        (word & 0x8000_0000) | mag.min(0x4974_2400)
    }
}

pub(crate) fn ceil_duration(word: u32) -> u32 {
    if word == 0 {
        return 0;
    }
    let exponent = ((word >> 23) as i32) - 127;
    if exponent < 0 {
        return 1;
    }
    let mantissa = (word & 0x007f_ffff) | 0x0080_0000;
    if exponent >= 23 {
        mantissa << (exponent - 23)
    } else {
        let shift = 23 - exponent;
        (mantissa >> shift) + u32::from(mantissa & ((1 << shift) - 1) != 0)
    }
}

fn finite_normal_zero(word: u32) -> bool {
    let mag = word & 0x7fff_ffff;
    mag == 0 || (0x0080_0000..0x7f80_0000).contains(&mag)
}

fn typed(program: &Program, rate: u32, block: u32, words: &[u32]) -> Result<(), String> {
    if program.completion.is_some() || words.len() != program.state_bytes() / 4 {
        return Err("checkpoint state size or native completion family is unsupported".into());
    }
    if words[0] != MAGIC
        || words[1] != block
        || words[2] != (rate as f32).to_bits()
        || words[3] != module_identity(program)?
    {
        return Err("checkpoint native header differs from the typed recipe/rate/capacity".into());
    }
    if !program.delays.is_empty() && words[4] != program.state_bytes() as u32 {
        return Err("checkpoint exact delay state size differs".into());
    }
    for (i, state) in program.states.iter().enumerate() {
        if state.initial.ty() == Type::Bool && words[program.header_words() + i] > 1 {
            return Err(format!(
                "checkpoint bool state '{}' is noncanonical",
                state.name
            ));
        }
    }
    for (i, delay) in program.delays.iter().enumerate() {
        if words[program.write_index_word(i)] >= delay.capacity {
            return Err(format!(
                "checkpoint delay cursor '{}' is out of range",
                delay.name
            ));
        }
    }
    Ok(())
}

fn reconstruct(recipe: &Recipe, frame: u32, words: &NativeWords) -> Result<RestoredHost, String> {
    reconstruct_with_controls(recipe, frame, words, None)
}

pub(crate) fn restore_live_controls(
    recipe: &Recipe,
    frame: u32,
    words: &NativeWords,
    raw: &ControlWords,
) -> Result<RestoredHost, String> {
    with_fp_environment(|| reconstruct_with_controls(recipe, frame, words, Some(raw)))
}

fn reconstruct_with_controls(
    recipe: &Recipe,
    frame: u32,
    words: &NativeWords,
    raw: Option<&ControlWords>,
) -> Result<RestoredHost, String> {
    let c = recipe.config();
    let p = recipe.program();
    if frame > c.total || words.ramps.len() != recipe.policies().len() {
        return Err("checkpoint frame or ramp count differs from recipe".into());
    }
    typed(p, c.rate, c.block, &words.target)?;
    let setup =
        streamed_interpolation::validate_setup(p, recipe.policies(), c.stream(), recipe.preset())?;
    let mut durations = vec![0; setup.defaults.len()];
    for &(index, duration) in setup.chosen.values() {
        durations[index as usize] = (duration as f32).to_bits();
    }
    let targets = if let Some(raw) = raw {
        if raw.targets.len() != setup.defaults.len()
            || raw.durations.len() != setup.defaults.len()
            || (frame == 0 && (raw.targets != setup.defaults || raw.durations != durations))
        {
            return Err("live checkpoint control shape or frame-zero controls differ".into());
        }
        durations.copy_from_slice(&raw.durations);
        raw.targets.clone()
    } else {
        let mut targets = setup.defaults.clone();
        for (f, i, v) in recipe.targets().resolve(p)? {
            if f < frame as usize {
                targets[i as usize] = v.to_bits();
            }
        }
        if let Some(timeline) = recipe.durations() {
            for (f, i, v) in timeline.resolve(p)? {
                if f < frame as usize {
                    durations[i as usize] = v.to_bits();
                }
            }
        }
        targets
    };
    let mut ramp_program = compile(&format!("{RAMP}\n{BRIDGE}"), Some("StreamedControlRamp"))
        .map_err(|e| e.to_string())?;
    ramp_program.eliminate_dead().map_err(|e| e.to_string())?;
    let parameter_start = p.header_words() + p.states.len();
    let mut committed = targets.clone();
    let mut expected_parameters = targets.clone();
    let mut ramps = Vec::new();
    for ((_, &(index, base)), native) in setup.chosen.iter().zip(&words.ramps) {
        typed(&ramp_program, c.rate, c.block, native)?;
        if native.len() != 11 {
            return Err("checkpoint canonical ramp must contain eleven words".into());
        }
        let r = &native[4..];
        let index = index as usize;
        let idle;
        if frame == 0 {
            let anchor = canonical(setup.defaults[index], false);
            if r != [anchor, 0, anchor, 0, 0, anchor, 0] {
                return Err("checkpoint frame-zero ramp differs from exact native prime".into());
            }
            idle = base == 0;
        } else {
            let goal = canonical(targets[index], false);
            let duration = canonical(durations[index], true);
            let ceiling = ceil_duration(duration);
            if !finite_normal_zero(r[0])
                || !finite_normal_zero(r[1])
                || r[2] != goal
                || r[5] != goal
                || r[3] != duration
                || r[6] != duration
                || r[4] > ceiling
                || (duration != 0 && r[4] == 0)
            {
                return Err("checkpoint ramp domain or canonical raw history differs".into());
            }
            idle = r[4] >= ceiling;
            expected_parameters[index] = r[0];
        }
        committed[index] = setup.defaults[index];
        ramps.push(RestoredRamp {
            target: targets[index],
            duration_target: durations[index],
            current: r[0],
            previous: if frame == 0 { None } else { Some(r[0]) },
            idle,
        });
        durations[index] = 0;
    }
    if durations.iter().any(|&word| word != 0) {
        return Err("live checkpoint has a duration on an unselected control".into());
    }
    if words.target[parameter_start..parameter_start + p.params.len()] != expected_parameters {
        return Err(
            "checkpoint parameters differ from raw history or last native ramp level".into(),
        );
    }
    if frame == 0 {
        for (i, state) in p.states.iter().enumerate() {
            if words.target[p.header_words() + i] != state.initial.bits() {
                return Err("checkpoint frame-zero target differs from initial typed state".into());
            }
        }
        if words.target[parameter_start + p.params.len()..]
            .iter()
            .any(|w| *w != 0)
        {
            return Err("checkpoint frame-zero target delay memory is not initial".into());
        }
    }
    Ok(RestoredHost { committed, ramps })
}

fn decimal(text: &str, maximum: usize) -> Result<usize, String> {
    if text.is_empty()
        || !text.bytes().all(|b| b.is_ascii_digit())
        || (text.len() > 1 && text.starts_with('0'))
    {
        return Err("checkpoint decimal is not canonical".into());
    }
    text.parse::<usize>()
        .ok()
        .filter(|v| *v <= maximum)
        .ok_or_else(|| "checkpoint decimal exceeds field domain".into())
}

impl Checkpoint {
    pub(crate) unsafe fn from_migration(
        recipe_bytes: &[u8],
        frame: u32,
        dispatch: Dispatch,
        words: NativeWords,
        expected: Expected<'_>,
    ) -> Result<Self, String> {
        with_fp_environment(|| {
            let recipe = Recipe::parse(recipe_bytes).map_err(|e| e.to_string())?;
            expected_pins(&expected, !recipe.policies().is_empty())?;
            if sha256(recipe_bytes) != expected.recipe {
                return Err("migration destination recipe pin differs".into());
            }
            let host = reconstruct(&recipe, frame, &words)?;
            Ok(Self {
                recipe,
                recipe_bytes: recipe_bytes.to_vec(),
                recipe_sha: expected.recipe.into(),
                target_sha: expected.target.into(),
                bridge_sha: expected.bridge.map(str::to_string),
                frame,
                dispatch,
                words,
                host,
            })
        })
    }

    pub unsafe fn capture(
        recipe_bytes: &[u8],
        session: &Session<'_>,
        expected: Expected<'_>,
    ) -> Result<Self, String> {
        with_fp_environment(|| {
            let recipe = Recipe::parse(recipe_bytes).map_err(|e| e.to_string())?;
            expected_pins(&expected, !recipe.policies().is_empty())?;
            if sha256(recipe_bytes) != expected.recipe {
                return Err("checkpoint recipe pin differs".into());
            }
            let words = session.export_native_words().map_err(|e| e.to_string())?;
            let frame = u32::try_from(session.position()).map_err(|e| e.to_string())?;
            let host = reconstruct(&recipe, frame, &words)?;
            Ok(Self {
                recipe,
                recipe_bytes: recipe_bytes.to_vec(),
                recipe_sha: expected.recipe.into(),
                target_sha: expected.target.into(),
                bridge_sha: expected.bridge.map(str::to_string),
                frame,
                dispatch: session.dispatch(),
                words,
                host,
            })
        })
    }

    pub fn parse(bytes: &[u8], expected: Expected<'_>) -> Result<Self, String> {
        with_fp_environment(|| Self::parse_inner(bytes, expected))
    }

    fn parse_inner(bytes: &[u8], expected: Expected<'_>) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("checkpoint exceeds format domain".into());
        }
        let mut offset = 0;
        let mut line = || -> Result<&str, String> {
            let start = offset;
            let length = bytes
                .get(start..)
                .and_then(|s| s.iter().position(|b| *b == b'\n'))
                .ok_or("checkpoint header lacks LF")?;
            offset = start
                .checked_add(length + 1)
                .ok_or("checkpoint length overflow")?;
            if offset > MAX_HEADER {
                return Err("checkpoint header exceeds format domain".into());
            }
            let text = std::str::from_utf8(&bytes[start..offset - 1]).map_err(|e| e.to_string())?;
            if !text.is_ascii() || text.contains('\r') {
                return Err("checkpoint header must use ASCII LF".into());
            }
            Ok(text)
        };
        if line()? != "musicalq-interpolation-checkpoint 1" {
            return Err("unsupported interpolation checkpoint format".into());
        }
        let mut field = |name: &str| -> Result<&str, String> {
            line()?
                .strip_prefix(name)
                .ok_or_else(|| format!("checkpoint expected {name}"))
        };
        let recipe_sha = field("recipe-sha256 ")?.to_string();
        let target_sha = field("target-sha256 ")?.to_string();
        let bridge_text = field("bridge-capsule-sha256 ")?;
        let bridge_sha = if bridge_text == "none" {
            None
        } else {
            Some(bridge_text.to_string())
        };
        let frame = decimal(field("frame ")?, 1_000_000)? as u32;
        let dispatch = match field("dispatch ")? {
            "native" => Dispatch::Native,
            "split" => Dispatch::Split,
            _ => return Err("checkpoint dispatch is invalid".into()),
        };
        let n = decimal(
            field("recipe-bytes ")?,
            interpolation_session_store::MAX_BYTES,
        )?;
        let w = decimal(field("target-words ")?, MAX_EXACT_STATE_BYTES / 4)?;
        let k = decimal(field("ramps ")?, 1024)?;
        let checksum = field("content-sha256 ")?.to_string();
        if line()? != "payload" {
            return Err("checkpoint payload marker differs".into());
        }
        expected_pins(&expected, k != 0)?;
        if recipe_sha != expected.recipe
            || target_sha != expected.target
            || bridge_sha.as_deref() != expected.bridge
        {
            return Err("checkpoint trusted recipe/target/capsule bindings differ".into());
        }
        let payload_length = n
            .checked_add(w.checked_mul(4).ok_or("checkpoint word length overflow")?)
            .and_then(|v| k.checked_mul(44).and_then(|r| v.checked_add(r)))
            .ok_or("checkpoint length overflow")?;
        if bytes.len().checked_sub(offset) != Some(payload_length) {
            return Err("checkpoint payload size or trailing bytes differ".into());
        }
        let checksum_start =
            offset - "payload\n".len() - "content-sha256 \n".len() - checksum.len();
        let mut hashed = bytes[..checksum_start].to_vec();
        hashed.extend_from_slice(b"payload\n");
        hashed.extend_from_slice(&bytes[offset..]);
        if !digest(&checksum) || sha256(&hashed) != checksum {
            return Err("checkpoint content checksum differs".into());
        }
        let recipe_bytes = bytes[offset..offset + n].to_vec();
        if sha256(&recipe_bytes) != recipe_sha {
            return Err("checkpoint embedded recipe pin differs".into());
        }
        let recipe = Recipe::parse(&recipe_bytes).map_err(|e| e.to_string())?;
        let state: Vec<u32> = bytes[offset + n..]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let words = NativeWords {
            target: state[..w].to_vec(),
            ramps: state[w..].chunks_exact(11).map(<[u32]>::to_vec).collect(),
        };
        let host = reconstruct(&recipe, frame, &words)?;
        Ok(Self {
            recipe,
            recipe_bytes,
            recipe_sha,
            target_sha,
            bridge_sha,
            frame,
            dispatch,
            words,
            host,
        })
    }

    pub fn load(path: &Path, expected: Expected<'_>) -> Result<Self, String> {
        let bytes = interpolation_session_store::read_regular(path, MAX_BYTES)
            .map_err(|e| e.to_string())?;
        Self::parse(&bytes, expected)
    }

    pub fn encode(&self) -> Vec<u8> {
        let prefix = format!("musicalq-interpolation-checkpoint 1\nrecipe-sha256 {}\ntarget-sha256 {}\nbridge-capsule-sha256 {}\nframe {}\ndispatch {}\nrecipe-bytes {}\ntarget-words {}\nramps {}\n", self.recipe_sha, self.target_sha, self.bridge_sha.as_deref().unwrap_or("none"), self.frame, if self.dispatch == Dispatch::Native { "native" } else { "split" }, self.recipe_bytes.len(), self.words.target.len(), self.words.ramps.len());
        let mut payload = self.recipe_bytes.clone();
        for word in self
            .words
            .target
            .iter()
            .chain(self.words.ramps.iter().flatten())
        {
            payload.extend_from_slice(&word.to_le_bytes());
        }
        let mut hashed = prefix.as_bytes().to_vec();
        hashed.extend_from_slice(b"payload\n");
        hashed.extend_from_slice(&payload);
        let mut bytes =
            format!("{prefix}content-sha256 {}\npayload\n", sha256(&hashed)).into_bytes();
        bytes.extend_from_slice(&payload);
        bytes
    }

    pub unsafe fn resume<'a>(
        &self,
        module: &'a Module,
        bridge: Option<(&'a Bridge, &BridgePin)>,
    ) -> Result<Session<'a>, String> {
        with_fp_environment(|| {
            let r = &self.recipe;
            let session = Session::prepare(
                module,
                r.program(),
                bridge,
                r.policies(),
                r.config().stream(),
                r.preset(),
                r.targets(),
                r.durations(),
                r.config().total,
            )?;
            unsafe {
                session.import_native_words(self.frame, &self.words, &self.host, self.dispatch)
            }
        })
    }

    pub(crate) unsafe fn restore_stream(&self, stream: &mut streamed_interpolation::Stream<'_>) -> Result<(), String> {
        with_fp_environment(|| unsafe { stream.import_native_words(&self.words, &self.host, self.dispatch) })
    }

    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }
    pub(crate) fn recipe_bytes(&self) -> &[u8] {
        &self.recipe_bytes
    }
    pub fn frame(&self) -> u32 {
        self.frame
    }
    pub fn dispatch(&self) -> Dispatch {
        self.dispatch
    }
    pub fn recipe_sha256(&self) -> &str {
        &self.recipe_sha
    }
    pub fn target_sha256(&self) -> &str {
        &self.target_sha
    }
    pub fn bridge_sha256(&self) -> Option<&str> {
        self.bridge_sha.as_deref()
    }
    pub fn native_words(&self) -> &NativeWords {
        &self.words
    }
}
