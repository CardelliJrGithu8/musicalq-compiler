use super::*;
use crate::backend::RetirementAdmission;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetirementResult {
    pub processed_frames: u32,
    pub consumed_events: u32,
    pub flags: u32,
    pub reserved: u32,
}

const _: () = assert!(
    std::mem::size_of::<RetirementResult>() == 16 && std::mem::align_of::<RetirementResult>() == 4
);

impl RetirementResult {
    pub fn retired(self) -> bool {
        self.flags == 1
    }
    pub fn words(self) -> [u32; 4] {
        [
            self.processed_frames,
            self.consumed_events,
            self.flags,
            self.reserved,
        ]
    }
    fn valid(self, frames: u32, events: &[Event]) -> bool {
        self.flags <= 1
            && self.reserved == 0
            && self.processed_frames <= frames
            && if self.retired() {
                self.processed_frames > 0
            } else {
                self.processed_frames == frames
            }
            && self.consumed_events as usize
                == events
                    .iter()
                    .take_while(|e| e.offset < self.processed_frames)
                    .count()
    }
}

pub type ProcessUntilCompletion = unsafe extern "C" fn(
    *mut u32,
    *const f32,
    *mut f32,
    u32,
    u32,
    u32,
    *mut RetirementResult,
    u32,
) -> i32;
pub type ProcessEventsUntilCompletion = unsafe extern "C" fn(
    *mut u32,
    *const f32,
    *mut f32,
    u32,
    *const Event,
    u32,
    u32,
    u32,
    *mut RetirementResult,
    u32,
) -> i32;

pub type ProcessStereoUntilCompletion = unsafe extern "C" fn(
    *mut u32,
    *const *const f32,
    *const *mut f32,
    u32,
    u32,
    u32,
    *mut RetirementResult,
    u32,
) -> i32;
pub type ProcessStereoEventsUntilCompletion = unsafe extern "C" fn(
    *mut u32,
    *const *const f32,
    *const *mut f32,
    u32,
    *const Event,
    u32,
    u32,
    u32,
    *mut RetirementResult,
    u32,
) -> i32;

#[derive(Clone, Copy)]
pub struct RetirementExports {
    pub base: Exports,
    pub process: ProcessUntilCompletion,
    pub process_events: Option<ProcessEventsUntilCompletion>,
}

pub struct RetirementModule {
    module: Module,
    process: ProcessUntilCompletion,
    process_events: Option<ProcessEventsUntilCompletion>,
}

pub struct StereoRetirementModule {
    module: Module,
    process: ProcessStereoUntilCompletion,
    process_events: Option<ProcessStereoEventsUntilCompletion>,
}

#[cfg(windows)]
unsafe fn find_retirement_export(module: &Module, name: &[u8]) -> Result<*mut c_void, String> {
    let pointer = GetProcAddress(module.handle, name.as_ptr().cast());
    if pointer.is_null() {
        Err("retirement extension export is missing".into())
    } else {
        Ok(pointer)
    }
}

impl RetirementModule {
    #[cfg(windows)]
    pub unsafe fn load(
        path: &Path,
        program: &Program,
        admission: &RetirementAdmission,
    ) -> Result<Self, String> {
        let module = load_retirement_family(path, program, admission, 1)?;
        let find = |name: &[u8]| find_retirement_export(&module, name);
        let process = std::mem::transmute::<_, ProcessUntilCompletion>(find(
            b"aud_process_until_completion_v1\0",
        )?);
        let process_events = if admission.backend.events {
            Some(std::mem::transmute::<_, ProcessEventsUntilCompletion>(
                find(b"aud_process_events_until_completion_v1\0")?,
            ))
        } else {
            None
        };
        Ok(Self {
            module,
            process,
            process_events,
        })
    }
}

#[cfg(windows)]
unsafe fn load_retirement_family(
    path: &Path,
    program: &Program,
    admission: &RetirementAdmission,
    outputs: u32,
) -> Result<Module, String> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    if program.outputs.len() != outputs as usize {
        return Err(
            "retirement Program output count differs from the selected loader family".into(),
        );
    }
    if admission.ir != admission.backend.lower_binding(program, admission.scheduled)?
        || admission.binding != crate::backend::retirement_binding(program)
    {
        return Err("retirement Program/IR binding differs from the exact build admission".into());
    }
    if path.extension().is_none() {
        return Err("retirement DLL requires an explicit extension".into());
    }
    let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&canonical)
        .map_err(|e| e.to_string())?;
    let mut image = Vec::new();
    file.read_to_end(&mut image).map_err(|e| e.to_string())?;
    if image != admission.image {
        return Err("retirement DLL bytes differ from the exact build admission".into());
    }
    let metadata =
        fs::read(canonical.with_extension("metadata.json")).map_err(|e| e.to_string())?;
    if metadata != admission.metadata {
        return Err("retirement metadata bytes differ from the exact build admission".into());
    }
    let expected = match (outputs, admission.backend.events) {
        (1, true) => &crate::backend::RETIREMENT_EVENT_EXPORTS[..],
        (1, false) => &crate::backend::RETIREMENT_ORDINARY_EXPORTS[..],
        (_, true) => &crate::backend::STEREO_RETIREMENT_EVENT_EXPORTS[..],
        (_, false) => &crate::backend::STEREO_RETIREMENT_ORDINARY_EXPORTS[..],
    };
    crate::backend::audit_image(&canonical, expected)?;
    let mut module = Module::load_inner(&canonical, true)?;
    let r = module.requirements;
    if r.abi_version != 1
        || r.struct_size != REQUIREMENTS_BYTES
        || r.state_bytes as usize != program.state_bytes()
        || r.state_align != 4
        || r.parameter_count as usize != program.params.len()
        || r.input_count != 0
        || r.output_count != outputs
        || r.max_frames != MAX_FRAMES
        || r.latency_frames != 0
        || r.scratch_bytes != 0
        || r.minimum_sample_rate != 8000
        || r.maximum_sample_rate != 192000
        || module.event_requirements.is_some() != admission.backend.events
    {
        return Err(
            "retirement requirements/family differ from the exact Program admission".into(),
        );
    }
    if let Some(e) = module.event_requirements {
        if e.capacity != EVENT_CAPACITY {
            return Err("retirement event capacity differs from the native contract".into());
        }
    }
    let find = |name: &[u8]| find_retirement_export(&module, name);
    let query: QueryCompletion = std::mem::transmute(find(b"aud_completion_info_v1\0")?);
    let read: ReadCompletion = std::mem::transmute(find(b"aud_completion_read_v1\0")?);
    let mut info = CompletionInfo::default();
    let c = program.completion.as_ref().unwrap();
    let expected = CompletionInfo {
        version: 1,
        record_bytes: 16,
        observation_count: 1,
        on_parameter: c.on_parameter as u32,
        off_parameter: c.off_parameter as u32,
        reserved: 0,
    };
    if query(&mut info, 24) != 0 || info != expected {
        return Err("retirement completion info differs from the exact Program admission".into());
    }
    module.exports.completion_info = Some(query);
    module.exports.completion_read = Some(read);
    module.completion = Some(info);
    module._completion_file = Some(file);
    Ok(module)
}

impl RetirementModule {
    #[cfg(not(windows))]
    pub unsafe fn load(_: &Path, _: &Program, _: &RetirementAdmission) -> Result<Self, String> {
        Err("native retirement loader supports Windows x64 only".into())
    }

    pub fn requirements(&self) -> Requirements {
        self.module.requirements()
    }
    pub fn event_requirements(&self) -> Option<EventRequirements> {
        self.module.event_requirements()
    }
    pub fn completion_info(&self) -> CompletionInfo {
        self.module.completion.unwrap()
    }
    pub unsafe fn exports(&self) -> RetirementExports {
        RetirementExports {
            base: self.module.exports,
            process: self.process,
            process_events: self.process_events,
        }
    }
    pub fn instance(
        &self,
        sample_rate: f32,
        max_frames: u32,
    ) -> Result<RetirementInstance<'_>, String> {
        Ok(RetirementInstance {
            owner: RetirementOwner::Mono(self),
            native: self.module.instance(sample_rate, max_frames)?,
            poisoned: false,
        })
    }
}

impl StereoRetirementModule {
    #[cfg(windows)]
    pub unsafe fn load(
        path: &Path,
        program: &Program,
        admission: &RetirementAdmission,
    ) -> Result<Self, String> {
        let module = load_retirement_family(path, program, admission, 2)?;
        let find = |name: &[u8]| find_retirement_export(&module, name);
        let process = std::mem::transmute::<_, ProcessStereoUntilCompletion>(find(
            b"aud_process_channels_until_completion_v1\0",
        )?);
        let process_events = if admission.backend.events {
            Some(
                std::mem::transmute::<_, ProcessStereoEventsUntilCompletion>(find(
                    b"aud_process_channels_events_until_completion_v1\0",
                )?),
            )
        } else {
            None
        };
        Ok(Self {
            module,
            process,
            process_events,
        })
    }

    #[cfg(not(windows))]
    pub unsafe fn load(_: &Path, _: &Program, _: &RetirementAdmission) -> Result<Self, String> {
        Err("native retirement loader supports Windows x64 only".into())
    }

    pub fn requirements(&self) -> Requirements {
        self.module.requirements()
    }

    pub unsafe fn exports(
        &self,
    ) -> (
        Exports,
        ProcessStereoUntilCompletion,
        Option<ProcessStereoEventsUntilCompletion>,
    ) {
        (self.module.exports, self.process, self.process_events)
    }

    pub fn instance(
        &self,
        sample_rate: f32,
        max_frames: u32,
    ) -> Result<RetirementInstance<'_>, String> {
        Ok(RetirementInstance {
            owner: RetirementOwner::Stereo(self),
            native: self.module.instance(sample_rate, max_frames)?,
            poisoned: false,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetirementError {
    Poisoned,
    Frames,
    EventCount,
    EventsUnavailable,
    Native(i32),
    UnexpectedStatus(i32),
    InvalidResult,
    InvalidObservation,
}

impl std::fmt::Display for RetirementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "native retirement {self:?}")
    }
}
impl std::error::Error for RetirementError {}

#[derive(Clone, Copy)]
enum RetirementOwner<'a> {
    Mono(&'a RetirementModule),
    Stereo(&'a StereoRetirementModule),
}

pub struct RetirementInstance<'a> {
    owner: RetirementOwner<'a>,
    native: Instance<'a>,
    poisoned: bool,
}

impl RetirementInstance<'_> {
    pub fn state_bits(&self) -> &[u32] {
        self.native.state_bits()
    }
    pub fn max_frames(&self) -> u32 {
        self.native.max_frames
    }
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }
    pub fn read_completion(&self) -> Result<CompletionRecord, i32> {
        self.native.read_completion()
    }
    fn status(&mut self, code: i32) -> Result<(), RetirementError> {
        match code {
            0 => Ok(()),
            1..=4 => Err(RetirementError::Native(code)),
            _ => {
                self.poisoned = true;
                Err(RetirementError::UnexpectedStatus(code))
            }
        }
    }
    pub fn set_param(&mut self, index: u32, value: f32) -> Result<(), RetirementError> {
        if self.poisoned {
            return Err(RetirementError::Poisoned);
        }
        let code = self.native.set_param(index, value);
        self.status(code)
    }
    pub fn reset(&mut self) -> Result<(), RetirementError> {
        let code = self.native.reset();
        self.status(code)?;
        self.poisoned = false;
        Ok(())
    }
    pub fn prepare(&mut self, sample_rate: f32, max_frames: u32) -> Result<(), RetirementError> {
        let code = self.native.prepare(sample_rate, max_frames);
        self.status(code)?;
        self.poisoned = false;
        Ok(())
    }
    pub fn process_until_completion(
        &mut self,
        output: &mut [f32],
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        self.execute(output, None, expected)
    }
    pub fn process_events_until_completion(
        &mut self,
        output: &mut [f32],
        events: &[Event],
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        self.execute(output, Some(events), expected)
    }
    pub fn process_stereo_until_completion(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        self.execute_stereo(left, right, None, expected)
    }

    pub fn process_stereo_events_until_completion(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[Event],
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        self.execute_stereo(left, right, Some(events), expected)
    }

    fn execute(
        &mut self,
        output: &mut [f32],
        events: Option<&[Event]>,
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        let RetirementOwner::Mono(owner) = self.owner else {
            return Err(RetirementError::Frames);
        };
        self.run(output.len(), events, expected, |state, frames, result| {
            let output = output.as_mut_ptr();
            let input = std::ptr::null();
            let [on, off] = expected;
            if let Some(events) = events {
                let process = owner
                    .process_events
                    .ok_or(RetirementError::EventsUnavailable)?;
                let count = event_count(events)?;
                Ok(unsafe {
                    process(
                        state,
                        input,
                        output,
                        frames,
                        events.as_ptr(),
                        count,
                        on,
                        off,
                        result,
                        16,
                    )
                })
            } else {
                Ok(unsafe { (owner.process)(state, input, output, frames, on, off, result, 16) })
            }
        })
    }

    fn execute_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: Option<&[Event]>,
        expected: [u32; 2],
    ) -> Result<RetirementResult, RetirementError> {
        let RetirementOwner::Stereo(owner) = self.owner else {
            return Err(RetirementError::Frames);
        };
        if left.len() != right.len() {
            return Err(RetirementError::Frames);
        }
        self.run(left.len(), events, expected, |state, frames, result| {
            let output = [left.as_mut_ptr(), right.as_mut_ptr()];
            let input = std::ptr::null();
            let [on, off] = expected;
            if let Some(events) = events {
                let process = owner
                    .process_events
                    .ok_or(RetirementError::EventsUnavailable)?;
                let count = event_count(events)?;
                Ok(unsafe {
                    process(
                        state,
                        input,
                        output.as_ptr(),
                        frames,
                        events.as_ptr(),
                        count,
                        on,
                        off,
                        result,
                        16,
                    )
                })
            } else {
                Ok(unsafe {
                    (owner.process)(state, input, output.as_ptr(), frames, on, off, result, 16)
                })
            }
        })
    }

    fn run(
        &mut self,
        length: usize,
        events: Option<&[Event]>,
        expected: [u32; 2],
        invoke: impl FnOnce(*mut u32, u32, &mut RetirementResult) -> Result<i32, RetirementError>,
    ) -> Result<RetirementResult, RetirementError> {
        if self.poisoned {
            return Err(RetirementError::Poisoned);
        }
        let frames = u32::try_from(length).map_err(|_| RetirementError::Frames)?;
        if frames > self.max_frames() || frames > MAX_FRAMES {
            return Err(RetirementError::Frames);
        }
        let mut result = RetirementResult::default();
        let code = invoke(self.native.memory.as_mut_ptr(), frames, &mut result)?;
        self.status(code)?;
        if !result.valid(frames, events.unwrap_or(&[])) {
            self.poisoned = true;
            return Err(RetirementError::InvalidResult);
        }
        if result.retired() {
            let observed = self.native.read_completion();
            if observed.map(|r| r.words()) != Ok([3, expected[0], expected[1], 0]) {
                self.poisoned = true;
                return Err(RetirementError::InvalidObservation);
            }
        }
        Ok(result)
    }
}

fn event_count(events: &[Event]) -> Result<u32, RetirementError> {
    let count = u32::try_from(events.len()).map_err(|_| RetirementError::EventCount)?;
    if count > EVENT_CAPACITY {
        return Err(RetirementError::EventCount);
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn query(_: *mut Requirements, _: u32) -> i32 {
        0
    }
    unsafe extern "C" fn prepare(_: *mut u32, _: u32, _: f32, _: u32) -> i32 {
        0
    }
    unsafe extern "C" fn state_op(_: *mut u32) -> i32 {
        0
    }
    unsafe extern "C" fn setter(_: *mut u32, _: u32, _: f32) -> i32 {
        0
    }
    unsafe extern "C" fn process(_: *mut u32, _: *const f32, _: *mut f32, _: u32) -> i32 {
        0
    }
    unsafe extern "C" fn read(_: *const u32, out: *mut CompletionRecord, _: u32) -> i32 {
        out.write(CompletionRecord::default());
        0
    }
    unsafe extern "C" fn fault(
        state: *mut u32,
        _: *const f32,
        output: *mut f32,
        frames: u32,
        _: u32,
        _: u32,
        result: *mut RetirementResult,
        _: u32,
    ) -> i32 {
        let mode = state.read();
        if mode == 6 {
            return 4;
        }
        state.add(4).write(state.add(4).read() + 1);
        if frames != 0 {
            output.write(0.0);
        }
        if mode == 5 {
            return 77;
        }
        result.write(RetirementResult {
            processed_frames: if mode == 1 {
                frames + 1
            } else if mode == 4 {
                1
            } else {
                frames
            },
            consumed_events: u32::from(mode == 2),
            flags: if mode == 3 {
                2
            } else if mode == 4 {
                1
            } else {
                0
            },
            reserved: 0,
        });
        0
    }
    #[test]
    fn synthetic_contract_faults_poison_without_rolling_back_effects_and_reset_is_explicit() {
        let mut cases = 0;
        for mode in 1..=6 {
            let exports = Exports {
                query,
                prepare,
                reset: state_op,
                release: state_op,
                set_param: setter,
                process,
                query_events: None,
                process_events: None,
                completion_info: None,
                completion_read: Some(read),
                process_channels: None,
                process_channels_events: None,
            };
            let module = Module {
                handle: std::ptr::null_mut(),
                requirements: Requirements {
                    state_bytes: 44,
                    state_align: 4,
                    max_frames: 8,
                    input_count: 0,
                    output_count: 1,
                    minimum_sample_rate: 8000,
                    maximum_sample_rate: 192000,
                    ..Requirements::default()
                },
                event_requirements: None,
                exports,
                completion: None,
                _completion_file: None,
            };
            let owner = RetirementModule {
                module,
                process: fault,
                process_events: None,
            };
            let mut memory = vec![0u32; 11];
            memory[0] = mode;
            let mut instance = RetirementInstance {
                owner: RetirementOwner::Mono(&owner),
                native: Instance {
                    module: &owner.module,
                    memory,
                    max_frames: 8,
                },
                poisoned: false,
            };
            let mut audio = [f32::from_bits(0xdead0123); 2];
            let expected = match mode {
                1..=3 => RetirementError::InvalidResult,
                4 => RetirementError::InvalidObservation,
                5 => RetirementError::UnexpectedStatus(77),
                _ => RetirementError::Native(4),
            };
            assert_eq!(
                instance.process_until_completion(&mut audio, [0, 0]),
                Err(expected)
            );
            assert_eq!(instance.is_poisoned(), mode != 6);
            if mode != 6 {
                assert_eq!(instance.state_bits()[4], 1);
                assert_eq!(audio[0].to_bits(), 0);
                let before = instance.state_bits().to_vec();
                assert_eq!(
                    instance.process_until_completion(&mut audio, [0, 0]),
                    Err(RetirementError::Poisoned)
                );
                assert_eq!(instance.set_param(0, 0.0), Err(RetirementError::Poisoned));
                assert_eq!(instance.state_bits(), before);
                instance.reset().unwrap();
                assert!(!instance.is_poisoned());
                instance.native.memory[0] = 0;
                assert_eq!(
                    instance
                        .process_until_completion(&mut audio, [0, 0])
                        .unwrap()
                        .words(),
                    [2, 0, 0, 0]
                );
            } else {
                assert_eq!(instance.state_bits()[4], 0);
                assert!(audio.iter().all(|v| v.to_bits() == 0xdead0123));
            }
            cases += 1;
        }
        assert_eq!(cases, 6);
        println!("V002_SYNTHETIC_OWNER_FAULTS cases=6 actual_native_execution=false partial_effects_retained=true poison_retry_refused=true explicit_reset=true");
    }
}
