use super::*;
use crate::backend::{GroupCompletionAdmission, VoiceReportLayout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceReport {
    pub valid: bool,
    pub complete: bool,
    pub on_bits: u32,
    pub off_bits: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupRetirementTarget {
    enabled: u32,
    on_bits: u32,
    off_bits: u32,
}

impl GroupRetirementTarget {
    pub const fn disabled() -> Self {
        Self {
            enabled: 0,
            on_bits: 0,
            off_bits: 0,
        }
    }

    pub const fn enabled(on_bits: u32, off_bits: u32) -> Self {
        Self {
            enabled: 1,
            on_bits,
            off_bits,
        }
    }

    fn matches(self, report: VoiceReport) -> bool {
        self.enabled == 1
            && report.valid
            && report.complete
            && report.on_bits == self.on_bits
            && report.off_bits == self.off_bits
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupRetirementResult {
    pub processed_frames: u32,
    pub consumed_events: u32,
    report_plus_one: u32,
    reserved: u32,
}

impl GroupRetirementResult {
    pub fn matching_report(self) -> Option<usize> {
        self.report_plus_one
            .checked_sub(1)
            .map(|index| index as usize)
    }

    pub fn has_zero_reserved_word(self) -> bool {
        self.reserved == 0
    }
}

const _: () = assert!(
    std::mem::size_of::<GroupRetirementTarget>() == 12
        && std::mem::align_of::<GroupRetirementTarget>() == 4
);
const _: () = assert!(
    std::mem::size_of::<GroupRetirementResult>() == 16
        && std::mem::align_of::<GroupRetirementResult>() == 4
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupRetirementError {
    Unavailable,
    InvalidRequest,
    Native(i32),
    InvalidResult,
    Poisoned,
}

pub type ProcessVoiceGroupUntil = unsafe extern "C" fn(
    *mut u32,
    *const *const f32,
    *const *mut f32,
    u32,
    *const Event,
    u32,
    *const GroupRetirementTarget,
    u32,
    *mut GroupRetirementResult,
    u32,
) -> i32;

pub struct GroupCompletionModule {
    module: Module,
    reports: Vec<VoiceReportLayout>,
    _image: fs::File,
    until: Option<ProcessVoiceGroupUntil>,
}

#[cfg(windows)]
unsafe fn find_retirement_entry(module: &Module) -> Result<ProcessVoiceGroupUntil, String> {
    let pointer =
        unsafe { GetProcAddress(module.handle, c"aud_process_voice_group_until_v1".as_ptr()) };
    if pointer.is_null() {
        return Err("admitted voice retirement entry is missing".into());
    }
    Ok(unsafe { std::mem::transmute::<*mut c_void, ProcessVoiceGroupUntil>(pointer) })
}

impl Module {
    pub unsafe fn load_published_voice_retirement(
        path: &Path,
        image_sha256: &str,
    ) -> Result<(Self, ProcessVoiceGroupUntil), String> {
        unsafe {
            Self::load_published_voice_retirement_for_rate_profile(
                path, image_sha256, NativeRateProfile::NativeV1,
            )
        }
    }

    #[cfg(windows)]
    pub unsafe fn load_published_voice_retirement_for_rate_profile(
        path: &Path,
        image_sha256: &str,
        profile: NativeRateProfile,
    ) -> Result<(Self, ProcessVoiceGroupUntil), String> {
        use crate::backend::group_completion::RETIREMENT_EXPORTS;
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;
        if path.extension().is_none() {
            return Err("published voice retirement requires an explicit image extension".into());
        }
        let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|error| error.to_string())?;
        let size = file.metadata().map_err(|error| error.to_string())?.len();
        if !(1..=64 * 1024 * 1024).contains(&size) {
            return Err("published voice retirement image extent is unsupported".into());
        }
        let mut image = Vec::with_capacity(size as usize);
        file.read_to_end(&mut image)
            .map_err(|error| error.to_string())?;
        if image.len() as u64 != size || crate::table_resource::sha256(&image) != image_sha256 {
            return Err("published voice retirement image digest differs".into());
        }
        crate::backend::audit_image(&path, &RETIREMENT_EXPORTS)?;
        let mut module = unsafe {
            Self::load_inner_for_family(&path, false, profile, true)
        }?;
        let requirements = module.requirements();
        if requirements.input_count != 0
            || requirements.output_count != 2
            || module
                .event_requirements()
                .is_none_or(|events| events.capacity != EVENT_CAPACITY)
        {
            return Err(
                "published voice retirement requirements differ from the native family".into(),
            );
        }
        let until = unsafe { find_retirement_entry(&module) }?;
        module._completion_file = Some(file);
        Ok((module, until))
    }

    #[cfg(not(windows))]
    pub unsafe fn load_published_voice_retirement_for_rate_profile(
        _: &Path,
        _: &str,
        _: NativeRateProfile,
    ) -> Result<(Self, ProcessVoiceGroupUntil), String> {
        Err("published voice retirement native loading supports Windows x64 only".into())
    }
}

impl GroupCompletionModule {
    #[cfg(windows)]
    pub unsafe fn load(
        path: &Path,
        program: &Program,
        admission: &GroupCompletionAdmission,
    ) -> Result<Self, String> {
        use crate::backend::group_completion;
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;

        if path.extension().is_none() {
            return Err("voice completion DLL requires an explicit extension".into());
        }
        let expected_ir = admission.backend.lower_internal(program, admission.retirement, admission.profile)?;
        if admission.binding != group_completion::binding(program) || admission.ir != expected_ir {
            return Err("voice completion Program differs from the exact build admission".into());
        }
        let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes != admission.image
            || fs::read(path.with_extension("metadata.json")).map_err(|error| error.to_string())?
                != admission.metadata
        {
            return Err(
                "voice completion DLL or metadata differs from the exact build admission".into(),
            );
        }
        let exports: &[&str] = if admission.retirement {
            &group_completion::RETIREMENT_EXPORTS
        } else {
            &group_completion::EXPORTS
        };
        crate::backend::audit_image(&path, exports)?;
        let module = unsafe {
            Module::load_inner_for_family(&path, false, admission.profile, true)
        }?;
        let requirements = module.requirements();
        if requirements.state_bytes as usize != admission.state_bytes
            || requirements.parameter_count as usize != program.params.len()
            || requirements.input_count != 0
            || requirements.output_count != 2
            || module
                .event_requirements()
                .is_none_or(|event| event.capacity != EVENT_CAPACITY)
        {
            return Err("voice completion requirements differ from the admitted layout".into());
        }
        let until = if admission.retirement {
            Some(unsafe { find_retirement_entry(&module) }?)
        } else {
            None
        };
        Ok(Self {
            module,
            reports: admission.reports.clone(),
            _image: file,
            until,
        })
    }

    #[cfg(not(windows))]
    pub unsafe fn load(
        _: &Path,
        _: &Program,
        _: &GroupCompletionAdmission,
    ) -> Result<Self, String> {
        Err("voice completion native loading supports Windows x64 only".into())
    }

    pub fn layout(&self) -> &[VoiceReportLayout] {
        &self.reports
    }

    pub fn instance(
        &self,
        sample_rate: f32,
        max_frames: u32,
    ) -> Result<GroupCompletionInstance<'_>, String> {
        Ok(GroupCompletionInstance {
            native: self.module.instance(sample_rate, max_frames)?,
            reports: &self.reports,
            until: self.until,
            poisoned: false,
        })
    }
}

pub struct GroupCompletionInstance<'a> {
    native: Instance<'a>,
    reports: &'a [VoiceReportLayout],
    until: Option<ProcessVoiceGroupUntil>,
    poisoned: bool,
}

impl GroupCompletionInstance<'_> {
    pub fn report(&self, index: usize) -> Option<VoiceReport> {
        let offset = self.reports.get(index)?.word_offset;
        let [valid, complete, on_bits, off_bits] =
            *self.native.state_bits().get(offset..offset + 4)?
        else {
            return None;
        };
        match (valid, complete, on_bits, off_bits) {
            (0, 0, 0, 0) | (1, 0..=1, _, _) => Some(VoiceReport {
                valid: valid == 1,
                complete: complete == 1,
                on_bits,
                off_bits,
            }),
            _ => None,
        }
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) -> i32 {
        if self.poisoned {
            return 1;
        }
        self.native.process_channels(&[], &mut [left, right])
    }

    pub fn process_events(&mut self, left: &mut [f32], right: &mut [f32], events: &[Event]) -> i32 {
        if self.poisoned {
            return 1;
        }
        self.native
            .process_channels_events(&[], &mut [left, right], events)
    }

    pub fn reset(&mut self) -> i32 {
        let status = self.native.reset();
        if status == 0 {
            self.poisoned = false;
        }
        status
    }

    pub fn state_bits(&self) -> &[u32] {
        self.native.state_bits()
    }

    pub fn process_until_completion(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[Event],
        targets: &[GroupRetirementTarget],
    ) -> Result<GroupRetirementResult, GroupRetirementError> {
        if self.poisoned {
            return Err(GroupRetirementError::Poisoned);
        }
        let until = self.until.ok_or(GroupRetirementError::Unavailable)?;
        if left.len() != right.len()
            || left.len() > self.native.max_frames as usize
            || left.len() > MAX_FRAMES as usize
            || events.len() > EVENT_CAPACITY as usize
            || targets.len() != self.reports.len()
        {
            return Err(GroupRetirementError::InvalidRequest);
        }
        let outputs = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut result = GroupRetirementResult::default();
        let status = unsafe {
            until(
                self.native.memory.as_mut_ptr(),
                std::ptr::null(),
                outputs.as_ptr(),
                left.len() as u32,
                events.as_ptr(),
                events.len() as u32,
                targets.as_ptr(),
                targets.len() as u32,
                &mut result,
                std::mem::size_of::<GroupRetirementResult>() as u32,
            )
        };
        if (1..=5).contains(&status) {
            return Err(GroupRetirementError::Native(status));
        }
        if status != 0 || !self.valid_prefix(result, left.len(), events, targets) {
            self.poisoned = true;
            return Err(GroupRetirementError::InvalidResult);
        }
        Ok(result)
    }

    fn valid_prefix(
        &self,
        result: GroupRetirementResult,
        frames: usize,
        events: &[Event],
        targets: &[GroupRetirementTarget],
    ) -> bool {
        let processed = result.processed_frames as usize;
        if result.reserved != 0
            || processed > frames
            || result.consumed_events as usize
                != events
                    .iter()
                    .take_while(|event| event.offset < result.processed_frames)
                    .count()
        {
            return false;
        }
        if frames == 0 {
            return result == GroupRetirementResult::default();
        }
        if processed == 0 {
            return false;
        }
        let mut first = None;
        for (index, target) in targets.iter().enumerate() {
            let Some(report) = self.report(index) else {
                return false;
            };
            if first.is_none() && target.matches(report) {
                first = Some(index);
            }
        }
        result.matching_report() == first && (first.is_some() || processed == frames)
    }
}
