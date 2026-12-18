use crate::{
    automation_store::Timeline,
    interpolation_anchors, interpolation_durations,
    preset_store::{parameter_ids, Preset},
};
use musicalqlang::{
    backend::{Artifacts, Llvm, LlvmPerFrame},
    compile,
    host::Module,
    ir::{Program, Value},
    table_resource::sha256,
};
use std::{collections::BTreeMap, fmt, fs, path::Path};

pub const RAMP: &str = include_str!("../library/processors/control-ramp.aud");
pub const BRIDGE: &str = include_str!("fixtures/interpolation-bridge.aud");
pub const MAX_DURATION: u32 = 16_777_216;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Input,
    Native,
    Admission,
    Publication,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Native => "native",
            Self::Admission => "admission",
            Self::Publication => "publication",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Input => "HI001_INPUT",
            Self::Native => "HI001_NATIVE",
            Self::Admission => "HI001_ADMISSION",
            Self::Publication => "HI001_PUBLICATION",
        }
    }
}

#[derive(Debug)]
pub struct Error {
    pub stage: Stage,
    pub message: String,
}

impl Error {
    pub fn new(stage: Stage, message: impl Into<String>) -> Self {
        Self {
            stage,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.stage.code(), self.message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub id: u32,
    pub duration_frames: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lowering {
    Hoisted,
    PerFrame,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub frames: u32,
    pub sample_rate: u32,
    pub prepare_block: u32,
    pub lowering: Lowering,
    pub llvm_opt: u8,
}

pub struct Plan<'a> {
    program: &'a Program,
    timeline: &'a Timeline,
    durations: Option<&'a Timeline>,
    policies: BTreeMap<u32, (u32, u32)>,
    config: Config,
    initial_words: Vec<u32>,
    preset: bool,
}

pub struct Prepared {
    pub timeline: Timeline,
    pub artifacts: Artifacts,
    pub canonical_ramp_sha256: String,
    pub bridge_sha256: String,
    pub assembled_source_sha256: String,
    pub native_dll_sha256: String,
    pub policies: Vec<Policy>,
    pub config: Config,
}

struct FpState(u32);

impl FpState {
    fn capture() -> Self {
        let mut word = 0;
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::asm!("stmxcsr [{p}]",p=in(reg)&mut word,options(nostack,preserves_flags));
        }
        Self(word)
    }
}

impl Drop for FpState {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::asm!("ldmxcsr [{p}]",p=in(reg)&self.0,options(nostack,preserves_flags));
        }
    }
}

pub(crate) fn with_fp_environment<T>(operation: impl FnOnce() -> T) -> T {
    let _fp = FpState::capture();
    operation()
}

impl<'a> Plan<'a> {
    pub fn new(
        program: &'a Program,
        timeline: &'a Timeline,
        policies: &[Policy],
        config: Config,
    ) -> Result<Self, Error> {
        Self::create(program, timeline, policies, config, None)
    }

    pub fn from_preset(
        program: &'a Program,
        timeline: &'a Timeline,
        policies: &[Policy],
        config: Config,
        preset: &Preset,
    ) -> Result<Self, Error> {
        Self::create(program, timeline, policies, config, Some(preset))
    }

    fn create(
        program: &'a Program,
        timeline: &'a Timeline,
        policies: &[Policy],
        config: Config,
        preset: Option<&Preset>,
    ) -> Result<Self, Error> {
        let invalid = |message| Error::new(Stage::Input, message);
        if !(1..=1_000_000).contains(&config.frames)
            || !(8000..=192000).contains(&config.sample_rate)
            || !(1..=4096).contains(&config.prepare_block)
            || ![0, 3].contains(&config.llvm_opt)
        {
            return Err(invalid("preparation requires frames 1..1000000, rate 8000..192000, block 1..4096 and LLVM optimization 0 or 3".to_string()));
        }
        let ids = parameter_ids(program).map_err(invalid)?;
        timeline.resolve(program).map_err(invalid)?;
        if timeline
            .records()
            .iter()
            .any(|(frame, _, _)| *frame >= config.frames)
        {
            return Err(invalid(
                "automation event is outside the preparation horizon".to_string(),
            ));
        }
        if policies.is_empty() {
            return Err(invalid(
                "at least one interpolation policy is required".to_string(),
            ));
        }
        let mut selected = BTreeMap::new();
        for policy in policies {
            let index = *ids
                .get(&policy.id)
                .ok_or_else(|| invalid(format!("unknown stable parameter id {}", policy.id)))?;
            if policy.duration_frames > MAX_DURATION {
                return Err(invalid(format!("duration exceeds {MAX_DURATION} frames")));
            }
            if !matches!(program.params[index as usize].initial, Value::F32(_)) {
                return Err(invalid(format!(
                    "stable parameter id {} is not f32",
                    policy.id
                )));
            }
            if selected
                .insert(policy.id, (index, policy.duration_frames))
                .is_some()
            {
                return Err(invalid(format!(
                    "duplicate interpolation policy for stable id {}",
                    policy.id
                )));
            }
        }
        let initial_words = interpolation_anchors::resolve(program, preset).map_err(invalid)?;
        if preset.is_some()
            && timeline
                .records()
                .iter()
                .filter(|(_, id, _)| !selected.contains_key(id))
                .count()
                + program.params.len()
                > crate::automation_store::MAX_EVENTS
        {
            return Err(Error::new(Stage::Admission, "preset seeds and required selected deliveries exceed the existing v1 16384-record domain"));
        }
        Ok(Self {
            program,
            timeline,
            durations: None,
            policies: selected,
            config,
            initial_words,
            preset: preset.is_some(),
        })
    }

    pub fn with_durations(mut self, timeline: &'a Timeline) -> Result<Self, Error> {
        interpolation_durations::resolve(
            self.program,
            timeline,
            self.policies.keys().copied(),
            self.config.frames,
        )
        .map_err(|e| Error::new(Stage::Input, e))?;
        self.durations = Some(timeline);
        Ok(self)
    }

    pub fn prepare(&self, native_dir: &Path) -> Result<Prepared, Error> {
        let _fp = FpState::capture();
        let native = |message| Error::new(Stage::Native, message);
        fs::create_dir(native_dir).map_err(|e| {
            native(format!(
                "fresh native namespace {}: {e}",
                native_dir.display()
            ))
        })?;
        let source = format!("{RAMP}\n{BRIDGE}");
        for (name, text) in [
            ("control-ramp.aud", RAMP),
            ("bridge.aud", BRIDGE),
            ("assembled.aud", source.as_str()),
        ] {
            fs::write(native_dir.join(name), text).map_err(|e| native(e.to_string()))?;
        }
        let mut bridge = compile(&source, Some("HostControlRamp"))
            .map_err(|e| native(e.diagnostic("assembled.aud", &source)))?;
        bridge.eliminate_dead().map_err(|e| native(e.to_string()))?;
        let artifacts = match self.config.lowering {
            Lowering::Hoisted => Llvm.build_requiring(
                &bridge,
                native_dir,
                "interpolation",
                self.config.llvm_opt,
                true,
                true,
            ),
            Lowering::PerFrame => LlvmPerFrame.build_requiring(
                &bridge,
                native_dir,
                "interpolation",
                self.config.llvm_opt,
                true,
                true,
            ),
        }
        .map_err(native)?;
        let library = artifacts
            .library
            .as_ref()
            .ok_or_else(|| native("native bridge did not produce a DLL".to_string()))?;
        let native_dll_sha256 = sha256(&fs::read(library).map_err(|e| native(e.to_string()))?);
        let module = unsafe { Module::load(library) }.map_err(native)?;
        let block = self.config.prepare_block as usize;
        let mut records = if self.preset {
            interpolation_anchors::unselected_seeds(
                self.program,
                &self.initial_words,
                self.policies.keys().copied(),
            )
            .map_err(|e| Error::new(Stage::Admission, e))?
        } else {
            Vec::new()
        };
        records.extend(
            self.timeline
                .records()
                .iter()
                .filter(|(_, id, _)| !self.policies.contains_key(id))
                .copied(),
        );
        for (id, (index, duration)) in &self.policies {
            let default = f32::from_bits(self.initial_words[*index as usize]);
            let mut instance = module
                .instance(self.config.sample_rate as f32, self.config.prepare_block)
                .map_err(native)?;
            let mut initial = [0.0];
            let status = instance.process_channels(&[&[default], &[0.0]], &mut [&mut initial]);
            if status != 0 {
                return Err(native(format!(
                    "default priming returned native status {status}"
                )));
            }
            let selected: Vec<_> = self
                .timeline
                .records()
                .iter()
                .filter(|(_, key, _)| key == id)
                .copied()
                .collect();
            let duration_events: Vec<_> = self
                .durations
                .into_iter()
                .flat_map(|t| t.records())
                .filter(|(_, key, _)| key == id)
                .copied()
                .collect();
            let mut duration_word = (*duration as f32).to_bits();
            let mut next_duration = 0;
            let mut target = default.to_bits();
            let mut next = 0;
            let mut previous = None;
            let mut targets = vec![0.0; block];
            let mut durations = vec![*duration as f32; block];
            let mut output = vec![0.0; block];
            for start in (0..self.config.frames as usize).step_by(block) {
                let count = block.min(self.config.frames as usize - start);
                for (offset, value) in targets[..count].iter_mut().enumerate() {
                    let frame = (start + offset) as u32;
                    while next < selected.len() && selected[next].0 == frame {
                        target = selected[next].2;
                        next += 1;
                    }
                    while next_duration < duration_events.len()
                        && duration_events[next_duration].0 == frame
                    {
                        duration_word = duration_events[next_duration].2;
                        next_duration += 1;
                    }
                    durations[offset] = f32::from_bits(duration_word);
                    *value = f32::from_bits(target);
                }
                let status = instance.process_channels(
                    &[&targets[..count], &durations[..count]],
                    &mut [&mut output[..count]],
                );
                if status != 0 {
                    return Err(native(format!(
                        "interpolation returned native status {status}"
                    )));
                }
                for (offset, value) in output[..count].iter().enumerate() {
                    let word = value.to_bits();
                    if previous != Some(word) {
                        records.push(((start + offset) as u32, *id, word));
                        if records.len() > crate::automation_store::MAX_EVENTS {
                            return Err(Error::new(
                                Stage::Admission,
                                "interpolated values exceed the existing v1 16384-record domain",
                            ));
                        }
                    }
                    previous = Some(word);
                }
            }
        }
        let timeline = Timeline::capture(self.program, &records)
            .map_err(|e| Error::new(Stage::Admission, e))?;
        let encoded = timeline.encode();
        let admitted = Timeline::parse(&encoded).map_err(|e| Error::new(Stage::Admission, e))?;
        admitted
            .resolve(self.program)
            .map_err(|e| Error::new(Stage::Admission, e))?;
        if admitted != timeline {
            return Err(Error::new(
                Stage::Admission,
                "interpolation did not round-trip through v1 admission",
            ));
        }
        Ok(Prepared {
            timeline,
            artifacts,
            canonical_ramp_sha256: sha256(RAMP.as_bytes()),
            bridge_sha256: sha256(BRIDGE.as_bytes()),
            assembled_source_sha256: sha256(source.as_bytes()),
            native_dll_sha256,
            policies: self
                .policies
                .iter()
                .map(|(id, (_, duration))| Policy {
                    id: *id,
                    duration_frames: *duration,
                })
                .collect(),
            config: self.config,
        })
    }
}
