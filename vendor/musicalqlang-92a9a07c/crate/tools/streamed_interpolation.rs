use crate::{
    checkpoint_library::PinnedModule,
    interpolation_anchors,
    interpolation_bridge_store::{self, Capsule},
    prepared_interpolation::{with_fp_environment, Lowering, Policy, MAX_DURATION, RAMP},
    preset_store::{parameter_ids, Preset},
};
use musicalqlang::{
    backend::{self, Artifacts, Llvm, LlvmPerFrame, EVENT_CAPACITY},
    compile,
    host::{Event, Instance, InstanceCheckpoint, Module},
    ir::{Program, Value},
    table_resource::sha256,
};
use std::{
    collections::BTreeMap,
    fs,
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
};

pub const BRIDGE: &str = include_str!("fixtures/streamed-interpolation-bridge.aud");

#[cfg(test)]
std::thread_local! {
    static INITIALIZATION_FAILURE: std::cell::RefCell<Option<Vec<u32>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn test_take_initialization_failure() -> Option<Vec<u32>> {
    INITIALIZATION_FAILURE.with(|slot| slot.borrow_mut().take())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgePin {
    pub ramp_sha256: String,
    pub bridge_sha256: String,
    pub image_sha256: String,
}

pub struct Bridge {
    module: PinnedModule,
    program: Program,
    image: Vec<u8>,
    pin: BridgePin,
    pub artifacts: Option<Artifacts>,
    image_path: PathBuf,
}

impl Bridge {
    pub fn build(directory: &Path, lowering: Lowering, llvm_opt: u8) -> Result<Self, String> {
        if ![0, 3].contains(&llvm_opt) {
            return Err("bridge LLVM optimization must be 0 or 3".into());
        }
        with_fp_environment(|| {
            fs::create_dir(directory)
                .map_err(|e| format!("fresh bridge namespace {}: {e}", directory.display()))?;
            let source = format!("{RAMP}\n{BRIDGE}");
            for (name, text) in [
                ("control-ramp.aud", RAMP),
                ("bridge.aud", BRIDGE),
                ("assembled.aud", source.as_str()),
            ] {
                fs::write(directory.join(name), text).map_err(|e| e.to_string())?;
            }
            let mut program = compile(&source, Some("StreamedControlRamp"))
                .map_err(|e| e.diagnostic("assembled.aud", &source))?;
            program.eliminate_dead().map_err(|e| e.to_string())?;
            let artifacts = match lowering {
                Lowering::Hoisted => Llvm.build_requiring(
                    &program,
                    directory,
                    "streamed-interpolation",
                    llvm_opt,
                    true,
                    true,
                ),
                Lowering::PerFrame => LlvmPerFrame.build_requiring(
                    &program,
                    directory,
                    "streamed-interpolation",
                    llvm_opt,
                    true,
                    true,
                ),
            }?;
            let path = artifacts
                .library
                .as_ref()
                .ok_or("bridge did not produce a DLL")?;
            let image = fs::read(path).map_err(|e| e.to_string())?;
            let pin = BridgePin {
                ramp_sha256: sha256(RAMP.as_bytes()),
                bridge_sha256: sha256(BRIDGE.as_bytes()),
                image_sha256: sha256(&image),
            };
            let module = unsafe { PinnedModule::load(path, Some(&pin.image_sha256)) }?;
            if fs::read(path).map_err(|e| e.to_string())? != image {
                return Err("bridge image changed while loading".into());
            }
            let instance = module.module().instance(48000.0, 4096)?;
            instance.check_identity(&program, path)?;
            drop(instance);
            Ok(Self {
                module,
                program,
                image,
                pin,
                image_path: path.clone(),
                artifacts: Some(artifacts),
            })
        })
    }

    pub fn publish_capsule(&self, path: &Path) -> Result<String, String> {
        self.admit(&self.pin)?;
        let bytes = interpolation_bridge_store::encode(&self.pin, &self.image)?;
        interpolation_bridge_store::write_new(path, &bytes)
    }

    pub(crate) fn capsule_digest(&self) -> Result<String, String> {
        Ok(sha256(&interpolation_bridge_store::encode(&self.pin, &self.image)?))
    }

    pub unsafe fn load_capsule(
        path: &Path,
        expected: &str,
        directory: &Path,
    ) -> Result<Self, String> {
        with_fp_environment(|| {
            let capsule = Capsule::load(
                path,
                expected,
                &sha256(RAMP.as_bytes()),
                &sha256(BRIDGE.as_bytes()),
            )?;
            let source = format!("{RAMP}\n{BRIDGE}");
            let mut program =
                compile(&source, Some("StreamedControlRamp")).map_err(|e| e.to_string())?;
            program.eliminate_dead().map_err(|e| e.to_string())?;
            fs::create_dir(directory).map_err(|e| e.to_string())?;
            let image_path = directory.join("streamed-interpolation.dll");
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&image_path)
                .map_err(|e| e.to_string())?;
            file.write_all(capsule.image())
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
            drop(file);
            if fs::read(&image_path).map_err(|e| e.to_string())? != capsule.image() {
                return Err("capsule extraction readback differs".into());
            }
            let stacks = backend::audit_image(&image_path, backend::export_names(&program, true))?;
            if stacks.iter().any(|(_, bytes)| *bytes > 4096) {
                return Err("capsule native stack exceeds the existing 4096-byte contract".into());
            }
            let module =
                unsafe { PinnedModule::load(&image_path, Some(&capsule.pin().image_sha256)) }?;
            let mut instance = module.module().instance(48000.0, 4096)?;
            instance.check_identity(&program, &image_path)?;
            let mut value = [0.0];
            let mut flag = [0.0];
            let status = instance.process_channels(&[&[0.0], &[0.0]], &mut [&mut value, &mut flag]);
            if status != 0 || value[0].to_bits() != 0 || flag[0].to_bits() != 0x3f800000 {
                return Err("capsule bridge prime/protocol differs".into());
            }
            drop(instance);
            Ok(Self {
                module,
                program,
                image: capsule.image().to_vec(),
                pin: capsule.pin().clone(),
                image_path,
                artifacts: None,
            })
        })
    }

    pub fn pin(&self) -> BridgePin {
        self.pin.clone()
    }

    fn admit(&self, expected: &BridgePin) -> Result<(), String> {
        if expected != &self.pin
            || expected.ramp_sha256 != sha256(RAMP.as_bytes())
            || expected.bridge_sha256 != sha256(BRIDGE.as_bytes())
            || expected.image_sha256 != sha256(&self.image)
        {
            return Err("streamed bridge source/image pin mismatch".into());
        }
        if fs::read(&self.image_path).map_err(|e| e.to_string())? != self.image {
            return Err("streamed bridge image differs from held admission".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    Native,
    Split,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub sample_rate: u32,
    pub max_frames: u32,
    pub dispatch: Dispatch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessStats {
    pub frames: u32,
    pub ramp_calls: u32,
    pub ramp_frames: u32,
    pub target_calls: u32,
    pub setter_calls: u32,
    pub dense_frames: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Ramp,
    Protocol,
    Setter,
    Target,
    TargetReset,
    RestoreParameter,
    RampReset,
    RampPrime,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ramp => "ramp",
            Self::Protocol => "bridge-protocol",
            Self::Setter => "setter",
            Self::Target => "target",
            Self::TargetReset => "target-reset",
            Self::RestoreParameter => "restore-parameter",
            Self::RampReset => "ramp-reset",
            Self::RampPrime => "ramp-prime",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    Shape,
    Frames,
    Events,
    Durations,
    Rate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Input(InputError),
    Poisoned,
    Native {
        stage: Stage,
        owner: u32,
        status: i32,
        completed_frames: u32,
        output_may_be_partial: bool,
    },
}

struct Ramp<'a> {
    id: u32,
    index: u32,
    duration: u32,
    duration_target: u32,
    default: u32,
    target: u32,
    current: u32,
    previous: Option<u32>,
    idle: bool,
    instance: Instance<'a>,
    values: Vec<f32>,
    flags: Vec<f32>,
}

pub struct Stream<'a> {
    owner: Rc<()>,
    target: Instance<'a>,
    ramps: Vec<Ramp<'a>>,
    selected: Vec<usize>,
    defaults: Vec<u32>,
    committed: Vec<u32>,
    recovery_words: Vec<u32>,
    targets: Vec<f32>,
    durations: Vec<f32>,
    events: Vec<Event>,
    event_capacity: usize,
    inputs: usize,
    outputs: usize,
    allocated_frames: u32,
    config: Config,
    dispatch: Dispatch,
    poisoned: bool,
    #[cfg(test)]
    test_attempts: usize,
    #[cfg(test)]
    test_fault: Option<(usize, bool)>,
    #[cfg(test)]
    test_protocol: Option<(usize, usize)>,
}

pub struct StreamCheckpoint<'a> {
    owner: Rc<()>,
    target: InstanceCheckpoint<'a>,
    ramps: Vec<RampCheckpoint<'a>>,
    committed: Vec<u32>,
    recovery_words: Vec<u32>,
    config: Config,
    event_capacity: usize,
}

pub struct NativeWords {
    pub target: Vec<u32>,
    pub ramps: Vec<Vec<u32>>,
}

pub(crate) struct ControlWords {
    pub targets: Vec<u32>,
    pub durations: Vec<u32>,
}

pub struct RestoredRamp {
    pub target: u32,
    pub duration_target: u32,
    pub current: u32,
    pub previous: Option<u32>,
    pub idle: bool,
}

pub struct RestoredHost {
    pub committed: Vec<u32>,
    pub ramps: Vec<RestoredRamp>,
}

struct RampCheckpoint<'a> {
    native: InstanceCheckpoint<'a>,
    target: u32,
    duration_target: u32,
    current: u32,
    previous: Option<u32>,
    idle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointFault {
    OwnerMismatch,
    Poisoned,
    Native(musicalqlang::host::CheckpointError),
}

impl std::fmt::Display for CheckpointFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OwnerMismatch => {
                f.write_str("checkpoint belongs to a different interpolation owner")
            }
            Self::Poisoned => f.write_str("cannot capture poisoned interpolation state"),
            Self::Native(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CheckpointFault {}

impl StreamCheckpoint<'_> {
    pub fn state_bytes(&self) -> usize {
        self.target.state_bytes()
            + self
                .ramps
                .iter()
                .map(|r| r.native.state_bytes())
                .sum::<usize>()
    }
    pub fn configured_max_frames(&self) -> u32 {
        self.config.max_frames
    }
}

fn protocol(value: u32, flag: u32) -> bool {
    value & 0x7f800000 != 0x7f800000
        && (value & 0x7f800000 != 0 || value & 0x007fffff == 0)
        && [0, 0x3f800000].contains(&flag)
}

fn dispatch_target(
    target: &mut Instance<'_>,
    inputs: &[&[f32]],
    outputs: &mut [&mut [f32]],
    start: usize,
    end: usize,
    events: &[Event],
    dispatch: Dispatch,
) -> i32 {
    let ins: [&[f32]; 8] = std::array::from_fn(|index| {
        if index < inputs.len() {
            &inputs[index][start..end]
        } else {
            &[]
        }
    });
    let count = outputs.len();
    let mut outs: [&mut [f32]; 8] = std::array::from_fn(|_| &mut [] as &mut [f32]);
    for (view, output) in outs.iter_mut().zip(outputs.iter_mut()) {
        *view = &mut output[start..end];
    }
    if dispatch == Dispatch::Split {
        target.process_channels_events_by_splitting(
            &ins[..inputs.len()],
            &mut outs[..count],
            events,
        )
    } else {
        target.process_channels_events(&ins[..inputs.len()], &mut outs[..count], events)
    }
}

pub(crate) struct ValidatedSetup {
    pub defaults: Vec<u32>,
    pub chosen: BTreeMap<u32, (u32, u32)>,
}

pub(crate) fn validate_setup(
    program: &Program,
    policies: &[Policy],
    config: Config,
    preset: Option<&Preset>,
) -> Result<ValidatedSetup, String> {
    if !(8000..=192000).contains(&config.sample_rate) || !(1..=4096).contains(&config.max_frames) {
        return Err("stream setup requires rate 8000..192000 and frames 1..4096".into());
    }
    backend::admit_native(program)?;
    if program.completion.is_some() {
        return Err("streamed private completion targets are not admitted".into());
    }
    if program
        .params
        .iter()
        .any(|slot| !matches!(slot.initial, Value::F32(_)))
    {
        return Err("streamed parameters must be f32".into());
    }
    let defaults = interpolation_anchors::resolve(program, preset)?;
    let mut chosen = BTreeMap::new();
    if !policies.is_empty() {
        let ids = parameter_ids(program)?;
        for policy in policies {
            let index = *ids
                .get(&policy.id)
                .ok_or_else(|| format!("unknown streamed stable id {}", policy.id))?;
            if policy.duration_frames > MAX_DURATION
                || chosen
                    .insert(policy.id, (index, policy.duration_frames))
                    .is_some()
            {
                return Err("duplicate or out-of-range streamed policy".into());
            }
        }
    }
    Ok(ValidatedSetup { defaults, chosen })
}

impl<'a> Stream<'a> {
    pub fn new(
        target_module: &'a Module,
        program: &Program,
        bridge: Option<(&'a Bridge, &BridgePin)>,
        policies: &[Policy],
        config: Config,
    ) -> Result<Self, String> {
        Self::create(target_module, program, bridge, policies, config, None)
    }

    pub fn from_preset(
        target_module: &'a Module,
        program: &Program,
        bridge: Option<(&'a Bridge, &BridgePin)>,
        policies: &[Policy],
        config: Config,
        preset: &Preset,
    ) -> Result<Self, String> {
        Self::create(
            target_module,
            program,
            bridge,
            policies,
            config,
            Some(preset),
        )
    }

    fn create(
        target_module: &'a Module,
        program: &Program,
        bridge: Option<(&'a Bridge, &BridgePin)>,
        policies: &[Policy],
        config: Config,
        preset: Option<&Preset>,
    ) -> Result<Self, String> {
        let ValidatedSetup { defaults, chosen } =
            validate_setup(program, policies, config, preset)?;
        if !policies.is_empty() {
            bridge
                .ok_or("selected controls need an admitted bridge")?
                .0
                .admit(bridge.unwrap().1)?;
        }
        with_fp_environment(|| {
            let mut target =
                target_module.instance(config.sample_rate as f32, config.max_frames)?;
            target.check_identity(program, Path::new("streamed-target"))?;
            if preset.is_some() {
                for (index, word) in defaults.iter().enumerate() {
                    let status = target.set_param(index as u32, f32::from_bits(*word));
                    if status != 0 {
                        #[cfg(test)]
                        INITIALIZATION_FAILURE
                            .with(|slot| *slot.borrow_mut() = Some(target.state_bits().to_vec()));
                        return Err(format!(
                            "preset initialization setter {index} returned native status {status}"
                        ));
                    }
                }
            }
            let requirements = target_module.requirements();
            let dispatch = if target_module.event_requirements().is_none() {
                Dispatch::Split
            } else {
                config.dispatch
            };
            let event_capacity = target_module
                .event_requirements()
                .map_or(EVENT_CAPACITY, |r| r.capacity) as usize;
            let mut selected = vec![usize::MAX; defaults.len()];
            let mut ramps = Vec::with_capacity(chosen.len());
            for (id, (index, duration)) in chosen {
                let b = bridge.unwrap().0;
                let mut instance = b
                    .module
                    .module()
                    .instance(config.sample_rate as f32, config.max_frames)?;
                instance.check_identity(&b.program, &b.image_path)?;
                let default = defaults[index as usize];
                let mut value = [0.0];
                let mut flag = [0.0];
                let status = instance.process_channels(
                    &[&[f32::from_bits(default)], &[0.0]],
                    &mut [&mut value, &mut flag],
                );
                if status != 0
                    || !protocol(value[0].to_bits(), flag[0].to_bits())
                    || flag[0].to_bits() != 0x3f800000
                {
                    #[cfg(test)]
                    INITIALIZATION_FAILURE
                        .with(|slot| *slot.borrow_mut() = Some(target.state_bits().to_vec()));
                    return Err(format!(
                        "streamed default priming failed for id {id}: {status}"
                    ));
                }
                selected[index as usize] = ramps.len();
                ramps.push(Ramp {
                    id,
                    index,
                    duration,
                    duration_target: (duration as f32).to_bits(),
                    default,
                    target: default,
                    current: value[0].to_bits(),
                    previous: None,
                    idle: duration == 0,
                    instance,
                    values: vec![value[0]; config.max_frames as usize],
                    flags: vec![1.0; config.max_frames as usize],
                });
            }
            Ok(Self {
                owner: Rc::new(()),
                target,
                ramps,
                selected,
                committed: defaults.clone(),
                recovery_words: defaults.clone(),
                defaults,
                targets: vec![0.0; config.max_frames as usize],
                durations: vec![0.0; config.max_frames as usize],
                events: vec![Event::default(); event_capacity],
                event_capacity,
                inputs: requirements.input_count as usize,
                outputs: requirements.output_count as usize,
                allocated_frames: config.max_frames,
                config,
                dispatch,
                poisoned: false,
                #[cfg(test)]
                test_attempts: 0,
                #[cfg(test)]
                test_fault: None,
                #[cfg(test)]
                test_protocol: None,
            })
        })
    }

    pub fn checkpoint(&self) -> Result<StreamCheckpoint<'a>, CheckpointFault> {
        if self.poisoned {
            return Err(CheckpointFault::Poisoned);
        }
        Ok(StreamCheckpoint {
            owner: Rc::clone(&self.owner),
            target: self.target.checkpoint(),
            ramps: self
                .ramps
                .iter()
                .map(|r| RampCheckpoint {
                    native: r.instance.checkpoint(),
                    target: r.target,
                    duration_target: r.duration_target,
                    current: r.current,
                    previous: r.previous,
                    idle: r.idle,
                })
                .collect(),
            committed: self.committed.clone(),
            recovery_words: self.recovery_words.clone(),
            config: self.config,
            event_capacity: self.event_capacity,
        })
    }

    pub fn restore_checkpoint(
        &mut self,
        checkpoint: &StreamCheckpoint<'_>,
    ) -> Result<(), CheckpointFault> {
        if !Rc::ptr_eq(&self.owner, &checkpoint.owner) {
            return Err(CheckpointFault::OwnerMismatch);
        }
        self.poisoned = true;
        self.target
            .restore_checkpoint(&checkpoint.target)
            .map_err(CheckpointFault::Native)?;
        for (ramp, saved) in self.ramps.iter_mut().zip(&checkpoint.ramps) {
            ramp.instance
                .restore_checkpoint(&saved.native)
                .map_err(CheckpointFault::Native)?;
        }
        for (ramp, saved) in self.ramps.iter_mut().zip(&checkpoint.ramps) {
            ramp.target = saved.target;
            ramp.duration_target = saved.duration_target;
            ramp.current = saved.current;
            ramp.previous = saved.previous;
            ramp.idle = saved.idle;
        }
        self.committed.copy_from_slice(&checkpoint.committed);
        self.recovery_words
            .copy_from_slice(&checkpoint.recovery_words);
        self.config = checkpoint.config;
        self.event_capacity = checkpoint.event_capacity;
        self.poisoned = false;
        Ok(())
    }

    pub fn dispatch(&self) -> Dispatch {
        self.dispatch
    }

    pub(crate) fn export_native_words(&self) -> Result<NativeWords, CheckpointFault> {
        if self.poisoned {
            return Err(CheckpointFault::Poisoned);
        }
        Ok(NativeWords {
            target: self.target.state_bits().to_vec(),
            ramps: self
                .ramps
                .iter()
                .map(|r| r.instance.state_bits().to_vec())
                .collect(),
        })
    }

    pub(crate) fn export_control_words(&self) -> ControlWords {
        let mut targets = self.committed.clone();
        let mut durations = vec![0; targets.len()];
        for ramp in &self.ramps {
            let index = ramp.index as usize;
            targets[index] = ramp.target;
            durations[index] = ramp.duration_target;
        }
        ControlWords { targets, durations }
    }

    pub(crate) unsafe fn import_native_words(
        &mut self,
        words: &NativeWords,
        host: &RestoredHost,
        dispatch: Dispatch,
    ) -> Result<(), String> {
        if dispatch != self.dispatch
            || words.ramps.len() != self.ramps.len()
            || host.ramps.len() != self.ramps.len()
            || host.committed.len() != self.committed.len()
        {
            return Err("checkpoint dispatch or prepared host shape differs".into());
        }
        let target = unsafe { self.target.import_checkpoint_words(&words.target) }
            .map_err(|e| e.to_string())?;
        let ramps = self
            .ramps
            .iter()
            .zip(&words.ramps)
            .map(|(r, w)| {
                unsafe { r.instance.import_checkpoint_words(w) }.map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.poisoned = true;
        self.target
            .restore_checkpoint(&target)
            .map_err(|e| e.to_string())?;
        for (r, saved) in self.ramps.iter_mut().zip(&ramps) {
            r.instance
                .restore_checkpoint(saved)
                .map_err(|e| e.to_string())?;
        }
        for (r, saved) in self.ramps.iter_mut().zip(&host.ramps) {
            r.target = saved.target;
            r.duration_target = saved.duration_target;
            r.current = saved.current;
            r.previous = saved.previous;
            r.idle = saved.idle;
        }
        self.committed.copy_from_slice(&host.committed);
        self.poisoned = false;
        Ok(())
    }

    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }
    pub fn selected_count(&self) -> usize {
        self.ramps.len()
    }
    pub fn configured_max_frames(&self) -> u32 {
        self.config.max_frames
    }
    pub fn prepared_buffer_bytes(&self) -> usize {
        self.selected.len() * std::mem::size_of::<usize>()
            + (self.defaults.len() + self.committed.len() + self.recovery_words.len()) * 4
            + (self.targets.len()
                + self.durations.len()
                + self
                    .ramps
                    .iter()
                    .map(|r| r.values.len() + r.flags.len())
                    .sum::<usize>())
                * 4
            + self.events.len() * std::mem::size_of::<Event>()
    }

    fn error(&mut self, stage: Stage, owner: u32, status: i32, completed: u32) -> Error {
        self.poisoned = true;
        Error::Native {
            stage,
            owner,
            status,
            completed_frames: completed,
            output_may_be_partial: true,
        }
    }

    fn before(&mut self, stage: Stage, owner: u32, completed: u32) -> Result<(), Error> {
        #[cfg(test)]
        {
            let ordinal = self.test_attempts;
            self.test_attempts += 1;
            if self.test_fault == Some((ordinal, false)) {
                return Err(self.error(stage, owner, 77, completed));
            }
        }
        let _ = (stage, owner, completed);
        Ok(())
    }

    fn after(
        &mut self,
        stage: Stage,
        owner: u32,
        status: i32,
        completed: u32,
    ) -> Result<(), Error> {
        if status != 0 {
            return Err(self.error(stage, owner, status, completed));
        }
        #[cfg(test)]
        if self.test_fault == Some((self.test_attempts - 1, true)) {
            return Err(self.error(stage, owner, 77, completed));
        }
        Ok(())
    }

    pub fn process(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        events: &[Event],
    ) -> Result<ProcessStats, Error> {
        self.process_with_durations(inputs, outputs, events, &[])
    }

    pub fn process_with_durations(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        events: &[Event],
        durations: &[Event],
    ) -> Result<ProcessStats, Error> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        if inputs.len() != self.inputs || outputs.len() != self.outputs {
            return Err(Error::Input(InputError::Shape));
        }
        let frames = outputs[0].len();
        if inputs.iter().any(|input| input.len() != frames)
            || outputs.iter().any(|output| output.len() != frames)
        {
            return Err(Error::Input(InputError::Shape));
        }
        if frames > self.config.max_frames as usize {
            return Err(Error::Input(InputError::Frames));
        }
        if events.len() > EVENT_CAPACITY as usize
            || events.iter().any(|event| {
                event.offset as usize >= frames || event.index as usize >= self.defaults.len()
            })
            || events
                .windows(2)
                .any(|pair| pair[0].offset > pair[1].offset)
        {
            return Err(Error::Input(InputError::Events));
        }
        if durations.len() > EVENT_CAPACITY as usize
            || durations.iter().any(|event| {
                event.offset as usize >= frames
                    || event.index as usize >= self.selected.len()
                    || self.selected[event.index as usize] == usize::MAX
            })
            || durations
                .windows(2)
                .any(|pair| pair[0].offset > pair[1].offset)
        {
            return Err(Error::Input(InputError::Durations));
        }
        if frames == 0 {
            return Ok(ProcessStats::default());
        }
        with_fp_environment(|| self.process_inner(inputs, outputs, events, durations, frames))
    }

    fn process_inner(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        events: &[Event],
        durations: &[Event],
        frames: usize,
    ) -> Result<ProcessStats, Error> {
        let mut stats = ProcessStats::default();
        for index in 0..self.ramps.len() {
            let parameter = self.ramps[index].index;
            let mut word = self.ramps[index].target;
            let mut duration_word = self.ramps[index].duration_target;
            let mut duration_at = 0;
            let mut at = 0;
            let mut changed = false;
            for frame in 0..frames {
                while at < events.len() && events[at].offset as usize == frame {
                    if events[at].index == parameter {
                        word = events[at].value.to_bits();
                    }
                    at += 1;
                }
                while duration_at < durations.len()
                    && durations[duration_at].offset as usize == frame
                {
                    if durations[duration_at].index == parameter {
                        duration_word = durations[duration_at].value.to_bits();
                    }
                    duration_at += 1;
                }
                self.targets[frame] = f32::from_bits(word);
                self.durations[frame] = f32::from_bits(duration_word);
                changed |= word != self.ramps[index].target
                    || duration_word != self.ramps[index].duration_target;
            }
            if self.ramps[index].idle && !changed {
                let value = f32::from_bits(self.ramps[index].current);
                self.ramps[index].values[..frames].fill(value);
                self.ramps[index].flags[..frames].fill(1.0);
            } else {
                let id = self.ramps[index].id;
                self.before(Stage::Ramp, id, 0)?;
                stats.ramp_calls += 1;
                stats.ramp_frames += frames as u32;
                let ramp = &mut self.ramps[index];
                let status = ramp.instance.process_channels(
                    &[&self.targets[..frames], &self.durations[..frames]],
                    &mut [&mut ramp.values[..frames], &mut ramp.flags[..frames]],
                );
                self.after(Stage::Ramp, id, status, 0)?;
                #[cfg(test)]
                if let Some((r, f)) = self.test_protocol {
                    if r == index && f < frames {
                        self.ramps[index].flags[f] = 2.0;
                    }
                }
                for frame in 0..frames {
                    if !protocol(
                        self.ramps[index].values[frame].to_bits(),
                        self.ramps[index].flags[frame].to_bits(),
                    ) {
                        return Err(self.error(Stage::Protocol, id, 78, 0));
                    }
                }
                self.ramps[index].idle =
                    self.ramps[index].flags[frames - 1].to_bits() == 0x3f800000;
            }
            self.ramps[index].target = word;
            self.ramps[index].duration_target = duration_word;
            self.ramps[index].current = self.ramps[index].values[frames - 1].to_bits();
        }
        let mut next = 0;
        let mut start = 0;
        let mut count = 0;
        for frame in 0..frames {
            let begin = next;
            while next < events.len() && events[next].offset as usize == frame {
                next += 1;
            }
            let unselected = events[begin..next]
                .iter()
                .filter(|event| self.selected[event.index as usize] == usize::MAX)
                .count();
            let generated = self
                .ramps
                .iter()
                .filter(|r| Self::changes(r, frame))
                .count();
            let frame_count = unselected + generated;
            if frame_count > self.event_capacity {
                if start < frame {
                    self.flush(inputs, outputs, start, frame, count, &mut stats)?;
                }
                count = 0;
                for event in &events[begin..next] {
                    if self.selected[event.index as usize] == usize::MAX {
                        self.setter(event.index, event.value, &mut stats)?;
                    }
                }
                for index in 0..self.ramps.len() {
                    if Self::changes(&self.ramps[index], frame) {
                        self.setter(
                            self.ramps[index].index,
                            self.ramps[index].values[frame],
                            &mut stats,
                        )?;
                    }
                }
                self.flush(inputs, outputs, frame, frame + 1, 0, &mut stats)?;
                stats.dense_frames += 1;
                start = frame + 1;
            } else {
                if count + frame_count > self.event_capacity {
                    self.flush(inputs, outputs, start, frame, count, &mut stats)?;
                    start = frame;
                    count = 0;
                }
                for event in &events[begin..next] {
                    if self.selected[event.index as usize] == usize::MAX {
                        self.events[count] = Event {
                            offset: (frame - start) as u32,
                            ..*event
                        };
                        count += 1;
                    }
                }
                for ramp in &self.ramps {
                    if Self::changes(ramp, frame) {
                        self.events[count] = Event {
                            offset: (frame - start) as u32,
                            index: ramp.index,
                            value: ramp.values[frame],
                        };
                        count += 1;
                    }
                }
            }
        }
        if start < frames {
            self.flush(inputs, outputs, start, frames, count, &mut stats)?;
        }
        for ramp in &mut self.ramps {
            ramp.previous = Some(ramp.values[frames - 1].to_bits());
        }
        for event in events {
            if self.selected[event.index as usize] == usize::MAX {
                self.committed[event.index as usize] = event.value.to_bits();
            }
        }
        Ok(stats)
    }

    fn changes(ramp: &Ramp<'_>, frame: usize) -> bool {
        let previous = if frame == 0 {
            ramp.previous
        } else {
            Some(ramp.values[frame - 1].to_bits())
        };
        previous != Some(ramp.values[frame].to_bits())
    }

    fn setter(&mut self, index: u32, value: f32, stats: &mut ProcessStats) -> Result<(), Error> {
        self.before(Stage::Setter, index, stats.frames)?;
        stats.setter_calls += 1;
        let status = self.target.set_param(index, value);
        self.after(Stage::Setter, index, status, stats.frames)
    }

    fn flush(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        start: usize,
        end: usize,
        count: usize,
        stats: &mut ProcessStats,
    ) -> Result<(), Error> {
        self.before(Stage::Target, 0, stats.frames)?;
        stats.target_calls += 1;
        let status = dispatch_target(
            &mut self.target,
            inputs,
            outputs,
            start,
            end,
            &self.events[..count],
            self.dispatch,
        );
        self.after(Stage::Target, 0, status, stats.frames)?;
        stats.frames += (end - start) as u32;
        Ok(())
    }

    pub fn reset(&mut self) -> Result<(), Error> {
        with_fp_environment(|| self.recover(None))
    }

    pub fn prepare(&mut self, sample_rate: u32, max_frames: u32) -> Result<(), Error> {
        if !(8000..=192000).contains(&sample_rate) {
            return Err(Error::Input(InputError::Rate));
        }
        if !(1..=self.allocated_frames).contains(&max_frames) {
            return Err(Error::Input(InputError::Frames));
        }
        with_fp_environment(|| self.recover(Some((sample_rate, max_frames))))
    }

    fn recover(&mut self, prepare: Option<(u32, u32)>) -> Result<(), Error> {
        self.poisoned = true;
        for index in 0..self.defaults.len() {
            self.recovery_words[index] = if prepare.is_some() || self.selected[index] != usize::MAX
            {
                self.defaults[index]
            } else {
                self.committed[index]
            };
        }
        self.before(Stage::TargetReset, 0, 0)?;
        let status = if let Some((rate, frames)) = prepare {
            self.target.prepare(rate as f32, frames)
        } else {
            self.target.reset()
        };
        self.after(Stage::TargetReset, 0, status, 0)?;
        for index in 0..self.defaults.len() {
            self.before(Stage::RestoreParameter, index as u32, 0)?;
            let status = self
                .target
                .set_param(index as u32, f32::from_bits(self.recovery_words[index]));
            self.after(Stage::RestoreParameter, index as u32, status, 0)?;
        }
        for index in 0..self.ramps.len() {
            let id = self.ramps[index].id;
            self.before(Stage::RampReset, id, 0)?;
            let status = if let Some((rate, frames)) = prepare {
                self.ramps[index].instance.prepare(rate as f32, frames)
            } else {
                self.ramps[index].instance.reset()
            };
            self.after(Stage::RampReset, id, status, 0)?;
            self.before(Stage::RampPrime, id, 0)?;
            let default = f32::from_bits(self.ramps[index].default);
            let mut value = [0.0];
            let mut flag = [0.0];
            let status = self.ramps[index]
                .instance
                .process_channels(&[&[default], &[0.0]], &mut [&mut value, &mut flag]);
            self.after(Stage::RampPrime, id, status, 0)?;
            if !protocol(value[0].to_bits(), flag[0].to_bits()) || flag[0].to_bits() != 0x3f800000 {
                return Err(self.error(Stage::Protocol, id, 78, 0));
            }
            self.ramps[index].values.fill(value[0]);
            self.ramps[index].flags.fill(1.0);
            self.ramps[index].current = value[0].to_bits();
        }
        for ramp in &mut self.ramps {
            ramp.target = ramp.default;
            ramp.duration_target = (ramp.duration as f32).to_bits();
            ramp.previous = None;
            ramp.idle = ramp.duration == 0;
        }
        self.committed.copy_from_slice(&self.recovery_words);
        if let Some((rate, frames)) = prepare {
            self.config.sample_rate = rate;
            self.config.max_frames = frames;
        }
        self.poisoned = false;
        Ok(())
    }

    #[cfg(test)]
    pub fn test_capacity(&mut self, capacity: usize) {
        assert!(capacity > 0 && capacity <= self.events.len());
        self.event_capacity = capacity;
    }
    #[cfg(test)]
    pub fn test_fault(&mut self, ordinal: Option<(usize, bool)>) {
        self.test_attempts = 0;
        self.test_fault = ordinal;
    }
    #[cfg(test)]
    pub fn test_attempts(&self) -> usize {
        self.test_attempts
    }
    #[cfg(test)]
    pub fn test_corrupt_protocol(&mut self, where_: Option<(usize, usize)>) {
        self.test_protocol = where_;
    }
    #[cfg(test)]
    pub fn test_host(
        &self,
    ) -> (
        Vec<u32>,
        Vec<u32>,
        Vec<(u32, u32, u32, Option<u32>, bool)>,
        u32,
        u32,
        usize,
    ) {
        (
            self.committed.clone(),
            self.recovery_words.clone(),
            self.ramps
                .iter()
                .map(|r| (r.target, r.duration_target, r.current, r.previous, r.idle))
                .collect(),
            self.config.sample_rate,
            self.config.max_frames,
            self.event_capacity,
        )
    }
    #[cfg(test)]
    pub fn test_state(&self) -> (Vec<u32>, Vec<Vec<u32>>) {
        (
            self.target.state_bits().to_vec(),
            self.ramps
                .iter()
                .map(|r| r.instance.state_bits().to_vec())
                .collect(),
        )
    }
}
