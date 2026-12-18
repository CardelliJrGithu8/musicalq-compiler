use musicalqlang::{host::Module, rate_profile::NativeRateProfile, table_resource::sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::Path,
};

pub struct PinnedModule {
    module: Module,
    _file: File,
    sha256: String,
}

impl PinnedModule {
    pub unsafe fn load(path: &Path, expected: Option<&str>) -> Result<Self, String> {
        unsafe {
            Self::load_inner(
                path,
                expected,
                NativeRateProfile::NativeV1,
                "checkpoint requires different exact DLL bytes; migration is not implicit",
            )
        }
    }

    #[allow(dead_code)]
    pub unsafe fn load_for_build(
        path: &Path,
        expected: &str,
        profile: NativeRateProfile,
    ) -> Result<Self, String> {
        unsafe {
            Self::load_inner(
                path,
                Some(expected),
                profile,
                "DLL bytes differ from build receipt",
            )
        }
    }

    #[allow(dead_code)]
    pub unsafe fn load_exact(path: &Path, expected: &str) -> Result<Self, String> {
        unsafe {
            Self::load_inner(path, Some(expected), NativeRateProfile::NativeV1,
                "native file does not match the expected DLL SHA-256")
        }
    }

    unsafe fn load_inner(
        path: &Path,
        expected: Option<&str>,
        profile: NativeRateProfile,
        mismatch: &str,
    ) -> Result<Self, String> {
        let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
        if !path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("dll"))
        {
            return Err("checkpoint library must have a DLL extension".into());
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let mut file = options.open(&path).map_err(|error| error.to_string())?;
        if !file
            .metadata()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("checkpoint library must be a regular file".into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        let hash = sha256(&bytes);
        if expected.is_some_and(|expected| expected != hash) {
            return Err(mismatch.into());
        }
        let module = unsafe { Module::load_with_rate_profile(&path, profile) }?;
        Ok(Self {
            module,
            _file: file,
            sha256: hash,
        })
    }

    pub fn module(&self) -> &Module {
        &self.module
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}
