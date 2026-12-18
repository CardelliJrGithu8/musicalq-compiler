use super::{channel_pointers, Event, Instance, InstanceCheckpoint, Module, Requirements, EVENT_CAPACITY};
use super::resource_checkpoint::{restore_validated, ResourceLayout};
use super::resource_session::ResourceSession;
use crate::backend::SampleBankAdmission;
use crate::ir::Program;
use crate::sample_bank::PreparedSampleLease;
use std::fs;
use std::path::Path;

type ProcessSampleBank = unsafe extern "C" fn(*mut u32, *const *const f32, *const *mut f32, u32,
    *const Event, u32, *const *const u32, u32, u32) -> i32;

pub struct SampleBankModule {
    module: Module,
    process: ProcessSampleBank,
    shape: [u32; 8],
    identity: u32,
    checkpoint_layout: ResourceLayout,
    _image_file: fs::File,
}

impl SampleBankModule {
    #[cfg(all(windows, target_arch = "x86_64"))]
    pub unsafe fn load(path: &Path, program: &Program, admission: &SampleBankAdmission) -> Result<Self, String> {
        use super::{refuse_mono_process, Exports, FreeLibrary, GetProcAddress, LoadLibraryW, Prepare,
            Query, SetParam, StateOp, REQUIREMENTS_BYTES};
        use crate::backend::{audit_image, image_export_names, sample_bank_identity, Backend, MAX_FRAMES, SAMPLE_BANK_EXPORTS};
        use std::io::Read;
        use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};

        if path.extension().is_none() {
            return Err("sample bank DLL requires an explicit extension".into());
        }
        if admission.backend.lower(program)? != admission.ir {
            return Err("sample bank Program differs from exact artifact admission".into());
        }
        let identity = sample_bank_identity(program)?;
        let expected_shape = program.sample_bank.ok_or("sample bank Program has no shape")?.query_words();
        let canonical = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&canonical).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        let mut exports = image_export_names(&bytes)?;
        exports.sort_unstable();
        let mut expected_exports = SAMPLE_BANK_EXPORTS;
        expected_exports.sort_unstable();
        if !exports.iter().map(String::as_str).eq(expected_exports) {
            return Err("sample bank DLL export family is mixed, foreign or incomplete".into());
        }
        if bytes != admission.image {
            return Err("sample bank DLL bytes differ from exact artifact admission".into());
        }
        audit_image(&canonical, &SAMPLE_BANK_EXPORTS)?;
        let wide: Vec<u16> = canonical.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            return Err(format!("LoadLibraryW {}: {}", canonical.display(), std::io::Error::last_os_error()));
        }
        let module = (|| {
            let find = |name: &[u8]| {
                let address = unsafe { GetProcAddress(handle, name.as_ptr().cast()) };
                if address.is_null() {
                    return Err(format!("missing admitted export {}", String::from_utf8_lossy(&name[..name.len() - 1])));
                }
                Ok(address)
            };
            let query: Query = unsafe { std::mem::transmute(find(b"aud_query\0")?) };
            let shape_query: unsafe extern "C" fn(*mut u32, u32) -> i32 =
                unsafe { std::mem::transmute(find(b"aud_query_sample_bank_v1\0")?) };
            let mut requirements = Requirements::default();
            if unsafe { query(&mut requirements, REQUIREMENTS_BYTES) } != 0
                || requirements.abi_version != 1 || requirements.struct_size != REQUIREMENTS_BYTES
                || requirements.state_align != 4 || requirements.state_bytes as usize != program.state_bytes()
                || requirements.parameter_count as usize != program.params.len()
                || requirements.input_count as usize != program.inputs.len()
                || requirements.output_count as usize != program.outputs.len()
                || requirements.max_frames != MAX_FRAMES || requirements.latency_frames != 0 || requirements.scratch_bytes != 0
                || (requirements.minimum_sample_rate, requirements.maximum_sample_rate) != (8000, 192000)
            {
                return Err("sample bank lifecycle query differs from exact Program admission".into());
            }
            let mut shape = [0; 8];
            if unsafe { shape_query(shape.as_mut_ptr(), 32) } != 0 || shape != expected_shape {
                return Err("sample shape query differs from exact Program admission".into());
            }
            let prepare: Prepare = unsafe { std::mem::transmute(find(b"aud_prepare\0")?) };
            let reset: StateOp = unsafe { std::mem::transmute(find(b"aud_reset\0")?) };
            let release: StateOp = unsafe { std::mem::transmute(find(b"aud_release\0")?) };
            let set_param: SetParam = unsafe { std::mem::transmute(find(b"aud_set_param\0")?) };
            let process: ProcessSampleBank = unsafe { std::mem::transmute(find(b"aud_process_sample_bank_events_v1\0")?) };
            let exports = Exports { query, prepare, reset, release, set_param, process: refuse_mono_process,
                query_events: None, process_events: None, completion_info: None, completion_read: None,
                process_channels: None, process_channels_events: None };
            let module = Module { handle, requirements, event_requirements: None, exports,
                completion: None, _completion_file: None };
            let family = if program.scratch.is_empty() { "sample-bank" } else { "sample-bank+scratch" };
            let checkpoint_layout = ResourceLayout::new(program, family, &admission.ir, &bytes, identity);
            Ok(Self { module, process, shape, identity, checkpoint_layout, _image_file: file })
        })();
        if module.is_err() {
            unsafe { FreeLibrary(handle) };
        }
        module
    }

    #[cfg(not(all(windows, target_arch = "x86_64")))]
    pub unsafe fn load(_: &Path, _: &Program, _: &SampleBankAdmission) -> Result<Self, String> {
        Err("native sample bank loader supports Windows x64 only".into())
    }

    pub fn requirements(&self) -> Requirements { self.module.requirements() }
    pub fn shape_words(&self) -> [u32; 8] { self.shape }

    pub fn restore_checkpoint_with_recipe(&self, bytes: &[u8], bank: &crate::sample_bank::PreparedSampleBank,
        recipe: &[u8]) -> Result<SampleBankInstance<'_>, String> {
        let lease = bank.bind_recipe(recipe, self.shape[2]).map_err(|error| format!("sample lease recipe refused ({error:?})"))?;
        self.restore_checkpoint_bytes(bytes, lease)
    }

    pub fn restore_resource_session(&self, bytes: &[u8], bank: &crate::sample_bank::PreparedSampleBank)
        -> Result<SampleBankInstance<'_>, String>
    {
        let session = ResourceSession::parse(bytes)?;
        let lease = session.bind_bank(bank)?;
        self.restore_checkpoint_bytes(session.checkpoint_bytes(), lease)
    }

    pub fn restore_checkpoint_bytes(&self, bytes: &[u8], lease: PreparedSampleLease) -> Result<SampleBankInstance<'_>, String> {
        let words = self.checkpoint_layout.decode(bytes, Some(lease.digest()))?;
        let mut restored = self.instance(f32::from_bits(words[2]), words[1], lease)?;
        unsafe { restore_validated(&mut restored.instance, &words) }?;
        Ok(restored)
    }

    pub fn instance(&self, sample_rate: f32, max_frames: u32, lease: PreparedSampleLease) -> Result<SampleBankInstance<'_>, String> {
        if lease.lanes().len() != self.shape[2] as usize {
            return Err("prepared lease lane count differs from the admitted sample shape".into());
        }
        let mut pointers = Vec::new();
        pointers.try_reserve_exact(lease.lanes().len()).map_err(|error| error.to_string())?;
        pointers.extend(lease.lanes().iter().enumerate().map(|(lane, _)| lease.channel(lane).unwrap().as_ptr()));
        let instance = self.module.instance(sample_rate, max_frames)?;
        if instance.state_bits().get(3) != Some(&self.identity) {
            return Err("prepared sample state identity differs from exact Program admission".into());
        }
        Ok(SampleBankInstance { instance, process: self.process, lease, pointers, checkpoint_layout: &self.checkpoint_layout })
    }
}

pub struct SampleBankInstance<'m> {
    instance: Instance<'m>,
    process: ProcessSampleBank,
    lease: PreparedSampleLease,
    pointers: Vec<*const u32>,
    checkpoint_layout: &'m ResourceLayout,
}

pub struct SampleBankCheckpoint<'m> {
    checkpoint: InstanceCheckpoint<'m>,
    binding_digest: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleBankRestoreError {
    LeaseMismatch,
    ModuleMismatch,
}

impl<'m> SampleBankInstance<'m> {
    pub fn reset(&mut self) -> i32 { self.instance.reset() }
    pub fn set_param(&mut self, index: u32, value: f32) -> i32 { self.instance.set_param(index, value) }
    pub fn state_bits(&self) -> &[u32] { self.instance.state_bits() }
    pub fn sample_rate(&self) -> f32 { f32::from_bits(self.instance.state_bits()[2]) }
    pub fn max_frames(&self) -> u32 { self.instance.max_frames }
    pub fn binding_digest(&self) -> &str { self.lease.digest() }

    pub fn checkpoint_bytes(&self) -> Result<Vec<u8>, String> {
        self.checkpoint_layout.encode(self.state_bits(), Some(self.binding_digest()))
    }

    pub fn resource_session_bytes(&self) -> Result<Vec<u8>, String> {
        ResourceSession::pack(&self.lease, &self.checkpoint_bytes()?)
    }

    pub fn checkpoint(&self) -> SampleBankCheckpoint<'m> {
        SampleBankCheckpoint { checkpoint: self.instance.checkpoint(), binding_digest: self.binding_digest().into() }
    }

    pub fn restore_checkpoint(&mut self, checkpoint: &SampleBankCheckpoint<'_>) -> Result<(), SampleBankRestoreError> {
        if checkpoint.binding_digest != self.binding_digest() {
            return Err(SampleBankRestoreError::LeaseMismatch);
        }
        self.instance.restore_checkpoint(&checkpoint.checkpoint).map_err(|_| SampleBankRestoreError::ModuleMismatch)
    }

    pub fn process_channels(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], events: &[Event]) -> i32 {
        let frames = match self.instance.channel_frames(inputs, outputs) {
            Ok(frames) => frames,
            Err(status) => return status,
        };
        if events.len() > EVENT_CAPACITY as usize { return 4; }
        let (ins, outs) = channel_pointers(inputs, outputs, 0);
        let (planes, lanes, sample_frames) = if frames == 0 {
            (std::ptr::null(), 0, 0)
        } else {
            (self.pointers.as_ptr(), self.pointers.len() as u32, self.lease.bank().frames())
        };
        unsafe { (self.process)(self.instance.raw_state(), ins.as_ptr(), outs.as_ptr(), frames as u32,
            events.as_ptr(), events.len() as u32, planes, lanes, sample_frames) }
    }
}

#[cfg(all(test, windows, target_arch = "x86_64"))]
#[path = "sample_bank_preflight_tests.rs"]
mod preflight_tests;
