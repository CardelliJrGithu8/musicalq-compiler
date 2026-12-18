use super::{channel_pointers, Event, Instance, Module, Requirements, EVENT_CAPACITY};
use crate::backend::{HostTimeAdmission, MAX_FRAMES};
use crate::ir::Program;
use std::fs;
use std::path::Path;

mod projection;
pub use projection::{HostTimeProjectionError, HostTimeSegment};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostTimeRow {
    pub flags: u32,
    pub tempo_bits: u32,
    pub beat: i32,
    pub phase_bits: u32,
    pub generation: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostTimeRequirements {
    pub version: u32,
    pub struct_size: u32,
    pub row_bytes: u32,
    pub row_align: u32,
    pub field_mask: u32,
    pub flags: u32,
    pub projection_revision: u32,
    pub max_frames: u32,
}

const _: () = assert!(std::mem::size_of::<HostTimeRow>() == 20 && std::mem::align_of::<HostTimeRow>() == 4);
const _: () = assert!(std::mem::size_of::<HostTimeRequirements>() == 32 && std::mem::align_of::<HostTimeRequirements>() == 4);

type ProcessHostTime = unsafe extern "C" fn(*mut u32, *const *const f32, *const *mut f32, u32,
    *const Event, u32, *const HostTimeRow, u32) -> i32;

pub struct HostTimeModule {
    module: Module,
    context: HostTimeRequirements,
    process: ProcessHostTime,
    identity: u32,
    _image_file: fs::File,
}

impl HostTimeModule {
    #[cfg(all(windows, target_arch = "x86_64"))]
    pub unsafe fn load(path: &Path, program: &Program, admission: &HostTimeAdmission) -> Result<Self, String> {
        use super::{Exports, FreeLibrary, GetProcAddress, LoadLibraryW, Prepare, Query, SetParam, StateOp,
                    REQUIREMENTS_BYTES, refuse_mono_process};
        use crate::backend::{audit_image, image_export_names, module_identity_for_rate_profile, HOST_TIME_EXPORTS};
        use std::io::Read;
        use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};

        if path.extension().is_none() {
            return Err("host-time DLL requires an explicit extension".into());
        }
        if admission.backend.lower_for_rate_profile(program, admission.profile)? != admission.ir {
            return Err("host-time Program differs from exact artifact admission".into());
        }
        let identity = module_identity_for_rate_profile(program, admission.profile)?;
        let canonical = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&canonical).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        let mut exports = image_export_names(&bytes)?;
        exports.sort_unstable();
        let mut expected_exports = HOST_TIME_EXPORTS;
        expected_exports.sort_unstable();
        if !exports.iter().map(String::as_str).eq(expected_exports) {
            return Err("host-time DLL export family is mixed, foreign or incomplete".into());
        }
        if bytes != admission.image {
            return Err("host-time DLL bytes differ from exact artifact admission".into());
        }
        audit_image(&canonical, &HOST_TIME_EXPORTS)?;
        let wide: Vec<u16> = canonical.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            return Err(format!("LoadLibraryW {}: {}", canonical.display(), std::io::Error::last_os_error()));
        }

        let accepted = (|| {
            let find = |name: &[u8]| {
                let address = unsafe { GetProcAddress(handle, name.as_ptr().cast()) };
                if address.is_null() {
                    return Err(format!("missing admitted export {}", String::from_utf8_lossy(&name[..name.len() - 1])));
                }
                Ok(address)
            };
            let query: Query = unsafe { std::mem::transmute(find(b"aud_query\0")?) };
            let prepare: Prepare = unsafe { std::mem::transmute(find(b"aud_prepare\0")?) };
            let reset: StateOp = unsafe { std::mem::transmute(find(b"aud_reset\0")?) };
            let release: StateOp = unsafe { std::mem::transmute(find(b"aud_release\0")?) };
            let set_param: SetParam = unsafe { std::mem::transmute(find(b"aud_set_param\0")?) };
            let process: ProcessHostTime = unsafe { std::mem::transmute(find(b"aud_process_host_time_events_v1\0")?) };
            let host_query: unsafe extern "C" fn(*mut HostTimeRequirements, u32) -> i32 =
                unsafe { std::mem::transmute(find(b"aud_query_host_time_v1\0")?) };
            let mut r = Requirements::default();
            if unsafe { query(&mut r, REQUIREMENTS_BYTES) } != 0 || r.abi_version != 1 || r.struct_size != REQUIREMENTS_BYTES
                || r.state_align != 4 || r.state_bytes as usize != program.state_bytes() || r.parameter_count as usize != program.params.len()
                || r.input_count as usize != program.inputs.len() || r.output_count as usize != program.outputs.len()
                || r.max_frames != MAX_FRAMES || r.latency_frames != 0 || r.scratch_bytes != 0
                || (r.minimum_sample_rate, r.maximum_sample_rate) != (admission.profile.minimum_hz(), admission.profile.maximum_hz())
            {
                return Err("host-time lifecycle query differs from exact Program admission".into());
            }
            let mut context = HostTimeRequirements::default();
            let expected = HostTimeRequirements { version: 1, struct_size: 32, row_bytes: 20, row_align: 4,
                field_mask: u32::from(program.host_time.bits()), flags: 15, projection_revision: 1, max_frames: MAX_FRAMES };
            if unsafe { host_query(&mut context, 32) } != 0 || context != expected {
                return Err("host-time context query differs from exact Program admission".into());
            }
            let exports = Exports { query, prepare, reset, release, set_param, process: refuse_mono_process,
                query_events: None, process_events: None, completion_info: None, completion_read: None,
                process_channels: None, process_channels_events: None };
            let module = Module { handle, requirements: r, event_requirements: None, exports,
                completion: None, _completion_file: None };
            Ok(Self { module, context, process, identity, _image_file: file })
        })();
        if accepted.is_err() {
            unsafe { FreeLibrary(handle) };
        }
        accepted
    }

    #[cfg(not(all(windows, target_arch = "x86_64")))]
    pub unsafe fn load(_: &Path, _: &Program, _: &HostTimeAdmission) -> Result<Self, String> {
        Err("native host-time loader supports Windows x64 only".into())
    }

    pub fn requirements(&self) -> Requirements { self.module.requirements() }
    pub fn context_requirements(&self) -> HostTimeRequirements { self.context }

    pub fn instance(&self, sample_rate: f32, max_frames: u32) -> Result<HostTimeInstance<'_>, String> {
        let instance = self.module.instance(sample_rate, max_frames)?;
        if instance.state_bits().get(3) != Some(&self.identity) {
            return Err("prepared host-time state identity differs from exact Program admission".into());
        }
        Ok(HostTimeInstance { instance, process: self.process })
    }
}

pub struct HostTimeInstance<'m> {
    instance: Instance<'m>,
    process: ProcessHostTime,
}

impl HostTimeInstance<'_> {
    pub fn reset(&mut self) -> i32 { self.instance.reset() }
    pub fn set_param(&mut self, index: u32, value: f32) -> i32 { self.instance.set_param(index, value) }
    pub fn state_bits(&self) -> &[u32] { self.instance.state_bits() }

    pub fn project_rows(&self, segment: HostTimeSegment, first_frame: i64, rows: &mut [HostTimeRow]) -> Result<(), HostTimeProjectionError> {
        if rows.len() > self.instance.max_frames as usize {
            return Err(HostTimeProjectionError::FrameCapacity);
        }
        let rate = f32::from_bits(self.instance.state_bits()[2]);
        projection::project(segment, rate, first_frame, rows)
    }

    pub fn process_channels(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], events: &[Event], rows: &[HostTimeRow]) -> i32 {
        let frames = match self.instance.channel_frames(inputs, outputs) {
            Ok(frames) => frames,
            Err(status) => return status,
        };
        if events.len() > EVENT_CAPACITY as usize { return 4; }
        if rows.len() != frames { return 6; }
        let (ins, outs) = channel_pointers(inputs, outputs, 0);
        unsafe { (self.process)(self.instance.raw_state(), ins.as_ptr(), outs.as_ptr(), frames as u32,
            events.as_ptr(), events.len() as u32, rows.as_ptr(), rows.len() as u32) }
    }
}
