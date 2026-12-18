use super::{Instance, Module, Requirements};
use super::resource_checkpoint::{restore_validated, ResourceLayout};
use crate::backend::ScratchAdmission;
use crate::ir::Program;
use std::fs;
use std::path::Path;

pub struct ScratchModule {
    module: Module,
    identity: u32,
    checkpoint_layout: ResourceLayout,
    _file: fs::File,
}

impl ScratchModule {
    #[cfg(all(windows, target_arch = "x86_64"))]
    pub unsafe fn load(path: &Path, program: &Program, admission: &ScratchAdmission) -> Result<Self, String> {
        use crate::backend::{audit_image, export_names, scratch_identity, Backend, MAX_FRAMES};
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;

        if path.extension().is_none() { return Err("scratch DLL requires an explicit extension".into()); }
        if admission.backend.lower(program)? != admission.ir {
            return Err("scratch Program differs from exact artifact admission".into());
        }
        let identity = scratch_identity(program)?;
        let canonical = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&canonical).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        if bytes != admission.image { return Err("scratch DLL bytes differ from exact artifact admission".into()); }
        audit_image(&canonical, export_names(program, true))?;
        let module = unsafe { Module::load(&canonical) }?;
        let requirements = module.requirements();
        if requirements.state_bytes as usize != program.state_bytes() || requirements.state_align != 4
            || requirements.parameter_count as usize != program.params.len() || requirements.input_count as usize != program.inputs.len()
            || requirements.output_count as usize != program.outputs.len() || requirements.scratch_bytes != 0
            || requirements.max_frames != MAX_FRAMES || requirements.latency_frames != 0
        {
            return Err("scratch lifecycle query differs from exact Program admission".into());
        }
        let checkpoint_layout = ResourceLayout::new(program, "scratch", &admission.ir, &bytes, identity);
        Ok(Self { module, identity, checkpoint_layout, _file: file })
    }

    #[cfg(not(all(windows, target_arch = "x86_64")))]
    pub unsafe fn load(_: &Path, _: &Program, _: &ScratchAdmission) -> Result<Self, String> {
        Err("native scratch loader supports Windows x64 only".into())
    }

    pub fn requirements(&self) -> Requirements { self.module.requirements() }

    pub fn instance(&self, sample_rate: f32, max_frames: u32) -> Result<Instance<'_>, String> {
        let instance = self.module.instance(sample_rate, max_frames)?;
        if instance.state_bits().get(3) != Some(&self.identity) {
            return Err("prepared scratch state identity differs from exact Program admission".into());
        }
        Ok(instance)
    }

    pub fn checkpoint_bytes(&self, instance: &Instance<'_>) -> Result<Vec<u8>, String> {
        if !instance.belongs_to(&self.module) { return Err("scratch instance belongs to another loaded module".into()); }
        self.checkpoint_layout.encode(instance.state_bits(), None)
    }

    pub fn restore_checkpoint_bytes(&self, bytes: &[u8]) -> Result<Instance<'_>, String> {
        let words = self.checkpoint_layout.decode(bytes, None)?;
        let mut instance = self.instance(f32::from_bits(words[2]), words[1])?;
        unsafe { restore_validated(&mut instance, &words) }?;
        Ok(instance)
    }
}
