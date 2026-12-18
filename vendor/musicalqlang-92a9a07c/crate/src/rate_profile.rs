use crate::{backend, ir::Program, table_resource::sha256};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeRateProfile {
    #[default]
    NativeV1,
    Vst3WideV1,
}

impl NativeRateProfile {
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::NativeV1),
            1 => Some(Self::Vst3WideV1),
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "native-v1" => Some(Self::NativeV1),
            "vst3-wide-v1" => Some(Self::Vst3WideV1),
            _ => None,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::NativeV1 => "native-v1",
            Self::Vst3WideV1 => "vst3-wide-v1",
        }
    }

    pub const fn code(self) -> u32 {
        match self {
            Self::NativeV1 => 0,
            Self::Vst3WideV1 => 1,
        }
    }

    pub const fn minimum_hz(self) -> u32 {
        match self {
            Self::NativeV1 => 8000,
            Self::Vst3WideV1 => 1000,
        }
    }

    pub const fn maximum_hz(self) -> u32 {
        match self {
            Self::NativeV1 => 192000,
            Self::Vst3WideV1 => 1280000,
        }
    }

    pub const fn minimum_f32_bits(self) -> u32 {
        match self {
            Self::NativeV1 => 0x45fa0000,
            Self::Vst3WideV1 => 0x447a0000,
        }
    }

    pub const fn maximum_f32_bits(self) -> u32 {
        match self {
            Self::NativeV1 => 0x483b8000,
            Self::Vst3WideV1 => 0x499c4000,
        }
    }

    pub const fn contains_f32_bits(self, bits: u32) -> bool {
        bits >= self.minimum_f32_bits() && bits <= self.maximum_f32_bits()
    }

    pub const fn contains_f64_bits(self, bits: u64) -> bool {
        let (low, high) = match self {
            Self::NativeV1 => (0x40bf400000000000, 0x4107700000000000),
            Self::Vst3WideV1 => (0x408f400000000000, 0x4133880000000000),
        };
        bits >= low && bits <= high
    }
}

pub fn requirements_words(program: &Program, profile: NativeRateProfile) -> Result<[u32; 12], String> {
    backend::module_identity_for_rate_profile(program, profile)?;
    Ok([
        1, 48, u32::try_from(program.state_bytes()).map_err(|_| "native state size exceeds u32")?,
        4, program.params.len() as u32, program.inputs.len() as u32,
        program.outputs.len() as u32, backend::MAX_FRAMES, 0, 0,
        profile.minimum_hz(), profile.maximum_hz(),
    ])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateProfileBinding {
    pub profile: NativeRateProfile,
    pub module_identity: u32,
    pub requirements_sha256: String,
    pub llvm_ir_sha256: String,
    pub binding_sha256: String,
}

impl RateProfileBinding {
    pub fn json(&self) -> String {
        format!("{{\"version\":1,\"id\":\"{}\",\"code\":{},\"minimum_sample_rate\":{},\"maximum_sample_rate\":{},\"native_rate_type\":\"f32\",\"host_rate_policy\":\"finite-f64-admit-then-nearest-even-f32\",\"module_identity\":{},\"requirements_sha256\":\"{}\",\"llvm_ir_sha256\":\"{}\",\"binding_sha256\":\"{}\"}}",
            self.profile.id(), self.profile.code(), self.profile.minimum_hz(), self.profile.maximum_hz(),
            self.module_identity, self.requirements_sha256, self.llvm_ir_sha256, self.binding_sha256)
    }
}

pub fn binding(program: &Program, profile: NativeRateProfile, llvm_ir: &[u8]) -> Result<RateProfileBinding, String> {
    let module_identity = backend::module_identity_for_rate_profile(program, profile)?;
    let requirements = requirements_words(program, profile)?;
    let requirements_sha256 = sha256(&requirements.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
    let llvm_ir_sha256 = sha256(llvm_ir);
    let text = format!("musicalqlang.native-rate-profile/1\nid={}\ncode={}\nminimum_hz={}\nmaximum_hz={}\nmodule_identity={}\nrequirements_sha256={}\nllvm_ir_sha256={}\n", profile.id(), profile.code(), profile.minimum_hz(), profile.maximum_hz(), module_identity, requirements_sha256, llvm_ir_sha256);
    Ok(RateProfileBinding { profile, module_identity, requirements_sha256, llvm_ir_sha256, binding_sha256: sha256(text.as_bytes()) })
}
