use crate::ir::{tap_delay, HostTimeField, Op, Program, Rate, Type, Value};
use crate::rate_profile::NativeRateProfile;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

mod conditional;
pub(crate) mod group_completion;
mod host_time;
mod retirement;
mod state_schedule;
mod sample_bank;
mod scratch;
#[cfg(test)]
mod scratch_emit_tests;
#[cfg(test)]
mod sample_emit_tests;
#[cfg(test)]
mod host_time_leaf_tests;
pub use group_completion::{
    GroupCompletionAdmission, GroupCompletionBackend, GroupCompletionBuild, VoiceReportLayout,
};
pub use retirement::{
    RetirementAdmission, RetirementBackend, RetirementBuild, RETIREMENT_EVENT_EXPORTS,
    RETIREMENT_ORDINARY_EXPORTS, STEREO_RETIREMENT_EVENT_EXPORTS, STEREO_RETIREMENT_ORDINARY_EXPORTS,
};
pub(crate) use retirement::binding as retirement_binding;

pub const TARGET: &str = "x86_64-pc-windows-msvc";
pub const LLVM_VERSION: &str = "22.1.8";
pub const TARGET_CPU: &str = "x86-64";
pub const TARGET_FEATURES: &str = "+cmov,+cx8,+fxsr,+mmx,+sse,+sse2,+x87";
pub const CLEARED_ENVIRONMENT: [&str; 3] = ["CCC_OVERRIDE_OPTIONS", "LINK", "_LINK_"];
pub const MAX_FRAMES: u32 = 4096;
pub const MAGIC: u32 = 1096107009;
pub const FP_ENVIRONMENT: u32 = 0x9FC0;
const _: () = assert!(
    FP_ENVIRONMENT & 0x6000 == 0,
    "FP_ENVIRONMENT must round to nearest even: LLVM LangRef 22.1.8 (Floating-Point Environment) assumes the default rounding mode outside strictfp, and the backend emits no strictfp"
);
const _: () = assert!(
    FP_ENVIRONMENT & 0x1F80 == 0x1F80,
    "FP_ENVIRONMENT must mask every floating-point exception: LLVM LangRef 22.1.8 (Floating-Point Environment) assumes exceptions do not trap outside strictfp"
);
const _: () = assert!(
    FP_ENVIRONMENT & 0x8040 == 0x8040,
    "FP_ENVIRONMENT must set FTZ and DAZ: the process exports declare \"denormal-fp-math\"=\"preserve-sign,preserve-sign\" (LLVM LangRef 22.1.8, Floating-Point Environment and function attributes)"
);
pub const EVENT_CAPACITY: u32 = 4096;
pub const EVENT_BYTES: u32 = 12;
pub const EVENT_REQUIREMENTS_BYTES: u32 = 20;
pub const EXPORT_NAMES: [&str; 8] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process",
    "aud_query_events",
    "aud_process_events",
];
pub const ASSEMBLE: [&str; 5] = [
    "--no-default-config",
    "-x",
    "assembler",
    "--target=x86_64-pc-windows-msvc",
    "-c",
];
pub const LAYOUT: &str =
    "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";

pub trait Backend {
    fn lower(&self, program: &Program) -> std::result::Result<String, String>;
    fn build(
        &self,
        program: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
    ) -> std::result::Result<Artifacts, String>;
}

pub struct Llvm;

pub struct LlvmPerFrame;

#[derive(Clone, Copy)]
enum NativeFamily<'a> {
    Ordinary,
    Completion,
    Retirement,
    HostTime,
    SampleBank,
    Scratch,
    VoiceGroup(group_completion::ReportMode<'a>),
}

impl NativeFamily<'_> {
    fn admit(self, p: &Program, profile: NativeRateProfile) -> Result<(), String> {
        if profile == NativeRateProfile::Vst3WideV1 {
            module_identity_for_rate_profile(p, profile)?;
        }
        match self {
            Self::Ordinary | Self::VoiceGroup(_) => refuse_completion(p),
            Self::Completion => admit_completion(p),
            Self::Retirement => retirement::admit(p),
            Self::HostTime => admit_host_time(p),
            Self::SampleBank => admit_sample_bank(p).map(|_| ()),
            Self::Scratch => admit_scratch(p),
        }
    }

    fn identity(self, p: &Program, profile: NativeRateProfile) -> Result<u32, String> {
        match self {
            Self::SampleBank => sample_bank_identity(p),
            Self::Scratch | Self::Retirement => layout_identity(p),
            _ => module_identity_for_rate_profile(p, profile),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScratchBackend {
    pub hoisted: bool,
}

pub struct ScratchAdmission {
    pub(crate) backend: ScratchBackend,
    pub(crate) ir: String,
    pub(crate) image: Vec<u8>,
}

pub struct ScratchBuild {
    pub artifacts: Artifacts,
    pub admission: ScratchAdmission,
}

impl ScratchBackend {
    fn lowering(self) -> Lowering {
        Lowering { hoist: self.hoisted, events: true, skip: false, schedule: false }
    }

    pub fn build_admitted(self, program: &Program, dir: &Path, name: &str, opt: u8) -> Result<ScratchBuild, String> {
        admit_scratch(program)?;
        check_artifact_name(name)?;
        fs::create_dir(dir).map_err(|error| format!("scratch admission requires a fresh build directory: {error}"))?;
        let artifacts = self.build(program, dir, name, opt, true)?;
        let ir = fs::read_to_string(&artifacts.ir).map_err(|error| error.to_string())?;
        let image = fs::read(artifacts.library.as_ref().ok_or("missing linked scratch DLL")?)
            .map_err(|error| error.to_string())?;
        Ok(ScratchBuild { artifacts, admission: ScratchAdmission { backend: self, ir, image } })
    }
}

impl Backend for ScratchBackend {
    fn lower(&self, program: &Program) -> Result<String, String> {
        self.lowering().lower_selected_family(program, NativeRateProfile::NativeV1, NativeFamily::Scratch)
    }

    fn build(&self, program: &Program, dir: &Path, name: &str, opt: u8, link: bool) -> Result<Artifacts, String> {
        self.lowering().build_selected_family(program, dir, name, opt, link, &[],
            NativeRateProfile::NativeV1, NativeFamily::Scratch).map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleBankBackend {
    pub hoisted: bool,
}

pub struct SampleBankAdmission {
    pub(crate) backend: SampleBankBackend,
    pub(crate) ir: String,
    pub(crate) image: Vec<u8>,
}

pub struct SampleBankBuild {
    pub artifacts: Artifacts,
    pub admission: SampleBankAdmission,
}

impl SampleBankBackend {
    fn lowering(self, program: &Program) -> Lowering {
        Lowering { hoist: self.hoisted, events: true, skip: program.scratch.is_empty(), schedule: false }
    }

    pub fn build_admitted(self, program: &Program, dir: &Path, name: &str, opt: u8) -> Result<SampleBankBuild, String> {
        admit_sample_bank(program)?;
        check_artifact_name(name)?;
        fs::create_dir(dir).map_err(|error| format!("sample bank admission requires a fresh build directory: {error}"))?;
        let artifacts = self.build(program, dir, name, opt, true)?;
        let ir = fs::read_to_string(&artifacts.ir).map_err(|error| error.to_string())?;
        let image = fs::read(artifacts.library.as_ref().ok_or("missing linked sample bank DLL")?)
            .map_err(|error| error.to_string())?;
        Ok(SampleBankBuild { artifacts, admission: SampleBankAdmission { backend: self, ir, image } })
    }
}

impl Backend for SampleBankBackend {
    fn lower(&self, program: &Program) -> Result<String, String> {
        self.lowering(program).lower_selected_family(program, NativeRateProfile::NativeV1, NativeFamily::SampleBank)
    }

    fn build(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool) -> Result<Artifacts, String> {
        self.lowering(program)
            .build_selected_family(program, dir, name, llvm_opt, link, &[], NativeRateProfile::NativeV1, NativeFamily::SampleBank)
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostTimeBackend {
    pub hoisted: bool,
}

pub struct HostTimeAdmission {
    pub(crate) backend: HostTimeBackend,
    pub(crate) profile: NativeRateProfile,
    pub(crate) ir: String,
    pub(crate) image: Vec<u8>,
}

pub struct HostTimeBuild {
    pub artifacts: Artifacts,
    pub admission: HostTimeAdmission,
}

impl HostTimeBackend {
    pub fn build_admitted(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8) -> std::result::Result<HostTimeBuild, String> {
        self.build_admitted_for_rate_profile(program, dir, name, llvm_opt, NativeRateProfile::NativeV1)
    }

    pub fn build_admitted_for_rate_profile(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8,
        profile: NativeRateProfile) -> Result<HostTimeBuild, String> {
        let artifacts = self.build_for_rate_profile(program, dir, name, llvm_opt, true, profile)?;
        let library = artifacts.library.as_ref().ok_or("host-time builder did not produce a linked image")?;
        let image = fs::read(library).map_err(|error| error.to_string())?;
        let ir = fs::read_to_string(&artifacts.ir).map_err(|error| error.to_string())?;
        Ok(HostTimeBuild { artifacts, admission: HostTimeAdmission { backend: *self, profile, ir, image } })
    }

    pub(crate) fn lower_for_rate_profile(&self, program: &Program, profile: NativeRateProfile) -> Result<String, String> {
        Lowering { hoist: self.hoisted, events: true, skip: true, schedule: false }
            .lower_selected_family(program, profile, NativeFamily::HostTime)
    }

    fn build_for_rate_profile(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool,
        profile: NativeRateProfile) -> Result<Artifacts, String> {
        Lowering { hoist: self.hoisted, events: true, skip: true, schedule: false }
            .build_selected_family(program, dir, name, llvm_opt, link, &[], profile, NativeFamily::HostTime)
            .map_err(|error| error.to_string())
    }
}

impl Backend for HostTimeBackend {
    fn lower(&self, program: &Program) -> Result<String, String> {
        self.lower_for_rate_profile(program, NativeRateProfile::NativeV1)
    }

    fn build(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool) -> Result<Artifacts, String> {
        self.build_for_rate_profile(program, dir, name, llvm_opt, link, NativeRateProfile::NativeV1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateProfileBackend {
    hoisted: bool,
    profile: NativeRateProfile,
    event_extension: Option<bool>,
}

impl RateProfileBackend {
    pub fn rate_profile(&self) -> NativeRateProfile { self.profile }

    pub fn with_event_extension(mut self, enabled: bool) -> Self {
        self.event_extension = Some(enabled);
        self
    }

    pub fn build_requiring(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool, require_events: bool) -> std::result::Result<Artifacts, String> {
        let explicit = [
            Lowering { hoist: self.hoisted, events: self.event_extension.unwrap_or(true), skip: true, schedule: false },
            Lowering { hoist: false, events: self.event_extension.unwrap_or(true), skip: true, schedule: false },
        ];
        let attempts = if self.event_extension.is_some() {
            &explicit[..if self.hoisted { 2 } else { 1 }]
        } else if self.hoisted {
            &HOISTED_ATTEMPTS[..]
        } else {
            &PER_FRAME_ATTEMPTS[..]
        };
        build_first_fitting_profile(attempts, program, dir, name, llvm_opt, link, require_events, self.profile, self.event_extension)
    }
}

impl Backend for RateProfileBackend {
    fn lower(&self, program: &Program) -> std::result::Result<String, String> {
        Lowering { hoist: self.hoisted, events: self.event_extension.unwrap_or(true), skip: true, schedule: false }.lower_mode_with_profile(program, false, self.profile)
    }

    fn build(&self, program: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool) -> std::result::Result<Artifacts, String> {
        self.build_requiring(program, dir, name, llvm_opt, link, false)
    }
}

pub const V1_EXPORTS: [&str; 6] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process",
];

#[derive(Debug)]
pub struct Artifacts {
    pub ir: PathBuf,
    pub optimized_ir: PathBuf,
    pub assembly: PathBuf,
    pub object: PathBuf,
    pub library: Option<PathBuf>,
    pub maximum_stack_bytes: usize,
    pub lowering: &'static str,
    pub event_extension: bool,
    pub fallback: Vec<String>,
}

fn ty(t: Type) -> &'static str {
    match t {
        Type::F32 => "float",
        Type::I32 => "i32",
        Type::Bool => "i1",
    }
}

fn literal(v: Value) -> String {
    match v {
        Value::F32(v) => format!("0x{:016X}", (v as f64).to_bits()),
        Value::I32(v) => v.to_string(),
        Value::Bool(v) => (v as u8).to_string(),
    }
}

fn operand(p: &Program, i: usize, hoist: bool) -> String {
    match p.nodes[i].op {
        Op::Constant(v) => literal(v),
        Op::State(slot) if hoist => format!("%st{slot}"),
        _ => format!("%v{i}"),
    }
}

pub const OPAQUE_ASM: &str = "asm sideeffect \"\", \"=x,0\"";
pub const MIN_ASM: &str = "asm sideeffect \"minss $2, $0\", \"=x,0,x\"";
pub const MAX_ASM: &str = "asm sideeffect \"maxss $2, $0\", \"=x,0,x\"";
pub const TRUNCATE_ASM: &str = "asm sideeffect \"cvttss2si $1, $0\", \"=r,x\"";
pub const OPAQUE_ATTRIBUTES: &str =
    "attributes #0 = { nounwind memory(inaccessiblemem: readwrite) }";

fn f32_constant(p: &Program, i: usize) -> bool {
    matches!(p.nodes[i].op, Op::Constant(Value::F32(_)))
}

fn opaque_constant(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("  %")?;
    let (name, rest) = rest.split_once(" = call float ")?;
    let rest = rest.strip_prefix(OPAQUE_ASM)?.strip_prefix("(float 0x")?;
    let value = rest.strip_suffix(") #0")?;
    (value.len() == 16 && value.bytes().all(|b| b.is_ascii_hexdigit())).then_some((name, value))
}

fn renamed(line: &str, names: &std::collections::HashMap<String, String>) -> String {
    if names.is_empty() || !line.contains('%') {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        out.push_str(names.get(name).map_or(name, String::as_str));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn share_opaque_constants(ir: &str) -> String {
    let lines: Vec<&str> = ir.lines().collect();
    let mut out = String::with_capacity(ir.len());
    let mut start = 0;
    while start < lines.len() {
        let end = (start + 1..lines.len())
            .find(|&i| lines[i].starts_with("define "))
            .unwrap_or(lines.len());
        let mut names = std::collections::HashMap::new();
        let mut first = std::collections::HashMap::new();
        let mut dropped = vec![false; end - start];
        for (k, line) in lines[start..end].iter().enumerate() {
            if !line.starts_with(' ') && line.ends_with(':') {
                first.clear();
            }
            if let Some((name, value)) = opaque_constant(line) {
                match first.get(value) {
                    Some(kept) => {
                        names.insert(name.to_string(), String::clone(kept));
                        dropped[k] = true;
                    }
                    None => {
                        first.insert(value.to_string(), name.to_string());
                    }
                }
            }
        }
        for (k, line) in lines[start..end].iter().enumerate() {
            if !dropped[k] {
                out.push_str(&renamed(line, &names));
                out.push('\n');
            }
        }
        start = end;
    }
    out
}

fn opaque(s: &mut String, name: &str, value: &str) {
    writeln!(s, "  %{name} = call float {OPAQUE_ASM}(float {value}) #0").unwrap();
}

fn opaque_operand(s: &mut String, p: &Program, i: usize, name: String, hoist: bool) -> String {
    if f32_constant(p, i) {
        opaque(s, &name, &operand(p, i, hoist));
        format!("%{name}")
    } else {
        operand(p, i, hoist)
    }
}

fn slot_ptr(s: &mut String, name: &str, index: usize) {
    writeln!(s, "  %{name} = getelementptr i32, ptr %state, i64 {index}").unwrap();
}

pub const LOWEST_ADDRESS: u64 = 0x1_0000;
pub const USER_ADDRESS_LIMIT: u64 = 0x8000_0000_0000;

fn pointer_check(s: &mut String, name: &str, pointer: &str) {
    writeln!(s, "  %{name}addr = ptrtoint ptr %{pointer} to i64\n  %{name}align = and i64 %{name}addr, 3\n  %{name}aligned = icmp eq i64 %{name}align, 0\n  %{name}notnull = icmp ne ptr %{pointer}, null\n  %{name}low = icmp uge i64 %{name}addr, {LOWEST_ADDRESS}\n  %{name}user = icmp ult i64 %{name}addr, {USER_ADDRESS_LIMIT}\n  %{name}range = and i1 %{name}low, %{name}user\n  %{name}placed = and i1 %{name}aligned, %{name}range\n  %{name}ok = and i1 %{name}placed, %{name}notnull").unwrap();
}

pub const EXACT_SIZE_TAG: u32 = 1;
pub const LRINT: &str = "@llvm.lrint.i32.f32";
pub const SQRT: &str = "@llvm.sqrt.f32";
pub const FABS: &str = "@llvm.fabs.f32";

fn exact_size(p: &Program) -> Option<u32> {
    (p.header_words() == 5).then(|| u32::try_from(p.state_bytes()).unwrap_or(u32::MAX))
}

pub fn module_identity(p: &Program) -> std::result::Result<u32, String> {
    admit_native(p)?;
    layout_identity(p)
}

fn layout_identity(p: &Program) -> std::result::Result<u32, String> {
    let words = if exact_size(p).is_none() {
        u32::try_from(p.state_bytes() / 4)
            .ok()
            .filter(|w| *w < 4096)
            .ok_or_else(|| {
                format!(
                    "state size {} bytes exceeds the 4095 words header word 3 can tag",
                    p.state_bytes()
                )
            })?
    } else {
        u32::try_from(p.state_bytes()).map_err(|_| {
            format!(
                "state size {} bytes does not fit header word 4",
                p.state_bytes()
            )
        })?;
        EXACT_SIZE_TAG
    };
    let mut h: u32 = 0x811c_9dc5;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u32::from(*b);
            h = h.wrapping_mul(0x0100_0193);
        }
    };
    feed(p.name.as_bytes());
    if p.mono() {
        feed(&[u8::from(p.has_input()), 0]);
    } else {
        feed(&[0xfc, p.inputs.len() as u8, p.outputs.len() as u8, 0]);
    }
    for slot in &p.states {
        feed(slot.name.as_bytes());
        feed(&[match slot.initial.ty() {
            Type::F32 => 1,
            Type::I32 => 2,
            Type::Bool => 3,
        }]);
    }
    feed(&[0xff]);
    for slot in &p.params {
        feed(slot.name.as_bytes());
        feed(&[0]);
    }
    if !p.delays.is_empty() {
        feed(&[0xfe]);
        for delay in &p.delays {
            feed(delay.name.as_bytes());
            feed(&[4]);
            feed(&delay.capacity.to_le_bytes());
        }
    }
    if !p.scratch.is_empty() {
        feed(&[0xfb]);
        for buffer in &p.scratch {
            for key in [&buffer.name, &buffer.owner] {
                feed(&(key.len() as u64).to_le_bytes());
                feed(key.as_bytes());
            }
            feed(&buffer.capacity.to_le_bytes());
        }
    }
    if p.completion.is_some() {
        feed(&[0xfd, 0x01]);
    }
    if p.host_time.bits() != 0 {
        feed(b"\0musicalq-host-time-v1\0");
        feed(&[p.host_time.bits()]);
    }
    Ok(words << 20 | ((h ^ (h >> 20)) & 0xF_FFFF))
}

pub(crate) fn scratch_identity(p: &Program) -> Result<u32, String> {
    admit_scratch(p)?;
    layout_identity(p)
}

pub(crate) fn sample_bank_identity(p: &Program) -> Result<u32, String> {
    let shape = admit_sample_bank(p)?;
    let mut fingerprint = 0x811c_9dc5u32;
    for byte in shape.query_words().into_iter().flat_map(u32::to_le_bytes) {
        fingerprint = (fingerprint ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    if !p.sample_lanes.is_empty() {
        for byte in p.sample_lanes.iter().flat_map(|lane| (lane.len() as u64).to_le_bytes().into_iter().chain(lane.bytes())) {
            fingerprint = (fingerprint ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    }
    Ok(layout_identity(p)? ^ (0x80000 | (fingerprint & 0x7ffff)))
}

fn state_guard(s: &mut String, identity: u32, exact: Option<u32>) {
    state_guard_with(s, false, identity, exact);
}

pub fn module_identity_for_rate_profile(p: &Program, profile: NativeRateProfile) -> std::result::Result<u32, String> {
    if profile == NativeRateProfile::Vst3WideV1 && p.completion.is_some() {
        return Err("vst3-wide-v1 supports ordinary native artifacts only; completion and retirement remain native-v1".into());
    }
    let identity = module_identity(p)?;
    Ok(if profile == NativeRateProfile::NativeV1 { identity } else { identity ^ 0x00080000 })
}

fn state_guard_with(s: &mut String, fp_environment: bool, identity: u32, exact: Option<u32>) {
    s.push_str("entry:\n");
    if fp_environment {
        s.push_str("  %fpsaved = alloca i32, align 4\n  %fpmode = alloca i32, align 4\n");
    }
    pointer_check(s, "s", "state");
    let prepared = if exact.is_some() {
        "sizecheck"
    } else {
        "ready"
    };
    writeln!(s, "  br i1 %sok, label %magiccheck, label %invalid\nmagiccheck:\n  %magic = load i32, ptr %state, align 4\n  %identityptr = getelementptr i32, ptr %state, i64 3\n  %identity = load i32, ptr %identityptr, align 4\n  %magicok = icmp eq i32 %magic, {MAGIC}\n  %identityok = icmp eq i32 %identity, {identity}\n  %prepared = and i1 %magicok, %identityok\n  br i1 %prepared, label %{prepared}, label %invalid\ninvalid:\n  ret i32 1").unwrap();
    if let Some(bytes) = exact {
        writeln!(s, "sizecheck:\n  %sizeptr = getelementptr i32, ptr %state, i64 4\n  %sizeword = load i32, ptr %sizeptr, align 4\n  %sized = icmp eq i32 %sizeword, {bytes}\n  br i1 %sized, label %ready, label %invalid").unwrap();
    }
    s.push_str("ready:\n");
}

fn delay_reset(s: &mut String, p: &Program) {
    if p.delays.is_empty() {
        return;
    }
    s.push_str("  br label %dlzpre\ndlzpre:\n");
    for k in 0..p.delays.len() {
        slot_ptr(s, &format!("dlreset{k}"), p.write_index_word(k));
        writeln!(s, "  store i32 0, ptr %dlreset{k}, align 4").unwrap();
    }
    slot_ptr(s, "dlzbase", p.ring_word(0));
    writeln!(s, "  br label %dlzero\ndlzero:\n  %dlzi = phi i64 [ 0, %dlzpre ], [ %dlzn, %dlzero ]\n  %dlzp = getelementptr i32, ptr %dlzbase, i64 %dlzi\n  store i32 0, ptr %dlzp, align 4\n  %dlzn = add i64 %dlzi, 1\n  %dlzmore = icmp ult i64 %dlzn, {}\n  br i1 %dlzmore, label %dlzero, label %dlzdone\ndlzdone:", p.ring_words()).unwrap();
}

fn delay_load(s: &mut String, p: &Program, k: usize, target: &str) {
    let capacity = p.delays[k].capacity;
    slot_ptr(s, &format!("dlslot{k}"), p.write_index_word(k));
    writeln!(s, "  %dlraw{k} = load i32, ptr %dlslot{k}, align 4\n  %dlok{k} = icmp ult i32 %dlraw{k}, {capacity}\n  %{target} = select i1 %dlok{k}, i32 %dlraw{k}, i32 0").unwrap();
    slot_ptr(s, &format!("dlring{k}"), p.ring_word(k));
}

fn delay_writes(s: &mut String, p: &Program, hoist: bool) {
    for w in &p.delay_writes {
        let k = w.slot;
        let capacity = p.delays[k].capacity;
        let value = opaque_operand(s, p, w.value, format!("okd{k}"), hoist);
        writeln!(s, "  %dlwi{k} = zext i32 %dlw{k} to i64\n  %dlwp{k} = getelementptr float, ptr %dlring{k}, i64 %dlwi{k}\n  store float {value}, ptr %dlwp{k}, align 4\n  %dlinc{k} = add i32 %dlw{k}, 1\n  %dlwrap{k} = icmp eq i32 %dlinc{k}, {capacity}\n  %dlnext{k} = select i1 %dlwrap{k}, i32 0, i32 %dlinc{k}").unwrap();
        if !hoist {
            writeln!(s, "  store i32 %dlnext{k}, ptr %dlslot{k}, align 4").unwrap();
        }
    }
}

fn tap_ir(s: &mut String, p: &Program, i: usize, k: usize, d: usize, value: &str) {
    let capacity = p.delays[k].capacity;
    if let Op::Constant(v) = p.nodes[d].op {
        writeln!(
            s,
            "  %tap{i}.j0 = add i32 %dlw{k}, {}",
            capacity - tap_delay(v, capacity)
        )
        .unwrap();
    } else {
        let floating = p.nodes[d].ty == Type::F32;
        let d = value;
        if floating {
            let (one, top) = (
                literal(Value::F32(1.0)),
                literal(Value::F32(capacity as f32)),
            );
            writeln!(s, "  %tap{i}.ge = fcmp oge float {d}, {one}\n  %tap{i}.lo = select i1 %tap{i}.ge, float {d}, float {one}\n  %tap{i}.le = fcmp ole float %tap{i}.lo, {top}\n  %tap{i}.f = select i1 %tap{i}.le, float %tap{i}.lo, float {top}\n  %tap{i}.d = call i32 {LRINT}(float %tap{i}.f)").unwrap();
        } else {
            writeln!(s, "  %tap{i}.small = icmp slt i32 {d}, 1\n  %tap{i}.lo = select i1 %tap{i}.small, i32 1, i32 {d}\n  %tap{i}.big = icmp sgt i32 %tap{i}.lo, {capacity}\n  %tap{i}.d = select i1 %tap{i}.big, i32 {capacity}, i32 %tap{i}.lo").unwrap();
        }
        writeln!(s, "  %tap{i}.wc = add i32 %dlw{k}, {capacity}\n  %tap{i}.j0 = sub i32 %tap{i}.wc, %tap{i}.d").unwrap();
    }
    writeln!(s, "  %tap{i}.over = icmp uge i32 %tap{i}.j0, {capacity}\n  %tap{i}.j1 = sub i32 %tap{i}.j0, {capacity}\n  %tap{i}.j = select i1 %tap{i}.over, i32 %tap{i}.j1, i32 %tap{i}.j0\n  %tap{i}.j64 = zext i32 %tap{i}.j to i64\n  %tap{i}.p = getelementptr float, ptr %dlring{k}, i64 %tap{i}.j64\n  %v{i} = load float, ptr %tap{i}.p, align 4").unwrap();
}

pub fn store_words(p: &Program) -> (usize, usize) {
    let header = p.header_words();
    let delays = p.delays.len() + p.ring_words();
    let scratch = p.scratch.iter().map(|slot| slot.capacity as usize).sum::<usize>();
    (
        header + p.states.len() + p.params.len() + delays + scratch + 4 * usize::from(p.completion.is_some()),
        p.states.len() + delays + scratch + 4 * usize::from(p.completion.is_some()),
    )
}

fn fp_enter(s: &mut String) {
    writeln!(s, "  call void asm sideeffect \"stmxcsr $0\", \"=*m,~{{memory}},~{{dirflag}},~{{fpsr}},~{{flags}}\"(ptr elementtype(i32) %fpsaved)\n  %fpold = load i32, ptr %fpsaved, align 4\n  %fpcontrol = and i32 %fpold, -64\n  %fpsame = icmp eq i32 %fpcontrol, {FP_ENVIRONMENT}\n  br i1 %fpsame, label %fpready, label %fpswitch\nfpswitch:\n  store i32 {FP_ENVIRONMENT}, ptr %fpmode, align 4\n  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{{memory}},~{{dirflag}},~{{fpsr}},~{{flags}}\"(ptr elementtype(i32) %fpmode)\n  br label %fpready\nfpready:").unwrap();
}

fn fp_leave(s: &mut String) {
    s.push_str("  br i1 %fpsame, label %fpkept, label %fprestore\nfprestore:\n  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory},~{dirflag},~{fpsr},~{flags}\"(ptr elementtype(i32) %fpsaved)\n  br label %fpkept\nfpkept:\n");
}

fn reset_stores(s: &mut String, p: &Program, params: bool) {
    for (i, slot) in p.states.iter().enumerate() {
        slot_ptr(s, &format!("resetstate{i}"), p.header_words() + i);
        writeln!(
            s,
            "  store i32 {}, ptr %resetstate{i}, align 4",
            slot.initial.bits()
        )
        .unwrap();
    }
    if params {
        for (i, slot) in p.params.iter().enumerate() {
            slot_ptr(
                s,
                &format!("resetparam{i}"),
                p.header_words() + p.states.len() + i,
            );
            writeln!(
                s,
                "  store i32 {}, ptr %resetparam{i}, align 4",
                slot.initial.bits()
            )
            .unwrap();
        }
    }
}

fn completion_clear(s: &mut String, p: &Program) {
    if p.completion.is_some() {
        for k in 0..4 {
            slot_ptr(s, &format!("completion_clear{k}"), p.state_bytes() / 4 - 4 + k);
            writeln!(s, "  store i32 0, ptr %completion_clear{k}, align 4").unwrap();
        }
    }
}

fn buffer_checks(s: &mut String, p: &Program) {
    pointer_check(s, "o", "output");
    writeln!(s, "  %count = zext i32 %frames to i64\n  %bytes = mul i64 %count, 4\n  %oend = add i64 %oaddr, %bytes\n  %send = add i64 %saddr, {}\n  %ooverflow = icmp ult i64 %oend, %oaddr\n  %soverflow = icmp ult i64 %send, %saddr\n  %overflow = or i1 %ooverflow, %soverflow\n  %nowrap = xor i1 %overflow, true\n  %before = icmp ule i64 %oend, %saddr\n  %after = icmp ule i64 %send, %oaddr\n  %separate = or i1 %before, %after\n  %oa = and i1 %separate, %o_ok_placeholder\n  %ovalid = and i1 %oa, %nowrap", p.state_bytes()).unwrap();
    *s = s.replace("%o_ok_placeholder", "%ook");
    if p.has_input() {
        pointer_check(s, "in", "input");
        s.push_str("  %iend = add i64 %inaddr, %bytes\n  %inoverflow = icmp ult i64 %iend, %inaddr\n  %innowrap = xor i1 %inoverflow, true\n  %ibefore = icmp ule i64 %iend, %saddr\n  %iafter = icmp ule i64 %send, %inaddr\n  %iseparate = or i1 %ibefore, %iafter\n  %iok = and i1 %inok, %iseparate\n  %ivalid = and i1 %iok, %innowrap\n  %io_before = icmp ule i64 %iend, %oaddr\n  %io_after = icmp ule i64 %oend, %inaddr\n  %io_same = icmp eq i64 %inaddr, %oaddr\n  %io_separate = or i1 %io_before, %io_after\n  %io_valid = or i1 %io_separate, %io_same\n  %both = and i1 %ovalid, %ivalid\n  %valid = and i1 %both, %io_valid\n");
    } else {
        s.push_str("  %valid = and i1 %ovalid, true\n");
    }
}

fn range_check(s: &mut String, name: &str, pointer: &str, align_mask: u64, bytes: &str) {
    writeln!(s, "  %{name}addr = ptrtoint ptr %{pointer} to i64\n  %{name}align = and i64 %{name}addr, {align_mask}\n  %{name}aligned = icmp eq i64 %{name}align, 0\n  %{name}notnull = icmp ne ptr %{pointer}, null\n  %{name}low = icmp uge i64 %{name}addr, {LOWEST_ADDRESS}\n  %{name}end = add i64 %{name}addr, {bytes}\n  %{name}nowrap = icmp uge i64 %{name}end, %{name}addr\n  %{name}high = icmp ule i64 %{name}end, {USER_ADDRESS_LIMIT}\n  %{name}a = and i1 %{name}aligned, %{name}notnull\n  %{name}b = and i1 %{name}low, %{name}nowrap\n  %{name}c = and i1 %{name}a, %{name}b\n  %{name}ok = and i1 %{name}c, %{name}high").unwrap();
}

fn conjunction(s: &mut String, prefix: &str, terms: &[String], target: &str) {
    let mut acc = terms[0].clone();
    for (k, term) in terms.iter().enumerate().skip(1) {
        writeln!(s, "  %{prefix}{k} = and i1 {acc}, {term}").unwrap();
        acc = format!("%{prefix}{k}");
    }
    writeln!(s, "  %{target} = and i1 {acc}, true").unwrap();
}

fn channel_checks(s: &mut String, p: &Program) {
    let (ins, outs) = (p.inputs.len(), p.outputs.len());
    writeln!(s, "  %count = zext i32 %frames to i64\n  %bytes = mul i64 %count, 4\n  %send = add i64 %saddr, {}", p.state_bytes()).unwrap();
    range_check(s, "oarr", "outputs", 7, &(8 * outs).to_string());
    let mut arrays = vec!["%oarrok".to_string()];
    if ins > 0 {
        range_check(s, "iarr", "inputs", 7, &(8 * ins).to_string());
        arrays.push("%iarrok".into());
    }
    conjunction(s, "arr", &arrays, "arraysok");
    s.push_str("  br i1 %arraysok, label %fetch, label %badbuffers\nfetch:\n");
    for (array, slot, channel, n) in [("outputs", "outslot", "outch", outs), ("inputs", "inslot", "inch", ins)] {
        for c in 0..n {
            writeln!(s, "  %{slot}{c} = getelementptr ptr, ptr %{array}, i64 {c}\n  %{channel}{c} = load volatile ptr, ptr %{slot}{c}, align 8").unwrap();
        }
    }
    let mut terms = Vec::new();
    for (prefix, channel, n) in [("oc", "outch", outs), ("ic", "inch", ins)] {
        for c in 0..n {
            let name = format!("{prefix}{c}");
            range_check(s, &name, &format!("{channel}{c}"), 3, "%bytes");
            writeln!(s, "  %{name}before = icmp ule i64 %{name}end, %saddr\n  %{name}after = icmp ule i64 %send, %{name}addr\n  %{name}apart = or i1 %{name}before, %{name}after\n  %{name}valid = and i1 %{name}ok, %{name}apart").unwrap();
            terms.push(format!("%{name}valid"));
        }
    }
    for a in 0..outs {
        for b in a + 1..outs {
            writeln!(s, "  %oo{a}x{b}before = icmp ule i64 %oc{a}end, %oc{b}addr\n  %oo{a}x{b}after = icmp ule i64 %oc{b}end, %oc{a}addr\n  %oo{a}x{b} = or i1 %oo{a}x{b}before, %oo{a}x{b}after").unwrap();
            terms.push(format!("%oo{a}x{b}"));
        }
    }
    for i in 0..ins {
        for o in 0..outs {
            writeln!(s, "  %io{i}x{o}before = icmp ule i64 %ic{i}end, %oc{o}addr\n  %io{i}x{o}after = icmp ule i64 %oc{o}end, %ic{i}addr\n  %io{i}x{o}same = icmp eq i64 %ic{i}addr, %oc{o}addr\n  %io{i}x{o}apart = or i1 %io{i}x{o}before, %io{i}x{o}after\n  %io{i}x{o} = or i1 %io{i}x{o}apart, %io{i}x{o}same").unwrap();
            terms.push(format!("%io{i}x{o}"));
        }
    }
    conjunction(s, "chk", &terms, "valid");
}

fn audio_checks(s: &mut String, p: &Program) {
    if !uses_channel_pointers(p) {
        buffer_checks(s, p);
    } else {
        channel_checks(s, p);
    }
}

fn uses_channel_pointers(p: &Program) -> bool {
    !p.mono() || p.sample_bank.is_some() || p.host_time.bits() != 0
}

fn output_stores(s: &mut String, p: &Program, hoist: bool) {
    if !uses_channel_pointers(p) {
        writeln!(s, "  %outptr = getelementptr float, ptr %output, i64 %frame\n  store float {}, ptr %outptr, align 4", operand(p, p.outputs[0].node, hoist)).unwrap();
        return;
    }
    for (c, output) in p.outputs.iter().enumerate() {
        writeln!(s, "  %outptr{c} = getelementptr float, ptr %outch{c}, i64 %frame\n  store float {}, ptr %outptr{c}, align 4", operand(p, output.node, hoist)).unwrap();
    }
}

pub const CHANNEL_EXPORT_NAMES: [&str; 8] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process_channels",
    "aud_query_events",
    "aud_process_channels_events",
];

pub const CHANNEL_V1_EXPORTS: [&str; 6] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process_channels",
];

pub fn export_names(p: &Program, events: bool) -> &'static [&'static str] {
    if p.sample_bank.is_some() {
        return &SAMPLE_BANK_EXPORTS;
    }
    if p.host_time.bits() != 0 {
        return &HOST_TIME_EXPORTS;
    }
    match (p.mono(), events) {
        (true, true) => &EXPORT_NAMES,
        (true, false) => &V1_EXPORTS,
        (false, true) => &CHANNEL_EXPORT_NAMES,
        (false, false) => &CHANNEL_V1_EXPORTS,
    }
}

fn events_export(name: &str) -> bool {
    matches!(name, "aud_process_events" | "aud_process_channels_events" |
        "aud_process_host_time_events_v1" | "aud_process_sample_bank_events_v1" |
        "aud_process_voice_group_events_v1")
}

pub const HOST_TIME_EXPORTS: [&str; 7] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param",
    "aud_query_host_time_v1", "aud_process_host_time_events_v1"];

pub(crate) const fn host_time_query_words(mask: u8) -> [u32; 8] {
    [1, 32, 20, 4, mask as u32, 15, 1, MAX_FRAMES]
}

pub const SAMPLE_BANK_EXPORTS: [&str; 7] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param",
    "aud_query_sample_bank_v1", "aud_process_sample_bank_events_v1"];

fn table_lerp_ir(s: &mut String, i: usize, resource: u32, count: usize, fraction: &str) {
    writeln!(s, "  %lerp{i}.next.raw = add i64 %lerp{i}.bounded, 1\n  %lerp{i}.end = icmp eq i64 %lerp{i}.next.raw, {count}\n  %lerp{i}.next = select i1 %lerp{i}.end, i64 0, i64 %lerp{i}.next.raw\n  %lerp{i}.a.ptr = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 %lerp{i}.bounded\n  %lerp{i}.a.word = load i32, ptr %lerp{i}.a.ptr, align 4\n  %lerp{i}.b.ptr = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 %lerp{i}.next\n  %lerp{i}.b.word = load i32, ptr %lerp{i}.b.ptr, align 4\n  %lerp{i}.fraction.word = bitcast float {fraction} to i32\n  %lerp{i}.exponent = and i32 %lerp{i}.fraction.word, 2139095040\n  %lerp{i}.normal = icmp ne i32 %lerp{i}.exponent, 0\n  %lerp{i}.finite = icmp ne i32 %lerp{i}.exponent, 2139095040\n  %lerp{i}.fraction.positive = icmp sge i32 %lerp{i}.fraction.word, 0\n  %lerp{i}.finite.normal = and i1 %lerp{i}.normal, %lerp{i}.finite\n  %lerp{i}.admitted = and i1 %lerp{i}.finite.normal, %lerp{i}.fraction.positive\n  %lerp{i}.nonnegative = select i1 %lerp{i}.admitted, i32 %lerp{i}.fraction.word, i32 0\n  %lerp{i}.over.one = icmp ugt i32 %lerp{i}.nonnegative, 1065353216\n  %lerp{i}.t.word = select i1 %lerp{i}.over.one, i32 1065353216, i32 %lerp{i}.nonnegative\n  %lerp{i}.t = bitcast i32 %lerp{i}.t.word to float\n  %lerp{i}.a = bitcast i32 %lerp{i}.a.word to float\n  %lerp{i}.b = bitcast i32 %lerp{i}.b.word to float").unwrap();
    opaque(s, &format!("lerp{i}.ao"), &format!("%lerp{i}.a"));
    opaque(s, &format!("lerp{i}.bo"), &format!("%lerp{i}.b"));
    opaque(s, &format!("lerp{i}.to"), &format!("%lerp{i}.t"));
    writeln!(s, "  %lerp{i}.difference.raw = fsub float %lerp{i}.bo, %lerp{i}.ao").unwrap();
    opaque(s, &format!("lerp{i}.difference"), &format!("%lerp{i}.difference.raw"));
    writeln!(s, "  %lerp{i}.scaled.raw = fmul float %lerp{i}.difference, %lerp{i}.to").unwrap();
    opaque(s, &format!("lerp{i}.scaled"), &format!("%lerp{i}.scaled.raw"));
    writeln!(s, "  %lerp{i}.value = fadd float %lerp{i}.ao, %lerp{i}.scaled\n  %lerp{i}.value.word = bitcast float %lerp{i}.value to i32\n  %lerp{i}.zero = icmp eq i32 %lerp{i}.t.word, 0\n  %lerp{i}.one = icmp eq i32 %lerp{i}.t.word, 1065353216\n  %lerp{i}.equal = icmp eq i32 %lerp{i}.a.word, %lerp{i}.b.word\n  %lerp{i}.first = or i1 %lerp{i}.zero, %lerp{i}.equal\n  %lerp{i}.second = select i1 %lerp{i}.one, i32 %lerp{i}.b.word, i32 %lerp{i}.value.word\n  %lerp{i}.result = select i1 %lerp{i}.first, i32 %lerp{i}.a.word, i32 %lerp{i}.second\n  %v{i} = bitcast i32 %lerp{i}.result to float").unwrap();
}

fn table_cycle_ir(s: &mut String, i: usize, resource: u32, count: usize, phase: &str) {
    let zero = literal(Value::F32(0.0));
    let one = literal(Value::F32(1.0));
    let positive = literal(Value::F32(8388608.0));
    let negative = literal(Value::F32(-8388608.0));
    let length = literal(Value::F32(count as f32));
    writeln!(s, "  %cycle{i}.word = bitcast float {phase} to i32\n  %cycle{i}.magnitude = and i32 %cycle{i}.word, 2147483647\n  %cycle{i}.normal = icmp uge i32 %cycle{i}.magnitude, 8388608\n  %cycle{i}.fractional = icmp ult i32 %cycle{i}.magnitude, 1258291200\n  %cycle{i}.admitted = and i1 %cycle{i}.normal, %cycle{i}.fractional\n  %cycle{i}.safe.word = select i1 %cycle{i}.admitted, i32 %cycle{i}.word, i32 0\n  %cycle{i}.safe = bitcast i32 %cycle{i}.safe.word to float\n  %cycle{i}.negative = icmp slt i32 %cycle{i}.safe.word, 0\n  %cycle{i}.magic = select i1 %cycle{i}.negative, float {negative}, float {positive}").unwrap();
    opaque(s, &format!("cycle{i}.v"), &format!("%cycle{i}.safe"));
    writeln!(s, "  %cycle{i}.sum.raw = fadd float %cycle{i}.v, %cycle{i}.magic").unwrap();
    opaque(s, &format!("cycle{i}.sum"), &format!("%cycle{i}.sum.raw"));
    writeln!(s, "  %cycle{i}.near.raw = fsub float %cycle{i}.sum, %cycle{i}.magic").unwrap();
    opaque(s, &format!("cycle{i}.near"), &format!("%cycle{i}.near.raw"));
    writeln!(s, "  %cycle{i}.lower.raw = fsub float %cycle{i}.near, {one}").unwrap();
    opaque(s, &format!("cycle{i}.lower"), &format!("%cycle{i}.lower.raw"));
    writeln!(s, "  %cycle{i}.over = fcmp ogt float %cycle{i}.near, %cycle{i}.v\n  %cycle{i}.floor = select i1 %cycle{i}.over, float %cycle{i}.lower, float %cycle{i}.near\n  %cycle{i}.reduced.raw = fsub float %cycle{i}.v, %cycle{i}.floor").unwrap();
    opaque(s, &format!("cycle{i}.reduced"), &format!("%cycle{i}.reduced.raw"));
    writeln!(s, "  %cycle{i}.one = fcmp oge float %cycle{i}.reduced, {one}\n  %cycle{i}.wrapped = select i1 %cycle{i}.one, float {zero}, float %cycle{i}.reduced\n  %cycle{i}.scaled.raw = fmul float %cycle{i}.wrapped, {length}").unwrap();
    opaque(s, &format!("cycle{i}.scaled"), &format!("%cycle{i}.scaled.raw"));
    writeln!(s, "  %cycle{i}.nonnegative = fcmp oge float %cycle{i}.scaled, {zero}\n  %cycle{i}.below = fcmp olt float %cycle{i}.scaled, {length}\n  %cycle{i}.inside = and i1 %cycle{i}.nonnegative, %cycle{i}.below\n  %cycle{i}.u = select i1 %cycle{i}.inside, float %cycle{i}.scaled, float {zero}\n  %cycle{i}.u.word = bitcast float %cycle{i}.u to i32\n  %cycle{i}.exponent = lshr i32 %cycle{i}.u.word, 23\n  %cycle{i}.above.one = icmp uge i32 %cycle{i}.exponent, 127\n  %cycle{i}.bounded.exponent = icmp ule i32 %cycle{i}.exponent, 143\n  %cycle{i}.shift.valid = and i1 %cycle{i}.above.one, %cycle{i}.bounded.exponent\n  %cycle{i}.shift.raw = sub i32 150, %cycle{i}.exponent\n  %cycle{i}.shift = select i1 %cycle{i}.shift.valid, i32 %cycle{i}.shift.raw, i32 0\n  %cycle{i}.mantissa = and i32 %cycle{i}.u.word, 8388607\n  %cycle{i}.significand = or i32 %cycle{i}.mantissa, 8388608\n  %cycle{i}.cell.raw = lshr i32 %cycle{i}.significand, %cycle{i}.shift\n  %cycle{i}.cell.small = select i1 %cycle{i}.shift.valid, i32 %cycle{i}.cell.raw, i32 0\n  %cycle{i}.cell.valid = icmp ult i32 %cycle{i}.cell.small, {count}\n  %cycle{i}.cell = select i1 %cycle{i}.cell.valid, i32 %cycle{i}.cell.small, i32 0\n  %cycle{i}.cell.float = sitofp i32 %cycle{i}.cell to float\n  %cycle{i}.fraction.raw = fsub float %cycle{i}.u, %cycle{i}.cell.float\n  %lerp{i}.bounded = zext i32 %cycle{i}.cell to i64").unwrap();
    opaque(s, &format!("cycle{i}.fraction"), &format!("%cycle{i}.fraction.raw"));
    table_lerp_ir(s, i, resource, count, &format!("%cycle{i}.fraction"));
}

fn periodic_index_ir(s: &mut String, prefix: &str, index: &str, count: usize) {
    let reciprocal = (1u64 << 32) / count as u64;
    writeln!(s, "  %{prefix}.signed = sext i32 {index} to i64\n  %{prefix}.neg = icmp slt i32 {index}, 0\n  %{prefix}.opposite = sub i64 0, %{prefix}.signed\n  %{prefix}.magnitude = select i1 %{prefix}.neg, i64 %{prefix}.opposite, i64 %{prefix}.signed\n  %{prefix}.product = mul i64 %{prefix}.magnitude, {reciprocal}\n  %{prefix}.quotient = lshr i64 %{prefix}.product, 32\n  %{prefix}.multiple = mul i64 %{prefix}.quotient, {count}\n  %{prefix}.remainder = sub i64 %{prefix}.magnitude, %{prefix}.multiple\n  %{prefix}.over = icmp uge i64 %{prefix}.remainder, {count}\n  %{prefix}.corrected = sub i64 %{prefix}.remainder, {count}\n  %{prefix}.positive = select i1 %{prefix}.over, i64 %{prefix}.corrected, i64 %{prefix}.remainder\n  %{prefix}.nonzero = icmp ne i64 %{prefix}.positive, 0\n  %{prefix}.reverse = and i1 %{prefix}.neg, %{prefix}.nonzero\n  %{prefix}.back = sub i64 {count}, %{prefix}.positive\n  %{prefix}.bounded = select i1 %{prefix}.reverse, i64 %{prefix}.back, i64 %{prefix}.positive").unwrap();
}

fn node_opaque_operand(s: &mut String, p: &Program, id: usize, name: String, hoist: bool, aliases: &std::collections::BTreeMap<usize, String>) -> String {
    aliases.get(&id).cloned().unwrap_or_else(|| opaque_operand(s, p, id, name, hoist))
}

fn node_ir(s: &mut String, p: &Program, i: usize, hoist: bool) {
    node_ir_inner(s, p, i, hoist, &std::collections::BTreeMap::new());
}

fn host_time_read_ir(s: &mut String, i: usize, field: HostTimeField) {
    use HostTimeField::*;
    let (word, mask) = match field {
        Tempo => (1, 0),
        Beat => (2, 0),
        BeatPhase => (3, 0),
        Generation => (4, 0),
        TempoValid => (0, 1),
        Playing => (0, 4),
        PlayingValid => (0, 2),
        BeatValid => (0, 8),
    };
    writeln!(s, "  %ht{i}.row = mul i64 %frame, 5\n  %ht{i}.index = add i64 %ht{i}.row, {word}\n  %ht{i}.ptr = getelementptr i32, ptr %rows, i64 %ht{i}.index").unwrap();
    match field.ty() {
        Type::I32 => writeln!(s, "  %v{i} = load i32, ptr %ht{i}.ptr, align 4").unwrap(),
        Type::F32 => writeln!(s, "  %ht{i}.raw = load i32, ptr %ht{i}.ptr, align 4\n  %v{i} = bitcast i32 %ht{i}.raw to float").unwrap(),
        Type::Bool => writeln!(s, "  %ht{i}.raw = load i32, ptr %ht{i}.ptr, align 4\n  %ht{i}.flag = and i32 %ht{i}.raw, {mask}\n  %v{i} = icmp ne i32 %ht{i}.flag, 0").unwrap(),
    }
}

fn node_ir_inner(s: &mut String, p: &Program, i: usize, hoist: bool, aliases: &std::collections::BTreeMap<usize, String>) {
    let n = &p.nodes[i];
    let a = |id| aliases.get(&id).cloned().unwrap_or_else(|| operand(p, id, hoist));
    match &n.op {
        Op::ScratchRead { slot, index } => scratch::read(s, p, i, *slot, &a(*index)),
        Op::SampleRead { lane, index, address } => sample_bank::read(s, i, *lane, &a(*index), *address),
        Op::Constant(_) => (),
        Op::Input(c) => {
            let base = if uses_channel_pointers(p) { format!("inch{c}") } else { "input".to_string() };
            writeln!(s, "  %input{i} = getelementptr float, ptr %{base}, i64 %frame\n  %v{i} = load float, ptr %input{i}, align 4").unwrap()
        }
        Op::HostTime(field) => host_time_read_ir(s, i, *field),
        Op::SampleRate => {
            slot_ptr(s, &format!("ptr{i}"), 2);
            writeln!(s, "  %v{i} = load float, ptr %ptr{i}, align 4").unwrap();
        }
        Op::State(index) | Op::Parameter(index) => {
            let index = p.header_words() + index + if matches!(n.op, Op::Parameter(_)) { p.states.len() } else { 0 };
            slot_ptr(s, &format!("ptr{i}"), index);
            if n.ty == Type::Bool {
                writeln!(s, "  %raw{i} = load i32, ptr %ptr{i}, align 4\n  %v{i} = trunc i32 %raw{i} to i1").unwrap();
            } else { writeln!(s, "  %v{i} = load {}, ptr %ptr{i}, align 4", ty(n.ty)).unwrap(); }
        }
        Op::Unary(op, x) if op == "to_i32" => {
            writeln!(s, "  %v{i} = call i32 {TRUNCATE_ASM}(float {}) #0", a(*x)).unwrap();
        }
        Op::Unary(op, x) if op == "abs" && n.ty == Type::I32 => {
            let operand = a(*x);
            writeln!(s, "  %v{i}.away = sub i32 0, {operand}\n  %v{i}.below = icmp slt i32 {operand}, 0\n  %v{i} = select i1 %v{i}.below, i32 %v{i}.away, i32 {operand}").unwrap();
        }
        Op::Unary(op, x) if matches!(op.as_str(), "sqrt" | "abs") => {
            let operand = node_opaque_operand(s, p, *x, format!("ok{i}x"), hoist, aliases);
            let intrinsic = if op == "sqrt" { SQRT } else { FABS };
            writeln!(s, "  %v{i} = call float {intrinsic}(float {operand})").unwrap();
        }
        Op::Unary(op, x) => {
            let operand = a(*x);
            match (op.as_str(), n.ty) {
                ("-", Type::F32) => writeln!(s, "  %v{i} = fneg float {operand}").unwrap(),
                ("-", Type::I32) => writeln!(s, "  %v{i} = sub i32 0, {operand}").unwrap(),
                ("!", Type::Bool) => writeln!(s, "  %v{i} = xor i1 {operand}, true").unwrap(),
                ("!", Type::I32) => writeln!(s, "  %v{i} = xor i32 {operand}, -1").unwrap(),
                _ => unreachable!(),
            }
        }
        Op::Binary(op, x, y) if matches!(op.as_str(), "min" | "max") => {
            let smaller = op == "min";
            if n.ty == Type::F32 {
                let instruction = if smaller { MIN_ASM } else { MAX_ASM };
                writeln!(s, "  %v{i} = call float {instruction}(float {}, float {}) #0", a(*x), a(*y)).unwrap();
            } else {
                let (left, right) = (a(*x), a(*y));
                let predicate = if smaller { "slt" } else { "sgt" };
                writeln!(s, "  %v{i}.first = icmp {predicate} i32 {left}, {right}\n  %v{i} = select i1 %v{i}.first, i32 {left}, i32 {right}").unwrap();
            }
        }
        Op::Binary(op, x, y) if matches!(op.as_str(), "<<" | ">>" | ">>>") => {
            let instruction = match op.as_str() {
                "<<" => "shll",
                ">>" => "sarl",
                _ => "shrl",
            };
            match p.nodes[*y].op {
                Op::Constant(Value::I32(count)) => {
                    writeln!(s, "  %v{i} = call i32 asm \"{instruction} $${}, $0\", \"=r,0,~{{flags}}\"(i32 {})", count & 31, a(*x)).unwrap()
                }
                _ => writeln!(s, "  %v{i} = call i32 asm \"{instruction} %cl, $0\", \"=r,0,{{cx}},~{{flags}}\"(i32 {}, i32 {})", a(*x), a(*y)).unwrap(),
            }
        }
        Op::Binary(op, x, y) => {
            let floating = p.nodes[*x].ty == Type::F32;
            let instruction = match (op.as_str(), floating) {
                ("+", true) => "fadd", ("-", true) => "fsub", ("*", true) => "fmul", ("/", true) => "fdiv",
                ("+", false) => "add", ("-", false) => "sub", ("*", false) => "mul",
                ("==", true) => "fcmp oeq", ("!=", true) => "fcmp une", ("<", true) => "fcmp olt", ("<=", true) => "fcmp ole", (">", true) => "fcmp ogt", (">=", true) => "fcmp oge",
                ("==", false) => "icmp eq", ("!=", false) => "icmp ne", ("<", false) => "icmp slt", ("<=", false) => "icmp sle", (">", false) => "icmp sgt", (">=", false) => "icmp sge",
                ("&&", false) => "and", ("||", false) => "or",
                ("&", false) => "and", ("|", false) => "or", ("^", false) => "xor", _ => unreachable!(),
            };
            let (left, right) = if floating && instruction.starts_with("fcmp") {
                (node_opaque_operand(s, p, *x, format!("ok{i}x"), hoist, aliases), node_opaque_operand(s, p, *y, format!("ok{i}y"), hoist, aliases))
            } else {
                (a(*x), a(*y))
            };
            writeln!(s, "  %v{i} = {instruction} {} {left}, {right}", ty(p.nodes[*x].ty)).unwrap();
        }
        Op::Select(c, x, y) => {
            let (yes, no) = if n.ty == Type::F32 {
                (node_opaque_operand(s, p, *x, format!("ok{i}x"), hoist, aliases), node_opaque_operand(s, p, *y, format!("ok{i}y"), hoist, aliases))
            } else {
                (a(*x), a(*y))
            };
            writeln!(s, "  %v{i} = select i1 {}, {} {yes}, {} {no}", a(*c), ty(n.ty), ty(n.ty)).unwrap();
        }
        Op::ToF32(x) => {
            writeln!(s, "  %v{i}.raw = sitofp i32 {} to float", a(*x)).unwrap();
            opaque(s, &format!("v{i}"), &format!("%v{i}.raw"));
        }
        Op::Tap(k, d) => tap_ir(s, p, i, *k, *d, &a(*d)),
        Op::TableRead { resource, index } => {
            let count = p.tables[*resource as usize].elements.len();
            let top = count - 1;
            let index = a(*index);
            writeln!(s, "  %table{i}.neg = icmp slt i32 {index}, 0\n  %table{i}.lo = select i1 %table{i}.neg, i32 0, i32 {index}\n  %table{i}.over = icmp sgt i32 %table{i}.lo, {top}\n  %table{i}.bounded = select i1 %table{i}.over, i32 {top}, i32 %table{i}.lo\n  %table{i}.wide = zext i32 %table{i}.bounded to i64\n  %table{i}.ptr = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 %table{i}.wide\n  %table{i}.word = load i32, ptr %table{i}.ptr, align 4\n  %v{i} = bitcast i32 %table{i}.word to float").unwrap();
        }
        Op::TableReadWrap { resource, index } => {
            let count = p.tables[*resource as usize].elements.len();
            let index = a(*index);
            periodic_index_ir(s, &format!("wrap{i}"), &index, count);
            writeln!(s, "  %wrap{i}.ptr = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 %wrap{i}.bounded\n  %wrap{i}.word = load i32, ptr %wrap{i}.ptr, align 4\n  %v{i} = bitcast i32 %wrap{i}.word to float").unwrap();
        }
        Op::TableLerpWrap { resource, index, fraction } => {
            let count = p.tables[*resource as usize].elements.len();
            periodic_index_ir(s, &format!("lerp{i}"), &a(*index), count);
            let fraction = a(*fraction);
            table_lerp_ir(s, i, *resource, count, &fraction);
        }
        Op::TableCycle { resource, phase } => {
            let count = p.tables[*resource as usize].elements.len();
            table_cycle_ir(s, i, *resource, count, &a(*phase));
        }
    }
}

#[derive(Clone, Copy)]
struct Lowering {
    hoist: bool,
    events: bool,
    skip: bool,
    schedule: bool,
}

pub const ARTIFACT_SUFFIXES: [&str; 9] = [
    ".dll",
    ".lib",
    ".metadata.json",
    ".audit.json",
    ".ll",
    ".optimized.ll",
    ".s",
    ".obj",
    ".commands.txt",
];

pub const CLI_SUFFIXES: [&str; 4] = [".before.air", ".after.air", ".lock", ".wav"];

pub fn check_artifact_name(name: &str) -> std::result::Result<(), String> {
    let lower = name.to_ascii_lowercase();
    let suffixes: Vec<&str> = ARTIFACT_SUFFIXES
        .iter()
        .chain(&CLI_SUFFIXES)
        .copied()
        .collect();
    for long in &suffixes {
        for short in &suffixes {
            let (long, short) = (long.to_ascii_lowercase(), short.to_ascii_lowercase());
            if long == short || !long.ends_with(&short) {
                continue;
            }
            let infix = &long[..long.len() - short.len()];
            if lower.ends_with(infix) {
                let other = &name[..name.len() - infix.len()];
                return Err(format!(
                    "source name '{name}' ends with '{infix}', so its {short} artifact would be {other}{long}, an artifact of source '{other}' (names are compared ignoring ASCII case); rename the source"
                ));
            }
        }
    }
    if name
        .as_bytes()
        .windows(2)
        .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
    {
        return Err(format!(
            "source name '{name}' contains '~' followed by a digit, which Windows uses for 8.3 short names, so its artifacts could be another source's; rename the source"
        ));
    }
    Ok(())
}

pub fn remove_stale_artifacts(dir: &Path, name: &str) -> std::result::Result<(), String> {
    for suffix in ARTIFACT_SUFFIXES {
        let stale = dir.join(format!("{name}{suffix}"));
        if stale.exists() {
            fs::remove_file(&stale)
                .map_err(|e| format!("cannot remove stale {}: {e}", stale.display()))?;
        }
    }
    Ok(())
}

enum AttemptError {
    StackLimit {
        export: String,
        bytes: Option<usize>,
    },
    Other(String),
}

impl std::fmt::Display for AttemptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StackLimit { export, bytes: Some(bytes) } => {
                write!(f, "machine stack requirement {bytes} of {export} exceeds 4096-byte subset limit")
            }
            Self::StackLimit { export, bytes: None } => write!(
                f,
                "machine stack requirement of {export} exceeds 4096-byte subset limit (stack probe: callq __chkstk)"
            ),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl From<String> for AttemptError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<&str> for AttemptError {
    fn from(message: &str) -> Self {
        Self::Other(message.to_string())
    }
}

fn build_first_fitting(
    attempts: &[Lowering],
    program: &Program,
    dir: &Path,
    name: &str,
    llvm_opt: u8,
    link: bool,
    require_events: bool,
) -> std::result::Result<Artifacts, String> {
    build_first_fitting_profile(attempts, program, dir, name, llvm_opt, link, require_events, NativeRateProfile::NativeV1, None)
}

fn build_first_fitting_profile(
    attempts: &[Lowering], program: &Program, dir: &Path, name: &str,
    llvm_opt: u8, link: bool, require_events: bool, profile: NativeRateProfile, event_extension: Option<bool>,
) -> std::result::Result<Artifacts, String> {
    if event_extension == Some(false) && require_events {
        return Err("event extension disabled explicitly but required by this build".into());
    }
    if profile == NativeRateProfile::Vst3WideV1 { module_identity_for_rate_profile(program, profile)?; }
    refuse_completion(program)?;
    check_artifact_name(name)?;
    remove_stale_artifacts(dir, name)?;
    let eligible = crate::control_skip::Plan::new(program).active();
    let mut candidates = Vec::new();
    for events in [true, false] {
        candidates.extend(attempts.iter().copied().filter(|attempt| attempt.events == events && event_extension.is_none_or(|enabled| enabled == events)));
        if eligible {
            candidates.extend(attempts.iter().copied().filter(|attempt| attempt.events == events && event_extension.is_none_or(|enabled| enabled == events)).map(|attempt| Lowering { skip: false, ..attempt }));
        }
    }
    let mut reasons = Vec::new();
    let mut last: Option<(String, Option<usize>)> = None;
    for attempt in &candidates {
        if !attempt.events
            && (require_events || (event_extension != Some(false) && !last.as_ref().is_some_and(|(export, _)| events_export(export))))
        {
            break;
        }
        let mut reported = reasons.clone();
        if eligible && !attempt.skip {
            reported.push("control compute-skipping disabled in this artifact after guarded stack-limit rejection; eager compatibility emission".to_string());
        }
        let result = if profile == NativeRateProfile::NativeV1 {
            attempt.build(program, dir, name, llvm_opt, link, &reported)
        } else {
            attempt.build_with_profile(program, dir, name, llvm_opt, link, &reported, profile)
        };
        match result {
            Ok(artifacts) => return Ok(artifacts),
            Err(AttemptError::Other(e)) => return Err(e),
            Err(limit @ AttemptError::StackLimit { .. }) => {
                reasons.push(format!(
                    "{}{}{} rejected: {limit}",
                    if attempt.hoist {
                        "hoisted"
                    } else {
                        "per-frame"
                    },
                    if attempt.events {
                        " with events"
                    } else {
                        " without events"
                    },
                    if eligible { if attempt.skip { " guarded" } else { " eager" } } else { "" }
                ));
                if let AttemptError::StackLimit { export, bytes } = limit {
                    last = Some((export, bytes));
                }
            }
        }
    }
    match last {
        Some((export, bytes)) if (require_events || event_extension == Some(true)) && events_export(&export) => Err(format!(
            "event extension required (--require-events): {export} needs {} of stack, over the 4096-byte limit; {}",
            bytes.map_or_else(|| "more than 4096 bytes".to_string(), |b| format!("{b} bytes")),
            reasons.join("; ")
        )),
        _ => Err(reasons.join("; ")),
    }
}

const HOISTED_ATTEMPTS: [Lowering; 3] = [
    Lowering {
        hoist: true,
        events: true,
        skip: true,
        schedule: false,
    },
    Lowering {
        hoist: false,
        events: true,
        skip: true,
        schedule: false,
    },
    Lowering {
        hoist: false,
        events: false,
        skip: true,
        schedule: false,
    },
];

const PER_FRAME_ATTEMPTS: [Lowering; 2] = [
    Lowering {
        hoist: false,
        events: true,
        skip: true,
        schedule: false,
    },
    Lowering {
        hoist: false,
        events: false,
        skip: true,
        schedule: false,
    },
];

pub fn admit_mono(program: &Program) -> std::result::Result<(), String> {
    program.verify().map_err(|e| e.to_string())?;
    if !program.mono() {
        return Err("native channels are not qualified; source/IR admission only".into());
    }
    Ok(())
}

pub fn native_shape_supported(program: &Program) -> bool {
    program.host_time.bits() == 0 && program.sample_bank.is_none() && program.scratch.is_empty()
        && native_channel_shape(program)
}

pub(crate) fn selected_source_shape_supported(program: &Program) -> bool {
    if program.host_time.bits() != 0 {
        admit_host_time(program).is_ok()
    } else if program.sample_bank.is_some() {
        admit_sample_bank(program).is_ok()
    } else if !program.scratch.is_empty() {
        admit_scratch(program).is_ok()
    } else {
        native_shape_supported(program)
    }
}

fn native_channel_shape(program: &Program) -> bool {
    program.inputs.len() <= crate::ir::MAX_CHANNELS
        && (1..=crate::ir::MAX_CHANNELS).contains(&program.outputs.len())
        && program.outputs.iter().all(|output| program.nodes.get(output.node).is_some_and(|node| node.ty == Type::F32))
        && (program.completion.is_none() || (program.inputs.is_empty() && program.outputs.len() == 1))
        && !program.has_voice_completion()
}

pub fn admit_native(program: &Program) -> std::result::Result<(), String> {
    program.verify().map_err(|e| e.to_string())?;
    refuse_unqualified_scratch(program)?;
    if program.sample_bank.is_some() {
        return Err("sample banks require a separate native process family".into());
    }
    if program.has_voice_completion() {
        return Err("embedded voice completion requires a dedicated native family".into());
    }
    if !native_channel_shape(program) {
        return Err("native shape requires 0..8 sample inputs and 1..8 f32 outputs; private completion remains zero-input mono".into());
    }
    Ok(())
}

fn refuse_completion(program: &Program) -> std::result::Result<(), String> {
    admit_native(program)?;
    require_ordinary(program)
}

pub fn lower_sample_bank(program: &Program, hoisted: bool) -> std::result::Result<String, String> {
    SampleBankBackend { hoisted }.lower(program)
}

pub fn lower_scratch(program: &Program, hoisted: bool) -> Result<String, String> {
    ScratchBackend { hoisted }.lower(program)
}

fn admit_scratch(program: &Program) -> Result<(), String> {
    program.verify().map_err(|error| error.to_string())?;
    if program.host_time.bits() != 0 {
        return Err("owned scratch cannot use the exclusive host-time process family".into());
    }
    if program.scratch.is_empty() || program.sample_bank.is_some() || program.completion.is_some()
        || !native_channel_shape(program)
    {
        return Err("the scratch lowering requires owned buffers and a channel layout without sample banks or completion".into());
    }
    Ok(())
}

fn admit_sample_bank(program: &Program) -> Result<crate::ir::SampleBankShape, String> {
    program.verify().map_err(|error| error.to_string())?;
    if program.host_time.bits() != 0 {
        return Err("sample banks cannot use the exclusive host-time process family".into());
    }
    let shape = program.sample_bank.ok_or("the sample-bank family requires a prepared shape")?;
    if program.completion.is_some() || !native_channel_shape(program) {
        return Err("the sample-bank family requires an ordinary channel layout".into());
    }
    Ok(shape)
}

fn refuse_unqualified_scratch(program: &Program) -> Result<(), String> {
    if !program.scratch.is_empty() {
        return Err("scratch storage requires its selected native lowering".into());
    }
    Ok(())
}

pub(crate) fn require_ordinary(program: &Program) -> std::result::Result<(), String> {
    if program.host_time.bits() != 0 {
        return Err("host-time programs require the exclusive host-time process family".into());
    }
    if program.has_voice_completion() {
        return Err("embedded voice completion requires a dedicated native family".into());
    }
    if program.completion.is_some() {
        return Err("completion artifacts are not qualified in Stage A; source/IR admission only".into());
    }
    Ok(())
}

pub(crate) fn admit_host_time(program: &Program) -> std::result::Result<(), String> {
    if program.sample_bank.is_some() || !program.scratch.is_empty() {
        return Err("host time cannot share the selected sample bank or scratch process family".into());
    }
    admit_native(program)?;
    if program.host_time.bits() == 0 || program.completion.is_some() {
        return Err("host-time emission requires a selected field set without completion".into());
    }
    program.verify().map_err(|error| error.to_string())
}

impl Llvm {
    pub fn with_rate_profile(&self, profile: NativeRateProfile) -> RateProfileBackend {
        RateProfileBackend { hoisted: true, profile, event_extension: None }
    }

    pub fn build_requiring(
        &self,
        program: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
        require_events: bool,
    ) -> std::result::Result<Artifacts, String> {
        build_first_fitting(
            &HOISTED_ATTEMPTS,
            program,
            dir,
            name,
            llvm_opt,
            link,
            require_events,
        )
    }
}

impl LlvmPerFrame {
    pub fn with_rate_profile(&self, profile: NativeRateProfile) -> RateProfileBackend {
        RateProfileBackend { hoisted: false, profile, event_extension: None }
    }

    pub fn build_requiring(
        &self,
        program: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
        require_events: bool,
    ) -> std::result::Result<Artifacts, String> {
        build_first_fitting(
            &PER_FRAME_ATTEMPTS,
            program,
            dir,
            name,
            llvm_opt,
            link,
            require_events,
        )
    }
}

impl Backend for Llvm {
    fn lower(&self, program: &Program) -> std::result::Result<String, String> {
        Lowering {
            hoist: true,
            events: true,
            skip: true,
            schedule: false,
        }
        .lower(program)
    }
    fn build(
        &self,
        program: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
    ) -> std::result::Result<Artifacts, String> {
        self.build_requiring(program, dir, name, llvm_opt, link, false)
    }
}

impl Backend for LlvmPerFrame {
    fn lower(&self, program: &Program) -> std::result::Result<String, String> {
        Lowering {
            hoist: false,
            events: true,
            skip: true,
            schedule: false,
        }
        .lower(program)
    }
    fn build(
        &self,
        program: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
    ) -> std::result::Result<Artifacts, String> {
        self.build_requiring(program, dir, name, llvm_opt, link, false)
    }
}

pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    write!(out, "\\u{:04x}", unit).unwrap();
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn load_once(s: &mut String, p: &Program, emitted: &mut [bool], id: usize) {
    if !emitted[id] && matches!(p.nodes[id].op, Op::State(_) | Op::Parameter(_)) {
        node_ir(s, p, id, false);
        emitted[id] = true;
    }
}

impl Lowering {
    fn plan(&self, p: &Program) -> Option<crate::control_skip::Plan> {
        if !self.skip { return None; }
        let plan = crate::control_skip::Plan::new(p);
        plan.active().then_some(plan)
    }

    fn per_frame_write(&self, s: &mut String, p: &Program, w: &crate::ir::Write) {
        slot_ptr(s, &format!("write{}", w.slot), p.header_words() + w.slot);
        let t = p.states[w.slot].initial.ty();
        if t == Type::Bool {
            writeln!(
                s,
                "  %widen{} = zext i1 {} to i32\n  store i32 %widen{}, ptr %write{}, align 4",
                w.slot,
                operand(p, w.value, false),
                w.slot,
                w.slot
            )
            .unwrap();
        } else {
            let value = opaque_operand(s, p, w.value, format!("okw{}", w.slot), false);
            writeln!(
                s,
                "  store {} {value}, ptr %write{}, align 4",
                ty(t),
                w.slot
            )
            .unwrap();
        }
    }

    fn per_frame_body(&self, s: &mut String, p: &Program, plan: Option<&crate::control_skip::Plan>) {
        if self.schedule {
            state_schedule::body(self, s, p, plan);
            return;
        }
        if !p.scratch.is_empty() {
            for index in 0..p.nodes.len() {
                node_ir(s, p, index, false);
            }
            output_stores(s, p, false);
            for write in &p.writes {
                self.per_frame_write(s, p, write);
            }
            return;
        }
        if let Some(plan) = plan {
            if p.completion.is_some() {
                conditional::stage(s,p,plan,false,|_|true);
                completion_capture(s,p,false);
                output_stores(s,p,false);
                for write in &p.writes { self.per_frame_write(s,p,write); }
                return;
            }
            let mut emitted=vec![false;p.nodes.len()];
            let mut committed=vec![false;p.writes.len()];
            let commit=|s:&mut String,emitted:&mut [bool],k:usize| {
                let write=&p.writes[k];
                for (j,node) in p.nodes.iter().enumerate() {
                    if matches!(node.op,Op::State(slot) if slot==write.slot) { load_once(s,p,emitted,j); }
                }
                load_once(s,p,emitted,write.value);
                self.per_frame_write(s,p,write);
            };
            for batch in conditional::batches(p,plan,false,|_|true) {
                if plan.guarded(batch[0]) {
                    for (condition,_) in &plan.guards[batch[0]] { load_once(s,p,&mut emitted,*condition); }
                    for i in &batch {
                        for dependency in p.nodes[*i].op.deps() {
                            if !batch.contains(&dependency) { load_once(s,p,&mut emitted,dependency); }
                        }
                    }
                    conditional::region(s,p,&batch,false,plan);
                    for i in batch { emitted[i]=true; }
                } else {
                    for i in batch {
                        if matches!(p.nodes[i].op,Op::State(_) | Op::Parameter(_)) { continue; }
                        for dependency in p.nodes[i].op.deps() { load_once(s,p,&mut emitted,dependency); }
                        if !emitted[i] { node_ir(s,p,i,false); emitted[i]=true; }
                        for k in 0..p.writes.len() {
                            if !committed[k] && p.writes[k].value==i { commit(s,&mut emitted,k); committed[k]=true; }
                        }
                    }
                }
            }
            for output in &p.outputs { load_once(s,p,&mut emitted,output.node); }
            output_stores(s,p,false);
            for (k,done) in committed.iter().enumerate() {
                if !done { commit(s,&mut emitted,k); }
            }
            for write in &p.delay_writes { load_once(s,p,&mut emitted,write.value); }
            return;
        }
        if p.completion.is_some() {
            for i in 0..p.nodes.len() {
                node_ir(s, p, i, false);
            }
            completion_capture(s, p, false);
            output_stores(s, p, false);
            for w in &p.writes {
                self.per_frame_write(s, p, w);
            }
            return;
        }
        let mut emitted = vec![false; p.nodes.len()];
        let mut committed = vec![false; p.writes.len()];
        let commit = |s: &mut String, emitted: &mut [bool], k: usize| {
            let w = &p.writes[k];
            for (j, n) in p.nodes.iter().enumerate() {
                if matches!(n.op, Op::State(slot) if slot == w.slot) {
                    load_once(s, p, emitted, j);
                }
            }
            load_once(s, p, emitted, w.value);
            self.per_frame_write(s, p, w);
        };
        for (i, n) in p.nodes.iter().enumerate() {
            if matches!(n.op, Op::State(_) | Op::Parameter(_)) {
                continue;
            }
            for d in n.op.deps() {
                load_once(s, p, &mut emitted, d);
            }
            node_ir(s, p, i, false);
            emitted[i] = true;
            for k in 0..p.writes.len() {
                if !committed[k] && p.writes[k].value == i {
                    commit(s, &mut emitted, k);
                    committed[k] = true;
                }
            }
        }
        for output in &p.outputs {
            load_once(s, p, &mut emitted, output.node);
        }
        output_stores(s, p, false);
        for k in 0..p.writes.len() {
            if !committed[k] {
                commit(s, &mut emitted, k);
            }
        }
        for w in &p.delay_writes {
            load_once(s, p, &mut emitted, w.value);
        }
    }

    fn per_frame_loop(&self, s: &mut String, p: &Program) {
        let plan = self.plan(p);
        let tail = scratch::loop_tail(p, if plan.is_some() { "cg_tail" } else { "loop" });
        s.push_str("  br i1 %valid, label %fpenter, label %badbuffers\nbadbuffers:\n  ret i32 3\nfpenter:\n");
        fp_enter(s);
        writeln!(s, "  br label %loop\nloop:\n  %frame = phi i64 [ 0, %fpready ], [ %next, %{tail} ]").unwrap();
        for k in 0..p.delays.len() {
            delay_load(s, p, k, &format!("dlw{k}"));
        }
        self.per_frame_body(s, p, plan.as_ref());
        if plan.is_some() { s.push_str("  br label %cg_tail\ncg_tail:\n"); }
        delay_writes(s, p, false);
        scratch::writes(s, p, false);
        s.push_str("  %next = add i64 %frame, 1\n  %more = icmp ult i64 %next, %count\n  br i1 %more, label %loop, label %fpleave\nfpleave:\n");
        completion_publish(s, p);
        fp_leave(s);
        s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    }

    fn hoisted_loop(&self, s: &mut String, p: &Program) {
        s.push_str("  br i1 %valid, label %fpenter, label %badbuffers\nbadbuffers:\n  ret i32 3\nfpenter:\n");
        fp_enter(s);
        s.push_str("  br label %kernel\n");
        self.kernel(s, p, "0", "%count", "fpleave", true);
        s.push_str("fpleave:\n");
        completion_publish(s, p);
        fp_leave(s);
        s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    }

    fn kernel(
        &self,
        s: &mut String,
        p: &Program,
        start: &str,
        end: &str,
        exit: &str,
        with_prepare: bool,
    ) {
        s.push_str("kernel:\n");
        let hoist = self.hoist;
        let hoist_state = hoist && !self.schedule;
        let plan = self.plan(p);
        let entry = if plan.is_some() { "cg_kernel_ready" } else { "kernel" };
        let tail = scratch::loop_tail(p, if plan.is_some() { "cg_tail" } else { "loop" });
        let read: Vec<bool> = (0..p.states.len())
            .map(|k| {
                p.nodes
                    .iter()
                    .any(|n| matches!(n.op, Op::State(slot) if slot == k))
            })
            .collect();
        let written: Vec<bool> = (0..p.states.len())
            .map(|k| p.writes.iter().any(|w| w.slot == k))
            .collect();
        let defer_write_addresses = p.completion.is_some();
        if hoist {
            if let Some(plan) = &plan {
                conditional::stage(s, p, plan, true, |rate| rate == Rate::Parameter || (with_prepare && rate != Rate::Sample));
            } else {
            for (i, n) in p.nodes.iter().enumerate() {
                if n.rate == Rate::Parameter || (with_prepare && n.rate != Rate::Sample) {
                    node_ir(s, p, i, true);
                }
            }
            }
            for (k, slot) in p.states.iter().enumerate().filter(|_| hoist_state) {
                if !read[k] && (!written[k] || defer_write_addresses) {
                    continue;
                }
                slot_ptr(s, &format!("stptr{k}"), p.header_words() + k);
                if !read[k] {
                    continue;
                }
                let target = if written[k] {
                    format!("stinit{k}")
                } else {
                    format!("st{k}")
                };
                if slot.initial.ty() == Type::Bool {
                    writeln!(s, "  %straw{k} = load i32, ptr %stptr{k}, align 4\n  %{target} = trunc i32 %straw{k} to i1").unwrap();
                } else {
                    writeln!(
                        s,
                        "  %{target} = load {}, ptr %stptr{k}, align 4",
                        ty(slot.initial.ty())
                    )
                    .unwrap();
                }
            }
            for k in 0..p.delays.len() {
                delay_load(s, p, k, &format!("dlinit{k}"));
            }
        }
        if plan.is_some() { s.push_str("  br label %cg_kernel_ready\ncg_kernel_ready:\n"); }
        writeln!(
            s,
            "  br label %loop\nloop:\n  %frame = phi i64 [ {start}, %{entry} ], [ %next, %{tail} ]"
        )
        .unwrap();
        for k in 0..p.delays.len() {
            if hoist {
                writeln!(
                    s,
                    "  %dlw{k} = phi i32 [ %dlinit{k}, %{entry} ], [ %dlnext{k}, %{tail} ]"
                )
                .unwrap();
            } else {
                delay_load(s, p, k, &format!("dlw{k}"));
            }
        }
        let constant_write: Vec<bool> = (0..p.states.len())
            .map(|k| {
                p.writes
                    .iter()
                    .any(|w| w.slot == k && f32_constant(p, w.value))
            })
            .collect();
        let next: Vec<String> = (0..p.states.len())
            .map(|k| {
                p.writes
                    .iter()
                    .find(|w| w.slot == k)
                    .map(|w| operand(p, w.value, true))
                    .unwrap_or_else(|| format!("%st{k}"))
            })
            .collect();
        if hoist_state {
            for (k, slot) in p.states.iter().enumerate() {
                if read[k] && written[k] {
                    let incoming = if constant_write[k] {
                        format!("%okl{k}")
                    } else {
                        next[k].clone()
                    };
                    writeln!(
                        s,
                        "  %st{k} = phi {} [ %stinit{k}, %{entry} ], [ {incoming}, %{tail} ]",
                        ty(slot.initial.ty())
                    )
                    .unwrap();
                }
            }
        }
        if hoist_state {
            if let Some(plan) = &plan {
                conditional::stage(s, p, plan, true, |rate| rate == Rate::Sample);
            } else {
            for (i, n) in p.nodes.iter().enumerate() {
                if n.rate == Rate::Sample && !matches!(n.op, Op::State(_)) {
                    node_ir(s, p, i, hoist);
                }
            }
            }
            completion_capture(s, p, true);
            output_stores(s, p, hoist);
        } else {
            self.per_frame_body(s, p, plan.as_ref());
        }
        if plan.is_some() { s.push_str("  br label %cg_tail\ncg_tail:\n"); }
        delay_writes(s, p, hoist);
        scratch::writes(s, p, hoist);
        writeln!(
            s,
            "  %next = add i64 %frame, 1\n  %more = icmp ult i64 %next, {end}"
        )
        .unwrap();
        if hoist_state {
            for k in 0..p.states.len() {
                if read[k] && written[k] && constant_write[k] {
                    opaque(s, &format!("okl{k}"), &next[k]);
                }
            }
        }
        s.push_str("  br i1 %more, label %loop, label %commit\ncommit:\n");
        if hoist_state {
            for w in &p.writes {
                let pointer = if defer_write_addresses {
                    let name = format!("stcommit{}", w.slot);
                    slot_ptr(s, &name, p.header_words() + w.slot);
                    name
                } else {
                    format!("stptr{}", w.slot)
                };
                if constant_write[w.slot] {
                    opaque(s, &format!("okc{}", w.slot), &next[w.slot]);
                    writeln!(
                        s,
                        "  store float %okc{k}, ptr %{pointer}, align 4",
                        k = w.slot
                    )
                    .unwrap();
                } else if p.states[w.slot].initial.ty() == Type::Bool {
                    writeln!(s, "  %widen{k} = zext i1 {} to i32\n  store i32 %widen{k}, ptr %{pointer}, align 4", next[w.slot], k = w.slot).unwrap();
                } else {
                    writeln!(
                        s,
                        "  store {} {}, ptr %{pointer}, align 4",
                        ty(p.states[w.slot].initial.ty()),
                        next[w.slot]
                    )
                    .unwrap();
                }
            }
            for w in &p.delay_writes {
                writeln!(
                    s,
                    "  store i32 %dlnext{k}, ptr %dlslot{k}, align 4",
                    k = w.slot
                )
                .unwrap();
            }
        }
        writeln!(s, "  br label %{exit}").unwrap();
    }

    fn query_events(&self, s: &mut String) {
        s.push_str("\ndefine dllexport i32 @aud_query_events(ptr %out, i32 %size) {\nentry:\n");
        pointer_check(s, "q", "out");
        writeln!(s, "  %enough = icmp uge i32 %size, {EVENT_REQUIREMENTS_BYTES}\n  %valid = and i1 %qok, %enough\n  br i1 %valid, label %write, label %bad\nbad:\n  ret i32 1\nwrite:").unwrap();
        for (i, v) in [1, EVENT_REQUIREMENTS_BYTES, EVENT_BYTES, 4, EVENT_CAPACITY]
            .iter()
            .enumerate()
        {
            writeln!(s, "  %q{i} = getelementptr i32, ptr %out, i64 {i}\n  store i32 {v}, ptr %q{i}, align 4").unwrap();
        }
        s.push_str("  ret i32 0\n}\n");
    }

    fn process_events(&self, s: &mut String, p: &Program, identity: u32) {
        let plan = self.plan(p);
        let ready = if plan.is_some() { "cg_events_ready" } else { "fpready" };
        let host_time = p.host_time.bits() != 0;
        let channel_pointers = uses_channel_pointers(p);
        if host_time {
            s.push_str("\ndefine dllexport i32 @aud_process_host_time_events_v1(ptr %state, ptr %inputs, ptr %outputs, i32 %frames, ptr %events, i32 %nevents, ptr %rows, i32 %row_count) {\n");
        } else if p.sample_bank.is_some() {
            s.push_str("\ndefine dllexport i32 @aud_process_sample_bank_events_v1(ptr %state, ptr %inputs, ptr %outputs, i32 %frames, ptr %events, i32 %nevents, ptr %planes, i32 %lane_count, i32 %sample_frames) {\n");
        } else if !channel_pointers {
            s.push_str("\ndefine dllexport i32 @aud_process_events(ptr %state, ptr %input, ptr %output, i32 %frames, ptr %events, i32 %nevents) {\n");
        } else {
            s.push_str("\ndefine dllexport i32 @aud_process_channels_events(ptr %state, ptr %inputs, ptr %outputs, i32 %frames, ptr %events, i32 %nevents) {\n");
        }
        let evo = if !channel_pointers {
            "  %evocount = zext i32 %frames to i64\n  %evobytes = mul i64 %evocount, 4\n  %evoaddr = ptrtoint ptr %output to i64\n  %evoend = add i64 %evoaddr, %evobytes\n  %evobefore = icmp ule i64 %evend, %evoaddr\n  %evoafter = icmp ule i64 %evoend, %evaddr\n  %evoapart = or i1 %evobefore, %evoafter\n"
        } else {
            "  %evoapart = and i1 true, true\n"
        };
        let sample_event_range = if p.sample_bank.is_some() || !p.scratch.is_empty() {
            format!("  %sb.ev.below = icmp ule i64 %evend, {USER_ADDRESS_LIMIT}\n  %sb.ev.valid = and i1 %evp, %sb.ev.below\n")
        } else {
            String::new()
        };
        let valid_events = if sample_event_range.is_empty() { "%evp" } else { "%sb.ev.valid" };
        let checked = if p.sample_bank.is_some() {
            "  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %sb.zero, label %buffers\nsb.zero:\n  %sb.zero.lanes = icmp eq i32 %lane_count, 0\n  %sb.zero.frames = icmp eq i32 %sample_frames, 0\n  %sb.zero.ok = and i1 %sb.zero.lanes, %sb.zero.frames\n  br i1 %sb.zero.ok, label %done, label %badbank\nbuffers:"
        } else if host_time {
            "  %ht.count.ok = icmp eq i32 %row_count, %frames\n  br i1 %ht.count.ok, label %ht.count.checked, label %badcontext\nht.count.checked:\n  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %done, label %buffers\nbuffers:"
        } else {
            "  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %done, label %buffers\nbuffers:"
        };
        completion_guard(s, p, true, identity, exact_size(p));
        writeln!(s, "  %toomany = icmp ugt i32 %frames, {MAX_FRAMES}\n  br i1 %toomany, label %badframes, label %capacity\ncapacity:").unwrap();
        slot_ptr(s, "capptr", 1);
        writeln!(s, "  %cap = load i32, ptr %capptr, align 4\n  %bounded = icmp ule i32 %frames, %cap\n  br i1 %bounded, label %evcount, label %badframes\nbadframes:\n  ret i32 2\nevcount:\n  %evmany = icmp ugt i32 %nevents, {EVENT_CAPACITY}\n  br i1 %evmany, label %badevents, label %evnonzero\nevnonzero:\n  %evnone = icmp eq i32 %nevents, 0\n  br i1 %evnone, label %evchecked, label %evpointer\nevpointer:").unwrap();
        pointer_check(s, "ev", "events");
        writeln!(s, "  %evcount64 = zext i32 %nevents to i64\n  %evbytes = mul i64 %evcount64, {EVENT_BYTES}\n  %evend = add i64 %evaddr, %evbytes\n  %evwrap = icmp ult i64 %evend, %evaddr\n  %evnowrap = xor i1 %evwrap, true\n  %evsend = add i64 %saddr, {}\n  %evsbefore = icmp ule i64 %evend, %saddr\n  %evsafter = icmp ule i64 %evsend, %evaddr\n  %evsapart = or i1 %evsbefore, %evsafter\n{evo}  %evp1 = and i1 %evok, %evnowrap\n  %evp2 = and i1 %evsapart, %evoapart\n  %evp = and i1 %evp1, %evp2\n{sample_event_range}  br i1 {valid_events}, label %evscan, label %badevents\nevscan:\n  %evi = phi i32 [ 0, %evpointer ], [ %evinext, %evscanok ]\n  %evprev = phi i32 [ 0, %evpointer ], [ %evoff, %evscanok ]\n  %evi64 = zext i32 %evi to i64\n  %evword = mul i64 %evi64, 3\n  %evoffp = getelementptr i32, ptr %events, i64 %evword\n  %evoff = load volatile i32, ptr %evoffp, align 4\n  %evidxw = add i64 %evword, 1\n  %evidxp = getelementptr i32, ptr %events, i64 %evidxw\n  %evidx = load volatile i32, ptr %evidxp, align 4\n  %evinframe = icmp ult i32 %evoff, %frames\n  %evsorted = icmp uge i32 %evoff, %evprev\n  %evinparam = icmp ult i32 %evidx, {}\n  %evgood1 = and i1 %evinframe, %evsorted\n  %evgood = and i1 %evgood1, %evinparam\n  br i1 %evgood, label %evscanok, label %badevents\nevscanok:\n  %evinext = add i32 %evi, 1\n  %evmore = icmp ult i32 %evinext, %nevents\n  br i1 %evmore, label %evscan, label %evchecked\nbadevents:\n  ret i32 4\nevchecked:\n{checked}", p.state_bytes(), p.params.len()).unwrap();
        audio_checks(s, p);
        if !channel_pointers {
            writeln!(s, "  br i1 %valid, label %segments, label %badbuffers\nbadbuffers:\n  ret i32 3\nsegments:").unwrap();
        } else {
            writeln!(s, "  br i1 %valid, label %evoutputs, label %badbuffers\nbadbuffers:\n  ret i32 3\nevoutputs:\n  br i1 %evnone, label %segments, label %evocheck\nevocheck:\n  %eoaddr = ptrtoint ptr %events to i64\n  %eocount = zext i32 %nevents to i64\n  %eobytes = mul i64 %eocount, {EVENT_BYTES}\n  %eoend = add i64 %eoaddr, %eobytes").unwrap();
            let mut apart = Vec::new();
            for c in 0..p.outputs.len() {
                writeln!(s, "  %eo{c}before = icmp ule i64 %eoend, %oc{c}addr\n  %eo{c}after = icmp ule i64 %oc{c}end, %eoaddr\n  %eo{c} = or i1 %eo{c}before, %eo{c}after").unwrap();
                apart.push(format!("%eo{c}"));
            }
            conjunction(s, "eoall", &apart, "eoapart");
            s.push_str("  br i1 %eoapart, label %segments, label %badevents\nsegments:\n");
        }
        if let Some(shape) = p.sample_bank {
            sample_bank::preflight(s, shape, p.inputs.len(), p.outputs.len());
        }
        if host_time {
            host_time::before_events(s, p.inputs.len(), p.outputs.len());
        }
        fp_enter(s);
        if self.hoist {
            if let Some(plan) = &plan {
                conditional::stage(s, p, plan, true, |rate| rate == Rate::Constant || rate == Rate::Prepare);
            } else {
            for (i, n) in p.nodes.iter().enumerate() {
                if n.rate == Rate::Constant || n.rate == Rate::Prepare {
                    node_ir(s, p, i, true);
                }
            }
            }
        }
        if plan.is_some() { s.push_str("  br label %cg_events_ready\ncg_events_ready:\n"); }
        writeln!(s, "  br label %seghead\nseghead:\n  %segstart = phi i32 [ 0, %{ready} ], [ %segend, %segtail ]\n  %segev = phi i32 [ 0, %{ready} ], [ %applyat, %segtail ]\n  br label %apply\napply:\n  %applyi = phi i32 [ %segev, %seghead ], [ %applynext, %applyskip ]\n  %applyhave = icmp ult i32 %applyi, %nevents\n  br i1 %applyhave, label %applypeek, label %applied\napplypeek:\n  %applyi64 = zext i32 %applyi to i64\n  %applyw = mul i64 %applyi64, 3\n  %applyoffp = getelementptr i32, ptr %events, i64 %applyw\n  %applyoff = load volatile i32, ptr %applyoffp, align 4\n  %applynow = icmp eq i32 %applyoff, %segstart\n  br i1 %applynow, label %applyindex, label %applied\napplyindex:\n  %applyidxw = add i64 %applyw, 1\n  %applyidxp = getelementptr i32, ptr %events, i64 %applyidxw\n  %applyidx = load volatile i32, ptr %applyidxp, align 4\n  %applyinrange = icmp ult i32 %applyidx, {params}\n  br i1 %applyinrange, label %applybody, label %applyskip\napplybody:\n  %applyvalw = add i64 %applyw, 2\n  %applyvalp = getelementptr i32, ptr %events, i64 %applyvalw\n  %applyval = load volatile float, ptr %applyvalp, align 4\n  %applyslotw = zext i32 %applyidx to i64\n  %applyslot = add i64 %applyslotw, {slot}\n  %applyparam = getelementptr i32, ptr %state, i64 %applyslot\n  store float %applyval, ptr %applyparam, align 4\n  br label %applyskip\napplyskip:\n  %applynext = add i32 %applyi, 1\n  br label %apply\napplied:\n  %applyat = phi i32 [ %applyi, %apply ], [ %applyi, %applypeek ]\n  %applyleft = icmp ult i32 %applyat, %nevents\n  br i1 %applyleft, label %segnext, label %seglast\nsegnext:\n  %segnexti64 = zext i32 %applyat to i64\n  %segnextw = mul i64 %segnexti64, 3\n  %segnextp = getelementptr i32, ptr %events, i64 %segnextw\n  %segnextoff = load volatile i32, ptr %segnextp, align 4\n  br label %segbounds\nseglast:\n  br label %segbounds\nsegbounds:\n  %segraw = phi i32 [ %segnextoff, %segnext ], [ %frames, %seglast ]\n  %seglow = add i32 %segstart, 1\n  %segabove = icmp ugt i32 %segraw, %seglow\n  %segmax = select i1 %segabove, i32 %segraw, i32 %seglow\n  %segover = icmp ugt i32 %segmax, %frames\n  %segend = select i1 %segover, i32 %frames, i32 %segmax\n  %segstart64 = zext i32 %segstart to i64\n  %segend64 = zext i32 %segend to i64\n  br label %kernel", slot = p.header_words() + p.states.len(), params = p.params.len()).unwrap();
        self.kernel(s, p, "%segstart64", "%segend64", "segtail", false);
        s.push_str("segtail:\n  %segfinished = icmp eq i32 %segend, %frames\n  br i1 %segfinished, label %fpleave, label %seghead\nfpleave:\n");
        completion_publish(s, p);
        fp_leave(s);
        s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    }

    fn lower(&self, program: &Program) -> std::result::Result<String, String> {
        self.lower_mode(program, false)
    }

    fn lower_mode(&self, program: &Program, completion: bool) -> std::result::Result<String, String> {
        self.lower_mode_with_profile(program, completion, NativeRateProfile::NativeV1)
    }

    fn lower_mode_with_profile(&self, program: &Program, completion: bool, profile: NativeRateProfile) -> std::result::Result<String, String> {
        let family = if completion { NativeFamily::Completion } else { NativeFamily::Ordinary };
        self.lower_selected_family(program, profile, family)
    }

    fn lower_selected_family(&self, program: &Program, profile: NativeRateProfile, family: NativeFamily<'_>) -> std::result::Result<String, String> {
        family.admit(program, profile)?;
        match family {
            NativeFamily::Retirement => retirement::lower_admitted(program, *self),
            NativeFamily::VoiceGroup(mode) => mode.lower(self.lower_base(program, profile, family)?, program, profile),
            _ => self.lower_base(program, profile, family),
        }
    }

    fn lower_base(&self, program: &Program, profile: NativeRateProfile, family: NativeFamily<'_>) -> std::result::Result<String, String> {
        program.verify().map_err(|e| e.to_string())?;
        let mut folded = program.clone();
        folded.fold_constants().map_err(|e| e.to_string())?;
        let p = &folded;
        if self.schedule && !state_schedule::eligible(p) {
            return Err("scheduled scalar writes require completion without scratch storage".into());
        }
        let state_bytes = u32::try_from(p.state_bytes()).map_err(|_| {
            format!(
                "state size {} bytes does not fit the 32-bit ABI fields",
                p.state_bytes()
            )
        })?;
        let identity = family.identity(p, profile)?;
        let mut s = format!("target datalayout = \"{LAYOUT}\"\ntarget triple = \"{TARGET}\"\n\n@_fltused = global i32 0\n\n");
        for table in &p.tables {
            let words = table
                .elements
                .iter()
                .map(|v| format!("i32 {v}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(s, "@aud_table_{} = internal constant [{} x i32] [{words}], section \".rdata$MQ{:04}\", align 4", table.id, table.elements.len(), table.id).unwrap();
        }
        if !p.tables.is_empty() {
            let resources = p
                .tables
                .iter()
                .map(|t| format!("ptr @aud_table_{}", t.id))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(s, "@llvm.compiler.used = appending global [{} x ptr] [{resources}], section \"llvm.metadata\"\n", p.tables.len()).unwrap();
        }
        s.push_str("define dllexport i32 @aud_query(ptr %out, i32 %size) {\nentry:\n");
        pointer_check(&mut s, "q", "out");
        s.push_str("  %enough = icmp uge i32 %size, 48\n  %valid = and i1 %qok, %enough\n  br i1 %valid, label %write, label %bad\nbad:\n  ret i32 1\nwrite:\n");
        for (i, v) in [
            1,
            48,
            state_bytes,
            4,
            p.params.len() as u32,
            p.inputs.len() as u32,
            p.outputs.len() as u32,
            MAX_FRAMES,
            0,
            0,
            profile.minimum_hz(),
            profile.maximum_hz(),
        ]
        .iter()
        .enumerate()
        {
            writeln!(s, "  %q{i} = getelementptr i32, ptr %out, i64 {i}\n  store i32 {v}, ptr %q{i}, align 4").unwrap();
        }
        s.push_str("  ret i32 0\n}\n\ndefine dllexport i32 @aud_prepare(ptr %state, i32 %size, float %sample_rate, i32 %max_frames) {\nentry:\n");
        pointer_check(&mut s, "s", "state");
        if p.completion.is_some() || !p.scratch.is_empty() { completion_extent(&mut s, "prepare", "saddr", p.state_bytes()); }
        let lowest_rate = profile.minimum_f32_bits();
        let rate_span = profile.maximum_f32_bits() - lowest_rate;
        writeln!(s, "  %enough = icmp uge i32 %size, {}\n  %srbits = bitcast float %sample_rate to i32\n  %srrel = sub i32 %srbits, {lowest_rate}\n  %sr = icmp ule i32 %srrel, {rate_span}\n  %positive = icmp ugt i32 %max_frames, 0\n  %bounded = icmp ule i32 %max_frames, {MAX_FRAMES}\n  %frames = and i1 %positive, %bounded\n  %a = and i1 %sok, %enough\n  %b = and i1 %sr, %frames\n  %valid = and i1 %a, %b\n  br i1 %valid, label %write, label %bad\nbad:\n  ret i32 1\nwrite:", state_bytes).unwrap();
        slot_ptr(&mut s, "cap", 1);
        slot_ptr(&mut s, "srptr", 2);
        slot_ptr(&mut s, "reserved", 3);
        writeln!(s, "  store i32 {MAGIC}, ptr %state, align 4\n  store i32 %max_frames, ptr %cap, align 4\n  store float %sample_rate, ptr %srptr, align 4\n  store i32 {identity}, ptr %reserved, align 4").unwrap();
        let exact = exact_size(p);
        if let Some(bytes) = exact {
            slot_ptr(&mut s, "exactsize", 4);
            writeln!(s, "  store i32 {bytes}, ptr %exactsize, align 4").unwrap();
        }
        reset_stores(&mut s, p, true);
        completion_clear(&mut s, p);
        delay_reset(&mut s, p);
        scratch::reset(&mut s, p);
        s.push_str("  ret i32 0\n}\n\ndefine dllexport i32 @aud_reset(ptr %state) {\n");
        completion_guard(&mut s, p, false, identity, exact);
        reset_stores(&mut s, p, false);
        completion_clear(&mut s, p);
        delay_reset(&mut s, p);
        scratch::reset(&mut s, p);
        s.push_str("  ret i32 0\n}\n\ndefine dllexport i32 @aud_release(ptr %state) {\n");
        completion_guard(&mut s, p, false, identity, exact);
        s.push_str("  store i32 0, ptr %state, align 4\n  ret i32 0\n}\n\ndefine dllexport i32 @aud_set_param(ptr %state, i32 %index, float %value) {\n");
        completion_guard(&mut s, p, false, identity, exact);
        writeln!(s, "  %inrange = icmp ult i32 %index, {}\n  br i1 %inrange, label %write, label %badindex\nbadindex:\n  ret i32 2\nwrite:\n  %wide = zext i32 %index to i64\n  %offset = add i64 %wide, {}\n  %param = getelementptr i32, ptr %state, i64 %offset\n  store float %value, ptr %param, align 4\n  ret i32 0\n}}", p.params.len(), p.header_words() + p.states.len()).unwrap();
        if let Some(shape) = p.sample_bank {
            sample_bank::query(&mut s, shape);
            self.process_events(&mut s, p, identity);
        } else if matches!(family, NativeFamily::HostTime) {
            host_time::query(&mut s, p.host_time.bits());
            self.process_events(&mut s, p, identity);
        } else {
            writeln!(s, "\ndefine dllexport i32 @{}(ptr %state, {}, i32 %frames) {{", if p.mono() { "aud_process" } else { "aud_process_channels" }, if p.mono() { "ptr %input, ptr %output" } else { "ptr %inputs, ptr %outputs" }).unwrap();
            completion_guard(&mut s, p, true, identity, exact);
            writeln!(s, "  %toomany = icmp ugt i32 %frames, {MAX_FRAMES}\n  br i1 %toomany, label %badframes, label %capacity\ncapacity:").unwrap();
            slot_ptr(&mut s, "capptr", 1);
            s.push_str("  %cap = load i32, ptr %capptr, align 4\n  %bounded = icmp ule i32 %frames, %cap\n  br i1 %bounded, label %zerocheck, label %badframes\nbadframes:\n  ret i32 2\nzerocheck:\n  %zero = icmp eq i32 %frames, 0\n  br i1 %zero, label %done, label %buffers\nbuffers:\n");
            audio_checks(&mut s, p);
            if self.hoist {
                self.hoisted_loop(&mut s, p);
            } else {
                self.per_frame_loop(&mut s, p);
            }
            if self.events {
                self.query_events(&mut s);
                self.process_events(&mut s, p, identity);
            }
        }
        if p.completion.is_some() { completion_queries(&mut s, p, identity); }
        if p.completion.is_some() || !p.scratch.is_empty() { s = s.replace("%a = and i1 %sok, %enough", "%prepareok = and i1 %sok, %prepareextent\n  %a = and i1 %prepareok, %enough"); }
        let attributes = format!("nounwind uwtable \"no-builtins\" \"target-cpu\"=\"{TARGET_CPU}\" \"target-features\"=\"{TARGET_FEATURES}\"");
        let s = s.replace(") {", &format!(") {attributes} {{"));
        let flushed =
            format!("{attributes} \"denormal-fp-math\"=\"preserve-sign,preserve-sign\" {{");
        let s = s
            .replace(
                &format!("i32 %frames) {attributes} {{"),
                &format!("i32 %frames) {flushed}"),
            )
            .replace(
                &format!("i32 %nevents) {attributes} {{"),
                &format!("i32 %nevents) {flushed}"),
            )
            .replace(
                &format!("i32 %sample_frames) {attributes} {{"),
                &format!("i32 %sample_frames) {flushed}"),
            )
            .replace(
                &format!("i32 %row_count) {attributes} {{"),
                &format!("i32 %row_count) {flushed}"),
            );
        let mut s = share_opaque_constants(&s);
        if s.contains(OPAQUE_ASM) || s.contains("\"=r,0\"") || s.contains(MIN_ASM) || s.contains(MAX_ASM) || s.contains(TRUNCATE_ASM) {
            writeln!(s, "\n{OPAQUE_ATTRIBUTES}").unwrap();
        }
        if s.contains(LRINT) {
            writeln!(s, "\ndeclare i32 {LRINT}(float)").unwrap();
        }
        for intrinsic in [SQRT, FABS] {
            if s.contains(&format!("{intrinsic}(")) {
                writeln!(s, "\ndeclare float {intrinsic}(float)").unwrap();
            }
        }
        if !p.sample_lanes.is_empty() {
            let descriptor = p.sample_lanes.iter().map(|name| json_string(name)).collect::<Vec<_>>().join(",");
            let digest = crate::table_resource::sha256(descriptor.as_bytes());
            writeln!(s, "\n!musicalq.sample_lanes = !{{!0}}\n!0 = !{{!\"{digest}\"}}").unwrap();
        }
        let violations = fp_island_violations(&s);
        if !violations.is_empty() {
            return Err(format!(
                "floating-point island check failed: {}",
                violations.join("; ")
            ));
        }
        Ok(s)
    }

    fn build(
        &self,
        p: &Program,
        dir: &Path,
        name: &str,
        llvm_opt: u8,
        link: bool,
        fallback: &[String],
    ) -> std::result::Result<Artifacts, AttemptError> {
        self.build_mode(p, dir, name, llvm_opt, link, fallback, false)
    }

    fn build_mode(&self, p: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool, fallback: &[String], completion: bool) -> std::result::Result<Artifacts, AttemptError> {
        let family = if completion { NativeFamily::Completion } else { NativeFamily::Ordinary };
        self.build_selected_family(p, dir, name, llvm_opt, link, fallback, NativeRateProfile::NativeV1, family)
    }

    fn build_with_profile(&self, p: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool, fallback: &[String], profile: NativeRateProfile) -> std::result::Result<Artifacts, AttemptError> {
        self.build_selected_family(p, dir, name, llvm_opt, link, fallback, profile, NativeFamily::Ordinary)
    }

    fn build_selected_family(&self, p: &Program, dir: &Path, name: &str, llvm_opt: u8, link: bool, fallback: &[String], profile: NativeRateProfile, family: NativeFamily<'_>) -> std::result::Result<Artifacts, AttemptError> {
        family.admit(p, profile)?;
        let retirement = matches!(family, NativeFamily::Retirement);
        let voice_reports = match family {
            NativeFamily::VoiceGroup(mode) => Some(mode),
            _ => None,
        };
        if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            return Err("native build currently requires Windows x64".into());
        }
        if llvm_opt != 0 && llvm_opt != 3 {
            return Err("LLVM optimization must be 0 or 3".into());
        }
        check_version("clang", "clang version")?;
        if link {
            check_version("lld-link", "LLD")?;
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let ir = dir.join(format!("{name}.ll"));
        let optimized_ir = dir.join(format!("{name}.optimized.ll"));
        let assembly = dir.join(format!("{name}.s"));
        let object = dir.join(format!("{name}.obj"));
        let library = link.then(|| dir.join(format!("{name}.dll")));
        let source = self.lower_selected_family(p, profile, family)?;
        let rate_profile_data = if profile == NativeRateProfile::NativeV1 { String::new() } else { format!(",\"native_rate_profile\":{}", crate::rate_profile::binding(p, profile, source.as_bytes())?.json()) };
        fs::write(&ir, source).map_err(|e| e.to_string())?;
        let common = [
            "--no-default-config",
            "-x",
            "ir",
            "--target=x86_64-pc-windows-msvc",
            "-march=x86-64",
            "-fno-fast-math",
            "-ffp-contract=off",
            "-fno-vectorize",
            "-fno-slp-vectorize",
            "-Wno-override-module",
            "-Xclang",
            "-llvm-verify-each",
        ];
        run(Command::new("clang")
            .args(common)
            .arg(format!("-O{llvm_opt}"))
            .args(["-S", "-emit-llvm"])
            .arg(&ir)
            .arg("-o")
            .arg(&optimized_ir))?;
        run(Command::new("clang")
            .args(common)
            .arg(format!("-O{llvm_opt}"))
            .arg("-S")
            .arg(&ir)
            .arg("-o")
            .arg(&assembly))?;
        let assembly_text = fs::read_to_string(&assembly).map_err(|e| e.to_string())?;
        let exports = if let Some(mode) = voice_reports {
            mode.exports()
        } else if retirement {
            retirement::exports(p.mono(), self.events)
        } else if p.completion.is_some() {
            if self.events { &COMPLETION_EVENT_EXPORTS[..] } else { &COMPLETION_ORDINARY_EXPORTS[..] }
        } else {
            export_names(p, self.events)
        };
        let stacks = audit_resources(&assembly_text, exports, &p.tables)?;
        if let Some(mode) = voice_reports {
            let mut violations = fp_island_assembly_violations(&assembly_text, &group_completion::PROCESSING);
            if mode.retirement {
                violations.extend(fp_island_assembly_violations(&assembly_text, &[group_completion::UNTIL]));
            }
            if !violations.is_empty() { return Err(format!("voice completion assembly FP check failed: {}", violations.join("; ")).into()); }
        }
        if retirement {
            let functions = &exports[exports.len() - if self.events { 2 } else { 1 }..];
            let violations = fp_island_assembly_violations(&assembly_text, functions);
            if !violations.is_empty() { return Err(format!("retirement assembly FP check failed: {}", violations.join("; ")).into()); }
        }
        if matches!(family, NativeFamily::SampleBank) {
            let violations = fp_island_assembly_violations(&assembly_text, &[SAMPLE_BANK_EXPORTS[6]]);
            if !violations.is_empty() {
                return Err(format!("sample bank assembly FP check failed: {}", violations.join("; ")).into());
            }
        }
        if matches!(family, NativeFamily::Scratch) {
            let processing: Vec<_> = exports.iter().copied().filter(|name| name.starts_with("aud_process")).collect();
            let violations = fp_island_assembly_violations(&assembly_text, &processing);
            if !violations.is_empty() {
                return Err(format!("scratch assembly FP check failed: {}", violations.join("; ")).into());
            }
        }
        if matches!(family, NativeFamily::HostTime) {
            let violations = fp_island_assembly_violations(&assembly_text, &["aud_process_host_time_events_v1"]);
            if !violations.is_empty() {
                return Err(format!("host-time assembly FP check failed: {}", violations.join("; ")).into());
            }
        }
        let calls = machine_calls(&assembly_text);
        let lowering = if self.hoist { "hoisted" } else { "per-frame" };
        let maximum_stack_bytes = stacks.iter().map(|f| f.1).max().unwrap_or(0);
        let per_export: Vec<String> = stacks
            .iter()
            .map(|(name, bytes)| format!("\"{name}\":{bytes}"))
            .collect();
        fs::write(&assembly, &assembly_text).map_err(|e| e.to_string())?;
        run(Command::new("clang")
            .args(ASSEMBLE)
            .arg(&assembly)
            .arg("-o")
            .arg(&object))?;
        let resource_storage = if p.tables.is_empty() { Vec::new() } else {
            crate::table_resource::audit_object(&object, &p.tables)?
        };
        let resource_audit = if p.tables.is_empty() { String::new() } else {
            let records = resource_storage.iter().map(|v|format!("{{\"id\":{},\"section\":{},\"offset\":{},\"count\":{}}}",v.id,json_string(&v.section),v.offset,v.count)).collect::<Vec<_>>().join(",");
            format!(",\"resource_storage\":{{\"readonly_object_words_verified\":true,\"assembly_symbols_qualified\":true,\"machine_addresses_verified\":false,\"linked_resource_addresses_verified\":false,\"resources\":[{records}]}}")
        };
        if let Some(dll) = &library {
            run(Command::new("lld-link")
                .args([
                    "/dll",
                    "/noentry",
                    "/nodefaultlib",
                    "/machine:x64",
                    "/Brepro",
                ])
                .arg(format!("/out:{}", dll.display()))
                .arg(&object))?;
            let mut audited = stacks.clone();
            audited.sort();
            let checked = audit_image(dll, exports).and_then(|mut image| {
                image.sort();
                if image == audited {
                    Ok(())
                } else {
                    Err(format!("the unwind data of {} describes the frames {image:?}, the audited text {audited:?}", dll.display()))
                }
            });
            if let Err(e) = checked {
                for linked in [dll.clone(), dll.with_extension("lib")] {
                    if linked.exists() {
                        fs::remove_file(&linked)
                            .map_err(|r| format!("{e}; cannot remove {}: {r}", linked.display()))?;
                    }
                }
                return Err(e.into());
            }
        }
        let legacy_events = self.events && !matches!(family, NativeFamily::SampleBank | NativeFamily::HostTime);
        let flags = common.join(" ");
        let log = format!("LLVM {LLVM_VERSION}; target {TARGET}; CPU {TARGET_CPU}; features {TARGET_FEATURES} in every IR function; vectorizers off; fp-contract off; fast-math off; verify-each; -O{llvm_opt}\nenvironment removed for clang and lld-link: {}\nclang {flags} -O{llvm_opt} -S -emit-llvm \"{}\" -o \"{}\"\nclang {flags} -O{llvm_opt} -S \"{}\" -o \"{}\"\nclang {} \"{}\" -o \"{}\"\n{}\n", CLEARED_ENVIRONMENT.join(" "), ir.display(), optimized_ir.display(), ir.display(), assembly.display(), ASSEMBLE.join(" "), assembly.display(), object.display(), library.as_ref().map(|d| format!("lld-link /dll /noentry /nodefaultlib /machine:x64 /Brepro /out:\"{}\" \"{}\"", d.display(), object.display())).unwrap_or_else(|| "link not requested".into()));
        fs::write(dir.join(format!("{name}.commands.txt")), log).map_err(|e| e.to_string())?;
        fs::write(dir.join(format!("{name}.audit.json")), format!("{{\"lowering\":\"{lowering}\",\"event_extension\":{},\"fallback\":[{}],\"maximum_function_stack_bytes\":{maximum_stack_bytes},\"function_stack_bytes\":{{{}}},\"stack_limit\":4096,\"machine_call_instructions\":{calls},\"scratch_bytes\":0,\"state_bytes\":{},\"prepare_store_words\":{},\"reset_store_words\":{}{resource_audit}{rate_profile_data}}}\n", legacy_events, fallback.iter().map(|r| json_string(r)).collect::<Vec<_>>().join(","), per_export.join(","), p.state_bytes(), store_words(p).0, store_words(p).1)).map_err(|e| e.to_string())?;
        let parameter_metadata: Vec<String> = p
            .params
            .iter()
            .enumerate()
            .map(|(i, param)| {
                let mut extra = String::new();
                if let Some(info) = p.param_info.get(&i) {
                    if let Some((low, high)) = info.range {
                        extra.push_str(&format!(
                            ",\"min_f32_bits\":{},\"max_f32_bits\":{},\"taper\":\"{}\"",
                            low.to_bits(),
                            high.to_bits(),
                            if info.log { "log" } else { "linear" }
                        ));
                    }
                    if let Some(steps) = info.steps {
                        extra.push_str(&format!(",\"steps\":{steps}"));
                    }
                    if !info.labels.is_empty() {
                        let labels: Vec<String> =
                            info.labels.iter().map(|l| json_string(l)).collect();
                        extra.push_str(&format!(",\"labels\":[{}]", labels.join(",")));
                    }
                    if let Some(unit) = &info.unit {
                        extra.push_str(&format!(",\"unit\":{}", json_string(unit)));
                    }
                    if let Some(title) = &info.title {
                        extra.push_str(&format!(",\"title\":{}", json_string(title)));
                    }
                    if let Some(id) = info.id {
                        extra.push_str(&format!(",\"id\":{id}"));
                    }
                }
                format!(
                    "{{\"index\":{i},\"name\":{},\"default_f32_bits\":{}{extra}}}",
                    json_string(&param.name),
                    param.initial.bits()
                )
            })
            .collect();
        let metadata_version = if matches!(family, NativeFamily::SampleBank) && !p.scratch.is_empty() {
            10
        } else if matches!(family, NativeFamily::Scratch) {
            9
        } else if matches!(family, NativeFamily::SampleBank) {
            8
        } else if matches!(family, NativeFamily::HostTime) {
            7
        } else if profile == NativeRateProfile::Vst3WideV1 {
            6
        } else if retirement {
            5
        } else if p.completion.is_some() {
            4
        } else if !p.tables.is_empty() {
            3
        } else if p.param_info.is_empty() {
            1
        } else {
            2
        };
        let mut resource_metadata = if let Some(c) = &p.completion {
            format!(",\"completion\":{{\"version\":1,\"observation_count\":1,\"info_bytes\":24,\"record_bytes\":16,\"on_parameter\":{},\"off_parameter\":{},\"public_tail_bytes\":{},\"private_transport_bytes\":16,\"backend\":\"language-llvm\",\"storage\":\"direct-fixed-stack\",\"events\":{}}}", c.on_parameter, c.off_parameter, p.state_bytes()-16, self.events)
        } else if p.tables.is_empty() {
            String::new()
        } else {
            let records = p
                .tables
                .iter()
                .map(|table| {
                    format!(
                        "{{\"id\":{},\"name\":{},\"count\":{},\"sha256\":{}}}",
                        table.id,
                        json_string(&table.name),
                        table.elements.len(),
                        json_string(&crate::table_resource::content_sha256(&table.elements))
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!(",\"resources\":[{records}]")
        };
        if retirement {
            let layout = if p.mono() { "" } else { ",\"output_layout\":\"planar-stereo\"" };
            resource_metadata.push_str(&format!(",\"retirement\":{{\"version\":1,\"result_bytes\":16,\"execution_policy\":\"per-frame\",\"token_match\":\"raw-u32\",\"events\":{}{layout}}}", self.events));
        }
        if let Some(shape) = p.sample_bank {
            let source_lanes = if p.sample_lanes.is_empty() { String::new() } else {
                let lanes = p.sample_lanes.iter().map(|name| json_string(name)).collect::<Vec<_>>().join(",");
                format!(",\"source_lanes\":[{lanes}]")
            };
            resource_metadata.push_str(&format!(",\"sample_bank_abi\":{{\"query_words\":{:?},\"parameter_events\":true{source_lanes}}}", shape.query_words()));
        }
        if matches!(family, NativeFamily::HostTime) {
            resource_metadata.push_str(&format!(",\"host_time_abi\":{{\"version\":1,\"row_bytes\":20,\"row_align\":4,\"field_mask\":{},\"projection_revision\":1,\"parameter_events\":true}}", p.host_time.bits()));
        }
        if let Some(mode) = voice_reports {
            resource_metadata.push_str(&group_completion::metadata(mode.reports));
            if mode.retirement {
                resource_metadata.push_str(",\"voice_retirement\":{\"version\":1,\"target_words\":3,\"result_words\":4,\"tie\":\"lowest-report-ordinal\"}");
            }
        }
        let channel_names = if p.mono() {
            String::new()
        } else {
            let list = |names: Vec<&String>| names.into_iter().map(|n| json_string(n)).collect::<Vec<_>>().join(",");
            format!(
                ",\"input_names\":[{}],\"output_names\":[{}]",
                list(p.inputs.iter().collect()),
                list(p.outputs.iter().map(|o| &o.name).collect())
            )
        };
        if !p.scratch.is_empty() {
            let slots: Vec<_> = p.scratch.iter().enumerate().map(|(index, slot)| format!(
                "{{\"name\":{},\"owner\":{},\"word_offset\":{},\"words\":{}}}", json_string(&slot.name),
                json_string(&slot.owner), p.scratch_word(index), slot.capacity)).collect();
            resource_metadata.push_str(&format!(",\"scratch_abi\":{{\"version\":1,\"slots\":[{}]}}", slots.join(",")));
        }
        let identity = family.identity(p, profile)?;
        fs::write(dir.join(format!("{name}.metadata.json")), format!("{{\"abi_version\":1,\"metadata_version\":{metadata_version},\"lowering\":\"{lowering}\",\"event_extension\":{},\"processor\":{},\"module_identity\":{},\"target\":\"{TARGET}\",\"fp_environment\":{{\"mxcsr\":\"0x{FP_ENVIRONMENT:04X}\",\"ftz\":true,\"daz\":true,\"rounding\":\"nearest-even\",\"exceptions\":\"masked\"}},\"state_bytes\":{},\"state_alignment\":4,\"scratch_bytes\":0,\"maximum_function_stack_bytes\":{maximum_stack_bytes},\"input_channels\":{},\"output_channels\":{}{channel_names},\"max_frames\":4096,\"latency_frames\":0,\"parameters\":[{}],\"fallback\":[{}]{resource_metadata}{rate_profile_data}}}\n", legacy_events, json_string(&p.name), identity, p.state_bytes(), p.inputs.len(), p.outputs.len(), parameter_metadata.join(","), fallback.iter().map(|r| json_string(r)).collect::<Vec<_>>().join(","))).map_err(|e| e.to_string())?;
        Ok(Artifacts {
            ir,
            optimized_ir,
            assembly,
            object,
            library,
            maximum_stack_bytes,
            lowering,
            event_extension: legacy_events,
            fallback: fallback.to_vec(),
        })
    }
}

const FP_INSTRUCTIONS: [&str; 13] = [
    "fadd", "fsub", "fmul", "fdiv", "frem", "fcmp", "fneg", "sitofp", "uitofp", "fptosi", "fptoui",
    "fpext", "fptrunc",
];

pub fn fp_island_violations(ir: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = ir.lines();
    while let Some(line) = lines.next() {
        let name = match line {
            l if l.starts_with("define ") && l.contains("@aud_process_until_completion_v1(") => "aud_process_until_completion_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_events_until_completion_v1(") => "aud_process_events_until_completion_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_channels_until_completion_v1(") => "aud_process_channels_until_completion_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_channels_events_until_completion_v1(") => "aud_process_channels_events_until_completion_v1",
            l if l.starts_with("define ") && l.contains("@aud_process(") => "aud_process",
            l if l.starts_with("define ") && l.contains("@aud_process_events(") => "aud_process_events",
            l if l.starts_with("define ") && l.contains("@aud_process_channels(") => "aud_process_channels",
            l if l.starts_with("define ") && l.contains("@aud_process_channels_events(") => "aud_process_channels_events",
            l if l.starts_with("define ") && l.contains("@aud_process_sample_bank_events_v1(") => "aud_process_sample_bank_events_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_host_time_events_v1(") => "aud_process_host_time_events_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_voice_group_v1(") => "aud_process_voice_group_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_voice_group_events_v1(") => "aud_process_voice_group_events_v1",
            l if l.starts_with("define ") && l.contains("@aud_process_voice_group_until_v1(") => group_completion::UNTIL,
            _ => continue,
        };
        let open = line.find('(').unwrap_or(0);
        let close = line[open..].find(')').map_or(line.len(), |c| open + c);
        if line[open..close].contains("float") {
            found.push(format!("{name} has a floating-point parameter"));
        }
        let (mut region, mut ready, mut leave) = (0u8, 0usize, 0usize);
        for body in lines.by_ref() {
            match body {
                "}" => break,
                "fpready:" => {
                    ready += 1;
                    region = region.max(1);
                    continue;
                }
                "fpleave:" => {
                    leave += 1;
                    region = 2;
                    continue;
                }
                _ => (),
            }
            let instruction = body
                .split_once(" = ")
                .map_or(body, |(_, value)| value)
                .trim_start();
            let opcode = instruction.split_whitespace().next().unwrap_or("");
            let opaque = body.contains(OPAQUE_ASM) || body.contains(MIN_ASM) || body.contains(MAX_ASM) || body.contains(TRUNCATE_ASM);
            if region != 1
                && (opaque
                    || FP_INSTRUCTIONS.contains(&opcode)
                    || body.contains(LRINT)
                    || body.contains(SQRT)
                    || body.contains(FABS))
            {
                found.push(format!(
                    "{name}: {} outside fpready..fpleave: {}",
                    if opaque {
                        "opaque value"
                    } else {
                        "floating-point instruction"
                    },
                    body.trim()
                ));
            }
        }
        if (ready, leave) != (1, 1) {
            found.push(format!(
                "{name}: expected one fpready: and one fpleave: label, found {ready} and {leave}"
            ));
        }
    }
    found
}

const IR_FLAG_WORDS: [&str; 17] = [
    "nsw",
    "nuw",
    "exact",
    "inbounds",
    "fast",
    "nnan",
    "ninf",
    "nsz",
    "arcp",
    "contract",
    "afn",
    "reassoc",
    "undef",
    "poison",
    "ssp",
    "sspstrong",
    "sspreq",
];

const IR_HIDDEN_WORK: [&str; 9] = [
    "llvm.fmuladd",
    "llvm.fma",
    "\"probe-stack\"",
    "\"stack-probe-size\"",
    "\"no-stack-arg-probe\"",
    "cfguard",
    "cf-protection",
    "winx64-eh-unwindv2",
    "\"no-jump-tables\"",
];

pub fn emitted_ir_violations(ir: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in ir.lines() {
        for hidden in IR_HIDDEN_WORK {
            if line.contains(hidden) {
                found.push(format!("{hidden}: {}", line.trim()));
            }
        }
        let code: String = line.split('"').step_by(2).collect::<Vec<_>>().join(" ");
        for word in code.split(|c: char| c.is_whitespace() || ",()[]{}".contains(c)) {
            if IR_FLAG_WORDS.contains(&word) {
                found.push(format!("{word}: {}", line.trim()));
            }
            if let Some(hex) = word.strip_prefix("0x").filter(|h| h.len() == 16) {
                if let Ok(bits) = u64::from_str_radix(hex, 16) {
                    if (f64::from_bits(bits) as f32).is_subnormal() {
                        found.push(format!("subnormal f32 literal {word}: {}", line.trim()));
                    }
                }
            }
        }
    }
    found
}

fn reads_mxcsr(mnemonic: &str) -> bool {
    let m = mnemonic.strip_prefix('v').unwrap_or(mnemonic);
    let packed_or_scalar = ["ss", "sd", "ps", "pd"].iter().any(|s| m.ends_with(s));
    m.starts_with("cvt")
        || packed_or_scalar
            && [
                "add", "sub", "mul", "div", "sqrt", "min", "max", "rcp", "rsqrt", "cmp", "comis",
                "ucomis", "round", "hadd", "hsub", "dp",
            ]
            .iter()
            .any(|p| m.starts_with(p))
}

pub fn fp_island_assembly_violations(assembly: &str, functions: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for name in functions {
        let Some(start) = assembly.find(&format!("\n{name}:")) else {
            found.push(format!("{name}: not found"));
            continue;
        };
        let body = &assembly[start + 1..];
        let body = &body[..body.find("-- End function").unwrap_or(body.len())];
        let lines: Vec<&str> = body
            .lines()
            .skip(1)
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty() && (!l.starts_with('.') || l.ends_with(':')))
            .collect();
        let mnemonic = |l: &str| {
            l.split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        };
        let operand = |l: &str| l.split_whitespace().nth(1).unwrap_or("").to_string();
        let Some(saved) = lines
            .iter()
            .find(|l| mnemonic(l) == "stmxcsr")
            .map(|l| operand(l))
        else {
            found.push(format!("{name}: no stmxcsr"));
            continue;
        };
        let mut starts = vec![0usize];
        let mut labels = std::collections::HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            if l.ends_with(':') {
                labels.insert(l.trim_end_matches(':').to_string(), i);
                starts.push(i);
            } else if mnemonic(l).starts_with('j') || mnemonic(l).starts_with("ret") {
                starts.push(i + 1);
            }
        }
        starts.sort_unstable();
        starts.dedup();
        let block_of = |i: usize| starts.partition_point(|s| *s <= i) - 1;
        let mut entry_states = vec![0u8; starts.len()];
        entry_states[0] = 1;
        let mut work = vec![0usize];
        let mut reported = std::collections::HashSet::new();
        while let Some(b) = work.pop() {
            let mut state = entry_states[b];
            let end = starts.get(b + 1).copied().unwrap_or(lines.len());
            let mut successors = Vec::new();
            let mut falls_through = true;
            for (i, l) in lines.iter().enumerate().take(end).skip(starts[b]) {
                let m = mnemonic(l);
                if m == "stmxcsr" && state & 1 != 0 {
                    state = (state & !1) | 2;
                } else if m == "ldmxcsr" && operand(l) == saved && state & 2 != 0 {
                    state = (state & !2) | 4;
                } else if reads_mxcsr(&m) && state & 5 != 0 && reported.insert(i) {
                    found.push(format!(
                        "{name}: {l} {} the floating-point mode switch",
                        if state & 1 != 0 { "before" } else { "after" }
                    ));
                }
                if m.starts_with('j') {
                    if let Some(&target) = labels.get(operand(l).as_str()) {
                        successors.push(block_of(target));
                    }
                    falls_through = m != "jmp" && m != "jmpq";
                } else if m.starts_with("ret") {
                    falls_through = false;
                }
            }
            if falls_through && b + 1 < starts.len() {
                successors.push(b + 1);
            }
            for s in successors {
                if entry_states[s] | state != entry_states[s] {
                    entry_states[s] |= state;
                    work.push(s);
                }
            }
        }
    }
    found
}

const DIRECTORIES: [&str; 16] = [
    "export",
    "import",
    "resource",
    "exception",
    "certificate",
    "base relocation",
    "debug",
    "architecture",
    "global pointer",
    "TLS",
    "load configuration",
    "bound import",
    "import address",
    "delay import",
    "CLR",
    "reserved",
];

pub fn audit_image(
    library: &Path,
    exports: &[&str],
) -> std::result::Result<Vec<(String, usize)>, String> {
    let bytes = fs::read(library).map_err(|e| format!("cannot read {}: {e}", library.display()))?;
    let fail = |what: String| format!("image audit of {}: {what}", library.display());
    let u16_at = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or_else(|| fail("truncated image".into()))
    };
    let u32_at = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| fail("truncated image".into()))
    };
    let byte = |at: usize| {
        bytes
            .get(at)
            .copied()
            .ok_or_else(|| fail("truncated image".into()))
    };
    let pe = u32_at(0x3c)?;
    if bytes.get(..2) != Some(&b"MZ"[..]) || bytes.get(pe..pe + 4) != Some(&b"PE\0\0"[..]) {
        return Err(fail("not a PE image".into()));
    }
    let (count, optional_size, optional) = (u16_at(pe + 6)?, u16_at(pe + 20)?, pe + 24);
    if u16_at(pe + 4)? != 0x8664 || u16_at(optional)? != 0x20b || u16_at(pe + 22)? & 0x2000 == 0 {
        return Err(fail("not an x64 PE32+ DLL".into()));
    }
    if u32_at(optional + 16)? != 0 {
        return Err(fail(format!(
            "entry point {:#x}, expected none",
            u32_at(optional + 16)?
        )));
    }
    let reserves: Vec<usize> = [72, 80, 88, 96]
        .iter()
        .map(|at| u32_at(optional + at))
        .collect::<std::result::Result<_, _>>()?;
    let upper: Vec<usize> = [76, 84, 92, 100]
        .iter()
        .map(|at| u32_at(optional + at))
        .collect::<std::result::Result<_, _>>()?;
    if reserves != [0x10_0000, 0x1000, 0x10_0000, 0x1000] || upper != [0, 0, 0, 0] {
        return Err(fail(format!("stack and heap reserve and commit {reserves:#x?}, expected the linker defaults 0x100000, 0x1000, 0x100000, 0x1000")));
    }
    if u32_at(optional + 108)? != 16 {
        return Err(fail(format!(
            "{} data directories, expected 16",
            u32_at(optional + 108)?
        )));
    }
    let directory = |i: usize| -> std::result::Result<(usize, usize), String> {
        Ok((
            u32_at(optional + 112 + 8 * i)?,
            u32_at(optional + 116 + 8 * i)?,
        ))
    };
    let mut present = Vec::new();
    for (i, name) in DIRECTORIES.iter().enumerate() {
        if ![0, 3, 6].contains(&i) && directory(i)? != (0, 0) {
            present.push(*name);
        }
    }
    if !present.is_empty() {
        return Err(fail(format!(
            "data directories present beyond export, exception and debug: {}",
            present.join(", ")
        )));
    }
    let mut sections = Vec::new();
    for i in 0..count {
        let at = optional + optional_size + 40 * i;
        let name = bytes
            .get(at..at + 8)
            .ok_or_else(|| fail("truncated section table".into()))?;
        let name =
            String::from_utf8_lossy(name.split(|b| *b == 0).next().unwrap_or(name)).into_owned();
        sections.push((
            name,
            u32_at(at + 12)?,
            u32_at(at + 8)?,
            u32_at(at + 20)?,
            u32_at(at + 16)?,
            u32_at(at + 36)?,
        ));
    }
    let executable: Vec<&str> = sections
        .iter()
        .filter(|s| s.5 & 0x2000_0000 != 0)
        .map(|s| s.0.as_str())
        .collect();
    if executable != [".text"] || sections.iter().any(|s| s.5 & 0xA000_0000 == 0xA000_0000) {
        return Err(fail(format!(
            "executable sections {executable:?}, expected only a non-writable .text"
        )));
    }
    let text = sections
        .iter()
        .find(|s| s.0 == ".text")
        .map(|s| (s.1, s.1 + s.2))
        .unwrap_or((0, 0));
    let data = |rva: usize, len: usize| -> std::result::Result<usize, String> {
        sections
            .iter()
            .find(|s| s.5 & 0x2000_0000 == 0 && s.1 <= rva && rva + len <= s.1 + s.2.min(s.4))
            .map(|s| s.3 + rva - s.1)
            .ok_or_else(|| {
                fail(format!(
                    "data at {rva:#x} is not inside a non-executable section"
                ))
            })
    };
    let (export_rva, export_size) = directory(0)?;
    let export = data(export_rva, export_size.max(40))?;
    let (functions, names) = (u32_at(export + 20)?, u32_at(export + 24)?);
    if functions != names {
        return Err(fail(format!(
            "{functions} exported addresses for {names} names"
        )));
    }
    let mut found = Vec::new();
    for i in 0..names {
        let name_at = data(u32_at(data(u32_at(export + 32)? + 4 * i, 4)?)?, 1)?;
        let name = bytes
            .get(name_at..)
            .unwrap_or(&[])
            .split(|b| *b == 0)
            .next()
            .unwrap_or(&[]);
        let ordinal = u16_at(data(u32_at(export + 36)? + 2 * i, 2)?)?;
        let address = u32_at(data(u32_at(export + 28)? + 4 * ordinal, 4)?)?;
        if !(text.0..text.1).contains(&address) {
            return Err(fail(format!(
                "export {} at {address:#x} is outside .text",
                String::from_utf8_lossy(name)
            )));
        }
        found.push((String::from_utf8_lossy(name).into_owned(), address));
    }
    let mut named: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
    named.sort_unstable();
    let mut expected = exports.to_vec();
    expected.sort_unstable();
    if named != expected {
        return Err(fail(format!("exports {named:?}, expected {expected:?}")));
    }
    let (exception_rva, exception_size) = directory(3)?;
    let table = if exception_size == 0 {
        0
    } else {
        data(exception_rva, exception_size)?
    };
    if exception_size % 12 != 0 {
        return Err(fail(format!(
            "exception directory of {exception_size} bytes"
        )));
    }
    let mut frames: Vec<(String, usize)> = exports.iter().map(|e| (e.to_string(), 0)).collect();
    let mut described = std::collections::HashSet::new();
    for entry in (0..exception_size / 12).map(|i| table + 12 * i) {
        let (begin, end, unwind) = (u32_at(entry)?, u32_at(entry + 4)?, u32_at(entry + 8)?);
        let owner = found.iter().find(|f| f.1 == begin).map(|f| f.0.clone());
        let Some(owner) =
            owner.filter(|o| begin < end && end <= text.1 && described.insert(o.clone()))
        else {
            return Err(fail(format!(
                "unwind entry {begin:#x}..{end:#x} does not cover exactly one export in .text"
            )));
        };
        let info = data(unwind, 4)?;
        let (header, codes, frame) = (byte(info)?, usize::from(byte(info + 2)?), byte(info + 3)?);
        if header != 1 || frame != 0 {
            return Err(fail(format!("{owner}: unwind version {} with flags {:#x} and frame register {frame:#x}, expected version 1 with no flags or frame register", header & 7, header >> 3)));
        }
        let slots = data(unwind + 4, 2 * codes)?;
        let slot = |i: usize| u16_at(slots + 2 * i);
        let (mut i, mut size) = (0, 0);
        while i < codes {
            let (op, operation) = (byte(slots + 2 * i + 1)? & 15, byte(slots + 2 * i + 1)? >> 4);
            let (bytes_added, used) = match (op, operation) {
                (0, _) => (8, 1),
                (1, 0) => (8 * slot(i + 1)?, 2),
                (1, 1) => (slot(i + 1)? | slot(i + 2)? << 16, 3),
                (2, info) => (8 * usize::from(info) + 8, 1),
                (4, _) | (8, _) => (0, 2),
                (5, _) | (9, _) => (0, 3),
                _ => {
                    return Err(fail(format!(
                        "{owner}: unwind operation {op} is outside the audited prologue forms"
                    )))
                }
            };
            size += bytes_added;
            i += used;
        }
        if let Some(f) = frames.iter_mut().find(|f| f.0 == owner) {
            f.1 = size;
        }
    }
    let (debug_rva, debug_size) = directory(6)?;
    if debug_size != 0 {
        data(debug_rva, debug_size)?;
    }
    Ok(frames)
}

pub fn audit_assembly(
    assembly: &str,
    exports: &[&str],
) -> std::result::Result<Vec<(String, usize)>, String> {
    audit(assembly, exports).map_err(|e| e.to_string())
}

const PREFIXES: [&str; 29] = [
    "rex64", "rex", "notrack", "lock", "rep", "repe", "repz", "repne", "repnz", "data16", "data32",
    "addr16", "addr32", "cs", "ds", "es", "fs", "gs", "ss", "bnd", "xacquire", "xrelease", "{vex}",
    "{vex2}", "{vex3}", "{evex}", "{disp8}", "{disp32}", "{load}",
];

#[derive(Clone, PartialEq)]
enum Section {
    Text,
    Constant(String),
    Bss,
    Directives,
}

const VOLATILE: [&str; 7] = ["rax", "rcx", "rdx", "r8", "r9", "r10", "r11"];
const NONVOLATILE: [&str; 18] = [
    "rbx", "rbp", "rdi", "rsi", "r12", "r13", "r14", "r15", "xmm6", "xmm7", "xmm8", "xmm9",
    "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15",
];
const PROCESSING: [&str; 13] = [
    "aud_process", "aud_process_events", "aud_process_channels", "aud_process_channels_events",
    "aud_process_until_completion_v1", "aud_process_events_until_completion_v1",
    "aud_process_channels_until_completion_v1", "aud_process_channels_events_until_completion_v1",
    "aud_process_sample_bank_events_v1", "aud_process_host_time_events_v1",
    "aud_process_voice_group_v1", "aud_process_voice_group_events_v1", group_completion::UNTIL,
];
const CONDITIONS: [&str; 30] = [
    "o", "no", "b", "c", "nae", "ae", "nb", "nc", "e", "z", "ne", "nz", "be", "na", "a", "nbe",
    "s", "ns", "p", "pe", "np", "po", "l", "nge", "ge", "nl", "le", "ng", "g", "nle",
];
const SSE_PREDICATES: [&str; 8] = ["eq", "lt", "le", "unord", "neq", "nlt", "nle", "ord"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Move,
    Write,
    Update,
    Shift,
    Compare,
    Multiply,
    Address,
    Branch,
    Push,
    Pop,
    Return,
    Nop,
    Extend,
    Mxcsr,
}

impl Kind {
    fn writes(self) -> bool {
        matches!(
            self,
            Kind::Move
                | Kind::Write
                | Kind::Update
                | Kind::Shift
                | Kind::Multiply
                | Kind::Address
                | Kind::Pop
        )
    }

    fn arity(self, count: usize) -> bool {
        match self {
            Kind::Return | Kind::Nop | Kind::Extend => count == 0,
            Kind::Update | Kind::Branch | Kind::Push | Kind::Pop | Kind::Mxcsr => count == 1,
            Kind::Shift => count == 1 || count == 2,
            Kind::Multiply => count == 2 || count == 3,
            _ => count == 2,
        }
    }
}

fn family(mnemonic: &str) -> Option<(Kind, usize)> {
    let width = |suffix: &str| match suffix {
        "b" => Some(1),
        "w" => Some(2),
        "l" => Some(4),
        "q" => Some(8),
        _ => None,
    };
    let fixed = match mnemonic {
        "retq" | "ret" => Some((Kind::Return, 0)),
        "nop" => Some((Kind::Nop, 0)),
        "cltq" | "cdqe" => Some((Kind::Extend, 8)),
        "stmxcsr" | "ldmxcsr" => Some((Kind::Mxcsr, 4)),
        "pushq" => Some((Kind::Push, 8)),
        "popq" => Some((Kind::Pop, 8)),
        "rolq" => Some((Kind::Shift, 8)),
        "jmp" => Some((Kind::Branch, 0)),
        "movabsq" | "movsd" => Some((Kind::Move, 8)),
        "movss" | "movd" => Some((Kind::Move, 4)),
        "movaps" | "movups" | "movdqa" | "movdqu" => Some((Kind::Move, 16)),
        "movzbl" | "movzbw" | "movzbq" | "movsbl" | "movsbw" | "movsbq" => Some((Kind::Move, 1)),
        "movzwl" | "movzwq" | "movswl" | "movswq" => Some((Kind::Move, 2)),
        "movslq" => Some((Kind::Move, 4)),
        "addss" | "subss" | "mulss" | "divss" | "sqrtss" | "maxss" | "minss" | "cvtss2si"
        | "cvtsi2ssl" => {
            Some((Kind::Write, 4))
        }
        "cvtsi2ss" | "cvtsi2ssq" => Some((Kind::Write, 8)),
        "ucomiss" | "comiss" => Some((Kind::Compare, 4)),
        "andps" | "andnps" | "orps" | "xorps" | "pand" | "pandn" | "por" | "pxor" | "pcmpeqd" => {
            Some((Kind::Write, 16))
        }
        "leal" | "leaq" => Some((Kind::Address, 0)),
        _ => None,
    };
    if fixed.is_some() {
        return fixed;
    }
    if let Some(rest) = mnemonic.strip_prefix("cmp") {
        for (suffix, bytes) in [("ss", 4), ("ps", 16)] {
            if rest
                .strip_suffix(suffix)
                .is_some_and(|p| SSE_PREDICATES.contains(&p))
            {
                return Some((Kind::Write, bytes));
            }
        }
    }
    if mnemonic
        .strip_prefix('j')
        .is_some_and(|c| CONDITIONS.contains(&c))
    {
        return Some((Kind::Branch, 0));
    }
    if mnemonic
        .strip_prefix("set")
        .is_some_and(|c| CONDITIONS.contains(&c))
    {
        return Some((Kind::Update, 1));
    }
    if let Some(rest) = mnemonic.strip_prefix("cmov").filter(|r| r.len() > 1) {
        let (condition, suffix) = rest.split_at(rest.len() - 1);
        return (CONDITIONS.contains(&condition) && suffix != "b")
            .then_some((Kind::Write, width(suffix)?));
    }
    let (base, suffix) = mnemonic.split_at(mnemonic.len().checked_sub(1)?);
    let bytes = width(suffix)?;
    let kind = match base {
        "mov" => Kind::Move,
        "add" | "sub" | "adc" | "sbb" | "and" | "or" | "xor" => Kind::Write,
        "cmp" | "test" => Kind::Compare,
        "bt" if bytes > 1 => Kind::Compare,
        "neg" | "not" | "inc" | "dec" => Kind::Update,
        "shl" | "shr" | "sar" => Kind::Shift,
        "imul" if bytes > 1 => Kind::Multiply,
        _ => return None,
    };
    Some((kind, bytes))
}

fn register(name: &str) -> Option<(String, bool)> {
    const LEGACY: [[&str; 4]; 8] = [
        ["rax", "eax", "ax", "al"],
        ["rbx", "ebx", "bx", "bl"],
        ["rcx", "ecx", "cx", "cl"],
        ["rdx", "edx", "dx", "dl"],
        ["rsi", "esi", "si", "sil"],
        ["rdi", "edi", "di", "dil"],
        ["rbp", "ebp", "bp", "bpl"],
        ["rsp", "esp", "sp", "spl"],
    ];
    if let Some(row) = LEGACY.iter().find(|row| row.contains(&name)) {
        return Some((row[0].to_string(), row[0] == name));
    }
    for n in 8..16 {
        for suffix in ["", "d", "w", "b"] {
            if name == format!("r{n}{suffix}") {
                return Some((format!("r{n}"), suffix.is_empty()));
            }
        }
    }
    (0..16)
        .any(|n| name == format!("xmm{n}"))
        .then(|| (name.to_string(), false))
}

#[derive(Clone, PartialEq)]
enum Operand {
    Register(String, bool),
    Immediate(i64),
    Memory {
        base: Option<String>,
        index: bool,
        displacement: Option<i64>,
    },
    Label,
}

fn parse_operand(text: &str) -> Option<Operand> {
    if let Some(name) = text.strip_prefix('%') {
        let (canonical, wide) = register(name)?;
        return Some(Operand::Register(canonical, wide));
    }
    if let Some(value) = text.strip_prefix('$') {
        return value.parse::<i64>().ok().map(Operand::Immediate);
    }
    if text.starts_with(".L") {
        return text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.$".contains(&b))
            .then_some(Operand::Label);
    }
    let open = text.find('(')?;
    let inner = text[open + 1..].strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').collect();
    let wide = |part: &str| {
        part.strip_prefix('%')
            .and_then(register)
            .filter(|(name, wide)| *wide && !name.starts_with("xmm"))
            .map(|r| r.0)
    };
    let base = match parts[0] {
        "" => None,
        "%rip" => Some("rip".to_string()),
        part => Some(wide(part)?),
    };
    let index = match parts.get(1) {
        Some(part) => wide(part).filter(|r| r != "rsp").is_some(),
        None => false,
    };
    if parts.len() > 3
        || parts
            .get(2)
            .is_some_and(|s| !matches!(*s, "1" | "2" | "4" | "8"))
        || (base.is_none() && !index)
    {
        return None;
    }
    let disp = &text[..open];
    let displacement = if disp.is_empty() {
        Some(0)
    } else if let Ok(value) = disp.parse::<i64>() {
        Some(value)
    } else if base.as_deref() == Some("rip") && !index && (constant_symbol(disp) || table_offset(disp).is_some()) {
        None
    } else {
        return None;
    };
    if base.as_deref() == Some("rip") && (index || displacement.is_some()) {
        return None;
    }
    Some(Operand::Memory {
        base,
        index,
        displacement,
    })
}

fn operands(text: &str) -> Option<Vec<Operand>> {
    let mut pieces = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                pieces.push(&text[start..at]);
                start = at + 1;
            }
            _ => (),
        }
    }
    if !text.trim().is_empty() {
        pieces.push(&text[start..]);
    }
    pieces
        .iter()
        .map(|p| p.trim())
        .map(|p| {
            if p.is_empty() || p.contains([' ', '\t']) {
                None
            } else {
                parse_operand(p)
            }
        })
        .collect()
}

#[derive(Clone, PartialEq)]
enum Slot {
    Push(String),
    Alloc(usize),
}

#[derive(Clone, PartialEq)]
enum Pending {
    Push(String),
    Alloc(usize),
    Save(String, i64),
}

struct Function {
    name: String,
    labels: std::collections::HashSet<String>,
    branches: Vec<(String, String)>,
    machine: usize,
    described: usize,
    unwind: bool,
    started: bool,
    prologue_done: bool,
    ended: bool,
    frame: Vec<Slot>,
    pending: Option<Pending>,
    depth: usize,
    epilogue: Option<Vec<Slot>>,
    returning: bool,
    saved: std::collections::HashSet<String>,
}

impl Function {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            labels: std::collections::HashSet::new(),
            branches: Vec::new(),
            machine: 0,
            described: 0,
            unwind: false,
            started: false,
            prologue_done: false,
            ended: false,
            frame: Vec::new(),
            pending: None,
            depth: 0,
            epilogue: None,
            returning: false,
            saved: std::collections::HashSet::new(),
        }
    }

    fn finish(&self) -> std::result::Result<usize, AttemptError> {
        if let Some((target, line)) = self
            .branches
            .iter()
            .find(|(target, _)| !self.labels.contains(target))
        {
            return Err(format!(
                "branch target {target} is not a label of {}: {line}",
                self.name
            )
            .into());
        }
        if self.machine != self.described || (self.machine != 0 && !self.unwind) {
            return Err(format!(
                "stack audit disagrees with instructions in {}: machine={}, unwind={}, metadata={}",
                self.name, self.machine, self.described, self.unwind
            )
            .into());
        }
        if self.unwind && !self.ended {
            return Err(format!(
                "the unwind description of {} is not closed by .seh_endproc",
                self.name
            )
            .into());
        }
        if self.described > 4096 {
            return Err(AttemptError::StackLimit {
                export: self.name.clone(),
                bytes: Some(self.described),
            });
        }
        Ok(self.described)
    }

    fn in_prologue(&self) -> bool {
        self.unwind && !self.prologue_done
    }

    fn in_epilogue(&self) -> bool {
        self.epilogue.is_some() || self.returning
    }

    fn stack_slot(&self, displacement: i64, bytes: usize) -> bool {
        let arguments = match self.name.as_str() {
            "aud_process_until_completion_v1" | "aud_process_channels_until_completion_v1" |
                "aud_process_host_time_events_v1" => 8,
            "aud_process_sample_bank_events_v1" => 9,
            "aud_process_events_until_completion_v1" | "aud_process_channels_events_until_completion_v1" => 10,
            group_completion::UNTIL => 10,
            _ if events_export(&self.name) => 6,
            _ => 4,
        };
        let Ok(start) = usize::try_from(displacement) else {
            return false;
        };
        let end = start + bytes;
        end <= self.depth || (start >= self.depth + 8 && end <= self.depth + 8 + 8 * arguments)
    }

    fn unwind_directive(
        &mut self,
        words: &[&str],
        line: &str,
    ) -> std::result::Result<(), AttemptError> {
        let register = |text: &str| {
            text.trim_end_matches(',')
                .strip_prefix('%')
                .map(str::to_string)
        };
        let pending = self.pending.take();
        let allowed = match words {
            [".seh_proc", name] => {
                let first =
                    *name == self.name && !self.unwind && !self.started && self.labels.is_empty();
                self.unwind = true;
                first
            }
            [".seh_stackalloc", size] => {
                let size = size
                    .parse::<usize>()
                    .map_err(|_| "unrecognized LLVM stack size")?;
                self.described += size;
                let described = match pending {
                    Some(Pending::Alloc(n)) => n == size,
                    Some(Pending::Push(r)) => size == 8 && VOLATILE.contains(&r.as_str()),
                    _ => false,
                };
                self.frame.push(Slot::Alloc(size));
                self.in_prologue() && described
            }
            [".seh_pushreg", text] => {
                self.described += 8;
                let named = register(text);
                let described = matches!((&pending, &named), (Some(Pending::Push(r)), Some(n)) if r == n && NONVOLATILE.contains(&r.as_str()));
                if let Some(n) = named {
                    self.frame.push(Slot::Push(n.clone()));
                    self.saved.insert(n);
                }
                self.in_prologue() && described
            }
            [".seh_savexmm", text, offset] => {
                let named = register(text);
                let described = matches!((&pending, &named, offset.parse::<i64>()), (Some(Pending::Save(r, at)), Some(n), Ok(o)) if r == n && *at == o && text.ends_with(','));
                if let Some(n) = named {
                    self.saved.insert(n);
                }
                self.in_prologue() && described
            }
            [".seh_endprologue"] => {
                let first = !self.prologue_done;
                self.prologue_done = true;
                self.unwind && first && pending.is_none()
            }
            [".seh_startepilogue"] => {
                let open =
                    self.unwind && self.prologue_done && !self.in_epilogue() && pending.is_none();
                self.epilogue = Some(self.frame.clone());
                open
            }
            [".seh_endepilogue"] => {
                let undone = self.epilogue.take().is_some_and(|rest| rest.is_empty());
                self.returning = true;
                undone
            }
            [".seh_endproc"] => {
                self.ended = true;
                self.unwind && self.prologue_done && !self.in_epilogue() && pending.is_none()
            }
            _ => false,
        };
        if !allowed {
            return Err(format!("unwind directive not allowed in {}: {line}", self.name).into());
        }
        Ok(())
    }

    fn instruction(
        &mut self,
        mnemonic: &str,
        kind: Kind,
        bytes: usize,
        list: &[Operand],
        line: &str,
    ) -> std::result::Result<(), AttemptError> {
        let name = self.name.clone();
        let fail = |what: &str| -> AttemptError { format!("{what} in {name}: {line}").into() };
        let last = list.len().saturating_sub(1);
        let stack_register = |o: &Operand| matches!(o, Operand::Register(r, _) if r == "rsp");
        if mnemonic == "rolq"
            && !matches!(list, [Operand::Immediate(32), Operand::Register(_, true) | Operand::Memory { .. }])
        {
            return Err(fail("a rotate outside the audited 64-bit word-pair swap form"));
        }
        if self.returning {
            if kind != Kind::Return {
                return Err(fail("an instruction between the epilogue and its return"));
            }
            self.returning = false;
            self.depth = self
                .frame
                .iter()
                .map(|s| if let Slot::Alloc(n) = s { *n } else { 8 })
                .sum();
            return Ok(());
        }
        if let Some(slots) = self.epilogue.as_mut() {
            let undone = match (mnemonic, list, slots.last()) {
                (
                    "addq",
                    [Operand::Immediate(n), Operand::Register(r, true)],
                    Some(Slot::Alloc(a)),
                ) if r == "rsp" && usize::try_from(*n).ok() == Some(*a) => *a,
                ("popq", [Operand::Register(r, true)], Some(Slot::Push(p))) if r == p => 8,
                ("popq", [Operand::Register(r, true)], Some(Slot::Alloc(8)))
                    if VOLATILE.contains(&r.as_str()) && r != "rax" =>
                {
                    8
                }
                _ => {
                    return Err(fail(
                        "an instruction that does not undo the prologue inside the epilogue",
                    ))
                }
            };
            slots.pop();
            self.depth -= undone;
            return Ok(());
        }
        if self.in_prologue() {
            if self.pending.is_some() {
                return Err(fail("a prologue stack write without its unwind directive"));
            }
            match (mnemonic, list) {
                ("pushq", [Operand::Register(r, true)]) if r != "rsp" && !r.starts_with("xmm") => {
                    self.pending = Some(Pending::Push(r.clone()));
                    self.machine += 8;
                    self.depth += 8;
                    return Ok(());
                }
                ("subq", [Operand::Immediate(n), Operand::Register(r, true)]) if r == "rsp" => {
                    let n = usize::try_from(*n)
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("dynamic or unrecognized stack allocation")?;
                    self.pending = Some(Pending::Alloc(n));
                    self.machine += n;
                    self.depth += n;
                    return Ok(());
                }
                (
                    "movaps" | "movdqa",
                    [Operand::Register(x, false), Operand::Memory {
                        base: Some(b),
                        index: false,
                        displacement: Some(d),
                    }],
                ) if b == "rsp" && self.stack_slot(*d, 16) => {
                    self.pending = Some(Pending::Save(x.clone(), *d));
                    return Ok(());
                }
                _ => (),
            }
        }
        if matches!(kind, Kind::Push | Kind::Pop)
            || (kind.writes() && list.get(last).is_some_and(stack_register))
        {
            return Err(fail("unrecognized stack-pointer write"));
        }
        if kind == Kind::Return && self.unwind {
            return Err(fail("a return outside an epilogue"));
        }
        if list.iter().any(stack_register) {
            return Err(fail("the stack pointer as a source register"));
        }
        if mnemonic.starts_with("bt")
            && !matches!(list, [Operand::Immediate(_) | Operand::Register(..), Operand::Register(..)])
        {
            return Err(fail("an operand outside the realtime subset"));
        }
        for (i, o) in list.iter().enumerate() {
            let allowed = match o {
                Operand::Label => kind == Kind::Branch,
                Operand::Immediate(_) => i == 0 && list.len() >= 2 && kind != Kind::Address,
                Operand::Register(r, _) => {
                    !(kind == Kind::Shift && i == 0 && list.len() == 2 && r != "rcx")
                }
                Operand::Memory { .. } => {
                    !matches!(kind, Kind::Branch | Kind::Push | Kind::Pop)
                        && (kind != Kind::Address || i == 0)
                }
            };
            if !allowed || (kind == Kind::Branch) != matches!(o, Operand::Label) {
                return Err(fail("an operand outside the realtime subset"));
            }
        }
        let memory: Vec<&Operand> = list
            .iter()
            .filter(|o| matches!(o, Operand::Memory { .. }))
            .collect();
        if memory.len() > 1
            || (kind == Kind::Mxcsr && memory.len() != 1)
            || (kind == Kind::Address && memory.len() != 1)
        {
            return Err(fail("an operand outside the realtime subset"));
        }
        if let Some(Operand::Memory {
            base: Some(b),
            index,
            displacement,
        }) = memory.first()
        {
            if b == "rsp" {
                if kind == Kind::Address {
                    return Err(fail("a stack address taken"));
                }
                if *index || !displacement.is_some_and(|d| self.stack_slot(d, bytes)) {
                    return Err(fail(
                        "a stack access outside the frame and the incoming arguments",
                    ));
                }
            }
        }
        if kind == Kind::Mxcsr {
            let on_stack =
                matches!(memory.first(), Some(Operand::Memory { base: Some(b), .. }) if b == "rsp");
            if !PROCESSING.contains(&name.as_str()) || !on_stack {
                return Err(fail(
                    "an MXCSR access outside the processing exports' stack frames",
                ));
            }
        }
        if reads_mxcsr(mnemonic) && !PROCESSING.contains(&name.as_str()) {
            return Err(fail(
                "an MXCSR-dependent instruction outside the processing exports",
            ));
        }
        if kind.writes() {
            if let Some(Operand::Register(r, _)) = list.get(last) {
                if NONVOLATILE.contains(&r.as_str()) && !self.saved.contains(r) {
                    return Err(fail(
                        "a write to a nonvolatile register the unwind data does not save",
                    ));
                }
            }
        }
        Ok(())
    }
}

fn table_offset(text: &str) -> Option<(&str, usize)> {
    let (symbol, offset) = text.split_once('+')?;
    let offset = offset.parse::<usize>().ok().filter(|k| *k > 0 && k % 4 == 0 && offset.bytes().all(|b| b.is_ascii_digit()))?;
    (symbol.starts_with("aud_table_") && constant_symbol(symbol)).then_some((symbol, offset))
}

fn constant_symbol(name: &str) -> bool {
    if let Some(id) = name.strip_prefix("aud_table_") {
        return !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
            && id.parse::<usize>().is_ok_and(|v| v < crate::table_resource::MAX_TABLES);
    }
    ["__real@", "__xmm@"].iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|hex| {
            !hex.is_empty()
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    })
}

fn known_symbol(name: &str, exports: &[&str]) -> bool {
    exports.contains(&name) || name == "_fltused" || name == "@feat.00" || constant_symbol(name)
}

fn section_switch(words: &[&str]) -> Option<std::result::Result<Section, String>> {
    let section = match words {
        [".text"] => Section::Text,
        [".bss"] => Section::Bss,
        [".section", ".drectve,\"yni\""] => Section::Directives,
        [".section", spec] if spec.starts_with(".rdata$MQ") => {
            let id = spec.strip_prefix(".rdata$MQ").and_then(|v| v.strip_suffix(",\"dr\""))
                .filter(|v| v.len() == 4 && v.bytes().all(|c| c.is_ascii_digit()))
                .and_then(|v| v.parse::<usize>().ok());
            match id {
                Some(id) if id < crate::table_resource::MAX_TABLES => Section::Constant(format!("aud_table_{id}")),
                _ => return Some(Err(format!("table section not allowed: {}",words.join(" ")))),
            }
        }
        [".section", spec] => match spec.strip_prefix(".rdata,\"dr\",discard,") {
            Some(symbol) if constant_symbol(symbol) => Section::Constant(symbol.to_string()),
            _ => return Some(Err(format!("section not allowed: {}", words.join(" ")))),
        },
        [first, ..]
            if matches!(
                *first,
                ".text"
                    | ".bss"
                    | ".data"
                    | ".section"
                    | ".pushsection"
                    | ".popsection"
                    | ".previous"
                    | ".subsection"
                    | ".rdata"
                    | ".comm"
                    | ".lcomm"
            ) =>
        {
            return Some(Err(format!("section not allowed: {}", words.join(" "))))
        }
        _ => return None,
    };
    Some(Ok(section))
}

fn data_directive(
    section: &Section,
    words: &[&str],
    line: &str,
    exports: &[&str],
    initial: bool,
) -> bool {
    let number = |w: &str| {
        w.parse::<i64>().is_ok()
            || w.strip_prefix("0x")
                .is_some_and(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    match (section, words) {
        (_, [".globl", name]) => known_symbol(name, exports),
        (Section::Text, [".def", name]) => name
            .strip_suffix(';')
            .is_some_and(|n| known_symbol(n, exports)),
        (Section::Text, [".scl", class]) => matches!(*class, "2;" | "3;"),
        (Section::Text, [".type", kind]) => matches!(*kind, "32;" | "0;"),
        (Section::Text, [".endef"]) => true,
        (Section::Text, [".p2align", power]) => {
            matches!(*power, "0" | "1" | "2" | "3" | "4" | "5" | "6")
        }
        (Section::Text, ["@feat.00", "=", "0"]) => initial,
        (Section::Constant(_), [".p2align", power, "0x0"]) => matches!(*power, "2," | "3," | "4,"),
        (Section::Constant(_), [".long", value]) => number(value),
        (Section::Constant(symbol), [".zero", value]) if symbol.starts_with("aud_table_") =>
            value.parse::<usize>().is_ok_and(|n| n > 0 && n <= crate::table_resource::MAX_BYTES && n % 4 == 0),
        (Section::Bss, [".p2align", "2,", "0x0"]) | (Section::Bss, [".long", "0"]) => true,
        (Section::Directives, [".addrsig"]) => true,
        (Section::Directives, [".addrsig_sym", symbol]) => symbol.starts_with("aud_table_") && constant_symbol(symbol),
        (Section::Directives, [".ascii", ..]) => {
            let text = line.strip_prefix(".ascii").unwrap_or("").trim();
            exports.iter().any(|e| text == format!("\" /EXPORT:{e}\""))
        }
        _ => false,
    }
}

fn statement(line: &str) -> std::result::Result<&str, String> {
    let (mut quoted, mut escaped, mut end) = (false, false, line.len());
    for (at, c) in line.char_indices() {
        match (quoted, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (_, false, '"') => quoted = !quoted,
            (false, _, '#') => {
                end = at;
                break;
            }
            _ => (),
        }
    }
    if quoted {
        return Err(format!("unterminated quoted text: {line}"));
    }
    let code = line[..end].trim();
    let mut outside = true;
    for c in code.chars() {
        if c == '"' {
            outside = !outside;
        } else if outside && !(c.is_ascii_alphanumeric() || " \t_.$%@,()-:;=*+".contains(c)) {
            return Err(format!(
                "character {c:?} outside the audited assembly syntax: {line}"
            ));
        }
    }
    Ok(code)
}

fn machine_calls(assembly: &str) -> usize {
    assembly
        .lines()
        .filter_map(|l| statement(l).ok())
        .filter_map(|s| s.split_ascii_whitespace().find(|w| !PREFIXES.contains(w)))
        .filter(|w| w.starts_with("call") || w.starts_with("lcall"))
        .count()
}

fn checked_characters(assembly: &str) -> std::result::Result<(), String> {
    let bytes = assembly.as_bytes();
    for (at, b) in bytes.iter().enumerate() {
        let allowed = match b {
            b'\t' | b'\n' | 0x20..=0x7e => true,
            b'\r' => bytes.get(at + 1) == Some(&b'\n'),
            _ => false,
        };
        if !allowed {
            let line = 1 + bytes[..at].iter().filter(|c| **c == b'\n').count();
            return Err(format!(
                "control or non-ASCII byte {b:#04x} on line {line} of the assembly"
            ));
        }
    }
    Ok(())
}

fn mnemonic_spelling(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_lowercase())
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn quoted_name(text: &str) -> bool {
    text.len() >= 2
        && text.starts_with('"')
        && text.ends_with('"')
        && !text[1..text.len() - 1].contains(['"', '\\'])
}

fn audit(
    assembly: &str,
    exports: &[&str],
) -> std::result::Result<Vec<(String, usize)>, AttemptError> {
    audit_resources(assembly,exports,&[])
}

pub fn audit_table_assembly(assembly: &str, exports: &[&str], tables: &[crate::ir::TableResource]) -> std::result::Result<Vec<(String,usize)>,String> {
    audit_resources(assembly,exports,tables).map_err(|e|e.to_string())
}

fn audit_resources(
    assembly: &str,
    exports: &[&str],
    tables: &[crate::ir::TableResource],
) -> std::result::Result<Vec<(String, usize)>, AttemptError> {
    crate::table_resource::verify(tables)?;
    for raw in assembly.lines() {
        let line = statement(raw)?;
        if line.starts_with(".file") { continue; }
        let words: Vec<_> = line.split_ascii_whitespace().collect();
        for name in line.split(|c:char| !c.is_ascii_alphanumeric() && c!='_') {
            if let Some(id) = name.strip_prefix("aud_table_") {
                let valid = !id.is_empty() && id.bytes().all(|b|b.is_ascii_digit())
                    && id.parse::<usize>().is_ok_and(|v| v < tables.len());
                if !valid { return Err(format!("unadmitted table assembly symbol {name}").into()); }
                if !line.starts_with('.') && !line.ends_with(':') {
                    let (mnemonic,rest) = line.split_once(char::is_whitespace).ok_or("invalid table address instruction")?;
                    let first = rest.split(',').next().unwrap_or("").trim();
                    let word = matches!(family(mnemonic),Some((Kind::Move,4)));
                    let base = first == format!("{name}(%rip)") && (mnemonic == "leaq" || word);
                    let element = first.strip_suffix("(%rip)").and_then(table_offset)
                        .filter(|(symbol, _)| *symbol == name)
                        .map(|(_, offset)| offset / 4);
                    let length = id.parse::<usize>().ok().and_then(|v| tables.get(v)).map_or(0, |r| r.elements.len());
                    let constant_read = word && element.is_some_and(|k| k < length);
                    if !base && !constant_read { return Err("table symbol may only form a RIP-relative address or supply a four-byte read inside the table".into()); }
                }
            }
        }
        if words.first() == Some(&".section") && words.get(1).is_some_and(|v|v.starts_with(".rdata$MQ")) {
            let id = words[1].strip_prefix(".rdata$MQ").and_then(|v|v.strip_suffix(",\"dr\""))
                .and_then(|v|v.parse::<usize>().ok());
            if !id.is_some_and(|v|v<tables.len()) { return Err("unadmitted table assembly section".into()); }
        }
    }
    let mut functions: Vec<(String, usize)> = Vec::new();
    let mut open: Option<Function> = None;
    let mut section = Section::Text;
    let mut initial = true;
    checked_characters(assembly)?;
    let lines = assembly
        .lines()
        .map(statement)
        .collect::<std::result::Result<Vec<&str>, String>>()?;
    let mut inside_inline_assembly = false;
    let inline: Vec<bool> = assembly
        .lines()
        .map(|raw| match raw.trim() {
            "#APP" => {
                inside_inline_assembly = true;
                false
            }
            "#NO_APP" => {
                inside_inline_assembly = false;
                false
            }
            _ => inside_inline_assembly,
        })
        .collect();
    for (index, line) in lines.iter().copied().enumerate() {
        if line.is_empty() {
            continue;
        }
        let owner = open
            .as_ref()
            .map_or("module".to_string(), |f| f.name.clone());
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        if line.contains('"') && !matches!(words[0], ".file" | ".ascii" | ".section") {
            return Err(format!(
                "quoted text outside the .file, .ascii and .section forms in {owner}: {line}"
            )
            .into());
        }
        if words[0] == ".file" {
            let name = line.strip_prefix(".file").unwrap_or("");
            if !initial || !quoted_name(name.trim()) {
                return Err(format!("unexpected .file directive: {line}").into());
            }
            continue;
        }
        if line.contains(';')
            && !(matches!(words.as_slice(), [".def" | ".scl" | ".type", last] if last.ends_with(';'))
                && line.matches(';').count() == 1)
        {
            return Err(format!("several statements on one line in {owner}: {line}").into());
        }
        if let Some(next) = section_switch(&words) {
            section = next?;
            initial = false;
            continue;
        }
        if words[0].contains(':') {
            let [label] = words.as_slice() else {
                return Err(format!("label and statement on one line in {owner}: {line}").into());
            };
            let name = label.strip_suffix(':').unwrap_or(label);
            match &section {
                Section::Text if name.starts_with("aud_") => {
                    if let Some(f) = open.take() {
                        functions.push((f.name.clone(), f.finish()?));
                    }
                    open = Some(Function::new(name));
                    initial = false;
                }
                Section::Text if name.starts_with(".L") => match open.as_mut() {
                    Some(f) if f.in_prologue() || f.in_epilogue() => {
                        return Err(format!(
                            "label inside the prologue or an epilogue of {owner}: {line}"
                        )
                        .into());
                    }
                    Some(f) if !f.ended => {
                        f.labels.insert(name.to_string());
                    }
                    _ => return Err(format!("local label outside the ABI exports: {line}").into()),
                },
                Section::Text => {
                    return Err(
                        format!("unexpected code label outside the ABI exports: {line}").into(),
                    )
                }
                Section::Constant(symbol) if symbol == name => (),
                Section::Bss if name == "_fltused" => (),
                _ => return Err(format!("unexpected label in a data section: {line}").into()),
            }
            continue;
        }
        if words[0].starts_with(".seh_") {
            match open.as_mut() {
                Some(f) if section == Section::Text && !f.ended => {
                    f.unwind_directive(&words, line)?
                }
                _ => return Err(format!("unwind directive outside an ABI export: {line}").into()),
            }
            continue;
        }
        if words[0].starts_with('.') || words.get(1) == Some(&"=") {
            if !data_directive(&section, &words, line, exports, initial) {
                return Err(format!("directive not allowed in {owner}: {line}").into());
            }
            continue;
        }
        let f = match open.as_mut() {
            Some(f) if section == Section::Text && !f.ended => f,
            _ => return Err(format!("instruction outside an ABI export: {line}").into()),
        };
        f.started = true;
        if words[0].bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(format!(
                "upper-case mnemonic outside the realtime subset in {owner}: {line}"
            )
            .into());
        }
        if !mnemonic_spelling(words[0]) {
            return Err(format!(
                "malformed mnemonic outside the realtime subset in {owner}: {line}"
            )
            .into());
        }
        let core: Vec<&str> = words
            .iter()
            .copied()
            .skip_while(|w| PREFIXES.contains(&w.to_ascii_lowercase().as_str()))
            .collect();
        let mnemonic = core.first().copied().unwrap_or("");
        if mnemonic.starts_with("call") && line.contains("__chkstk") {
            if f.prologue_done {
                return Err(format!("dynamic stack allocation in {owner}: {line}").into());
            }
            let prologue_ends = lines[index + 1..]
                .iter()
                .take_while(|l| !(l.starts_with("aud_") && l.ends_with(':')))
                .any(|l| l.split_whitespace().next() == Some(".seh_endprologue"));
            if !prologue_ends {
                return Err(format!(
                    "stack probe in {owner} outside a recognizable prologue: {line}"
                )
                .into());
            }
            return Err(AttemptError::StackLimit {
                export: owner,
                bytes: None,
            });
        }
        if mnemonic.starts_with("call") {
            return Err(format!(
                "machine runtime call outside realtime allowlist in {owner}: {line}"
            )
            .into());
        }
        if mnemonic.starts_with('j') {
            match core.as_slice() {
                [_, target] if target.starts_with(".L") => {
                    f.branches.push((target.to_string(), line.to_string()))
                }
                _ => {
                    return Err(format!(
                        "machine control transfer outside the function in {owner}: {line}"
                    )
                    .into())
                }
            }
        }
        if core.len() != words.len() || mnemonic.is_empty() {
            return Err(format!(
                "instruction prefix outside the realtime subset in {owner}: {line}"
            )
            .into());
        }
        let admitted = if mnemonic == "cvttss2si" {
            inline[index].then_some((Kind::Write, 4))
        } else {
            family(mnemonic)
        };
        let Some((kind, bytes)) = admitted else {
            return Err(
                format!("instruction outside the realtime subset in {owner}: {line}").into(),
            );
        };
        let Some(list) = operands(&line[mnemonic.len()..]) else {
            return Err(
                format!("an operand outside the realtime subset in {owner}: {line}").into(),
            );
        };
        if !kind.arity(list.len()) {
            return Err(
                format!("an operand count outside the realtime subset in {owner}: {line}").into(),
            );
        }
        f.instruction(mnemonic, kind, bytes, &list, line)?;
    }
    if let Some(f) = open.take() {
        functions.push((f.name.clone(), f.finish()?));
    }
    let mut names: Vec<&str> = functions.iter().map(|f| f.0.as_str()).collect();
    names.sort_unstable();
    let mut expected = exports.to_vec();
    expected.sort_unstable();
    if names != expected {
        return Err(format!(
            "expected assembly for exactly the ABI functions {expected:?}; found {names:?}"
        )
        .into());
    }
    Ok(functions)
}

pub fn check_version(tool: &str, prefix: &str) -> std::result::Result<(), String> {
    let output = run(Command::new(tool).arg("--version"))?;
    if !output.contains(&format!("{prefix} {LLVM_VERSION} "))
        && !output
            .lines()
            .any(|l| l == format!("{prefix} {LLVM_VERSION}"))
    {
        return Err(format!(
            "pinned {tool} {LLVM_VERSION} required; got {output}"
        ));
    }
    Ok(())
}

pub fn run(command: &mut Command) -> std::result::Result<String, String> {
    for variable in CLEARED_ENVIRONMENT {
        command.env_remove(variable);
    }
    let output = command
        .output()
        .map_err(|e| format!("cannot execute {command:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "command {command:?} failed ({}):\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}


pub const COMPLETION_ORDINARY_EXPORTS: [&str; 8] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process", "aud_completion_info_v1", "aud_completion_read_v1"];
pub const COMPLETION_EVENT_EXPORTS: [&str; 10] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process", "aud_query_events", "aud_process_events", "aud_completion_info_v1", "aud_completion_read_v1"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionBackend {
    pub hoisted: bool,
    pub events: bool,
}

#[derive(Debug)]
pub struct CompletionAdmission {
    pub(crate) backend: CompletionBackend,
    pub(crate) scheduled: bool,
    pub(crate) ir: String,
    pub(crate) binding: String,
    pub(crate) image: Vec<u8>,
}

#[derive(Debug)]
pub struct CompletionBuild {
    pub artifacts: Artifacts,
    pub admission: CompletionAdmission,
}

pub fn admit_completion(p: &Program) -> std::result::Result<(), String> {
    if p.host_time.bits() != 0 {
        return Err("completion cannot use the exclusive host-time process family".into());
    }
    admit_mono(p)?;
    p.verify().map_err(|e| e.to_string())?;
    verify_completion_domain(p)?;
    module_identity(p)?;
    Ok(())
}

fn verify_completion_domain(p: &Program) -> std::result::Result<(), String> {
    if p.completion.is_none() { return Err("explicit completion builder requires Some completion".into()); }
    if p.has_input() || !p.delays.is_empty() || !p.delay_writes.is_empty() || !p.tables.is_empty() || !p.voices.is_empty() || p.nodes.iter().any(|n| matches!(n.op, Op::Input(_) | Op::Tap(_, _) | Op::TableRead { .. })) {
        return Err("completion input/delay/table/voice artifacts are not qualified".into());
    }
    Ok(())
}

pub(crate) fn completion_binding(p: &Program) -> String {
    let states: Vec<_> = p.states.iter().map(|s| (&s.name, &s.owner, s.initial.ty(), s.initial.bits())).collect();
    let params: Vec<_> = p.params.iter().map(|s| (&s.name, &s.owner, s.initial.bits())).collect();
    format!("{}\n{states:?}\n{params:?}\n{:?}", p.name, p.param_info)
}

impl CompletionBackend {
    pub fn lower(&self, p: &Program) -> std::result::Result<String, String> {
        self.lower_binding(p, false)
    }
    pub(crate) fn lower_binding(&self, p: &Program, schedule: bool) -> std::result::Result<String, String> {
        Lowering { hoist: self.hoisted, events: self.events, skip: true, schedule }.lower_mode(p, true)
    }
    pub fn build(&self, p: &Program, dir: &Path, name: &str, opt: u8) -> std::result::Result<CompletionBuild, String> {
        admit_completion(p)?;
        check_artifact_name(name)?;
        if dir.exists() { return Err("completion build requires a fresh output namespace".into()); }
        let lowering = Lowering { hoist: self.hoisted, events: self.events, skip: true, schedule: false };
        let (artifacts, scheduled) = state_schedule::build(lowering, p, dir, name, opt, NativeFamily::Completion)?;
        let admission = CompletionAdmission { backend: *self, scheduled, ir: fs::read_to_string(&artifacts.ir).map_err(|e| e.to_string())?, binding: completion_binding(p), image: fs::read(artifacts.library.as_ref().unwrap()).map_err(|e| e.to_string())? };
        Ok(CompletionBuild { artifacts, admission })
    }
}

fn completion_extent(s: &mut String, name: &str, base: &str, bytes: usize) {
    writeln!(s, "  %{name}end = add i64 %{base}, {bytes}\n  %{name}wrap = icmp ult i64 %{name}end, %{base}\n  %{name}nowrap = xor i1 %{name}wrap, true\n  %{name}userend = icmp ule i64 %{name}end, {USER_ADDRESS_LIMIT}\n  %{name}extent = and i1 %{name}nowrap, %{name}userend").unwrap();
}

fn completion_guard(s: &mut String, p: &Program, fp: bool, identity: u32, exact: Option<u32>) {
    let mut text = String::new();
    if fp { state_guard_with(&mut text, true, identity, exact); } else { state_guard(&mut text, identity, exact); }
    if p.completion.is_some() || !p.scratch.is_empty() {
        let mut extent = String::new();
        completion_extent(&mut extent, "guard", "saddr", p.state_bytes());
        extent.push_str("  %guardvalid = and i1 %sok, %guardextent\n");
        text = text.replace("  br i1 %sok,", &format!("{extent}  br i1 %guardvalid,"));
        if fp && p.completion.is_some() { text = text.replacen("entry:\n", "entry:\n  %completion_private = alloca [4 x i32], align 4\n", 1); }
    }
    s.push_str(&text);
}

fn completion_capture(s: &mut String, p: &Program, hoist: bool) {
    if let Some(c) = &p.completion {
        writeln!(s, "  %completion_bool = zext i1 {} to i32\n  %completion_bit = shl i32 %completion_bool, 1\n  %completion_flags = or i32 %completion_bit, 1\n  %completion_on = bitcast float {} to i32\n  %completion_off = bitcast float {} to i32", operand(p, c.complete, hoist), operand(p, c.on_token, hoist), operand(p, c.off_token, hoist)).unwrap();
        for (k, word) in ["%completion_flags", "%completion_on", "%completion_off", "0"].iter().enumerate() {
            writeln!(s, "  %completion_word{k} = getelementptr [4 x i32], ptr %completion_private, i64 0, i64 {k}\n  store volatile i32 {word}, ptr %completion_word{k}, align 4").unwrap();
        }
    }
}

fn completion_publish(s: &mut String, p: &Program) {
    if p.completion.is_some() {
        for k in 0..4 {
            writeln!(s, "  %completion_from{k} = getelementptr [4 x i32], ptr %completion_private, i64 0, i64 {k}\n  %completion_final{k} = load volatile i32, ptr %completion_from{k}, align 4").unwrap();
            slot_ptr(s, &format!("completion_to{k}"), p.state_bytes() / 4 - 4 + k);
            writeln!(s, "  store i32 %completion_final{k}, ptr %completion_to{k}, align 4").unwrap();
        }
    }
}

fn completion_queries(s: &mut String, p: &Program, identity: u32) {
    let c = p.completion.as_ref().unwrap();
    s.push_str("\ndefine dllexport i32 @aud_completion_info_v1(ptr %out, i32 %size) {\nentry:\n  %sized = icmp eq i32 %size, 24\n  br i1 %sized, label %placement, label %badsize\nbadsize:\n  ret i32 1\nplacement:\n");
    pointer_check(s, "q", "out");
    completion_extent(s, "q", "qaddr", 24);
    s.push_str("  %placed = and i1 %qok, %qextent\n  br i1 %placed, label %write, label %badpointer\nbadpointer:\n  ret i32 3\nwrite:\n");
    for (k, word) in [1, 16, 1, c.on_parameter as u32, c.off_parameter as u32, 0].iter().enumerate() {
        writeln!(s, "  %info{k} = getelementptr i32, ptr %out, i64 {k}\n  store i32 {word}, ptr %info{k}, align 4").unwrap();
    }
    s.push_str("  ret i32 0\n}\n\ndefine dllexport i32 @aud_completion_read_v1(ptr %state, ptr %out, i32 %size) {\nentry:\n  %sized = icmp eq i32 %size, 16\n  br i1 %sized, label %placement, label %badsize\nbadsize:\n  ret i32 1\nplacement:\n");
    pointer_check(s, "s", "state");
    completion_extent(s, "s", "saddr", p.state_bytes());
    s.push_str("  %svalid = and i1 %sok, %sextent\n  br i1 %svalid, label %header, label %badpointer\nbadpointer:\n  ret i32 3\nheader:\n");
    writeln!(s, "  %magic = load i32, ptr %state, align 4\n  %layoutp = getelementptr i32, ptr %state, i64 3\n  %layout = load i32, ptr %layoutp, align 4\n  %magicok = icmp eq i32 %magic, {MAGIC}\n  %layoutok = icmp eq i32 %layout, {identity}\n  %prepared = and i1 %magicok, %layoutok\n  br i1 %prepared, label %output, label %badsize\noutput:").unwrap();
    pointer_check(s, "q", "out");
    completion_extent(s, "q", "qaddr", 16);
    s.push_str("  %before = icmp ule i64 %qend, %saddr\n  %after = icmp ule i64 %send, %qaddr\n  %separate = or i1 %before, %after\n  %outputvalid = and i1 %qok, %qextent\n  %valid = and i1 %outputvalid, %separate\n  br i1 %valid, label %copy, label %badpointer\ncopy:\n");
    for k in 0..4 {
        slot_ptr(s, &format!("read{k}"), p.state_bytes() / 4 - 4 + k);
        writeln!(s, "  %word{k} = load i32, ptr %read{k}, align 4\n  %out{k} = getelementptr i32, ptr %out, i64 {k}\n  store i32 %word{k}, ptr %out{k}, align 4").unwrap();
    }
    s.push_str("  ret i32 0\n}\n");
}

pub fn image_export_names(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    let word = |at: usize| bytes.get(at..at.saturating_add(4)).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(|| "truncated PE image".to_string());
    let half = |at: usize| bytes.get(at..at.saturating_add(2)).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(|| "truncated PE image".to_string());
    let pe = word(0x3c)?;
    if bytes.get(..2) != Some(&b"MZ"[..]) || bytes.get(pe..pe.saturating_add(4)) != Some(&b"PE\0\0"[..]) { return Err("not a PE image".into()); }
    let optional = pe.checked_add(24).ok_or("PE offset overflow")?;
    if half(optional)? != 0x20b { return Err("not PE32+".into()); }
    let sections = half(pe + 6)?;
    let section_base = optional + half(pe + 20)?;
    let mut regions = Vec::new();
    for k in 0..sections {
        let at = section_base + 40 * k;
        regions.push((word(at + 12)?, word(at + 16)?, word(at + 20)?));
    }
    let rva = |value: usize, length: usize| -> std::result::Result<usize, String> {
        for &(base, size, offset) in &regions {
            if let Some(relative) = value.checked_sub(base) {
                if relative.checked_add(length).is_some_and(|end| end <= size) {
                    let at = offset.checked_add(relative).ok_or("PE offset overflow")?;
                    if at.checked_add(length).is_some_and(|end| end <= bytes.len()) { return Ok(at); }
                }
            }
        }
        Err("invalid export RVA".into())
    };
    let export_rva = word(optional + 112)?;
    if export_rva == 0 { return Ok(Vec::new()); }
    let export = rva(export_rva, 40)?;
    let count = word(export + 24)?;
    if count > bytes.len() / 4 { return Err("invalid export count".into()); }
    let name_rvas = word(export + 32)?;
    let mut result = Vec::new();
    for k in 0..count {
        let at = rva(word(rva(name_rvas.checked_add(4 * k).ok_or("PE overflow")?, 4)?)?, 1)?;
        let tail = &bytes[at..];
        let end = tail.iter().position(|b| *b == 0).ok_or("unterminated export name")?;
        result.push(std::str::from_utf8(&tail[..end]).map_err(|_| "invalid export name")?.to_string());
    }
    Ok(result)
}
