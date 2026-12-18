use crate::backend::{EVENT_BYTES, EVENT_CAPACITY, EVENT_REQUIREMENTS_BYTES, MAX_FRAMES};
use crate::rate_profile::NativeRateProfile;
use crate::ir::{Program, MAX_CHANNELS, MAX_EXACT_STATE_BYTES};
use std::ffi::{c_char, c_void};
use std::fs;
use std::path::Path;

mod group_completion;
mod host_time;
mod resource_checkpoint;
pub mod resource_session;
mod retirement;
pub mod sample_bank;
pub mod scratch;
pub use group_completion::{GroupCompletionInstance, GroupCompletionModule, GroupRetirementError,
    GroupRetirementResult, GroupRetirementTarget, ProcessVoiceGroupUntil, VoiceReport};
pub use host_time::{HostTimeInstance, HostTimeModule, HostTimeProjectionError, HostTimeRequirements,
                    HostTimeRow, HostTimeSegment};
pub use retirement::{ProcessEventsUntilCompletion, ProcessStereoEventsUntilCompletion,
    ProcessStereoUntilCompletion, ProcessUntilCompletion, RetirementError, RetirementExports,
    RetirementInstance, RetirementModule, RetirementResult, StereoRetirementModule};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Requirements {
    pub abi_version: u32,
    pub struct_size: u32,
    pub state_bytes: u32,
    pub state_align: u32,
    pub parameter_count: u32,
    pub input_count: u32,
    pub output_count: u32,
    pub max_frames: u32,
    pub latency_frames: u32,
    pub scratch_bytes: u32,
    pub minimum_sample_rate: u32,
    pub maximum_sample_rate: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    pub offset: u32,
    pub index: u32,
    pub value: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EventRequirements {
    pub version: u32,
    pub struct_size: u32,
    pub event_size: u32,
    pub event_align: u32,
    pub capacity: u32,
}

pub const REQUIREMENTS_BYTES: u32 = 48;

const _: () = assert!(
    std::mem::size_of::<Requirements>() == REQUIREMENTS_BYTES as usize
        && std::mem::align_of::<Requirements>() == 4
);
const _: () = assert!(
    std::mem::size_of::<EventRequirements>() == EVENT_REQUIREMENTS_BYTES as usize
        && std::mem::align_of::<EventRequirements>() == 4
);
const _: () = assert!(
    std::mem::size_of::<Event>() == EVENT_BYTES as usize && std::mem::align_of::<Event>() == 4
);

pub type Query = unsafe extern "C" fn(*mut Requirements, u32) -> i32;
pub type QueryEvents = unsafe extern "C" fn(*mut EventRequirements, u32) -> i32;
pub type ProcessEvents =
    unsafe extern "C" fn(*mut u32, *const f32, *mut f32, u32, *const Event, u32) -> i32;
pub type Prepare = unsafe extern "C" fn(*mut u32, u32, f32, u32) -> i32;
pub type StateOp = unsafe extern "C" fn(*mut u32) -> i32;
pub type SetParam = unsafe extern "C" fn(*mut u32, u32, f32) -> i32;
pub type Process = unsafe extern "C" fn(*mut u32, *const f32, *mut f32, u32) -> i32;
pub type ProcessChannels = unsafe extern "C" fn(*mut u32, *const *const f32, *const *mut f32, u32) -> i32;
pub type ProcessChannelsEvents =
    unsafe extern "C" fn(*mut u32, *const *const f32, *const *mut f32, u32, *const Event, u32) -> i32;

unsafe extern "C" fn refuse_mono_process(_: *mut u32, _: *const f32, _: *mut f32, _: u32) -> i32 {
    1
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

#[derive(Clone, Copy)]
pub struct Exports {
    pub query: Query,
    pub prepare: Prepare,
    pub reset: StateOp,
    pub release: StateOp,
    pub set_param: SetParam,
    pub process: Process,
    pub query_events: Option<QueryEvents>,
    pub process_events: Option<ProcessEvents>,
    pub completion_info: Option<QueryCompletion>,
    pub completion_read: Option<ReadCompletion>,
    pub process_channels: Option<ProcessChannels>,
    pub process_channels_events: Option<ProcessChannelsEvents>,
}

pub struct Module {
    handle: *mut c_void,
    requirements: Requirements,
    event_requirements: Option<EventRequirements>,
    exports: Exports,
    completion: Option<CompletionInfo>,
    _completion_file: Option<fs::File>,
}

impl Module {
    pub fn rate_profile(&self) -> NativeRateProfile {
        if self.requirements.minimum_sample_rate == 1000 && self.requirements.maximum_sample_rate == 1280000 {
            NativeRateProfile::Vst3WideV1
        } else {
            NativeRateProfile::NativeV1
        }
    }

    pub fn requirements(&self) -> Requirements {
        self.requirements
    }

    pub fn event_requirements(&self) -> Option<EventRequirements> {
        self.event_requirements
    }

    pub unsafe fn exports(&self) -> Exports {
        self.exports
    }

    #[cfg(windows)]
    pub unsafe fn load(path: &Path) -> Result<Self, String> {
        unsafe { Self::load_inner(path, false) }
    }

    #[cfg(windows)]
    unsafe fn load_inner(path: &Path, completion: bool) -> Result<Self, String> {
        unsafe { Self::load_inner_with_rate_profile(path, completion, NativeRateProfile::NativeV1) }
    }

    #[cfg(windows)]
    pub unsafe fn load_with_rate_profile(path: &Path, profile: NativeRateProfile) -> Result<Self, String> {
        unsafe { Self::load_inner_with_rate_profile(path, false, profile) }
    }

    #[cfg(windows)]
    unsafe fn load_inner_with_rate_profile(path: &Path, completion: bool, profile: NativeRateProfile) -> Result<Self, String> {
        unsafe { Self::load_inner_for_family(path, completion, profile, false) }
    }

    #[cfg(windows)]
    unsafe fn load_inner_for_family(path: &Path, completion: bool, profile: NativeRateProfile, voice_reports: bool) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        if path.extension().is_none() {
            return Err(format!(
                "{} has no file extension; LoadLibraryW would load {}.dll instead",
                path.display(),
                path.display()
            ));
        }
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        if !completion {
            let names = crate::backend::image_export_names(&fs::read(&path).map_err(|e| e.to_string())?)?;
            let host_time = names.iter().any(|name| name == "aud_query_host_time_v1" || name == "aud_process_host_time_events_v1");
            let sample_bank = names.iter().any(|name| name == "aud_query_sample_bank_v1" || name == "aud_process_sample_bank_events_v1");
            if host_time && sample_bank {
                return Err("native DLL mixes host-time and sample-bank exports".into());
            }
            if host_time {
                return Err("host-time modules require the explicit admitted loader".into());
            }
            if names.iter().any(|name| name == "aud_completion_info_v1" || name == "aud_completion_read_v1") {
                return Err("completion modules require exact admitted load_completion before preparation".into());
            }
            if sample_bank {
                return Err("sample bank modules require the explicit admitted loader".into());
            }
            if !voice_reports && names.iter().any(|name| {
                crate::backend::group_completion::PROCESSING.contains(&name.as_str())
                    || name == crate::backend::group_completion::UNTIL
            }) {
                return Err("voice completion modules require the explicit admitted loader".into());
            }
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            return Err(format!(
                "LoadLibraryW {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        let find = |name: &[u8]| -> Result<*mut c_void, String> {
            let p = unsafe { GetProcAddress(handle, name.as_ptr().cast()) };
            if p.is_null() {
                Err(format!("missing export {}", String::from_utf8_lossy(name.strip_suffix(b"\0").unwrap_or(name))))
            } else {
                Ok(p)
            }
        };
        let result = (|| {
            let query: Query = unsafe { std::mem::transmute(find(b"aud_query\0")?) };
            let prepare: Prepare = unsafe { std::mem::transmute(find(b"aud_prepare\0")?) };
            let reset: StateOp = unsafe { std::mem::transmute(find(b"aud_reset\0")?) };
            let release: StateOp = unsafe { std::mem::transmute(find(b"aud_release\0")?) };
            let set_param: SetParam = unsafe { std::mem::transmute(find(b"aud_set_param\0")?) };
            let mut requirements = Requirements::default();
            let status = unsafe { query(&mut requirements, REQUIREMENTS_BYTES) };
            if status != 0
                || requirements.abi_version != 1
                || requirements.struct_size != REQUIREMENTS_BYTES
                || requirements.state_align != 4
                || !(16..=MAX_EXACT_STATE_BYTES as u32).contains(&requirements.state_bytes)
                || requirements.state_bytes % 4 != 0
                || requirements.max_frames != MAX_FRAMES
                || requirements.parameter_count > 1024
                || requirements.input_count as usize > MAX_CHANNELS
                || !(1..=MAX_CHANNELS).contains(&(requirements.output_count as usize))
                || requirements.scratch_bytes != 0
                || requirements.latency_frames != 0
                || requirements.minimum_sample_rate != profile.minimum_hz()
                || requirements.maximum_sample_rate != profile.maximum_hz()
            {
                return Err(format!("unsupported module requirements: {requirements:?}"));
            }
            let mono = requirements.input_count <= 1 && requirements.output_count == 1;
            let (process_name, events_name, foreign): (&[u8], &[u8], [&[u8]; 2]) = if voice_reports {
                (b"aud_process_voice_group_v1\0", b"aud_process_voice_group_events_v1\0", [b"aud_process_channels\0", b"aud_process_channels_events\0"])
            } else if mono {
                (b"aud_process\0", b"aud_process_events\0", [b"aud_process_channels\0", b"aud_process_channels_events\0"])
            } else {
                (b"aud_process_channels\0", b"aud_process_channels_events\0", [b"aud_process\0", b"aud_process_events\0"])
            };
            if let Some(name) = foreign.iter().find(|name| find(name).is_ok()) {
                let count = |n: u32, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
                return Err(format!(
                    "a module with {} and {} must not export {}",
                    count(requirements.input_count, "input"),
                    count(requirements.output_count, "output"),
                    String::from_utf8_lossy(&name[..name.len() - 1])
                ));
            }
            let process = find(process_name)?;
            let events = match (find(b"aud_query_events\0"), find(events_name)) {
                (Ok(q), Ok(p)) => {
                    let query_events: QueryEvents = unsafe { std::mem::transmute(q) };
                    let process_events = p;
                    let mut e = EventRequirements::default();
                    let status = unsafe { query_events(&mut e, EVENT_REQUIREMENTS_BYTES) };
                    if status != 0
                        || e.version != 1
                        || e.struct_size != EVENT_REQUIREMENTS_BYTES
                        || e.event_size != EVENT_BYTES
                        || e.event_align != 4
                        || e.capacity == 0
                        || e.capacity > EVENT_CAPACITY
                    {
                        return Err(format!("unsupported event requirements: {e:?}"));
                    }
                    Some((e, query_events, process_events))
                }
                (Err(_), Err(_)) => None,
                _ => return Err("module exports only half of the event extension".into()),
            };
            Ok((
                requirements,
                query,
                prepare,
                reset,
                release,
                set_param,
                process,
                events,
            ))
        })();
        match result {
            Ok((requirements, query, prepare, reset, release, set_param, process, events)) => {
                let mono = requirements.input_count <= 1 && requirements.output_count == 1;
                let exports = if mono {
                    Exports {
                        query,
                        prepare,
                        reset,
                        release,
                        set_param,
                        process: unsafe { std::mem::transmute::<*mut c_void, Process>(process) },
                        query_events: events.map(|(_, q, _)| q),
                        process_events: events.map(|(_, _, p)| unsafe { std::mem::transmute::<*mut c_void, ProcessEvents>(p) }),
                        completion_info: None,
                        completion_read: None,
                        process_channels: None,
                        process_channels_events: None,
                    }
                } else {
                    Exports {
                        query,
                        prepare,
                        reset,
                        release,
                        set_param,
                        process: refuse_mono_process,
                        query_events: events.map(|(_, q, _)| q),
                        process_events: None,
                        completion_info: None,
                        completion_read: None,
                        process_channels: Some(unsafe { std::mem::transmute::<*mut c_void, ProcessChannels>(process) }),
                        process_channels_events: events
                            .map(|(_, _, p)| unsafe { std::mem::transmute::<*mut c_void, ProcessChannelsEvents>(p) }),
                    }
                };
                Ok(Self {
                    handle,
                    requirements,
                    event_requirements: events.map(|(e, _, _)| e),
                    completion: None,
                    _completion_file: None,
                    exports,
                })
            }
            Err(e) => {
                unsafe {
                    FreeLibrary(handle);
                }
                Err(e)
            }
        }
    }

    #[cfg(not(windows))]
    pub unsafe fn load(_: &Path) -> Result<Self, String> {
        Err("native loader supports Windows x64 only".into())
    }

    #[cfg(not(windows))]
    pub unsafe fn load_with_rate_profile(_: &Path, _: NativeRateProfile) -> Result<Self, String> {
        Err("native loader supports Windows x64 only".into())
    }

    pub fn completion_info(&self) -> Option<CompletionInfo> { self.completion }

    #[cfg(windows)]
    pub unsafe fn load_completion(path: &Path, program: &Program, admission: &crate::backend::CompletionAdmission) -> Result<Self, String> {
        use std::os::windows::fs::OpenOptionsExt;
        use std::io::Read;
        crate::backend::admit_completion(program)?;
        if admission.ir != admission.backend.lower_binding(program, admission.scheduled)? || admission.binding != crate::backend::completion_binding(program) {
            return Err("completion Program/metadata does not match exact artifact admission".into());
        }
        if path.extension().is_none() { return Err("completion DLL requires an explicit extension".into()); }
        let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&canonical).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes != admission.image { return Err("completion DLL bytes differ from exact artifact admission".into()); }
        let expected_exports = if admission.backend.events { &crate::backend::COMPLETION_EVENT_EXPORTS[..] } else { &crate::backend::COMPLETION_ORDINARY_EXPORTS[..] };
        crate::backend::audit_image(&canonical, expected_exports)?;
        let mut module = unsafe { Self::load_inner(&canonical, true)? };
        let r = module.requirements;
        if r.state_bytes as usize != program.state_bytes() || r.parameter_count as usize != program.params.len() || r.input_count != 0 || module.event_requirements.is_some() != admission.backend.events {
            return Err("completion requirements/family differ from exact Program admission".into());
        }
        let q = unsafe { GetProcAddress(module.handle, b"aud_completion_info_v1\0".as_ptr().cast()) };
        let read = unsafe { GetProcAddress(module.handle, b"aud_completion_read_v1\0".as_ptr().cast()) };
        if q.is_null() || read.is_null() { return Err("completion extension pair missing".into()); }
        let query: QueryCompletion = unsafe { std::mem::transmute(q) };
        let read: ReadCompletion = unsafe { std::mem::transmute(read) };
        let mut info = CompletionInfo::default();
        let status = unsafe { query(&mut info, 24) };
        let c = program.completion.as_ref().unwrap();
        let expected = CompletionInfo { version: 1, record_bytes: 16, observation_count: 1, on_parameter: c.on_parameter as u32, off_parameter: c.off_parameter as u32, reserved: 0 };
        if status != 0 || info != expected { return Err("completion Info differs from exact Program binding".into()); }
        module.exports.completion_info = Some(query);
        module.exports.completion_read = Some(read);
        module.completion = Some(info);
        module._completion_file = Some(file);
        Ok(module)
    }

    #[cfg(not(windows))]
    pub unsafe fn load_completion(_: &Path, _: &Program, _: &crate::backend::CompletionAdmission) -> Result<Self, String> { Err("native completion loader supports Windows x64 only".into()) }

    pub fn instance(&self, sample_rate: f32, max_frames: u32) -> Result<Instance<'_>, String> {
        let lowest = self.requirements.minimum_sample_rate as f32;
        let highest = self.requirements.maximum_sample_rate as f32;
        if !self.rate_profile().contains_f32_bits(sample_rate.to_bits()) {
            return Err(format!("sample rate {sample_rate} is outside the module's range {lowest}-{highest}"));
        }
        let mut memory = vec![0u32; self.requirements.state_bytes as usize / 4];
        let status = unsafe {
            (self.exports.prepare)(
                memory.as_mut_ptr(),
                self.requirements.state_bytes,
                sample_rate,
                max_frames,
            )
        };
        if status != 0 {
            return Err(format!("prepare rejected sample_rate={sample_rate}, max_frames={max_frames}: status {status}"));
        }
        Ok(Instance {
            module: self,
            memory,
            max_frames,
        })
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            FreeLibrary(self.handle);
        }
    }
}

pub struct Instance<'a> {
    module: &'a Module,
    memory: Vec<u32>,
    max_frames: u32,
}

pub struct InstanceCheckpoint<'a> {
    module: &'a Module,
    memory: Vec<u32>,
    max_frames: u32,
}

impl InstanceCheckpoint<'_> {
    pub fn state_bytes(&self) -> usize {
        self.memory.len() * std::mem::size_of::<u32>()
    }

    pub fn max_frames(&self) -> u32 {
        self.max_frames
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    ModuleMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointImportError {
    Length,
    Header,
    SampleRate,
    Frames,
}

impl std::fmt::Display for CheckpointImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Length => "checkpoint state word count differs from the loaded module",
            Self::Header => "checkpoint native header differs from the loaded module",
            Self::SampleRate => "checkpoint sample rate is outside the module range",
            Self::Frames => "checkpoint frame capacity is outside the module range",
        })
    }
}

impl std::error::Error for CheckpointImportError {}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("checkpoint belongs to a different loaded module")
    }
}

impl std::error::Error for CheckpointError {}

impl<'a> Instance<'a> {
    pub fn belongs_to(&self, module: &Module) -> bool {
        std::ptr::eq(self.module, module)
    }

    pub unsafe fn import_checkpoint_words(&self, words: &[u32]) -> Result<InstanceCheckpoint<'a>, CheckpointImportError> {
        if words.len() != self.memory.len() {
            return Err(CheckpointImportError::Length);
        }
        if words[0] != crate::backend::MAGIC || words[3] != self.memory[3] {
            return Err(CheckpointImportError::Header);
        }
        let requirements = self.module.requirements;
        if words[1] == 0 || words[1] > requirements.max_frames {
            return Err(CheckpointImportError::Frames);
        }
        let low = (requirements.minimum_sample_rate as f32).to_bits();
        let high = (requirements.maximum_sample_rate as f32).to_bits();
        if !(low..=high).contains(&words[2]) {
            return Err(CheckpointImportError::SampleRate);
        }
        Ok(InstanceCheckpoint { module: self.module, memory: words.to_vec(), max_frames: words[1] })
    }

    pub fn checkpoint(&self) -> InstanceCheckpoint<'a> {
        InstanceCheckpoint {
            module: self.module,
            memory: self.memory.clone(),
            max_frames: self.max_frames,
        }
    }

    pub fn restore_checkpoint(&mut self, checkpoint: &InstanceCheckpoint<'_>) -> Result<(), CheckpointError> {
        if !std::ptr::eq(self.module, checkpoint.module) {
            return Err(CheckpointError::ModuleMismatch);
        }
        self.memory.copy_from_slice(&checkpoint.memory);
        self.max_frames = checkpoint.max_frames;
        Ok(())
    }

    pub fn process(&mut self, input: Option<&[f32]>, output: &mut [f32]) -> i32 {
        if self.module.exports.process_channels.is_some() {
            return 1;
        }
        if output.len() > self.max_frames as usize {
            return 2;
        }
        let pointer = if self.module.requirements.input_count == 1 && !output.is_empty() {
            match input {
                Some(v) if v.len() == output.len() => v.as_ptr(),
                _ => return 3,
            }
        } else {
            std::ptr::null()
        };
        unsafe {
            (self.module.exports.process)(
                self.memory.as_mut_ptr(),
                pointer,
                output.as_mut_ptr(),
                output.len() as u32,
            )
        }
    }

    pub fn process_in_place(&mut self, buffer: &mut [f32]) -> i32 {
        if self.module.exports.process_channels.is_some() {
            return 1;
        }
        if buffer.len() > self.max_frames as usize {
            return 2;
        }
        let samples = buffer.as_mut_ptr();
        unsafe {
            (self.module.exports.process)(
                self.memory.as_mut_ptr(),
                samples.cast_const(),
                samples,
                buffer.len() as u32,
            )
        }
    }

    pub fn process_events(&mut self, input: Option<&[f32]>, output: &mut [f32], events: &[Event]) -> i32 {
        let Some(process_events) = self.module.exports.process_events else {
            return 1;
        };
        if output.len() > self.max_frames as usize {
            return 2;
        }
        if events.len() > u32::MAX as usize {
            return 4;
        }
        let pointer = if self.module.requirements.input_count == 1 && !output.is_empty() {
            match input {
                Some(v) if v.len() == output.len() => v.as_ptr(),
                _ => return 3,
            }
        } else {
            std::ptr::null()
        };
        unsafe {
            process_events(
                self.memory.as_mut_ptr(),
                pointer,
                output.as_mut_ptr(),
                output.len() as u32,
                events.as_ptr(),
                events.len() as u32,
            )
        }
    }

    pub fn process_events_in_place(&mut self, buffer: &mut [f32], events: &[Event]) -> i32 {
        let Some(process_events) = self.module.exports.process_events else {
            return 1;
        };
        if buffer.len() > self.max_frames as usize {
            return 2;
        }
        if events.len() > u32::MAX as usize {
            return 4;
        }
        let samples = buffer.as_mut_ptr();
        unsafe {
            process_events(
                self.memory.as_mut_ptr(),
                samples.cast_const(),
                samples,
                buffer.len() as u32,
                events.as_ptr(),
                events.len() as u32,
            )
        }
    }

    pub fn process_events_by_splitting(&mut self, input: Option<&[f32]>, output: &mut [f32], events: &[Event]) -> i32 {
        if self.module.exports.process_channels.is_some() {
            return 1;
        }
        if output.len() > self.max_frames as usize {
            return 2;
        }
        if events.len() > EVENT_CAPACITY as usize {
            return 4;
        }
        let mut previous = 0;
        for event in events {
            if event.offset as usize >= output.len()
                || event.offset < previous
                || event.index >= self.module.requirements.parameter_count
            {
                return 4;
            }
            previous = event.offset;
        }
        let input = if self.module.requirements.input_count == 1 && !output.is_empty() {
            match input {
                Some(v) if v.len() == output.len() => Some(v),
                _ => return 3,
            }
        } else {
            None
        };
        let mut start = 0;
        let mut next = 0;
        while start < output.len() {
            while next < events.len() && events[next].offset as usize == start {
                let status = self.set_param(events[next].index, events[next].value);
                if status != 0 {
                    return status;
                }
                next += 1;
            }
            let end = events.get(next).map_or(output.len(), |e| e.offset as usize);
            let status = self.process(input.map(|v| &v[start..end]), &mut output[start..end]);
            if status != 0 {
                return status;
            }
            start = end;
        }
        0
    }

    pub fn channels(&self) -> (usize, usize) {
        let r = self.module.requirements;
        (r.input_count as usize, r.output_count as usize)
    }

    fn channel_frames(&self, inputs: &[&[f32]], outputs: &[&mut [f32]]) -> Result<usize, i32> {
        let (ins, outs) = self.channels();
        if inputs.len() != ins || outputs.len() != outs {
            return Err(3);
        }
        let frames = outputs[0].len();
        if frames > self.max_frames as usize {
            return Err(2);
        }
        if inputs.iter().any(|v| v.len() != frames) || outputs.iter().any(|v| v.len() != frames) {
            return Err(3);
        }
        Ok(frames)
    }

    pub fn process_channels(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]) -> i32 {
        let frames = match self.channel_frames(inputs, outputs) {
            Ok(frames) => frames,
            Err(status) => return status,
        };
        let Some(process) = self.module.exports.process_channels else {
            return self.process(inputs.first().copied(), outputs[0]);
        };
        let (ins, outs) = channel_pointers(inputs, outputs, 0);
        unsafe { process(self.memory.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), frames as u32) }
    }

    pub fn process_channels_events(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], events: &[Event]) -> i32 {
        let frames = match self.channel_frames(inputs, outputs) {
            Ok(frames) => frames,
            Err(status) => return status,
        };
        if events.len() > u32::MAX as usize {
            return 4;
        }
        let Some(process) = self.module.exports.process_channels_events else {
            if self.module.exports.process_channels.is_some() {
                return 1;
            }
            return self.process_events(inputs.first().copied(), outputs[0], events);
        };
        let (ins, outs) = channel_pointers(inputs, outputs, 0);
        unsafe {
            process(
                self.memory.as_mut_ptr(),
                ins.as_ptr(),
                outs.as_ptr(),
                frames as u32,
                events.as_ptr(),
                events.len() as u32,
            )
        }
    }

    pub fn process_channels_events_by_splitting(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], events: &[Event]) -> i32 {
        let frames = match self.channel_frames(inputs, outputs) {
            Ok(frames) => frames,
            Err(status) => return status,
        };
        let Some(process) = self.module.exports.process_channels else {
            return self.process_events_by_splitting(inputs.first().copied(), outputs[0], events);
        };
        if events.len() > EVENT_CAPACITY as usize {
            return 4;
        }
        let mut previous = 0;
        for event in events {
            if event.offset as usize >= frames || event.offset < previous || event.index >= self.module.requirements.parameter_count {
                return 4;
            }
            previous = event.offset;
        }
        let mut start = 0;
        let mut next = 0;
        while start < frames {
            while next < events.len() && events[next].offset as usize == start {
                let status = self.set_param(events[next].index, events[next].value);
                if status != 0 {
                    return status;
                }
                next += 1;
            }
            let end = events.get(next).map_or(frames, |e| e.offset as usize);
            let (ins, outs) = channel_pointers(inputs, outputs, start);
            let status = unsafe { process(self.memory.as_mut_ptr(), ins.as_ptr(), outs.as_ptr(), (end - start) as u32) };
            if status != 0 {
                return status;
            }
            start = end;
        }
        0
    }

    pub fn set_param(&mut self, index: u32, value: f32) -> i32 {
        unsafe { (self.module.exports.set_param)(self.memory.as_mut_ptr(), index, value) }
    }
    pub fn reset(&mut self) -> i32 {
        unsafe { (self.module.exports.reset)(self.memory.as_mut_ptr()) }
    }
    pub fn prepare(&mut self, sample_rate: f32, max_frames: u32) -> i32 {
        let requirements = self.module.requirements;
        if !self.module.rate_profile().contains_f32_bits(sample_rate.to_bits()) {
            return 1;
        }
        let status = unsafe {
            (self.module.exports.prepare)(
                self.memory.as_mut_ptr(),
                requirements.state_bytes,
                sample_rate,
                max_frames,
            )
        };
        if status == 0 {
            self.max_frames = max_frames;
        }
        status
    }
    pub fn read_completion(&self) -> Result<CompletionRecord, i32> {
        let read = self.module.exports.completion_read.ok_or(1)?;
        let mut record = CompletionRecord::default();
        let status = unsafe { read(self.memory.as_ptr(), &mut record, 16) };
        if status == 0 { Ok(record) } else { Err(status) }
    }

    pub fn state_bits(&self) -> &[u32] {
        &self.memory
    }
    pub fn check_identity(&self, program: &Program, library: &Path) -> Result<(), String> {
        if program.inputs.len() != self.module.requirements.input_count as usize
            || program.outputs.len() != self.module.requirements.output_count as usize
        {
            return Err("the loaded module channel counts do not match the compiled program".into());
        }
        let expected = crate::backend::module_identity_for_rate_profile(program, self.module.rate_profile())?;
        if self.memory[3] != expected {
            return Err(format!(
                "the loaded module is not the compiled program: {} holds identity {:#010x}, {} has {:#010x}",
                library.display(),
                self.memory[3],
                program.name,
                expected
            ));
        }
        if !program.delays.is_empty() && self.memory.get(4).copied() != Some(program.state_bytes() as u32) {
            return Err(format!(
                "the loaded module is not the compiled program: {} holds state size {:?} in word 4, {} needs {}",
                library.display(),
                self.memory.get(4),
                program.name,
                program.state_bytes()
            ));
        }
        Ok(())
    }
    pub fn raw_state(&mut self) -> *mut u32 {
        self.memory.as_mut_ptr()
    }
}

fn channel_pointers(
    inputs: &[&[f32]],
    outputs: &mut [&mut [f32]],
    start: usize,
) -> ([*const f32; MAX_CHANNELS], [*mut f32; MAX_CHANNELS]) {
    let mut ins = [std::ptr::null(); MAX_CHANNELS];
    let mut outs = [std::ptr::null_mut(); MAX_CHANNELS];
    for (pointer, channel) in ins.iter_mut().zip(inputs) {
        *pointer = channel[start..].as_ptr();
    }
    for (pointer, channel) in outs.iter_mut().zip(outputs.iter_mut()) {
        *pointer = channel[start..].as_mut_ptr();
    }
    (ins, outs)
}

impl Drop for Instance<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.module.exports.release)(self.memory.as_mut_ptr());
        }
    }
}

pub fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) -> Result<(), String> {
    write_wav_channels(path, samples, 1, sample_rate)
}

pub fn encode_wav_channels(samples: &[f32], channels: u16, sample_rate: u32) -> Result<Vec<u8>, String> {
    if sample_rate == 0 {
        return Err("WAV sample rate must be positive".into());
    }
    if channels == 0 || samples.len() % channels as usize != 0 {
        return Err(format!("WAV data of {} samples is not whole frames of {channels} channels", samples.len()));
    }
    let block_align = channels.checked_mul(4).ok_or("WAV block alignment exceeds 16-bit bound")?;
    let byte_rate = sample_rate
        .checked_mul(u32::from(block_align))
        .ok_or("WAV byte rate exceeds 32-bit bound")?;
    let bytes = u32::try_from(samples.len())
        .ok()
        .and_then(|n| n.checked_mul(4))
        .ok_or("WAV data exceeds 32-bit bound")?;
    let extensible = channels > 2;
    let format_bytes: u32 = if extensible { 40 } else { 16 };
    let riff_size = bytes.checked_add(32 + format_bytes).ok_or("WAV RIFF size exceeds bound")?;
    let mut data = Vec::new();
    data.try_reserve_exact(bytes as usize + 80).map_err(|error| format!("cannot allocate WAV bytes: {error}"))?;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&riff_size.to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&format_bytes.to_le_bytes());
    data.extend_from_slice(&(if extensible { 0xFFFEu16 } else { 3u16 }).to_le_bytes());
    data.extend_from_slice(&channels.to_le_bytes());
    data.extend_from_slice(&sample_rate.to_le_bytes());
    data.extend_from_slice(&byte_rate.to_le_bytes());
    data.extend_from_slice(&block_align.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    if extensible {
        data.extend_from_slice(&22u16.to_le_bytes());
        data.extend_from_slice(&32u16.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    }
    data.extend_from_slice(b"fact");
    data.extend_from_slice(&4u32.to_le_bytes());
    data.extend_from_slice(&((samples.len() / channels as usize) as u32).to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for sample in samples {
        data.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(data)
}

pub fn write_wav_channels(path: &Path, samples: &[f32], channels: u16, sample_rate: u32) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static TEMPORARY: AtomicU64 = AtomicU64::new(0);
    let data = encode_wav_channels(samples, channels, sample_rate)?;
    let name = path.file_name().ok_or_else(|| format!("{}: WAV path has no file name", path.display()))?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut temporary = name.to_os_string();
    temporary.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary = path.with_file_name(temporary);
    let written = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(&data)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if let Err(e) = written {
        let _ = fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}


#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionInfo {
    pub version: u32,
    pub record_bytes: u32,
    pub observation_count: u32,
    pub on_parameter: u32,
    pub off_parameter: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionRecord {
    pub flags: u32,
    pub on_token_bits: u32,
    pub off_token_bits: u32,
    pub reserved: u32,
}

impl CompletionRecord {
    pub fn words(self) -> [u32; 4] { [self.flags, self.on_token_bits, self.off_token_bits, self.reserved] }
}

pub type QueryCompletion = unsafe extern "C" fn(*mut CompletionInfo, u32) -> i32;
pub type ReadCompletion = unsafe extern "C" fn(*const u32, *mut CompletionRecord, u32) -> i32;
const _: () = assert!(std::mem::size_of::<CompletionInfo>() == 24 && std::mem::align_of::<CompletionInfo>() == 4);
const _: () = assert!(std::mem::size_of::<CompletionRecord>() == 16 && std::mem::align_of::<CompletionRecord>() == 4);
