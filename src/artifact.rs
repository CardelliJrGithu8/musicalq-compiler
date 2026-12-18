use crate::{llvm, module, native, plan::Plan, Result, LANGUAGE_REVISION};
use std::{fs, path::{Path, PathBuf}, process::Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend { Llvm, Native, NativeAllocated, LlvmLanes(crate::lanes::Options) }

impl Backend {
    pub fn parse(value: &str) -> Result<Self> {
        match value { "llvm" => Ok(Self::Llvm), "native" => Ok(Self::Native), "native-allocated" => Ok(Self::NativeAllocated),
            "llvm-lanes" => Ok(Self::LlvmLanes(crate::lanes::Options::ALL)),
            _ => Err(format!("unsupported backend '{value}'; choose llvm, native, native-allocated or llvm-lanes")) }
    }
    pub fn name(self) -> &'static str { match self { Self::Llvm => "llvm", Self::Native => "native", Self::NativeAllocated => "native-allocated", Self::LlvmLanes(_) => "llvm-lanes" } }
}

pub struct Artifact {
    pub dll: PathBuf,
    pub object: PathBuf,
    pub plan: Plan,
    pub backend: Backend,
}

pub fn tool(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_LLVM_BIN").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Program Files/LLVM/bin")).join(format!("{name}.exe"))
}

fn run(name: &str, args: &[String], log: &mut String) -> Result<String> {
    let executable = tool(name);
    let output = Command::new(&executable).args(args).output().map_err(|e| format!("{}: {e}", executable.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    log.push_str(&format!("{} {:?}\nstatus={}\n{stdout}{stderr}\n", executable.display(), args, output.status));
    if !output.status.success() { return Err(format!("{name} failed: {stdout}{stderr}")); }
    Ok(stdout.into_owned())
}

pub fn build(plan: &Plan, backend: Backend, dir: &Path, opt: u8) -> Result<Artifact> {
    match backend {
        // Claude's llvm-lanes (CL01-CL06, ported in CL08): its recorded option ladder is part of the backend.
        Backend::LlvmLanes(options) => crate::llvm_lanes::build_with_fallback(plan, options, dir, opt),
        _ => build_with_literals(plan, backend, dir, opt, llvm::Literals::Legacy),
    }
}

/// One build of exactly `backend` with legacy literals; `build` adds llvm-lanes' recorded option fallback.
pub fn build_exact(plan: &Plan, backend: Backend, dir: &Path, opt: u8) -> Result<Artifact> {
    build_with_literals(plan, backend, dir, opt, llvm::Literals::Legacy)
}

/// Interned literals are an explicit internal LLVM block option; no fallback.
pub fn build_with_literals(plan: &Plan, backend: Backend, dir: &Path, opt: u8, literals: llvm::Literals) -> Result<Artifact> {
    build_with_llvm_options(plan, backend, dir, opt, llvm::Options { literals, ..llvm::Options::default() })
}

pub fn build_with_llvm_options(plan: &Plan, backend: Backend, dir: &Path, opt: u8, options: llvm::Options) -> Result<Artifact> {
    build_with_interval_divisions(plan, backend, dir, opt, options, llvm::IntervalDivisions::Legacy)
}

/// Default-off, per-invocation internal LLVM block division reuse; no fallback.
pub fn build_with_interval_divisions(plan: &Plan, backend: Backend, dir: &Path, opt: u8, options: llvm::Options, policy: llvm::IntervalDivisions) -> Result<Artifact> {
    build_inner(plan, backend, dir, opt, options, policy, InternalBuild::Ordinary)
}

/// CL16 (Claude): the internal LLVM factory for a Plan with tables, beside the entry points above, which keep
/// refusing one (C028; `artifact::build_table_native` is the Native counterpart). It builds what `build` builds
/// for `Backend::Llvm`, from `llvm::emit_tables`, and then checks where the tables ended up, before anything is
/// accepted: in the object, each `aud_table_N` in an initialized read-only non-executable section with exactly
/// the Plan's words (the language's own object audit); in the linked image, no writable section at all, and each
/// table's bytes present in a read-only data section. A Plan without tables builds as `build` builds it.
pub fn build_llvm_tables(plan: &Plan, dir: &Path, opt: u8, options: llvm::Options, policy: llvm::IntervalDivisions) -> Result<Artifact> {
    build_inner(plan, Backend::Llvm, dir, opt, options, policy, InternalBuild::Tables)
}

/// CL19 (Claude): the `llvm-lanes` counterpart of `build_llvm_tables`: what `build` builds for `Backend::LlvmLanes`
/// (its option ladder included), for a Plan that may have tables, with the same checks of where the tables ended
/// up. `build` itself keeps refusing a table-bearing Plan on lanes.
pub fn build_lanes_tables(plan: &Plan, options: crate::lanes::Options, dir: &Path, opt: u8) -> Result<Artifact> {
    crate::llvm_lanes::build_tables_with_fallback(plan, options, dir, opt)
}

/// One exact build through the table factory, for the lanes ladder.
pub(crate) fn build_exact_tables(plan: &Plan, backend: Backend, dir: &Path, opt: u8) -> Result<Artifact> {
    build_inner(plan, backend, dir, opt, llvm::Options::default(), llvm::IntervalDivisions::Legacy, InternalBuild::Tables)
}

/// Build and admit the explicit mono Native literal ring profile.
pub fn build_literal_ring_native(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_ring_native(plan, dir, NativeRingProfile::Literal)
}

/// Build and admit the explicit mono Native i32 ring profile.
pub fn build_i32_ring_native(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_ring_native(plan, dir, NativeRingProfile::I32)
}

/// Build and admit the explicit mono Native f32 ring profile.
pub fn build_f32_ring_native(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_ring_native(plan, dir, NativeRingProfile::F32)
}

/// Build the selected internal Native ring profile for this Plan.
pub fn build_native_ring(plan: &Plan, dir: &Path) -> Result<Artifact> {
    if plan.channels.is_some() && !plan.delays.is_empty() {
        return build(plan, Backend::Native, dir, 3);
    }
    build_ring_native(plan, dir, native_ring_profile(plan)?)
}

/// Return the separate artifact family for a mono ring-bearing Plan.
pub fn native_ring_stem(plan: &Plan) -> Option<&'static str> {
    if plan.delays.is_empty() || plan.channels.is_some() {
        return None;
    }
    native_ring_profile(plan).ok().map(NativeRingProfile::stem)
}

fn build_ring_native(plan: &Plan, dir: &Path, profile: NativeRingProfile) -> Result<Artifact> {
    let (tick, block) = profile.encode(plan)?;
    build_inner(plan, Backend::Native, dir, 3, llvm::Options::default(), llvm::IntervalDivisions::Legacy,
        InternalBuild::Ring(profile, tick, block))
}

pub const NATIVE_LITERAL_RING_STEM: &str = "native-literal-ring";
pub const NATIVE_I32_RING_STEM: &str = "native-i32-ring";
pub const NATIVE_F32_RING_STEM: &str = "native-f32-ring";

/// CL16: where a table-bearing LLVM build's tables are. Returns the metadata lines that record it.
pub(crate) fn audit_llvm_tables(plan: &Plan, object: &Path, dll: &Path) -> Result<String> {
    let resources: Vec<musicalqlang::ir::TableResource> = plan.tables.iter().enumerate()
        .map(|(id, elements)| musicalqlang::ir::TableResource { id: id as u32, name: format!("table_{id}"), elements: elements.clone() }).collect();
    let stored = musicalqlang::table_resource::audit_object_bytes(&fs::read(object).map_err(|e| e.to_string())?, &resources)
        .map_err(|error| format!("llvm table audit: {error}"))?;
    let image = fs::read(dll).map_err(|e| e.to_string())?;
    let bad = |detail: &str| format!("llvm table audit: {detail}");
    let u16le = |at: usize| image.get(at..at + 2).map(|b| u16::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(|| bad("truncated image"));
    let u32le = |at: usize| image.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| bad("truncated image"));
    let pe = u32le(0x3c)? as usize;
    if image.get(pe..pe + 4) != Some(b"PE\0\0") { return Err(bad("the linked image is not a PE file")); }
    let (sections, first) = (u16le(pe + 6)?, pe + 24 + u16le(pe + 20)?);
    let mut readonly: Vec<&[u8]> = Vec::new();
    for section in 0..sections {
        let header = first + section * 40;
        let (size, raw, flags) = (u32le(header + 16)? as usize, u32le(header + 20)? as usize, u32le(header + 36)?);
        if flags & 0x8000_0000 != 0 { return Err(bad("the linked image has a writable section")); }
        // Initialized data, readable, not executable.
        if flags & 0x4000_0040 == 0x4000_0040 && flags & 0x2000_0000 == 0 {
            readonly.push(image.get(raw..raw + size).ok_or_else(|| bad("a section lies outside the image"))?);
        }
    }
    for (id, table) in plan.tables.iter().enumerate() {
        let bytes: Vec<u8> = table.iter().flat_map(|word| word.to_le_bytes()).collect();
        if !readonly.iter().any(|section| section.windows(bytes.len()).any(|window| window == bytes.as_slice())) {
            return Err(bad(&format!("table {id} is not in a read-only data section of the linked image")));
        }
    }
    let placed = stored.iter().map(|table| format!("{{\"id\": {}, \"section\": \"{}\", \"offset\": {}, \"words\": {}}}", table.id, table.section, table.offset, table.count)).collect::<Vec<_>>().join(", ");
    Ok(format!(",\n  \"tables\": {},\n  \"table_bytes\": {},\n  \"table_storage\": \"read-only constants of the module; audited in the object and in the linked image\",\n  \"table_objects\": [{placed}]",
        plan.tables.len(), plan.tables.iter().map(|table| table.len() * 4).sum::<usize>()))
}

fn probed_allocation(disassembly: &str) -> Option<u64> {
    let instructions: Vec<String> = disassembly.lines()
        .filter_map(|line| line.split_once('\t').map(|(_, rest)| rest.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    let calls = instructions.iter().filter(|instruction| instruction.starts_with("call")).count();
    let probes: Vec<u64> = instructions.windows(3).filter_map(|w| {
        let size = w[0].strip_prefix("mov eax, 0x")?;
        if w[1].starts_with("call") && w[2] == "sub rsp, rax" { u64::from_str_radix(size, 16).ok() } else { None }
    }).collect();
    if calls == 0 || probes.len() != calls { return None; }
    probes.into_iter().max()
}

pub(crate) fn internal_kernel_listing(plan: &Plan, backend: Backend, object: &Path) -> Vec<String> {
    let guarded = matches!(backend, Backend::LlvmLanes(options) if options.guarded_avx2);
    let kernels = match (plan.channels.is_some(), guarded) {
        (true, true) => "--disassemble-symbols=mq_process_channels_v1,mq_query_v1,mq_lanes_sse2,mq_lanes_avx2",
        (false, true) => "--disassemble-symbols=mq_tick_v1,mq_process_v1,mq_query_v1,mq_lanes_sse2,mq_lanes_avx2",
        (true, false) => "--disassemble-symbols=mq_process_channels_v1",
        (false, false) => "--disassemble-symbols=mq_tick_v1,mq_process_v1",
    };
    let mut args = vec!["-d".into()];
    if guarded { args.push("-r".into()); }
    args.extend([kernels.into(), "--x86-asm-syntax=intel".into(), object.display().to_string()]);
    args
}

enum InternalBuild {
    Ordinary,
    Tables,
    Ring(NativeRingProfile, native::Encoding, native::Encoding),
}

#[derive(Clone, Copy)]
enum NativeRingProfile { Literal, I32, F32 }

impl NativeRingProfile {
    fn encode(self, plan: &Plan) -> Result<(native::Encoding, native::Encoding)> {
        match self {
            Self::Literal => native::encode_literal_ring(plan),
            Self::I32 => native::encode_i32_ring(plan),
            Self::F32 => native::encode_f32_ring(plan),
        }
    }

    fn stem(self) -> &'static str {
        match self {
            Self::Literal => NATIVE_LITERAL_RING_STEM,
            Self::I32 => NATIVE_I32_RING_STEM,
            Self::F32 => NATIVE_F32_RING_STEM,
        }
    }

    fn provenance(self) -> &'static str {
        match self {
            Self::Literal => "in-project x64 mono literal ring emitter; exact native image text and entry admission",
            Self::I32 => "in-project x64 mono i32 ring emitter; exact native image text and entry admission",
            Self::F32 => "in-project x64 mono f32 ring emitter; exact native image text and entry admission",
        }
    }
}

fn native_ring_profile(plan: &Plan) -> Result<NativeRingProfile> {
    use crate::plan::{Instruction, ScalarType};

    let types = plan.value_types()?;
    let mut profile = NativeRingProfile::Literal;
    for value in &plan.values {
        if let Instruction::Tap { distance, .. } = value.instruction {
            if types[distance] == ScalarType::F32 {
                return Ok(NativeRingProfile::F32);
            }
            if !matches!(plan.values[distance].instruction, Instruction::IntConstant(_)) {
                profile = NativeRingProfile::I32;
            }
        }
    }
    Ok(profile)
}

struct NativeObject {
    text: Vec<u8>,
    object: Vec<u8>,
    block_offset: u32,
    query_offset: u32,
}

fn ordinary_native_object(mut text: Vec<u8>, block: &[u8], descriptor: &[u8]) -> Result<NativeObject> {
    let block_offset = u32::try_from(text.len()).map_err(|_| "native code too large")?;
    text.extend_from_slice(block);
    let query_offset = module::append_native_query(&mut text, descriptor)?;
    let object = native::coff_with_symbols(&text, &[("mq_tick_v1", 0), ("mq_process_v1", block_offset), ("mq_query_v1", query_offset)])?;
    Ok(NativeObject { text, object, block_offset, query_offset })
}

fn verify_native_object(expected: &NativeObject, stored: &[u8]) -> Result<()> {
    if stored != expected.object.as_slice() {
        return Err("Native object differs from the requested Plan encoding".into());
    }
    Ok(())
}

fn planar_native_object(plan: &Plan, descriptor: &[u8], backend: Backend)
    -> Result<(crate::native_public::PublicEncoding, Option<native::AllocationReport>)> {
    let (mut block, process, report) = if backend == Backend::NativeAllocated {
        let (block, process, report) = native::encode_planar_allocated_block(plan)?;
        (block, process, Some(report))
    } else {
        let (block, process) = native::encode_planar_block(plan)?;
        (block, process, None)
    };
    let query = module::append_native_query(&mut block.bytes, descriptor)?;
    let stack_bytes = process.stack_bytes;
    let functions = vec![process, crate::native_public::Function {
        name: module::PLANAR_EXPORTS[1], start: query, end: block.bytes.len() as u32,
        prolog_bytes: 0, stack_bytes: 0, epilog_start: None,
    }];
    let object = crate::native_public::coff(&block.bytes, &functions)?;
    Ok((crate::native_public::PublicEncoding { bytes: block.bytes, assembly: block.assembly, object, stack_bytes, functions }, report))
}

const NATIVE_NUMERIC_PROVENANCE: &str = "in-project x64 mono scalar numeric emitter; exact native image text and entry admission";
const ALLOCATED_NUMERIC_PROVENANCE: &str = "in-project x64 mono scalar register allocation; exact native image text and entry admission";
const ALLOCATED_RING_PROVENANCE: &str = "in-project x64 mono register allocation with plan-owned ring storage; exact native image text and entry admission";
const NATIVE_PLANAR_PROVENANCE: &str = "in-project x64 planar encoder; exact Native object, linked text and unwind admission";
const ALLOCATED_PLANAR_PROVENANCE: &str = "in-project x64 planar register allocation; exact Native object, linked text and unwind admission";

pub(crate) fn uses_scalar_numeric(plan: &Plan) -> bool {
    plan.values.iter().any(|value| value.instruction.newer_operator())
}

pub(crate) fn readmit_native_ring(plan: &Plan, object: &[u8], image: &[u8], metadata: &[u8]) -> Result<()> {
    let profile = native_ring_profile(plan)?;
    let (tick, block) = profile.encode(plan)?;
    let expected = ordinary_native_object(tick.bytes, &block.bytes, &module::descriptor(plan)?)?;
    verify_native_object(&expected, object)?;
    crate::table_audit::verify_internal_native_text(image, &expected.text, expected.block_offset, expected.query_offset)?;
    if metadata != internal_metadata(plan, Backend::Native, 3, "SSE2", profile.provenance()).as_bytes() {
        return Err("the stored Native ring metadata differs from the admitted payload".into());
    }
    Ok(())
}

pub(crate) fn readmit_native_numeric(plan: &Plan, opt: u8, object: &[u8], image: &[u8], metadata: &[u8]) -> Result<()> {
    let (tick, block) = (native::encode(plan)?, native::encode_block(plan)?);
    let expected = ordinary_native_object(tick.bytes, &block.bytes, &module::descriptor(plan)?)?;
    verify_native_object(&expected, object)?;
    crate::table_audit::verify_internal_native_text(image, &expected.text, expected.block_offset, expected.query_offset)?;
    if metadata != internal_metadata(plan, Backend::Native, opt, "SSE2", NATIVE_NUMERIC_PROVENANCE).as_bytes() {
        return Err("the stored Native scalar numeric metadata differs from the admitted payload".into());
    }
    Ok(())
}

pub(crate) fn readmit_native_planar(plan: &Plan, backend: Backend, opt: u8, object: &[u8], image: &[u8],
    metadata: &[u8], reports: Option<[&[u8]; 2]>,
) -> Result<()> {
    let (expected, report) = planar_native_object(plan, &module::descriptor(plan)?, backend)?;
    if object != expected.object { return Err("Native planar object differs from the requested Plan encoding".into()); }
    crate::public_image::verify_internal_native_planar(image, &expected.bytes, &expected.functions)?;
    let original = if let Some(report) = report {
        if reports != Some([report.dump().as_bytes(), allocation_metadata(&report).as_bytes()]) {
            return Err("the stored allocated Native planar reports differ from the admitted Plan".into());
        }
        allocated_metadata(plan, opt, ALLOCATED_PLANAR_PROVENANCE)?
    } else {
        internal_metadata(plan, Backend::Native, opt, "SSE2", NATIVE_PLANAR_PROVENANCE)
    };
    let expected = channel_metadata(&original, plan.channels.as_ref().unwrap())?;
    if metadata != expected.as_bytes() { return Err("the stored Native planar metadata differs from the admitted payload".into()); }
    Ok(())
}

pub(crate) fn readmit_allocated_numeric(plan: &Plan, opt: u8, object: &[u8], image: &[u8], metadata: &[u8],
    reports: [&[u8]; 2],
) -> Result<()> {
    let (tick, block, report) = native::encode_allocated_entries(plan)?;
    let expected = ordinary_native_object(tick.bytes, &block.bytes, &module::descriptor(plan)?)?;
    verify_native_object(&expected, object)?;
    crate::table_audit::verify_internal_native_text(image, &expected.text, expected.block_offset, expected.query_offset)?;
    let provenance = if plan.delays.is_empty() { ALLOCATED_NUMERIC_PROVENANCE } else { ALLOCATED_RING_PROVENANCE };
    let expected_metadata = allocated_metadata(plan, opt, provenance)?;
    if metadata != expected_metadata.as_bytes() {
        return Err("the stored allocated Native numeric metadata differs from the admitted payload".into());
    }
    if reports != [report.dump().as_bytes(), allocation_metadata(&report).as_bytes()] {
        return Err("the stored allocated Native numeric reports differ from the admitted Plan".into());
    }
    Ok(())
}

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c398_literal_ring_image.rs"]
mod literal_ring_image;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c419_native_numeric_image.rs"]
mod native_numeric_image;

fn internal_metadata(plan: &Plan, backend: Backend, opt: u8, features: &str, provenance: &str) -> String {
    let (kernel, tick) = if matches!(backend, Backend::Native | Backend::NativeAllocated) && plan.channels.is_some() {
        (module::PLANAR_EXPORTS[0], "none")
    } else { ("mq_process_v1", "mq_tick_v1") };
    format!(
        "{{\n  \"schema\": 2,\n  \"kernel_abi\": \"{kernel}\",\n  \"module_abi\": \"mq_query_v1-exact-plan-v1\",\n  \"tick_baseline\": \"{tick}\",\n  \"max_frames\": 4096,\n  \"max_events\": 1024,\n  \"compiler\": \"musicalqcompiler-0.1.0\",\n  \"language_revision\": \"{LANGUAGE_REVISION}\",\n  \"backend\": \"{}\",\n  \"fallback\": false,\n  \"target\": \"x86_64-pc-windows-msvc\",\n  \"features\": \"{features}\",\n  \"numerical_policy\": \"strict-f32-ftz-daz-0x9fc0\",\n  \"llvm_opt\": {opt},\n  \"context_bytes\": {},\n  \"state_words\": {},\n  \"parameter_words\": {},\n  \"plan_values\": {},\n  \"provenance\": \"{provenance}\"\n}}\n",
        backend.name(), plan.context_words() * 4, plan.state_initial.len(), plan.parameter_initial.len(), plan.values.len(),
    )
}

fn channel_metadata(original: &str, channels: &crate::plan::Channels) -> Result<String> {
    let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
    Ok(format!("{prefix},\n  \"channels\": {{\"inputs\": {}, \"outputs\": {}}},\n  \"channel_kernel\": \"mq_process_channels_v1\",\n  \"channel_layout\": \"planar; block holds two arrays of channel pointers\",\n  \"tick\": \"none\"\n}}\n",
        channels.inputs, channels.outputs.len()))
}

fn allocated_metadata(plan: &Plan, opt: u8, provenance: &str) -> Result<String> {
    let original = internal_metadata(plan, Backend::NativeAllocated, opt, "SSE2", provenance);
    if plan.delays.is_empty() { return Ok(original); }
    let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
    let ring_words = plan.context_words() - plan.ring_start_word();
    Ok(format!("{prefix},\n  \"delay_storage\": \"rings-in-context\",\n  \"delay_count\": {},\n  \"ring_words\": {ring_words}\n}}\n", plan.delays.len()))
}

fn build_inner(plan: &Plan, backend: Backend, dir: &Path, opt: u8, options: llvm::Options,
    policy: llvm::IntervalDivisions, profile: InternalBuild) -> Result<Artifact> {
    let tables = matches!(&profile, InternalBuild::Tables);
    let ring = match &profile { InternalBuild::Ring(profile, ..) => Some(*profile), _ => None };
    let planar_native = matches!(backend, Backend::Native | Backend::NativeAllocated) && plan.channels.is_some();
    let allocated_ring = backend == Backend::NativeAllocated && !plan.delays.is_empty();
    let numeric = !planar_native && matches!(backend, Backend::Native | Backend::NativeAllocated) && ring.is_none() && uses_scalar_numeric(plan);
    match backend {
        // CL16: the table factory admits tables; it has no completion observation to carry.
        Backend::Llvm | Backend::LlvmLanes(_) if tables => crate::completion::require_none(plan)?,
        Backend::Llvm => native::require_table_free_allowing_rings(plan)?,
        Backend::LlvmLanes(_) => native::require_lanes(plan)?,
        Backend::Native if ring.is_some() => (),
        Backend::Native | Backend::NativeAllocated if planar_native => native::require_planar_block(plan)?,
        Backend::Native => native::require_table_free(plan)?,
        Backend::NativeAllocated => native::require_allocated_mono_plan(plan)?,
    }
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) { return Err("compiler artifact target requires Windows x64".into()); }
    if opt != 0 && opt != 3 { return Err("LLVM optimization must be 0 or 3".into()); }
    if policy != llvm::IntervalDivisions::Legacy && backend != Backend::Llvm {
        return Err("first-frame interval divisions require the internal llvm backend; no fallback".into());
    }
    if options.tick_noimplicitfloat && backend != Backend::Llvm {
        return Err("tick noimplicitfloat requires the internal llvm backend; no fallback".into());
    }
    if options.literals == llvm::Literals::Interned && backend != Backend::Llvm {
        return Err("interned LLVM literals require the internal llvm backend; no fallback".into());
    }
    plan.verify()?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let stem = ring.map_or(backend.name(), NativeRingProfile::stem);
    let output = crate::output::Output::begin(&dir, stem)?;
    let base = dir.join(stem);
    let object = base.with_extension("obj");
    let dll = base.with_extension("dll");
    let mut log = String::new();
    let emission = (|| -> Result<()> {
        for name in ["clang", "lld-link"] {
            let version = run(name, &["--version".into()], &mut log)?;
            if !version.lines().next().is_some_and(|line| line.contains("22.1.8")) {
                return Err(format!("{name} must be pinned to 22.1.8: {version}"));
            }
        }
        fs::write(base.with_extension("plan"), plan.dump()).map_err(|e| e.to_string())?;
        let descriptor = module::descriptor(plan)?;
        fs::write(base.with_extension("descriptor.bin"), &descriptor).map_err(|e| e.to_string())?;
        let mut interval_values = Vec::new();
        let mut admitted_native = None;
        let mut admitted_planar = None;
        match backend {
            Backend::Llvm | Backend::LlvmLanes(_) => {
                let ir = base.with_extension("ll");
                let text = if let Backend::LlvmLanes(lane_options) = backend {
                    let (text, lanes) = if tables { crate::llvm_lanes::emit_tables(plan, lane_options)? } else { crate::llvm_lanes::emit(plan, lane_options)? };
                    fs::write(base.with_extension("lanes.txt"), lanes.dump()).map_err(|e| e.to_string())?;
                    text
                } else {
                    let emitted = if tables { llvm::emit_tables(plan, options, policy)? } else { llvm::emit_with_interval_divisions_report(plan, options, policy)? };
                    interval_values = emitted.report().applied_values();
                    emitted.into_parts().0
                };
                fs::write(&ir, text + &module::llvm_query(&descriptor)?).map_err(|e| e.to_string())?;
                let common = vec!["--target=x86_64-pc-windows-msvc".into(), "-march=x86-64".into(), "-ffp-contract=off".into(), format!("-O{opt}"), "-x".into(), "ir".into()];
                let mut args = common.clone();
                args.extend(["-mno-incremental-linker-compatible".into(), "-c".into(), ir.display().to_string(), "-o".into(), object.display().to_string()]);
                run("clang", &args, &mut log)?;
                let mut args = common;
                args.extend(["-S".into(), "-emit-llvm".into(), ir.display().to_string(), "-o".into(), base.with_extension("optimized.ll").display().to_string()]);
                run("clang", &args, &mut log)?;
            }
            Backend::Native | Backend::NativeAllocated if planar_native => {
                let (compiled, report) = planar_native_object(plan, &descriptor, backend)?;
                if let Some(report) = report {
                    fs::write(base.with_extension("allocation.txt"), report.dump()).map_err(|e| e.to_string())?;
                    fs::write(base.with_extension("allocation.json"), allocation_metadata(&report)).map_err(|e| e.to_string())?;
                }
                fs::write(base.with_extension("bin"), &compiled.bytes).map_err(|e| e.to_string())?;
                fs::write(base.with_extension("s"), &compiled.assembly).map_err(|e| e.to_string())?;
                fs::write(&object, &compiled.object).map_err(|e| e.to_string())?;
                admitted_planar = Some(compiled);
            }
            Backend::Native | Backend::NativeAllocated => {
                let (encoding, block) = if let InternalBuild::Ring(_, tick, block) = profile {
                    (tick, block)
                } else if backend == Backend::NativeAllocated {
                    let (tick, block, report) = native::encode_allocated_entries(plan)?;
                    fs::write(base.with_extension("allocation.txt"), report.dump()).map_err(|e| e.to_string())?;
                    fs::write(base.with_extension("allocation.json"), allocation_metadata(&report)).map_err(|e| e.to_string())?;
                    (tick, block)
                } else {
                    (native::encode(plan)?, native::encode_block(plan)?)
                };
                let compiled = ordinary_native_object(encoding.bytes, &block.bytes, &descriptor)?;
                fs::write(base.with_extension("bin"), &compiled.text).map_err(|e| e.to_string())?;
                fs::write(base.with_extension("s"), encoding.assembly + "\n" + &block.assembly).map_err(|e| e.to_string())?;
                fs::write(&object, &compiled.object).map_err(|e| e.to_string())?;
                if ring.is_some() || numeric || allocated_ring { admitted_native = Some(compiled); }
            }
        }
        // CL10: a multichannel module's one kernel is `mq_process_channels_v1`; it has no tick and no mono block.
        let multichannel = plan.channels.is_some();
        let disassembly = run("llvm-objdump", &internal_kernel_listing(plan, backend, &object), &mut log)?;
        if multichannel && !disassembly.contains("<mq_process_channels_v1>:") { return Err("multichannel kernel missing from the object".into()); }
        fs::write(base.with_extension("disassembly.txt"), &disassembly).map_err(|e| e.to_string())?;
        if disassembly.lines().any(|line| line.split_whitespace().any(|part| matches!(part, "call" | "callq"))) {
            // At -O0 with one opaque literal per use, a large Program's frame reaches 4096 bytes and LLVM adds a
            // stack probe; C014 measured it for Poly, and the language's poly.aud meets it today. Say what to try.
            // (Claude, 2026-11-11.)
            let probed = if backend == Backend::Llvm { probed_allocation(&disassembly) } else { None };
            let hint = if let Some(bytes) = probed {
                let mut remedies = Vec::new();
                if options.literals == llvm::Literals::Legacy { remedies.push("--llvm-literals interned"); }
                remedies.push("--backend llvm-lanes");
                if opt == 0 { remedies.push("--llvm-opt 3"); }
                format!(" (the stack probe of a frame allocation of {bytes} bytes; a frame of 4096 bytes or more needs one, and this build refuses it: try {})", remedies.join(", or "))
            } else if backend == Backend::Llvm && opt == 0 && options.literals == llvm::Literals::Legacy {
                " (at --llvm-opt 0 this is usually the stack probe of a frame of 4096 bytes or more: try --llvm-literals interned or --llvm-opt 3)".to_string()
            } else if backend == Backend::Llvm && options.literals == llvm::Literals::Legacy && plan.values.len() > 4096 {
                // CL17: a large program keeps one opaque literal per use alive across its block, and the frame
                // passes one page at -O3 as well. Measured on programs of 18,000 to 65,000 values.
                " (in a large program this is usually the stack probe of a frame of 4096 bytes or more, from one stored literal per use: try --llvm-literals interned, or --backend llvm-lanes)".to_string()
            } else { String::new() };
            return Err(format!("generated kernel contains an unsupported call{hint}"));
        }
        if matches!(backend, Backend::LlvmLanes(options) if options.guarded_avx2) {
            crate::llvm_lanes::verify_internal_dispatch(plan, &disassembly)?;
        }
        if let Some(compiled) = &admitted_native {
            verify_native_object(compiled, &fs::read(&object).map_err(|e| e.to_string())?)?;
        }
        if multichannel {
            run("lld-link", &[
                "/dll".into(), "/noentry".into(), "/nodefaultlib".into(), "/machine:x64".into(),
                "/export:mq_process_channels_v1".into(), "/export:mq_query_v1".into(),
                "/timestamp:0".into(), "/nxcompat".into(), "/dynamicbase".into(),
                format!("/out:{}", dll.display()), object.display().to_string(),
            ], &mut log)?;
        } else {
        run("lld-link", &[
            "/dll".into(), "/noentry".into(), "/nodefaultlib".into(), "/machine:x64".into(),
            "/export:mq_tick_v1".into(), "/export:mq_process_v1".into(), "/export:mq_query_v1".into(),
            "/timestamp:0".into(), "/nxcompat".into(), "/dynamicbase".into(),
            format!("/out:{}", dll.display()), object.display().to_string(),
        ], &mut log)?;
        }
        let headers = run("llvm-readobj", &["--file-headers".into(), "--coff-exports".into(), "--coff-imports".into(), "--unwind".into(), dll.display().to_string()], &mut log)?;
        fs::write(base.with_extension("headers.txt"), &headers).map_err(|e| e.to_string())?;
        if headers.contains("Import {") { return Err("generated DLL unexpectedly imports runtime functions".into()); }
        if let Some(compiled) = &admitted_native {
            verify_native_object(compiled, &fs::read(&object).map_err(|e| e.to_string())?)?;
            crate::table_audit::verify_internal_native_text(
                &fs::read(&dll).map_err(|e| e.to_string())?, &compiled.text, compiled.block_offset, compiled.query_offset,
            )?;
        }
        if let Some(expected) = &admitted_planar {
            if fs::read(&object).map_err(|e| e.to_string())? != expected.object {
                return Err("linked Native planar object differs from the emitted object".into());
            }
            crate::public_image::verify_internal_native_planar(&fs::read(&dll).map_err(|e| e.to_string())?, &expected.bytes, &expected.functions)?;
        }
        if matches!(backend, Backend::LlvmLanes(options) if options.guarded_avx2) {
            let object_bytes = fs::read(&object).map_err(|error| error.to_string())?;
            let image_bytes = fs::read(&dll).map_err(|error| error.to_string())?;
            crate::llvm_lanes::verify_guarded_image(plan, &object_bytes, &image_bytes)?;
        }
        let provenance = match backend {
            Backend::Native if planar_native => NATIVE_PLANAR_PROVENANCE,
            Backend::Native if numeric => NATIVE_NUMERIC_PROVENANCE,
            Backend::Native => ring.map_or("in-project x64 encoder and COFF writer; LLD linker", NativeRingProfile::provenance),
            Backend::NativeAllocated if planar_native => ALLOCATED_PLANAR_PROVENANCE,
            Backend::NativeAllocated if allocated_ring => ALLOCATED_RING_PROVENANCE,
            Backend::NativeAllocated if numeric => ALLOCATED_NUMERIC_PROVENANCE,
            Backend::NativeAllocated => "experimental in-project x64 scalar register allocation and COFF writer; LLD linker",
            Backend::Llvm => "LLVM/Clang and LLD 22.1.8",
            Backend::LlvmLanes(_) => "CL01 exact lane plan (voice lanes, resident state, segment hoisting) for mq_process_v1; llvm tick; LLVM/Clang and LLD 22.1.8",
        };
        // CL03's experimental wide kernel needs AVX2, which the descriptor cannot yet say; the metadata does.
        let features = match backend {
            Backend::LlvmLanes(lane_options) if lane_options.guarded_avx2 => "SSE2; guarded AVX2 block",
            Backend::LlvmLanes(lane_options) if lane_options.wide => "SSE2; mq_process_v1 AVX2",
            _ => "SSE2",
        };
        let metadata = if allocated_ring { allocated_metadata(plan, opt, provenance)? }
            else { internal_metadata(plan, backend, opt, features, provenance) };
        fs::write(base.with_extension("metadata.json"), metadata).map_err(|e| e.to_string())?;
        if tables && !plan.tables.is_empty() {
            // CL16: the tables' storage is checked before the build is accepted, and recorded.
            let record = audit_llvm_tables(plan, &object, &dll)?;
            let path = base.with_extension("metadata.json");
            let original = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
            fs::write(path, format!("{prefix}{record}\n}}\n")).map_err(|e| e.to_string())?;
        }
        if let Some(channels) = &plan.channels {
            // The fields above keep their historical values; these say what a multichannel module really exports.
            let path = base.with_extension("metadata.json");
            let original = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            fs::write(path, channel_metadata(&original, channels)?).map_err(|e| e.to_string())?;
        }
        if options.literals == llvm::Literals::Interned {
            let path = base.with_extension("metadata.json");
            let original = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
            fs::write(path, format!("{prefix},\n  \"llvm_literals\": \"interned\",\n  \"literal_scope\": \"block-only-exact-u32-first-occurrence\"\n}}\n")).map_err(|e| e.to_string())?;
        }
        if options.tick_noimplicitfloat {
            let path = base.with_extension("metadata.json");
            let original = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
            fs::write(path, format!("{prefix},\n  \"llvm_tick_noimplicitfloat\": true,\n  \"tick_attribute_scope\": \"mq_tick_v1-only\"\n}}\n")).map_err(|e| e.to_string())?;
        }
        if policy == llvm::IntervalDivisions::FirstFrame {
            let path = base.with_extension("metadata.json");
            let original = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
            let values = interval_values;
            fs::write(path, format!("{prefix},\n  \"llvm_interval_divisions\": \"first-frame\",\n  \"interval_division_scope\": \"internal-block-direct-parameter-over-sample-rate\",\n  \"interval_division_values\": {values:?},\n  \"volatile_reads\": \"per-frame-unchanged\"\n}}\n")).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    let logged = fs::write(base.with_extension("commands.txt"), log).map_err(|e| e.to_string());
    output.finish(crate::output::logged(emission, logged))?;
    Ok(Artifact { dll, object, plan: plan.clone(), backend })
}

/// Explicit C029 internal, nonallocated Native table factory. No CLI/default
/// routing calls this API. Empty resources delegate the original Native opt3
/// factory exactly; this is the same backend, not a fallback to another path.
/// A table-bearing invocation requires an exclusively fresh directory, owning
/// its extra map/audit sidecars without changing the old Output suffix policy.
pub fn build_table_native(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_table_native_mode(plan, dir, Backend::Native)
}

/// The file stem shared by allocated Native table builds and cached artifacts.
pub const NATIVE_ALLOCATED_TABLE_STEM: &str = "native-allocated-tables";
/// The file stem shared by explicit Native scratch table builds and cached artifacts.
pub const NATIVE_SCRATCH_TABLE_STEM: &str = "native-tables";

/// Explicit internal allocation for the four immutable table operations.
/// The object and linked image are checked before publication.
pub fn build_allocated_table_native(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_table_native_mode(plan, dir, Backend::NativeAllocated)
}

fn build_table_native_mode(plan: &Plan, dir: &Path, backend: Backend) -> Result<Artifact> {
    build_table_native_output(plan, dir, backend, true)
}

pub(crate) fn build_allocated_table_cache_output(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_table_native_output(plan, dir, Backend::NativeAllocated, false)
}

pub(crate) fn build_scratch_table_cache_output(plan: &Plan, dir: &Path) -> Result<Artifact> {
    build_table_native_output(plan, dir, Backend::Native, false)
}

impl NativeObject {
    fn canonical(&self) -> crate::table_audit::AllocatedTableCode<'_> {
        crate::table_audit::AllocatedTableCode {
            text: &self.text, block_offset: self.block_offset, query_offset: self.query_offset,
        }
    }
}

fn native_table_object(
    plan: &Plan, tick: &native::TableEncoding, block: &native::TableEncoding, descriptor: &[u8],
) -> Result<NativeObject> {
    let mut text = tick.encoding.bytes.clone();
    while text.len() % 16 != 0 { text.push(0x90); }
    let block_offset = u32::try_from(text.len()).map_err(|_| "table native block offset exceeds COFF bounds")?;
    let mut relocations = tick.relocations.clone();
    for relocation in &block.relocations {
        relocations.push(native::TableRelocation { offset: block_offset.checked_add(relocation.offset)
            .ok_or("table native relocation offset overflow")?, resource: relocation.resource });
    }
    text.extend_from_slice(&block.encoding.bytes);
    let query_offset = module::append_native_query(&mut text, descriptor)?;
    let object = native::coff_with_tables(plan, &text,
        &[("mq_tick_v1", 0), ("mq_process_v1", block_offset), ("mq_query_v1", query_offset)], &relocations)?;
    Ok(NativeObject { text, object, block_offset, query_offset })
}

fn build_table_native_output(plan: &Plan, dir: &Path, backend: Backend, fresh: bool) -> Result<Artifact> {
    let allocated = backend == Backend::NativeAllocated;
    let stem = if allocated { NATIVE_ALLOCATED_TABLE_STEM } else { NATIVE_SCRATCH_TABLE_STEM };
    crate::completion::require_none(plan)?;
    plan.verify()?;
    if plan.tables.is_empty() {
        if allocated { return Err("allocated Native table build requires declared resources".into()); }
        return build(plan, Backend::Native, dir, 3);
    }
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("compiler artifact target requires Windows x64".into());
    }
    // Complete source/resource and generated-object admission precedes namespace
    // creation and every external command, including tool version queries.
    let descriptor = module::descriptor(plan)?;
    let mut planar;
    let planar_body;
    let mono;
    let (object_bytes, text, assembly, allocation, canonical, allocated_planar, process_end) = if plan.channels.is_some() {
        let (encoded, body, report) = if allocated {
            let (encoded, body, report) = native::allocated_planar_table_object_parts(plan)?;
            (encoded, Some(body), Some(report))
        } else {
            (native::encode_planar_table_object(plan)?, None, None)
        };
        planar = encoded;
        planar_body = body;
        let assembly = std::mem::take(&mut planar.assembly);
        (planar.object.as_slice(), planar.bytes.as_slice(), assembly, report, None,
            planar_body.as_ref().map(|body| (&planar, body)), Some(planar.functions[0].end))
    } else {
        let (tick, block, allocation) = if allocated {
            let (tick, block, report) = native::encode_allocated_tables(plan)?;
            (tick, block, Some(report))
        } else {
            (native::encode_table_tick(plan)?, native::encode_table_block(plan)?, None)
        };
        mono = native_table_object(plan, &tick, &block, &descriptor)?;
        let canonical = mono.canonical();
        if allocated {
            crate::table_audit::audit_allocated_object(plan, &mono.object, canonical)?;
        } else {
            crate::table_audit::audit_object(plan, &mono.object)?;
        }
        (mono.object.as_slice(), mono.text.as_slice(), tick.encoding.assembly+"\n"+&block.encoding.assembly,
            allocation, Some(canonical), None, None)
    };
    let dir = if fresh {
        let name = dir.file_name().ok_or("table factory requires a fresh named directory")?;
        let parent = dir.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let dir = fs::canonicalize(parent).map_err(|e| e.to_string())?.join(name);
        fs::create_dir(&dir).map_err(|e| format!("table factory requires an exclusively fresh directory {}: {e}", dir.display()))?;
        dir
    } else {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        dir.to_path_buf()
    };
    let dir = fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let output = crate::output::Output::begin(&dir,stem)?;
    let base = dir.join(stem); let object = base.with_extension("obj"); let dll = base.with_extension("dll");
    let map = base.with_extension("map"); let mut log = String::new();
    let emission = (|| -> Result<()> {
        for name in ["clang","lld-link"] {
            let version = run(name,&["--version".into()],&mut log)?;
            if !version.lines().next().is_some_and(|line| line.contains("22.1.8")) {
                return Err(format!("{name} must be pinned to 22.1.8: {version}"));
            }
        }
        fs::write(base.with_extension("plan"),plan.dump()).map_err(|e| e.to_string())?;
        fs::write(base.with_extension("descriptor.bin"),&descriptor).map_err(|e| e.to_string())?;
        fs::write(base.with_extension("bin"),text).map_err(|e| e.to_string())?;
        fs::write(base.with_extension("s"),&assembly).map_err(|e| e.to_string())?;
        if let Some(report) = &allocation {
            fs::write(base.with_extension("allocation.txt"), report.dump()).map_err(|e| e.to_string())?;
            fs::write(base.with_extension("allocation.json"), allocation_metadata(report)).map_err(|e| e.to_string())?;
        }
        fs::write(&object,object_bytes).map_err(|e| e.to_string())?;
        let mut listing = vec!["-d".into()];
        if let Some(end) = process_end {
            listing.extend(["--section=.text".into(), format!("--stop-address={end}")]);
        } else {
            listing.push("--disassemble-symbols=mq_tick_v1,mq_process_v1".into());
        }
        listing.extend(["--x86-asm-syntax=intel".into(), object.display().to_string()]);
        let disassembly = run("llvm-objdump", &listing, &mut log)?;
        fs::write(base.with_extension("disassembly.txt"),&disassembly).map_err(|e| e.to_string())?;
        if disassembly.lines().any(|line| line.split_whitespace().any(|part| matches!(part,"call"|"callq"))) {
            return Err("generated kernel contains an unsupported call".into());
        }
        if fs::read(&object).map_err(|e| e.to_string())?.as_slice() != object_bytes {
            return Err("admitted table object changed before linking".into());
        }
        // /opt:noref retains every resource, including unused/folded vectors;
        // /map provides independently checked object-symbol/linked-RVA anchors.
        let mut link = vec!["/dll".into(),"/noentry".into(),"/nodefaultlib".into(),"/machine:x64".into()];
        let exports: &[&str] = if process_end.is_some() { &module::PLANAR_EXPORTS }
            else { &["mq_tick_v1", "mq_process_v1", "mq_query_v1"] };
        link.extend(exports.iter().map(|name| format!("/export:{name}")));
        link.extend([
            "/timestamp:0".into(),"/nxcompat".into(),"/dynamicbase".into(),"/opt:noref".into(),
            format!("/map:{}",map.display()),format!("/out:{}",dll.display()),object.display().to_string()]);
        run("lld-link", &link, &mut log)?;
        let image = fs::read(&dll).map_err(|e| e.to_string())?;
        let map_bytes = fs::read(&map).map_err(|e| e.to_string())?;
        let map_text = std::str::from_utf8(&map_bytes).map_err(|_| "native table linker map is not UTF-8")?;
        let (audit, metadata) = if process_end.is_some() {
            native_planar_table_facts(plan, object_bytes, &image, map_text, allocated_planar)?
        } else {
            let admitted = if allocated {
                crate::table_audit::audit_allocated_linked(plan, object_bytes, &image, map_text,
                    canonical.ok_or("allocated table encoding missing")?)?
            } else {
                crate::table_audit::audit_linked(plan, object_bytes, &image, map_text)?
            };
            let audit = if allocated { admitted.allocated_json() } else { admitted.json() };
            (audit, native_table_metadata(plan, backend, stem, admitted.sites.len()))
        };
        if fs::read(&object).map_err(|e| e.to_string())?.as_slice() != object_bytes {
            return Err("admitted table object changed during linking".into());
        }
        fs::write(base.with_extension("table-audit.json"), audit).map_err(|e| e.to_string())?;
        let headers = run("llvm-readobj",&["--file-headers".into(),"--coff-exports".into(),"--coff-imports".into(),
            "--unwind".into(),dll.display().to_string()],&mut log)?;
        fs::write(base.with_extension("headers.txt"),headers).map_err(|e| e.to_string())?;
        // Diagnostics are retained, but admission depends on the raw readers.
        // Recheck the same image/map after the final external diagnostic command.
        if fs::read(&dll).map_err(|e| e.to_string())? != image || fs::read(&map).map_err(|e| e.to_string())? != map_bytes
            || fs::read(&object).map_err(|e| e.to_string())?.as_slice() != object_bytes {
            return Err("admitted table artifact changed before publication".into());
        }
        fs::write(base.with_extension("metadata.json"), metadata).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let logged = fs::write(base.with_extension("commands.txt"),log).map_err(|e|e.to_string());
    output.finish(crate::output::logged(emission,logged))?;
    Ok(Artifact { dll,object,plan:plan.clone(),backend })
}

fn native_planar_table_facts(plan: &Plan, object: &[u8], image: &[u8], map: &str,
    allocated: Option<(&crate::native_public::PublicEncoding, &crate::native_public::TableBody)>,
) -> Result<(String, String)> {
    let (admitted, backend, stem, factory, provenance) = if let Some((expected, body)) = allocated {
        (crate::table_audit::audit_allocated_planar_table_linked(plan, object, image, map, expected, body)?,
         Backend::NativeAllocated, NATIVE_ALLOCATED_TABLE_STEM, "internal-native-planar-allocated",
         "explicit internal allocated Native planar table encoder; Plan-bound code and independently admitted COFF/PE/map")
    } else {
        (crate::table_audit::audit_internal_planar_table_linked(plan, object, image, map)?,
         Backend::Native, NATIVE_SCRATCH_TABLE_STEM, "internal-native-planar",
         "explicit internal Native planar table encoder; independently admitted COFF/PE/map")
    };
    let original = internal_metadata(plan, backend, 3, "SSE2", provenance);
    let ports = plan.channels.as_ref().ok_or("Native planar table metadata requires channel geometry")?;
    let channel = channel_metadata(&original, ports)?;
    let prefix = channel.strip_suffix("\n}\n").ok_or("internal metadata boundary missing")?;
    let ring_words: u32 = plan.delays.iter().map(|delay| delay.capacity + 1).sum();
    let table_bytes: usize = plan.tables.iter().map(|table| table.len() * 4).sum();
    let metadata = format!("{prefix},\n  \"table_factory\": \"{factory}\",\n  \"table_resources\": {},\n  \"table_bytes\": {table_bytes},\n  \"table_read_sites\": {},\n  \"delay_count\": {},\n  \"ring_words\": {ring_words},\n  \"table_address_audit\": \"{stem}.table-audit.json\"\n}}\n",
        plan.tables.len(), admitted.sites.len(), plan.delays.len());
    Ok((admitted.internal_planar_json(allocated.is_some()), metadata))
}

fn native_table_metadata(plan: &Plan, backend: Backend, stem: &str, read_sites: usize) -> String {
    let allocated = backend == Backend::NativeAllocated;
    let (provenance, factory) = if allocated {
        ("explicit internal allocated Native table encoder; Plan-bound code and independently decoded table addresses",
            "C379-opt-in-internal-native-allocated")
    } else {
        ("explicit internal nonallocated native table encoder; independently admitted COFF/PE/map",
            "C029-opt-in-internal-native")
    };
    let ring_geometry = if allocated && !plan.delays.is_empty() {
        format!(",\n  \"delay_storage\": \"rings-in-context\",\n  \"delay_count\": {},\n  \"ring_words\": {}",
            plan.delays.len(), plan.context_words() - plan.ring_start_word())
    } else {
        String::new()
    };
    format!(
        "{{\n  \"schema\": 2,\n  \"kernel_abi\": \"mq_process_v1\",\n  \"module_abi\": \"mq_query_v1-exact-plan-v1\",\n  \"tick_baseline\": \"mq_tick_v1\",\n  \"max_frames\": 4096,\n  \"max_events\": 1024,\n  \"compiler\": \"musicalqcompiler-0.1.0\",\n  \"language_revision\": \"{LANGUAGE_REVISION}\",\n  \"backend\": \"{}\",\n  \"fallback\": false,\n  \"target\": \"x86_64-pc-windows-msvc\",\n  \"features\": \"SSE2\",\n  \"numerical_policy\": \"strict-f32-ftz-daz-0x9fc0\",\n  \"llvm_opt\": 3,\n  \"context_bytes\": {},\n  \"state_words\": {},\n  \"parameter_words\": {},\n  \"plan_values\": {},\n  \"provenance\": \"{provenance}\",\n  \"table_factory\": \"{factory}\",\n  \"table_resources\": {},\n  \"table_bytes\": {},\n  \"table_read_sites\": {},\n  \"table_address_audit\": \"{stem}.table-audit.json\"{ring_geometry}\n}}\n",
        backend.name(),plan.context_words()*4,plan.state_initial.len(),plan.parameter_initial.len(),plan.values.len(),
        plan.tables.len(),plan.tables.iter().map(|t|t.len()*4).sum::<usize>(),read_sites)
}

pub(crate) fn readmit_allocated_table(
    plan: &Plan, object: &[u8], image: &[u8], map: &[u8], proof: &[u8], metadata: &[u8],
    reports: [&[u8]; 2],
) -> Result<()> {
    let map = std::str::from_utf8(map).map_err(|_| "the stored allocated Native table map is not UTF-8")?;
    let (expected_proof, expected_metadata, report) = if plan.channels.is_some() {
        let (expected, body, report) = native::allocated_planar_table_object_parts(plan)?;
        if object != expected.object.as_slice() {
            return Err("the stored allocated Native planar table object differs from the exact Plan encoding".into());
        }
        let (proof, metadata) = native_planar_table_facts(plan, object, image, map, Some((&expected, &body)))?;
        (proof, metadata, report)
    } else {
        let (tick, block, report) = native::encode_allocated_tables(plan)?;
        let canonical = native_table_object(plan, &tick, &block, &module::descriptor(plan)?)?;
        if object != canonical.object.as_slice() {
            return Err("the stored allocated Native table object differs from the exact Plan encoding".into());
        }
        let admitted = crate::table_audit::audit_allocated_linked(plan, object, image, map, canonical.canonical())?;
        (admitted.allocated_json(), native_table_metadata(plan, Backend::NativeAllocated, NATIVE_ALLOCATED_TABLE_STEM, admitted.sites.len()), report)
    };
    if proof != expected_proof.as_bytes() {
        return Err("the stored allocated Native table proof differs from the linked admission".into());
    }
    if metadata != expected_metadata.as_bytes() {
        return Err("the stored allocated Native table metadata differs from the admitted payload".into());
    }
    if reports != [report.dump().as_bytes(), allocation_metadata(&report).as_bytes()] {
        return Err("the stored allocated Native table reports differ from the admitted Plan".into());
    }
    Ok(())
}

pub(crate) fn readmit_scratch_table(
    plan: &Plan, object: &[u8], image: &[u8], map: &[u8], proof: &[u8], metadata: &[u8],
) -> Result<()> {
    let map = std::str::from_utf8(map).map_err(|_| "the stored Native scratch table map is not UTF-8")?;
    if plan.channels.is_some() {
        let (expected_proof, expected_metadata) = native_planar_table_facts(plan, object, image, map, None)?;
        if proof != expected_proof.as_bytes() {
            return Err("the stored Native planar table proof differs from the linked admission".into());
        }
        if metadata != expected_metadata.as_bytes() {
            return Err("the stored Native planar table metadata differs from the admitted payload".into());
        }
        return Ok(());
    }
    let admitted = crate::table_audit::audit_linked(plan, object, image, map)?;
    if proof != admitted.json().as_bytes() {
        return Err("the stored Native scratch table proof differs from the linked admission".into());
    }
    let expected = native_table_metadata(plan, Backend::Native, NATIVE_SCRATCH_TABLE_STEM, admitted.sites.len());
    if metadata != expected.as_bytes() {
        return Err("the stored Native scratch table metadata differs from the admitted payload".into());
    }
    Ok(())
}

fn json_string(value: &str) -> String {
    let mut text = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => text.push_str("\\\""), '\\' => text.push_str("\\\\"), '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"), '\t' => text.push_str("\\t"),
            ch if ch < ' ' => text.push_str(&format!("\\u{:04x}", ch as u32)),
            _ => text.push(ch),
        }
    }
    text.push('"'); text
}

fn allocation_metadata(report: &native::AllocationReport) -> String {
    format!("{{\n  \"schema\": 1,\n  \"strategy\": \"experimental scalar farthest-next-use with prepared scratch spills\",\n  \"scratch_reads\": {},\n  \"scratch_writes\": {},\n  \"spill_reloads\": {},\n  \"spill_stores\": {},\n  \"spill_values\": {:?},\n  \"peak_live_values\": {},\n  \"value_registers\": {},\n  \"reserved_registers\": {:?},\n  \"register_copies\": {},\n  \"destructive_operand_copies\": {},\n  \"bit_transfers\": {},\n  \"values\": {},\n  \"use_occurrences\": {},\n  \"eviction_decisions\": {},\n  \"register_requests\": {},\n  \"register_candidates_examined\": {},\n  \"static_body_instructions\": {},\n  \"compile_work_bound\": {},\n  \"processing_work_bound\": {},\n  \"remarks\": [{}],\n  \"scope\": \"Static emitted per-tick counts, not cache traffic, measured cycles or a speedup\"\n}}\n",
        report.scratch_reads, report.scratch_writes, report.spill_reloads, report.spill_stores,
        report.spill_values, report.peak_live_values, report.value_registers, report.reserved_registers,
        report.register_copies, report.destructive_operand_copies, report.bit_transfers,
        report.values, report.use_occurrences, report.eviction_decisions, report.register_requests,
        report.register_candidates_examined, report.static_body_instructions,
        json_string(&report.compile_work_bound), json_string(&report.processing_work_bound),
        report.remarks.iter().map(|value| json_string(value)).collect::<Vec<_>>().join(", "))
}
