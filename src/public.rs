//! Opt-in compiler-owned public aud v1 modules. The language backend is never
//! called here: Program supplies source layout, Plan supplies executable meaning.
use crate::{artifact::{self, Backend}, diagnostics::{Diagnostic, LoweringError}, llvm, module, native_public,
    plan::{DelayPolicy, Plan}, Result, LANGUAGE_REVISION};
use musicalqlang::ir::{Program, Type};
use std::{fmt::Write, fs, path::{Path, PathBuf}, process::Command};

pub const MAGIC: u32 = 1096107009;
pub const MAX_FRAMES: u32 = 4096;
pub const MAX_STACK_BYTES: usize = 4096;
pub const EXPORTS: [&str; 6] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"];
pub const EVENT_EXPORTS: [&str; 8] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process", "aud_query_events", "aud_process_events"];
/// CL11: the exports of a multichannel module without the event pair (the language's ABI, `docs/abi.md` CH001): it
/// has no `aud_process`, so a host built for one channel fails at symbol lookup instead of misreading the buffers.
pub const CHANNEL_EXPORTS: [&str; 6] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process_channels"];
/// CL15: the exports of a multichannel module with the event pair (the same ABI section).
pub const CHANNEL_EVENT_EXPORTS: [&str; 8] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process_channels", "aud_query_events", "aud_process_channels_events"];

/// Inspect retained object/disassembly bytes without linking, loading, or
/// authorizing admission. Stack totals come from COFF unwind declarations;
/// unavailable diagnostics leave every existing admission gate independent.
pub fn object_diagnostics(object: &[u8], disassembly: &str, context_bookkeeping_bytes: usize) -> String {
    crate::public_object::inspect(object, disassembly, context_bookkeeping_bytes).json()
}

/// The event path reserves 32 extra private bookkeeping bytes. It shares the
/// exact public layout with the six-export module, not its internal stack frame.
pub fn event_frame_bytes(plan: &Plan, layout: &Layout) -> Result<usize> {
    layout.verify(plan)?;
    let frame = layout.frame_bytes.checked_add(32).ok_or("public event frame overflow")?;
    if frame >= MAX_STACK_BYTES { return Err(format!("public event stack frame {frame} must be below {MAX_STACK_BYTES} bytes")); }
    Ok(frame)
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub state_bytes: u32,
    pub fingerprint: u32,
    pub parameter_offset: u32,
    /// Context-derived native bookkeeping bound, including alignment. LLVM's
    /// actual frame is admitted separately from its linked machine/unwind data.
    pub frame_bytes: usize,
    pub storage: Storage,
    pub compact: Option<crate::compact::Context>,
    /// Immutable source eligibility and exact meaning/policy certificate.
    pub completion_binding: Option<crate::completion::Binding>,
}

/// Private context policy. No policy changes the public instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage { Legacy, Compact, Ssa }

/// Explicit LLVM wrapper policy. Existing APIs preserve their emitted bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LlvmOptions {
    pub literals: llvm::Literals,
    pub recompute_copy_pointers: bool,
}

impl Default for LlvmOptions {
    fn default() -> Self { Self { literals: llvm::Literals::Legacy, recompute_copy_pointers: false } }
}

impl Layout {
    pub fn new(program: &Program, plan: &Plan) -> Result<Self> {
        Self::with_storage(program, plan, Storage::Legacy, false)
    }

    /// Derive the exact Plan and Legacy layout of a certified table-free mono
    /// completion effect whose bounded delay taps lower to fixed state slots.
    pub fn for_fixed_delay_completion(program: &Program) -> Result<(Plan, Self)> {
        let plan = Plan::lower_fixed_delay_completion(program)?;
        let layout = Self::from_lowered_plan(program, &plan, Storage::Legacy, true, false)?;
        Ok((plan, layout))
    }

    /// Derive the SSA wrapper layout for the explicit ring-completion route.
    pub fn for_ring_delay_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::ring_completion_with_storage(program, Storage::Ssa)
    }

    /// Derive the Native wrapper layout for the explicit ring-completion route.
    pub fn for_native_ring_delay_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::ring_completion_with_storage(program, Storage::Legacy)
    }

    fn ring_completion_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_ring_delay_completion(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, true, true)?;
        Ok((plan, layout))
    }

    /// Derive an exact LLVM SSA layout for input-free ring completion.
    pub fn for_generator_ring_delay_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::generator_ring_completion_with_storage(program, Storage::Ssa)
    }

    /// Derive an exact Native Legacy layout for input-free ring completion.
    pub fn for_native_generator_ring_delay_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::generator_ring_completion_with_storage(program, Storage::Legacy)
    }

    fn generator_ring_completion_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_generator_ring_delay_completion(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, true, true)?;
        Ok((plan, layout))
    }

    /// Derive the LLVM wrapper layout for a mono effect with tables and rings.
    pub fn for_table_ring_completion_effect(program: &Program) -> Result<(Plan, Self)> {
        Self::table_ring_effect_with_storage(program, Storage::Ssa)
    }

    /// Derive the Native Legacy layout for a mono effect with tables and rings.
    pub fn for_native_table_ring_completion_effect(program: &Program) -> Result<(Plan, Self)> {
        Self::table_ring_effect_with_storage(program, Storage::Legacy)
    }

    fn table_ring_effect_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_table_ring_completion_effect(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, true, true)?;
        Ok((plan, layout))
    }

    /// Derive the LLVM layout for an input-free mono generator with tables and rings.
    pub fn for_table_ring_completion_generator(program: &Program) -> Result<(Plan, Self)> {
        Self::table_ring_generator_with_storage(program, Storage::Ssa)
    }

    /// Derive the Native Legacy layout for an input-free mono generator with tables and rings.
    pub fn for_native_table_ring_completion_generator(program: &Program) -> Result<(Plan, Self)> {
        Self::table_ring_generator_with_storage(program, Storage::Legacy)
    }

    fn table_ring_generator_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_table_ring_completion_generator(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, true, true)?;
        Ok((plan, layout))
    }

    /// Derive the public SSA layout for table-free planar completion.
    pub fn for_planar_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_completion_with_storage(program, Storage::Ssa)
    }

    /// Derive the public Native Legacy layout for table-free planar completion.
    pub fn for_native_planar_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_completion_with_storage(program, Storage::Legacy)
    }

    /// Derive the public LLVM SSA layout for planar immutable-table completion.
    pub fn for_planar_table_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_table_completion_with_storage(program, Storage::Ssa)
    }

    /// Derive the public Native Legacy layout for planar immutable-table completion.
    pub fn for_native_planar_table_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_table_completion_with_storage(program, Storage::Legacy)
    }

    fn planar_table_completion_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_planar_table_completion(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, false, false)?;
        Ok((plan, layout))
    }

    /// Derive the LLVM layout for planar completion with immutable tables and ring histories.
    pub fn for_planar_table_ring_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_table_ring_completion_with_storage(program, Storage::Ssa)
    }

    /// Derive the Native Legacy layout for planar completion with immutable tables and ring histories.
    pub fn for_native_planar_table_ring_completion(program: &Program) -> Result<(Plan, Self)> {
        Self::planar_table_ring_completion_with_storage(program, Storage::Legacy)
    }

    fn planar_table_ring_completion_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_planar_table_ring_completion(program)?;
        let layout = Self::from_lowered_plan(program, &plan, storage, true, true)?;
        Ok((plan, layout))
    }

    fn planar_completion_with_storage(program: &Program, storage: Storage) -> Result<(Plan, Self)> {
        let plan = Plan::lower_planar_completion(program)?;
        let rings = !plan.delays.is_empty();
        let layout = Self::from_lowered_plan(program, &plan, storage, rings, rings)?;
        Ok((plan, layout))
    }

    pub fn new_compact(program: &Program, plan: &Plan) -> Result<Self> {
        Self::with_storage(program, plan, Storage::Compact, false)
    }

    /// Minimal private context for the LLVM block's SSA temporaries.
    pub fn new_ssa(program: &Program, plan: &Plan) -> Result<Self> {
        Self::with_storage(program, plan, Storage::Ssa, false)
    }

    pub(crate) fn for_build(program: &Program, plan: &Plan, storage: Storage, backend: Backend) -> Result<Self> {
        let native_planar_rings = backend == Backend::Native && storage == Storage::Legacy
            && plan.channels.is_some() && !plan.delays.is_empty();
        Self::with_storage(program, plan, storage, native_planar_rings)
    }

    fn with_storage(program: &Program, plan: &Plan, storage: Storage, native_planar_rings: bool) -> Result<Self> {
        let has_delays = !program.delays.is_empty() || !program.delay_writes.is_empty();
        // CL12: a multichannel Program's delays are rings in the instance's own state, in the language's layout
        // (`musicalqlang::ir::Program::state_bytes`, `write_index_word`, `ring_word`): a fifth header word holding
        // the exact state size, the state slots, the parameters, one write-index word per delay, then every
        // delay's history.
        let rings = ring_state(program) || (storage == Storage::Ssa && has_delays && !plan.delays.is_empty());
        if native_planar_rings { crate::completion::require_none(plan)?; }
        if rings && storage != Storage::Ssa && !native_planar_rings { return Err(if program.mono() { PUBLIC_RINGS_NEED_SSA } else { PUBLIC_CHANNELS_NEED_SSA }.into()); }
        if has_delays && storage != Storage::Legacy && !rings {
            return Err("public delay storage layout is unsupported; use the internal mq ABI".into());
        }
        let admitted = lower_with_storage(program, storage)?;
        if module::descriptor(&admitted)? != module::descriptor(plan)? || program.name != plan.name {
            return Err("public Program and Plan differ in exact executable meaning/layout".into());
        }
        Self::from_lowered_plan(program, plan, storage, has_delays, rings)
    }

    // Only called after binding a separate Plan, or immediately after
    // lowering the same Program in this module.
    fn from_lowered_plan(program: &Program, plan: &Plan, storage: Storage, has_delays: bool, rings: bool) -> Result<Self> {
        let header = if rings { 5 } else { 4 };
        let ring_words = if rings { plan.ring_words() } else { 0 };
        let words = (header + plan.state_initial.len() + plan.parameter_initial.len() + ring_words).checked_add(if plan.completion.is_some() { 4 } else { 0 }).ok_or("public completion word overflow")?;
        if rings {
            // The exact size is in header word 4, so the 4095-word bound of the fingerprint's size field does not
            // apply; the language's own bound on a state with delays does.
            if words * 4 > MAX_RING_STATE_BYTES || words * 4 != program.state_bytes() {
                return Err(format!("public ring state of {} bytes exceeds the {MAX_RING_STATE_BYTES}-byte bound or differs from the language's layout", words * 4));
            }
        } else if words >= 4096 { return Err("public layout exceeds the fingerprint word bound".into()); }
        let compact = if storage == Storage::Compact { Some(crate::compact::Context::new(plan)?) } else { None };
        let context_words = if storage == Storage::Ssa { plan.state_initial.len() + 2 + if plan.completion.is_some() { 4 } else { 0 } }
            else { compact.as_ref().map_or(plan.ring_start_word(), |c| c.context_words(plan)) };
        let frame_bytes = ((context_words * 4 + 15) & !15) + 72 + channel_array_bytes(plan);
        if frame_bytes >= MAX_STACK_BYTES {
            if plan.completion.is_some() { return Err(format!("completion data layout frame {frame_bytes} must be below {MAX_STACK_BYTES}; no machine fallback")); }
            return Err(format!("public stack frame {frame_bytes} must be below {MAX_STACK_BYTES} bytes; use the internal mq ABI for this Plan"));
        }
        // Exact pinned public name/layout policy, deliberately not semantic
        // identity. Complete descriptor bytes are separately retained offline.
        let mut hash = 0x811c9dc5u32;
        let mut feed = |bytes: &[u8]| for byte in bytes { hash = (hash ^ u32::from(*byte)).wrapping_mul(0x01000193); };
        feed(program.name.as_bytes());
        // CL11: header word 3 of a multichannel module covers its two channel counts in place of the one-channel
        // input flag, byte for byte as the language's own `module_identity` feeds them, so the language host's
        // `check_identity` accepts the module and a one-channel module of the same layout refuses its state.
        if program.mono() { feed(&[u8::from(program.has_input()), 0]); }
        else { feed(&[0xfc, program.inputs.len() as u8, program.outputs.len() as u8, 0]); }
        for slot in &program.states {
            feed(slot.name.as_bytes());
            feed(&[match slot.initial.ty() { Type::F32 => 1, Type::I32 => 2, Type::Bool => 3 }]);
        }
        feed(&[0xff]);
        for slot in &program.params { feed(slot.name.as_bytes()); feed(&[0]); }
        if plan.completion.is_some() && !rings { feed(&[0xfd,1]); }
        if rings {
            // The language's own identity bytes for delays, so its host's `check_identity` accepts the module.
            feed(&[0xfe]);
            for delay in &program.delays { feed(delay.name.as_bytes()); feed(&[4]); feed(&delay.capacity.to_le_bytes()); }
            if plan.completion.is_some() { feed(&[0xfd,1]); }
        } else if has_delays {
            feed(&[0xfc,1]);
            let mut field = |bytes: &[u8]| -> Result<()> {
                let length = u32::try_from(bytes.len()).map_err(|_| "public delay layout tag field exceeds u32")?;
                feed(&length.to_le_bytes()); feed(bytes); Ok(())
            };
            field(b"mq-public-delay-layout-v1")?;
            field(&(program.delays.len() as u32).to_le_bytes())?;
            let mut base = program.states.len() as u32;
            for delay in &program.delays {
                field(delay.owner.as_bytes())?;
                field(delay.name.as_bytes())?;
                field(&delay.capacity.to_le_bytes())?;
                field(&base.to_le_bytes())?;
                for age in 0..delay.capacity {
                    field(&age.to_le_bytes())?;
                    field(&(base + age).to_le_bytes())?;
                }
                base += delay.capacity;
            }
        }
        let size_field = if rings { EXACT_SIZE_TAG } else { words as u32 };
        let fingerprint = size_field << 20 | ((hash ^ (hash >> 20)) & 0xfffff);
        let completion_binding = if plan.completion.is_some() { Some(crate::completion::Binding::admit(program,plan,storage,fingerprint)?) } else { None };
        Ok(Self { state_bytes: (words * 4) as u32, fingerprint,
            parameter_offset: ((header + plan.state_initial.len()) * 4) as u32, frame_bytes, storage, compact, completion_binding })
    }

    /// CL12: whether header word 3 carries the exact-size tag instead of a word count, as the language's identity
    /// does for a module with delay state. Such a state has a fifth header word holding its size in bytes. An
    /// ordinary layout's size field is at least 4, so the two cannot be confused.
    pub fn exact_size(&self) -> bool { self.fingerprint >> 20 == EXACT_SIZE_TAG }
    /// Header words before the first state slot: 4, or 5 with the exact size.
    pub fn header_words(&self) -> usize { if self.exact_size() { 5 } else { 4 } }

    pub fn context_words(&self, plan: &Plan) -> usize {
        if self.storage == Storage::Ssa { plan.state_initial.len() + 2 + if plan.completion.is_some() { 4 } else { 0 } }
        else { self.compact.as_ref().map_or(plan.ring_start_word(), |c| c.context_words(plan)) }
    }
    pub fn scratch_offset(&self, plan: &Plan, value: usize) -> u32 {
        self.compact.as_ref().map_or_else(|| plan.scratch_offset(value), |c| c.offsets[value])
    }
    pub fn saved_mode_offset(&self, plan: &Plan) -> u32 {
        if self.storage == Storage::Ssa { (plan.state_initial.len() * 4) as u32 }
        else { self.compact.as_ref().map_or_else(|| plan.saved_mode_offset(), |c| c.saved_mode_offset(plan)) }
    }
    pub fn mode_offset(&self, plan: &Plan) -> u32 {
        if self.storage == Storage::Ssa { self.saved_mode_offset(plan) + 4 }
        else { self.compact.as_ref().map_or_else(|| plan.mode_offset(), |c| c.mode_offset(plan)) }
    }

    pub fn completion_offset(&self, plan: &Plan) -> Option<u32> {
        plan.completion.map(|_| {
            ((self.header_words() + plan.state_initial.len() + plan.parameter_initial.len() + plan.ring_words()) * 4) as u32
        })
    }
    pub fn report_offset(&self, plan: &Plan) -> Option<u32> { plan.completion.map(|_| self.mode_offset(plan)+4) }

    pub fn verify_program(&self, program: &Program, plan: &Plan) -> Result<()> {
        self.verify(plan)?;
        let native_planar_rings = self.storage == Storage::Legacy && self.exact_size();
        let expected = if plan.channels.is_some() && plan.completion.is_some() {
            if !plan.tables.is_empty() && !plan.delays.is_empty() && matches!(self.storage, Storage::Legacy | Storage::Ssa) {
                Self::planar_table_ring_completion_with_storage(program, self.storage)?.1
            } else if !plan.tables.is_empty() && matches!(self.storage, Storage::Legacy | Storage::Ssa) {
                Self::planar_table_completion_with_storage(program, self.storage)?.1
            } else {
                Self::planar_completion_with_storage(program, self.storage)?.1
            }
        } else if self.exact_size() && plan.completion.is_some() {
            if !plan.has_input && !plan.tables.is_empty() && matches!(self.storage, Storage::Legacy | Storage::Ssa) {
                Self::table_ring_generator_with_storage(program, self.storage)?.1
            } else if !plan.tables.is_empty() && matches!(self.storage, Storage::Legacy | Storage::Ssa) {
                Self::table_ring_effect_with_storage(program, self.storage)?.1
            } else if plan.has_input {
                Self::ring_completion_with_storage(program, self.storage)?.1
            } else {
                Self::generator_ring_completion_with_storage(program, self.storage)?.1
            }
        } else if self.storage == Storage::Legacy && !self.exact_size()
            && plan.completion.is_some() && !program.delays.is_empty()
        {
            Self::for_fixed_delay_completion(program)?.1
        } else {
            Self::with_storage(program, plan, self.storage, native_planar_rings)?
        };
        if self.state_bytes!=expected.state_bytes || self.fingerprint!=expected.fingerprint || self.parameter_offset!=expected.parameter_offset
            || self.frame_bytes!=expected.frame_bytes || self.completion_binding!=expected.completion_binding {
            return Err("public Program/layout certificate differs".into());
        }
        Ok(())
    }

    pub fn verify(&self, plan: &Plan) -> Result<()> {
        plan.verify()?;
        match (self.storage, &self.compact) {
            (Storage::Legacy | Storage::Ssa, None) => (),
            (Storage::Compact, Some(context)) => context.verify(plan)?,
            _ => return Err("inconsistent public storage policy/certificate".into()),
        }
        match (plan.completion,self.completion_binding.as_ref()) {
            (Some(_),Some(binding)) => binding.verify(plan,self.storage,self.fingerprint)?,
            (None,None) => (),
            _ => return Err("inconsistent public completion eligibility certificate".into()),
        }
        // Both public ring routes use the exact size. Native Legacy scratch
        // supports planar rings directly in the public instance.
        let rings=!plan.delays.is_empty();
        let native_rings = self.storage == Storage::Legacy && (plan.channels.is_some() || plan.completion.is_some());
        if rings && !native_rings && self.storage != Storage::Ssa {
            return Err("public ring delays need SSA storage".into());
        }
        let header=if rings { 5 } else { 4 };
        let words=header+plan.state_initial.len()+plan.parameter_initial.len()+plan.ring_words()+if plan.completion.is_some() { 4 } else { 0 };
        let frame=((self.context_words(plan)*4+15)&!15)+72+channel_array_bytes(plan);
        let (bounded,size_field)=if rings { (words*4<=MAX_RING_STATE_BYTES,EXACT_SIZE_TAG) } else { (words<4096,words as u32) };
        if !bounded || self.state_bytes as usize!=words*4 || self.parameter_offset as usize!=(header+plan.state_initial.len())*4
            || self.fingerprint>>20!=size_field || self.frame_bytes!=frame || frame>=MAX_STACK_BYTES {
            return Err("inconsistent or over-bound public layout/frame".into());
        }
        Ok(())
    }
}

pub struct Artifact {
    pub dll: PathBuf,
    pub object: PathBuf,
    pub plan: Plan,
    pub layout: Layout,
    pub backend: Backend,
}

/// The size field of header word 3 that says "the exact size is in header word 4" (the language's
/// `backend::EXACT_SIZE_TAG`).
pub const EXACT_SIZE_TAG: u32 = 1;
/// The language's bound on a state that holds delays (`musicalqlang::ir::MAX_EXACT_STATE_BYTES`).
pub const MAX_RING_STATE_BYTES: usize = musicalqlang::ir::MAX_EXACT_STATE_BYTES;

/// CL12: whether a Program's public module keeps ring delays in its state: a multichannel Program with a delay.
/// CL14: and a one-channel Program with a delay that the fixed lowering refuses (a delay longer than the state
/// bound, a computed or f32 tap distance). The test is the fixed lowering itself, so a one-channel Program that
/// built before CL14 keeps the fixed lowering, the legacy storage rule and every byte of its layout.
pub fn ring_state(program: &Program) -> bool {
    if program.delays.is_empty() && program.delay_writes.is_empty() { return false; }
    !program.mono() || Plan::lower(program).is_err()
}

/// The Plan a public module is built from: the fixed lowering, or for `ring_state` every delay as a ring.
pub fn lower(program: &Program) -> Result<Plan> {
    lower_with_storage(program, Storage::Legacy)
}

/// Bind the cache's Legacy layout to the Plan just lowered from this Program.
pub(crate) fn prepare_native_table_layout(program: &Program) -> Result<(Plan, Layout)> {
    let plan = lower(program)?;
    let rings = !plan.delays.is_empty();
    if rings && program.mono() { return Err(PUBLIC_RINGS_NEED_SSA.into()); }
    let has_delays = !program.delays.is_empty() || !program.delay_writes.is_empty();
    let layout = Layout::from_lowered_plan(program, &plan, Storage::Legacy, has_delays, rings)?;
    Ok((plan, layout))
}

pub fn lower_with_storage(program: &Program, storage: Storage) -> Result<Plan> {
    select_plan(program, storage).map(|(plan, _)| plan).map_err(LoweringError::legacy)
}

fn select_plan(program: &Program, storage: Storage)
    -> std::result::Result<(Plan, Option<LoweringError>), LoweringError>
{
    if program.delays.is_empty() && program.delay_writes.is_empty() {
        return Plan::lower_checked(program, DelayPolicy::Fixed).map(|plan| (plan, None));
    }
    let fixed_refusal = if storage != Storage::Ssa && program.mono() {
        match Plan::lower_checked(program, DelayPolicy::Fixed) {
            Ok(plan) => return Ok((plan, None)),
            Err(error) => Some(error),
        }
    } else {
        None
    };
    Plan::lower_checked(program, DelayPolicy::RingAlways).map(|plan| (plan, fixed_refusal))
}

/// CL12: zero every ring word (write indexes and histories) of an exact-size state, as preparation and reset must.
/// One loop of plain stores; the function carries "no-builtin-memset", and the build's own audit refuses a module
/// that calls anything. `from` is the block this follows.
fn zero_rings(s: &mut String, plan: &Plan, layout: &Layout, from: &str) {
    let first = layout.header_words() + plan.state_initial.len() + plan.parameter_initial.len();
    writeln!(s, "  %ringbase = getelementptr i32, ptr %state, i64 {first}\n  br label %ringzero\nringzero:\n  %ringi = phi i64 [ 0, %{from} ], [ %ringn, %ringzero ]\n  %ringp = getelementptr i32, ptr %ringbase, i64 %ringi\n  store i32 0, ptr %ringp, align 4\n  %ringn = add nuw i64 %ringi, 1\n  %ringmore = icmp ult i64 %ringn, {}\n  br i1 %ringmore, label %ringzero, label %ringdone\nringdone:", plan.ring_words()).unwrap();
}

/// CL11: `aud_process_channels` keeps its own copy of every channel pointer on its stack, 8 bytes each. Zero for a
/// one-channel Plan, whose declared frame is unchanged.
pub(crate) fn channel_array_bytes(plan: &Plan) -> usize {
    plan.channels.as_ref().map_or(0, |channels| 8 * (channels.inputs as usize + channels.outputs.len()))
}

/// CL14: the one route that builds a one-channel module with ring delays.
pub(crate) const PUBLIC_RINGS_NEED_SSA: &str = "a one-channel public module whose delays the fixed lowering refuses keeps them as rings in its state and needs SSA storage (--backend llvm or llvm-lanes with --public-storage ssa); no fallback";

// CL15 took "and have no event pair" out of this: a multichannel module now has one.
pub(crate) const PUBLIC_CHANNELS_NEED_SSA: &str = "public multichannel modules need SSA storage (--backend llvm or llvm-lanes with --public-storage ssa); no fallback";

/// `placement` for an array of pointers: nonnull, 8-byte aligned, its whole extent in [64 KiB, 2^47] without wrapping.
fn pointer_array_placement(s: &mut String, name: &str, pointer: &str, bytes: u64) {
    writeln!(s, "  %{name}addr = ptrtoint ptr {pointer} to i64\n  %{name}align = and i64 %{name}addr, 7\n  %{name}aligned = icmp eq i64 %{name}align, 0\n  %{name}low = icmp uge i64 %{name}addr, 65536\n  %{name}end = add i64 %{name}addr, {bytes}\n  %{name}high = icmp ule i64 %{name}end, 140737488355328\n  %{name}nooverflow = icmp uge i64 %{name}end, %{name}addr\n  %{name}a = and i1 %{name}aligned, %{name}low\n  %{name}b = and i1 %{name}high, %{name}nooverflow\n  %{name}ok = and i1 %{name}a, %{name}b").unwrap();
}

/// CL11: `aud_process_channels`, the language's multichannel process export (`docs/abi.md`, CH001), around the
/// inlined channel block. Checks in the ABI's order: the state (status 1); the frame count (2); zero frames return
/// 0 without reading either array; the two pointer arrays (3); every channel pointer fetched once, before anything
/// is stored; each channel's placement and its disjointness from the state (3); aliasing (3): every two outputs
/// disjoint, each input and each output identical or disjoint, inputs unchecked against each other.
fn channel_process(s: &mut String, plan: &Plan, layout: &Layout, channels: &crate::plan::Channels,
    recompute_copy_pointers: bool, completion: bool) -> Result<()> {
    let (inputs, outputs) = (channels.inputs as usize, channels.outputs.len());
    s.push_str("\ndefine i32 @aud_process_channels(ptr %state, ptr %inputs, ptr %outputs, i32 %frames) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n");
    // Constant entry-block allocas, as in aud_process: one fixed prolog allocation and no stack probe.
    writeln!(s, "  %context = alloca [{} x i32], align 16\n  %block = alloca [24 x i8], align 8\n  %outarray = alloca [{outputs} x ptr], align 8", layout.context_words(plan)).unwrap();
    if inputs > 0 { writeln!(s, "  %inarray = alloca [{inputs} x ptr], align 8").unwrap(); }
    state_guard(s, layout);
    s.push_str("  %capptr = getelementptr i32, ptr %state, i64 1\n  %capacity = load i32, ptr %capptr, align 4\n  %caplow = icmp uge i32 %capacity, 1\n  %caphigh = icmp ule i32 %capacity, 4096\n  %within = icmp ule i32 %frames, %capacity\n  %ca = and i1 %caplow, %caphigh\n  %framesok = and i1 %ca, %within\n  br i1 %framesok, label %nonempty, label %badframes\nbadframes:\n  ret i32 2\nnonempty:\n  %empty = icmp eq i32 %frames, 0\n  br i1 %empty, label %done, label %arrays\narrays:\n  %frames64 = zext i32 %frames to i64\n  %extent = mul i64 %frames64, 4\n");
    pointer_array_placement(s, "outarr", "%outputs", 8 * outputs as u64);
    if inputs > 0 {
        pointer_array_placement(s, "inarr", "%inputs", 8 * inputs as u64);
        s.push_str("  %arraysok = and i1 %outarrok, %inarrok\n");
    } else { s.push_str("  %arraysok = and i1 %outarrok, true\n"); }
    s.push_str("  br i1 %arraysok, label %fetch, label %badbuffers\nfetch:\n");
    // Every channel pointer is read once, here; later stores cannot change which buffers are used.
    let mut names = Vec::new();
    for (kind, array, count) in [("ic", "%inputs", inputs), ("oc", "%outputs", outputs)] {
        for channel in 0..count {
            writeln!(s, "  %{kind}{channel}slot = getelementptr ptr, ptr {array}, i64 {channel}\n  %{kind}{channel} = load ptr, ptr %{kind}{channel}slot, align 8").unwrap();
            names.push(format!("{kind}{channel}"));
        }
    }
    // Each channel: placement of its first sample, then its whole extent, then disjointness from the state.
    let mut accepted = String::from("true");
    let mut conjunction = 0;
    let mut require = |s: &mut String, condition: String| {
        writeln!(s, "  %chanacc{conjunction} = and i1 {accepted}, {condition}").unwrap();
        accepted = format!("%chanacc{conjunction}");
        conjunction += 1;
    };
    for name in &names {
        placement(s, name, &format!("%{name}"), 4);
        writeln!(s, "  %{name}last = add i64 %{name}addr, %extent\n  %{name}nowrap = icmp uge i64 %{name}last, %{name}addr\n  %{name}user = icmp ule i64 %{name}last, 140737488355328\n  %{name}before = icmp ule i64 %{name}last, %stateaddr\n  %{name}after = icmp uge i64 %{name}addr, %stateend\n  %{name}apart = or i1 %{name}before, %{name}after\n  %{name}c = and i1 %{name}ok, %{name}nowrap\n  %{name}d = and i1 %{name}user, %{name}apart\n  %{name}good = and i1 %{name}c, %{name}d").unwrap();
        require(s, format!("%{name}good"));
    }
    // Every two outputs are disjoint.
    for first in 0..outputs {
        for second in first + 1..outputs {
            writeln!(s, "  %oo{first}_{second}a = icmp ule i64 %oc{first}last, %oc{second}addr\n  %oo{first}_{second}b = icmp ule i64 %oc{second}last, %oc{first}addr\n  %oo{first}_{second} = or i1 %oo{first}_{second}a, %oo{first}_{second}b").unwrap();
            require(s, format!("%oo{first}_{second}"));
        }
    }
    // Each input and each output are one buffer or disjoint.
    for input in 0..inputs {
        for output in 0..outputs {
            writeln!(s, "  %io{input}_{output}same = icmp eq i64 %ic{input}addr, %oc{output}addr\n  %io{input}_{output}a = icmp ule i64 %ic{input}last, %oc{output}addr\n  %io{input}_{output}b = icmp ule i64 %oc{output}last, %ic{input}addr\n  %io{input}_{output}apart = or i1 %io{input}_{output}a, %io{input}_{output}b\n  %io{input}_{output} = or i1 %io{input}_{output}same, %io{input}_{output}apart").unwrap();
            require(s, format!("%io{input}_{output}"));
        }
    }
    writeln!(s, "  br i1 {accepted}, label %execute, label %badbuffers\nbadbuffers:\n  ret i32 3\nexecute:").unwrap();
    let header = layout.header_words();
    for slot in 0..plan.state_initial.len() {
        writeln!(s, "  %pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %old{slot} = load i32, ptr %pub{slot}, align 4\n  %ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  store i32 %old{slot}, ptr %ctx{slot}, align 4", header + slot).unwrap();
    }
    // The block's two pointers name this function's own copies of the channel pointers.
    for channel in 0..inputs {
        writeln!(s, "  %inarray{channel} = getelementptr ptr, ptr %inarray, i64 {channel}\n  store ptr %ic{channel}, ptr %inarray{channel}, align 8").unwrap();
    }
    for channel in 0..outputs {
        writeln!(s, "  %outarray{channel} = getelementptr ptr, ptr %outarray, i64 {channel}\n  store ptr %oc{channel}, ptr %outarray{channel}, align 8").unwrap();
    }
    writeln!(s, "  %params = getelementptr i8, ptr %state, i64 {}\n  store ptr {}, ptr %block, align 8\n  %outfield = getelementptr i8, ptr %block, i64 8\n  store ptr %outarray, ptr %outfield, align 8\n  %framesfield = getelementptr i8, ptr %block, i64 16\n  store i32 %frames, ptr %framesfield, align 4\n  %rateptr = getelementptr i32, ptr %state, i64 2\n  %ratebits = load i32, ptr %rateptr, align 4\n  %ratefield = getelementptr i8, ptr %block, i64 20\n  store i32 %ratebits, ptr %ratefield, align 4\n  call void @mq_public_body_v1(ptr %context, ptr %params, ptr %block) strictfp",
        layout.parameter_offset, if inputs > 0 { "%inarray" } else { "null" }).unwrap();
    // `copy_out`, with the state slots after this layout's header (4 words, or 5 with the exact size). The ring
    // words are not copied: the body reads and writes them in the state itself.
    for slot in 0..plan.state_initial.len() {
        let (context, public) = if recompute_copy_pointers {
            writeln!(s, "  %copy_ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  %copy_pub{slot} = getelementptr i32, ptr %state, i64 {}", header + slot).unwrap();
            (format!("%copy_ctx{slot}"), format!("%copy_pub{slot}"))
        } else { (format!("%ctx{slot}"), format!("%pub{slot}")) };
        writeln!(s, "  %next{slot} = load i32, ptr {context}, align 4\n  store i32 %next{slot}, ptr {public}, align 4").unwrap();
    }
    if completion { publish_completion(s, plan, layout)?; }
    s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChannelEventMode { Ordinary, CallbackFp, Completion }

/// CL15: the event pair of a multichannel module: `aud_query_events`, as a one-channel module's, and
/// `aud_process_channels_events` (the language's ABI, `docs/abi.md`, CH001), appended to the six-export text `s`.
/// The checks run in the ABI's order: the state (status 1); the frame count (2); the event list (4): its count, and
/// with `count > 0` its placement, its disjointness from the state and every record, as `public_events` checks them
/// for one channel; zero frames return 0 without reading either array; the arrays, every channel and the aliasing
/// rules (3), which are the very text of `aud_process_channels`, taken from `s` as `public_events` takes
/// `aud_process`'s; and last, with `count > 0`, the event list against every output channel (4). It may overlap an
/// input. The segment loop is `public_events`'s: events at a segment's first frame are applied in array order, then
/// the body runs to the next event's frame. Before each segment every channel pointer in this function's own two
/// arrays is moved to the segment's first frame.
fn channel_events(plan: &Plan, layout: &Layout, mut s: String, recompute_copy_pointers: bool,
    mode: ChannelEventMode) -> Result<String> {
    if mode != ChannelEventMode::Completion { crate::completion::require_none(plan)?; }
    let callback_fp = mode == ChannelEventMode::CallbackFp;
    let channels = plan.channels.as_ref().ok_or("public channel events were asked for a one-channel Plan")?;
    let (inputs, outputs) = (channels.inputs as usize, channels.outputs.len());
    let parameters = plan.parameter_initial.len();
    // The buffer checks of `aud_process_channels`, from its `arrays` label to the branch that accepts the call. Any
    // change of that emitter's shape fails here instead of losing a check.
    let process = s.rfind("\ndefine i32 @aud_process_channels(").ok_or("missing public channel process definition")?;
    let body = &s[process..];
    let start = body.find("arrays:\n").ok_or("missing public channel array checks")?;
    let end = body[start..].find("execute:\n").ok_or("missing public channel execute label")? + start + "execute:\n".len();
    let checks = body[start..end].strip_suffix("label %execute, label %badbuffers\nbadbuffers:\n  ret i32 3\nexecute:\n")
        .ok_or("public channel checks end in an unexpected branch")?.to_owned();

    crate::public_events::query(&mut s);
    s.push_str("\ndefine i32 @aud_process_channels_events(ptr %state, ptr %inputs, ptr %outputs, i32 %frames, ptr %events, i32 %count) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n");
    writeln!(s, "  %context = alloca [{} x i32], align 16\n  %block = alloca [24 x i8], align 8\n  %outarray = alloca [{outputs} x ptr], align 8", layout.context_words(plan)).unwrap();
    if inputs > 0 { writeln!(s, "  %inarray = alloca [{inputs} x ptr], align 8").unwrap(); }
    state_guard(&mut s, layout);
    // Statuses 2 and 4, and zero frames. A zero-frame call with events is refused: no record's offset is below 0.
    crate::public_events::limits(&mut s, "arrays");
    crate::public_events::event_extent(&mut s);
    s.push_str("  %ea = and i1 %eventsok, %eventnooverflow\n  %eb = and i1 %eventhigh, %eventstateok\n  %eventplacementok = and i1 %ea, %eb\n  br i1 %eventplacementok, label %preflight_start, label %badevents\n");
    crate::public_events::record_preflight(&mut s, parameters, "arrays");
    // Status 3: the arrays, the fetch, every channel, the aliasing rules.
    s.push_str(&checks);
    s.push_str("label %channels_ok, label %badbuffers\nbadbuffers:\n  ret i32 3\nchannels_ok:\n  br i1 %noevents, label %execute, label %event_outputs\nevent_outputs:\n");
    // Status 4, last: the event list is disjoint from every output channel. Its extent is formed again here: the
    // block that formed it first does not lead to every path into this one.
    s.push_str("  %evoaddr = ptrtoint ptr %events to i64\n  %evocount = zext i32 %count to i64\n  %evobytes = mul i64 %evocount, 12\n  %evoend = add i64 %evoaddr, %evobytes\n");
    let mut apart = String::from("true");
    for channel in 0..outputs {
        writeln!(s, "  %evo{channel}before = icmp ule i64 %evoend, %oc{channel}addr\n  %evo{channel}after = icmp uge i64 %evoaddr, %oc{channel}last\n  %evo{channel} = or i1 %evo{channel}before, %evo{channel}after\n  %evoall{channel} = and i1 {apart}, %evo{channel}").unwrap();
        apart = format!("%evoall{channel}");
    }
    writeln!(s, "  br i1 {apart}, label %execute, label %badevents\nexecute:").unwrap();
    if callback_fp { llvm::install_block_fp(&mut s, layout.saved_mode_offset(plan)); }
    let header = layout.header_words();
    for slot in 0..plan.state_initial.len() {
        writeln!(s, "  %pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %old{slot} = load i32, ptr %pub{slot}, align 4\n  %ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  store i32 %old{slot}, ptr %ctx{slot}, align 4", header + slot).unwrap();
    }
    for channel in 0..inputs { writeln!(s, "  %inarray{channel} = getelementptr ptr, ptr %inarray, i64 {channel}").unwrap(); }
    for channel in 0..outputs { writeln!(s, "  %outarray{channel} = getelementptr ptr, ptr %outarray, i64 {channel}").unwrap(); }
    writeln!(s, "  %params = getelementptr i8, ptr %state, i64 {}\n  store ptr {}, ptr %block, align 8\n  %outfield = getelementptr i8, ptr %block, i64 8\n  store ptr %outarray, ptr %outfield, align 8\n  %framesfield = getelementptr i8, ptr %block, i64 16\n  %rateptr = getelementptr i32, ptr %state, i64 2\n  %ratebits = load i32, ptr %rateptr, align 4\n  %ratefield = getelementptr i8, ptr %block, i64 20\n  store i32 %ratebits, ptr %ratefield, align 4\n  br label %segment_start",
        layout.parameter_offset, if inputs > 0 { "%inarray" } else { "null" }).unwrap();
    crate::public_events::segments(&mut s, parameters);
    // The body reads this function's own two pointer arrays; each entry is moved to the segment's first frame.
    for channel in 0..inputs {
        writeln!(s, "  %inseg{channel} = getelementptr float, ptr %ic{channel}, i64 %start64\n  store ptr %inseg{channel}, ptr %inarray{channel}, align 8").unwrap();
    }
    for channel in 0..outputs {
        writeln!(s, "  %outseg{channel} = getelementptr float, ptr %oc{channel}, i64 %start64\n  store ptr %outseg{channel}, ptr %outarray{channel}, align 8").unwrap();
    }
    if callback_fp {
        crate::public_events::segment_call_with_body(&mut s, llvm::CALLBACK_FP_BODY);
        s.push_str(llvm::RESTORE_BLOCK_FP);
    } else {
        crate::public_events::segment_call(&mut s);
    }
    copy_out(&mut s, plan, header, recompute_copy_pointers);
    if mode == ChannelEventMode::Completion { publish_completion(&mut s, plan, layout)?; }
    s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    Ok(s)
}

pub(crate) fn placement(s: &mut String, name: &str, pointer: &str, bytes: u64) {
    writeln!(s, "  %{name}addr = ptrtoint ptr {pointer} to i64\n  %{name}align = and i64 %{name}addr, 3\n  %{name}aligned = icmp eq i64 %{name}align, 0\n  %{name}low = icmp uge i64 %{name}addr, 65536\n  %{name}end = add i64 %{name}addr, {bytes}\n  %{name}high = icmp ule i64 %{name}end, 140737488355328\n  %{name}nooverflow = icmp uge i64 %{name}end, %{name}addr\n  %{name}a = and i1 %{name}aligned, %{name}low\n  %{name}b = and i1 %{name}high, %{name}nooverflow\n  %{name}ok = and i1 %{name}a, %{name}b").unwrap();
}

pub(crate) fn state_guard(s: &mut String, layout: &Layout) {
    placement(s, "state", "%state", u64::from(layout.state_bytes));
    s.push_str("  br i1 %stateok, label %header, label %invalid\ninvalid:\n  ret i32 1\nheader:\n");
    let next = if layout.exact_size() { "sizecheck" } else { "ready" };
    writeln!(s, "  %magic = load i32, ptr %state, align 4\n  %tagptr = getelementptr i32, ptr %state, i64 3\n  %tag = load i32, ptr %tagptr, align 4\n  %magiceq = icmp eq i32 %magic, {MAGIC}\n  %tageq = icmp eq i32 %tag, {}\n  %headercap = getelementptr i32, ptr %state, i64 1\n  %hc = load i32, ptr %headercap, align 4\n  %hclow = icmp uge i32 %hc, 1\n  %hchigh = icmp ule i32 %hc, 4096\n  %headerrate = getelementptr i32, ptr %state, i64 2\n  %hr = load i32, ptr %headerrate, align 4\n  %hrlow = icmp uge i32 %hr, {}\n  %hrhigh = icmp ule i32 %hr, {}\n  %ha = and i1 %magiceq, %tageq\n  %hb = and i1 %hclow, %hchigh\n  %hd = and i1 %hrlow, %hrhigh\n  %he = and i1 %ha, %hb\n  %prepared = and i1 %he, %hd\n  br i1 %prepared, label %{}, label %invalid\n{}:", layout.fingerprint,8000.0f32.to_bits(),192000.0f32.to_bits(), next, next).unwrap();
    if layout.exact_size() {
        // CL12: a state with rings also carries its exact size, in header word 4, as the language's modules do.
        writeln!(s, "  %sizeptr = getelementptr i32, ptr %state, i64 4\n  %sizeword = load i32, ptr %sizeptr, align 4\n  %sized = icmp eq i32 %sizeword, {}\n  br i1 %sized, label %ready, label %invalid\nready:", layout.state_bytes).unwrap();
    }
}

fn stores(s: &mut String, offset: usize, words: &[u32], prefix: &str) {
    for (i, word) in words.iter().enumerate() {
        writeln!(s, "  %{prefix}{i} = getelementptr i32, ptr %state, i64 {}\n  store i32 {word}, ptr %{prefix}{i}, align 4", offset + i).unwrap();
    }
}

pub fn emit_llvm(plan: &Plan, layout: &Layout) -> Result<String> {
    emit_llvm_with_literals(plan, layout, llvm::Literals::Legacy)
}

/// Explicit exact-word literal interning requires the proven SSA context.
pub fn emit_llvm_with_literals(plan: &Plan, layout: &Layout, literals: llvm::Literals) -> Result<String> {
    emit_llvm_with_options(plan, layout, LlvmOptions { literals, ..LlvmOptions::default() })
}

/// Shorten copy-in pointer lifetimes without changing the audio body/context.
pub fn emit_llvm_with_options(plan: &Plan, layout: &Layout, options: LlvmOptions) -> Result<String> { emit_llvm_inner(plan, layout, options, false) }

/// CL19 (Claude): `emit_llvm_with_options`, with tables admitted on the SSA route when `tables` is set (the public
/// table factory, `build_tables`).
fn emit_llvm_inner(plan: &Plan, layout: &Layout, options: LlvmOptions, tables: bool) -> Result<String> {
    if tables && layout.storage != Storage::Ssa { return Err(PUBLIC_TABLES_NEED_SSA.into()); }
    if plan.channels.is_some() {
        // CL11: a multichannel public module is the SSA wrapper around the channel block.
        crate::native::require_public_channels_with(plan, tables)?;
        if layout.storage != Storage::Ssa { return Err(PUBLIC_CHANNELS_NEED_SSA.into()); }
    } else { crate::native::require_public_mono_with(plan, layout.storage == Storage::Ssa, tables)?; }
    layout.verify(plan)?;
    let literals = options.literals;
    if options.recompute_copy_pointers && layout.storage != Storage::Ssa {
        return Err("recomputed public pointers require LLVM SSA storage; no fallback".into());
    }
    if layout.storage == Storage::Compact { return Err("compact public storage requires native; LLVM compact is unsupported".into()); }
    if literals == llvm::Literals::Interned && layout.storage != Storage::Ssa {
        return Err("interned public LLVM literals require SSA storage; no fallback".into());
    }
    let original = if layout.storage == Storage::Ssa { llvm::emit_ssa_block_with(plan, literals, tables)? } else { llvm::emit(plan)? };
    wrap_llvm(plan, layout, options, &original, false)
}

/// CL06 (Claude; ported in CL08): an `llvm-lanes` kernel as the body of the SSA wrapper, every byte of the wrapper
/// as for `llvm`. The kernel keeps one opaque literal per bit pattern itself, so interned literals do not apply;
/// SSE2 only.
pub fn emit_lanes_with_options(plan: &Plan, layout: &Layout, lanes: crate::lanes::Options, options: LlvmOptions) -> Result<String> { emit_lanes_inner(plan, layout, lanes, options, false) }

fn emit_lanes_inner(plan: &Plan, layout: &Layout, lanes: crate::lanes::Options, options: LlvmOptions, tables: bool) -> Result<String> {
    // CL13: a channel Plan's lanes kernel is the body of the multichannel wrapper, with any rings in the state.
    // CL14: a one-channel Plan may bring rings too, on this SSA route.
    if plan.channels.is_some() { crate::native::require_public_channels_with(plan, tables)?; } else { crate::native::require_public_mono_with(plan, layout.storage == Storage::Ssa, tables)?; }
    layout.verify(plan)?;
    if layout.storage != Storage::Ssa { return Err("public llvm-lanes requires SSA storage; no fallback".into()); }
    if options.literals != llvm::Literals::Legacy { return Err("public llvm-lanes keeps its own literals; interned literals do not apply".into()); }
    let (original, _) = crate::llvm_lanes::emit_public_body_with(plan, lanes, tables)?;
    wrap_llvm(plan, layout, options, &original, false)
}

/// CL06: the event pair around the same `llvm-lanes` body.
pub fn emit_lanes_with_events_and_options(plan: &Plan, layout: &Layout, lanes: crate::lanes::Options, options: LlvmOptions) -> Result<String> { emit_lanes_events_inner(plan, layout, lanes, options, false) }

fn emit_lanes_events_inner(plan: &Plan, layout: &Layout, lanes: crate::lanes::Options, options: LlvmOptions, tables: bool) -> Result<String> {
    if lanes.pack_outputs { return Err("packed output lanes require the six-export public ABI".into()); }
    // CL15: a channel Plan gets the multichannel event pair around the same lanes body.
    if plan.channels.is_some() {
        event_frame_bytes(plan, layout)?;
        return channel_events(plan, layout, emit_lanes_inner(plan, layout, lanes, options, tables)?,
            options.recompute_copy_pointers, ChannelEventMode::Ordinary);
    }
    crate::native::require_public_mono_with(plan, layout.storage == Storage::Ssa, tables)?;
    event_frame_bytes(plan, layout)?;
    crate::public_events::emit(plan, layout, emit_lanes_inner(plan, layout, lanes, options, tables)?, options.recompute_copy_pointers)
}

/// Private ordinary Legacy composition preview. Builders/loaders remain closed.
pub(crate) fn emit_completion_legacy(plan: &Plan, layout: &Layout) -> Result<String> {
    let body = llvm::emit_completion_body(plan, layout)?;
    let queries = crate::completion_queries::llvm(plan, layout)?;
    wrap_completion(plan, layout, &body, &queries)
}

pub(crate) fn emit_completion_legacy_effect(plan: &Plan, layout: &Layout, events: bool,
    profile: crate::completion_body::Profile) -> Result<String> {
    if !plan.has_input || plan.channels.is_some() {
        return Err("public LLVM completion effect requires a mono input and output".into());
    }
    emit_mono_completion(plan, layout, events, profile)
}

pub(crate) fn emit_mono_completion(plan: &Plan, layout: &Layout, events: bool,
    profile: crate::completion_body::Profile) -> Result<String> {
    let body = llvm::emit_completion_effect_body(plan, layout, profile)?;
    wrap_mono_completion(plan, layout, events, profile, &body)
}

pub(crate) fn emit_mono_completion_with_carried_cursors(
    plan: &Plan,
    layout: &Layout,
    events: bool,
    profile: crate::completion_body::Profile,
) -> Result<String> {
    let body = llvm::emit_ring_generator_body_with_carried_cursors(plan, layout, profile)?;
    wrap_mono_completion(plan, layout, events, profile, &body)
}

fn wrap_mono_completion(plan: &Plan, layout: &Layout, events: bool,
    profile: crate::completion_body::Profile, body: &str) -> Result<String> {
    let queries = crate::completion_queries::llvm_for_public(plan, layout, profile)?;
    let ordinary = wrap_completion(plan, layout, body, &queries)?;
    if events {
        crate::public_events::emit_completion(plan, layout, ordinary, profile)
    } else {
        Ok(ordinary)
    }
}

pub(crate) fn emit_planar_completion(plan: &Plan, layout: &Layout, events: bool,
    profile: crate::completion_body::Profile) -> Result<String> {
    let body = llvm::emit_completion_effect_body(plan, layout, profile)?;
    wrap_planar_completion(plan, layout, events, profile, &body)
}

pub(crate) fn emit_planar_table_ring_completion_with_span(
    plan: &Plan,
    layout: &Layout,
    events: bool,
    prepare_tap: bool,
) -> Result<String> {
    let body = llvm::emit_planar_table_ring_body_with_span(plan, layout, prepare_tap)?;
    wrap_planar_completion(plan, layout, events, crate::completion_body::Profile::PlanarTableRings, &body)
}

fn wrap_planar_completion(plan: &Plan, layout: &Layout, events: bool,
    profile: crate::completion_body::Profile, body: &str) -> Result<String> {
    let queries = crate::completion_queries::llvm_for_public(plan, layout, profile)?;
    let ordinary = wrap_completion(plan, layout, body, &queries)?;
    if events {
        event_frame_bytes(plan, layout)?;
        channel_events(plan, layout, ordinary, false, ChannelEventMode::Completion)
    } else {
        Ok(ordinary)
    }
}

fn wrap_completion(plan: &Plan, layout: &Layout, body: &str, queries: &str) -> Result<String> {
    let mut s = wrap_llvm(plan, layout, LlvmOptions::default(), body, true)?;
    let queries = queries.strip_prefix("target triple = \"x86_64-pc-windows-msvc\"\n\n")
        .ok_or("completion query module prefix differs")?;
    s.push_str(queries);
    Ok(s)
}

fn wrap_llvm(plan: &Plan, layout: &Layout, options: LlvmOptions, original: &str, completion: bool) -> Result<String> {
    // CL11: a channel Plan's body is the channel block; it reaches here only through the SSA route.
    if plan.channels.is_some() && layout.storage != Storage::Ssa { return Err(PUBLIC_CHANNELS_NEED_SSA.into()); }
    // CL14: so does a one-channel Plan with rings, which the body reads and writes in the public state.
    if !plan.delays.is_empty() && layout.storage != Storage::Ssa { return Err(PUBLIC_RINGS_NEED_SSA.into()); }
    let entry = if completion { "define void @c035_completion_body" } else if plan.channels.is_some() { "define void @mq_process_channels_v1" } else { "define void @mq_process_v1" };
    let block = original.find(entry).ok_or("internal LLVM block boundary missing")?;
    // Keep the historical None boundary byte-for-byte; Some uses its explicit body.
    let declarations = if completion { block } else if layout.storage == Storage::Ssa { block - 1 }
        else { original.find("define float @mq_tick_v1").ok_or("internal LLVM declaration boundary missing")? };
    let mut s = original[..declarations].to_owned();
    let body = original[block..].replacen(entry, "define internal void @mq_public_body_v1", 1)
        .replacen(" strictfp nounwind uwtable ", " alwaysinline strictfp nounwind uwtable ", 1);
    s.push_str(&body);
    s.push_str("\ndefine i32 @aud_query(ptr %out, i32 %bytes) nounwind uwtable {\nentry:\n");
    placement(&mut s, "query", "%out", 48);
    s.push_str("  %enough = icmp uge i32 %bytes, 48\n  %ok = and i1 %queryok, %enough\n  br i1 %ok, label %write, label %invalid\ninvalid:\n  ret i32 1\nwrite:\n");
    // Words 5 and 6 are the input and output channel counts; a one-channel module writes what it always wrote.
    let (input_count, output_count) = plan.channels.as_ref().map_or((u32::from(plan.has_input), 1), |c| (c.inputs, c.outputs.len() as u32));
    for (i, word) in [1,48,layout.state_bytes,4,plan.parameter_initial.len() as u32,input_count,output_count,4096,0,0,8000,192000].iter().enumerate() {
        writeln!(s, "  %q{i} = getelementptr i32, ptr %out, i64 {i}\n  store i32 {word}, ptr %q{i}, align 4").unwrap();
    }
    // Selected SSA lifecycle stores must not become external memset calls.
    // Keep all instructions and the legacy headers exact; the object helper
    // gate still verifies the actual lowering rather than trusting this hint.
    let initializer_attribute = if layout.storage == Storage::Ssa { " \"no-builtin-memset\"" } else { "" };
    writeln!(s, "  ret i32 0\n}}\n\ndefine i32 @aud_prepare(ptr %state, i32 %bytes, float %rate, i32 %capacity) nounwind uwtable{initializer_attribute} {{\nentry:").unwrap();
    placement(&mut s, "state", "%state", u64::from(layout.state_bytes));
    writeln!(s, "  %enough = icmp uge i32 %bytes, {}\n  %caplow = icmp uge i32 %capacity, 1\n  %caphigh = icmp ule i32 %capacity, 4096\n  %ratebits = bitcast float %rate to i32\n  %ratelow = icmp uge i32 %ratebits, {}\n  %ratehigh = icmp ule i32 %ratebits, {}\n  %a = and i1 %stateok, %enough\n  %b = and i1 %caplow, %caphigh\n  %c = and i1 %ratelow, %ratehigh\n  %d = and i1 %a, %b\n  %ok = and i1 %c, %d\n  br i1 %ok, label %write, label %invalid\ninvalid:\n  ret i32 1\nwrite:\n  store i32 {MAGIC}, ptr %state, align 4\n  %cap = getelementptr i32, ptr %state, i64 1\n  store i32 %capacity, ptr %cap, align 4\n  %rateptr = getelementptr i32, ptr %state, i64 2\n  store i32 %ratebits, ptr %rateptr, align 4\n  %tag = getelementptr i32, ptr %state, i64 3\n  store i32 {}, ptr %tag, align 4", layout.state_bytes,8000.0f32.to_bits(),192000.0f32.to_bits(),layout.fingerprint).unwrap();
    let header = layout.header_words();
    if layout.exact_size() { stores(&mut s,4,&[layout.state_bytes],"size"); }
    stores(&mut s,header,&plan.state_initial,"s");
    stores(&mut s,header+plan.state_initial.len(),&plan.parameter_initial,"p");
    if completion { clear_completion(&mut s, plan, layout)?; }
    if layout.exact_size() { zero_rings(&mut s, plan, layout, "write"); }
    s.push_str("  ret i32 0\n}\n");
    for release in [false,true] {
        writeln!(s, "\ndefine i32 @{}(ptr %state) nounwind uwtable{} {{\nentry:",if release {"aud_release"}else{"aud_reset"},if release {""}else{initializer_attribute}).unwrap();
        state_guard(&mut s,layout);
        if release { s.push_str("  store i32 0, ptr %state, align 4\n"); } else {
            stores(&mut s,header,&plan.state_initial,"s");
            if completion { clear_completion(&mut s, plan, layout)?; }
            if layout.exact_size() { zero_rings(&mut s, plan, layout, "ready"); }
        }
        s.push_str("  ret i32 0\n}\n");
    }
    s.push_str("\ndefine i32 @aud_set_param(ptr %state, i32 %index, float %value) nounwind uwtable {\nentry:\n");
    state_guard(&mut s,layout);
    writeln!(s,"  %indexok = icmp ult i32 %index, {}\n  br i1 %indexok, label %write, label %badindex\nbadindex:\n  ret i32 2\nwrite:\n  %index64 = zext i32 %index to i64\n  %params = getelementptr i8, ptr %state, i64 {}\n  %destination = getelementptr i32, ptr %params, i64 %index64\n  %bits = bitcast float %value to i32\n  store i32 %bits, ptr %destination, align 4\n  ret i32 0\n}}",plan.parameter_initial.len(),layout.parameter_offset).unwrap();
    if let Some(channels) = &plan.channels {
        // CL11: a multichannel module has `aud_process_channels` and no `aud_process`.
        channel_process(&mut s, plan, layout, channels, options.recompute_copy_pointers, completion)?;
        return Ok(s);
    }
    s.push_str("\ndefine i32 @aud_process(ptr %state, ptr %input, ptr %output, i32 %frames) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n");
    // Constant entry-block allocas become one fixed prolog allocation. In a
    // conditional block LLVM O0 treats them as dynamic and emits __chkstk.
    writeln!(s,"  %context = alloca [{} x i32], align 16\n  %block = alloca [24 x i8], align 8",layout.context_words(plan)).unwrap();
    state_guard(&mut s,layout);
    s.push_str("  %capptr = getelementptr i32, ptr %state, i64 1\n  %capacity = load i32, ptr %capptr, align 4\n  %caplow = icmp uge i32 %capacity, 1\n  %caphigh = icmp ule i32 %capacity, 4096\n  %within = icmp ule i32 %frames, %capacity\n  %ca = and i1 %caplow, %caphigh\n  %framesok = and i1 %ca, %within\n  br i1 %framesok, label %nonempty, label %badframes\nbadframes:\n  ret i32 2\nnonempty:\n  %empty = icmp eq i32 %frames, 0\n  br i1 %empty, label %done, label %buffers\nbuffers:\n  %frames64 = zext i32 %frames to i64\n  %extent = mul i64 %frames64, 4\n");
    // Static minimum checks plus dynamically bounded complete extents.
    placement(&mut s,"output","%output",4);
    s.push_str("  %outend = add i64 %outputaddr, %extent\n  %outnooverflow = icmp uge i64 %outend, %outputaddr\n  %outuser = icmp ule i64 %outend, 140737488355328\n  %outbefore = icmp ule i64 %outend, %stateaddr\n  %outafter = icmp uge i64 %outputaddr, %stateend\n  %outdisjoint = or i1 %outbefore, %outafter\n  %oa = and i1 %outputok, %outnooverflow\n  %ob = and i1 %outuser, %outdisjoint\n  %outok = and i1 %oa, %ob\n");
    if plan.has_input {
        placement(&mut s,"input","%input",4);
        s.push_str("  %inend = add i64 %inputaddr, %extent\n  %innooverflow = icmp uge i64 %inend, %inputaddr\n  %inuser = icmp ule i64 %inend, 140737488355328\n  %inbefore = icmp ule i64 %inend, %stateaddr\n  %inafter = icmp uge i64 %inputaddr, %stateend\n  %indisjoint = or i1 %inbefore, %inafter\n  %ia = and i1 %inputok, %innooverflow\n  %ib = and i1 %inuser, %indisjoint\n  %inok = and i1 %ia, %ib\n  %exactalias = icmp eq i64 %inputaddr, %outputaddr\n  %ibeforeo = icmp ule i64 %inend, %outputaddr\n  %obeforei = icmp ule i64 %outend, %inputaddr\n  %separate = or i1 %ibeforeo, %obeforei\n  %aliasok = or i1 %exactalias, %separate\n  %both = and i1 %inok, %outok\n  %buffersok = and i1 %both, %aliasok\n");
    } else { s.push_str("  %buffersok = and i1 %outok, true\n"); }
    s.push_str("  br i1 %buffersok, label %execute, label %badbuffers\nbadbuffers:\n  ret i32 3\nexecute:\n");
    for slot in 0..plan.state_initial.len() {
        // CL14: the state slots follow this layout's header: 4 words, or 5 when the state holds rings.
        writeln!(s,"  %pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %old{slot} = load i32, ptr %pub{slot}, align 4\n  %ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  store i32 %old{slot}, ptr %ctx{slot}, align 4",header+slot).unwrap();
    }
    writeln!(s,"  %params = getelementptr i8, ptr %state, i64 {}\n  store ptr %input, ptr %block, align 8\n  %outfield = getelementptr i8, ptr %block, i64 8\n  store ptr %output, ptr %outfield, align 8\n  %framesfield = getelementptr i8, ptr %block, i64 16\n  store i32 %frames, ptr %framesfield, align 4\n  %rateptr = getelementptr i32, ptr %state, i64 2\n  %ratebits = load i32, ptr %rateptr, align 4\n  %ratefield = getelementptr i8, ptr %block, i64 20\n  store i32 %ratebits, ptr %ratefield, align 4\n  call void @mq_public_body_v1(ptr %context, ptr %params, ptr %block) strictfp",layout.parameter_offset).unwrap();
    copy_out(&mut s, plan, header, options.recompute_copy_pointers);
    if completion {
        publish_completion(&mut s, plan, layout)?;
    }
    s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    Ok(s)
}

pub(crate) fn publish_completion(s: &mut String, plan: &Plan, layout: &Layout) -> Result<()> {
    let source = layout.report_offset(plan).ok_or("private completion report absent")?;
    let destination = layout.completion_offset(plan).ok_or("public completion report absent")?;
    for word in 0..4 {
        writeln!(s, "  %completion_src{word} = getelementptr i8, ptr %context, i64 {}\n  %completion_word{word} = load i32, ptr %completion_src{word}, align 4\n  %completion_dst{word} = getelementptr i8, ptr %state, i64 {}\n  store i32 %completion_word{word}, ptr %completion_dst{word}, align 4", source + word * 4, destination + word * 4).unwrap();
    }
    Ok(())
}

fn clear_completion(s: &mut String, plan: &Plan, layout: &Layout) -> Result<()> {
    let offset = layout.completion_offset(plan).ok_or("public completion report absent")?;
    stores(s, offset as usize / 4, &[0; 4], "completion_clear");
    Ok(())
}

#[cfg(test)]
#[path = "../tests/support/c036_wrapper.rs"]
mod completion_wrapper_tests;

// Derived copy-in addresses otherwise stay live across the inlined audio body.
// Recompute only on the successful copy-out path, from the same immutable bases.
// CL14 (Claude): the state slots follow `header` words: 4, or 5 when the state holds rings. The ring words are not
// copied: the body reads and writes them in the state itself.
pub(crate) fn copy_out(s: &mut String, plan: &Plan, header: usize, recompute: bool) {
    for slot in 0..plan.state_initial.len() {
        let (context, public) = if recompute {
            writeln!(s, "  %copy_ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  %copy_pub{slot} = getelementptr i32, ptr %state, i64 {}", header + slot).unwrap();
            (format!("%copy_ctx{slot}"), format!("%copy_pub{slot}"))
        } else { (format!("%ctx{slot}"), format!("%pub{slot}")) };
        writeln!(s, "  %next{slot} = load i32, ptr {context}, align 4\n  store i32 %next{slot}, ptr {public}, align 4").unwrap();
    }
}

fn run(name: &str, args: &[String], log: &mut String) -> Result<String> {
    let tool=artifact::tool(name);
    writeln!(log,"{} {args:?}",tool.display()).unwrap();
    let mut command=Command::new(tool); command.args(args);
    for key in ["CCC_OVERRIDE_OPTIONS","LINK","_LINK_"] {command.env_remove(key);}
    let output=command.output().map_err(|e|{writeln!(log,"spawn failed: {e}").unwrap();format!("{name}: {e}")})?;
    let text=format!("{}{}",String::from_utf8_lossy(&output.stdout),String::from_utf8_lossy(&output.stderr));
    writeln!(log,"status={}\n{text}",output.status).unwrap();
    if !output.status.success(){return Err(format!("{name} failed: {text}"));} Ok(text)
}

pub fn build(program: &Program, backend: Backend, directory: &Path, opt: u8) -> Result<Artifact> {
    build_with_options(program, backend, directory, opt, false, Storage::Legacy)
}

/// Opt in to the pinned host's direct event and single-slice in-place APIs.
pub fn build_with_events(program: &Program, backend: Backend, directory: &Path, opt: u8) -> Result<Artifact> {
    build_with_options(program, backend, directory, opt, true, Storage::Legacy)
}

pub fn emit_llvm_with_events(plan: &Plan, layout: &Layout) -> Result<String> {
    emit_llvm_with_events_and_literals(plan, layout, llvm::Literals::Legacy)
}

pub fn emit_llvm_with_events_and_literals(plan: &Plan, layout: &Layout, literals: llvm::Literals) -> Result<String> {
    emit_llvm_with_events_and_options(plan, layout, LlvmOptions { literals, ..LlvmOptions::default() })
}

pub fn emit_llvm_with_events_and_options(plan: &Plan, layout: &Layout, options: LlvmOptions) -> Result<String> { emit_llvm_events_inner(plan, layout, options, false) }

fn emit_llvm_events_inner(plan: &Plan, layout: &Layout, options: LlvmOptions, tables: bool) -> Result<String> {
    // CL15: a channel Plan gets the multichannel event pair around the channel block.
    if plan.channels.is_some() {
        event_frame_bytes(plan, layout)?;
        return channel_events(plan, layout, emit_llvm_inner(plan, layout, options, tables)?,
            options.recompute_copy_pointers, ChannelEventMode::Ordinary);
    }
    crate::native::require_public_mono_with(plan, layout.storage == Storage::Ssa, tables)?;
    event_frame_bytes(plan, layout)?;
    crate::public_events::emit(plan, layout, emit_llvm_inner(plan, layout, options, tables)?, options.recompute_copy_pointers)
}

fn emit_llvm_callback_fp_events(plan: &Plan, layout: &Layout) -> std::result::Result<String, CallbackFpRefusal> {
    callback_fp_shape(plan, layout)?;
    let emission = (|| {
        let mut text = emit_llvm_inner(plan, layout, LlvmOptions::default(), true)?;
        llvm::append_callback_fp_body(&mut text, plan)?;
        channel_events(plan, layout, text, false, ChannelEventMode::CallbackFp)
    })();
    emission.map_err(|error| CallbackFpRefusal::new(CallbackFpReason::LlvmIrEmission, error))
}

fn callback_fp_shape(plan: &Plan, layout: &Layout) -> std::result::Result<(), CallbackFpRefusal> {
    use crate::plan::Instruction;

    const PROFILE: &str = "callback-scoped FP requires the LLVM SSA stereo table event profile without rings";
    if layout.storage != Storage::Ssa {
        return Err(CallbackFpRefusal::new(CallbackFpReason::SsaRequired, PROFILE));
    }
    if !plan.delays.is_empty() {
        return Err(CallbackFpRefusal::new(CallbackFpReason::RingDelaysUnsupported, PROFILE));
    }
    if plan.tables.is_empty() {
        return Err(CallbackFpRefusal::new(CallbackFpReason::ImmutableTablesRequired, PROFILE));
    }
    if !plan.channels.as_ref().is_some_and(|channels| channels.inputs == 2 && channels.outputs.len() == 2) {
        return Err(CallbackFpRefusal::new(CallbackFpReason::StereoRequired, PROFILE));
    }
    crate::completion::require_none(plan)
        .map_err(|error| CallbackFpRefusal::new(CallbackFpReason::CompletionUnsupported, error))?;
    // This vocabulary has no floating-point status reads. All arithmetic
    // remains constrained, and the installed mode masks hardware exceptions.
    for value in &plan.values {
        match value.instruction {
            Instruction::Tap { .. } =>
                return Err(CallbackFpRefusal::new(CallbackFpReason::RingTapUnsupported, "callback-scoped FP does not admit ring taps")),
            Instruction::Constant(_) | Instruction::Input | Instruction::SampleRate |
            Instruction::Parameter(_) | Instruction::State(_) | Instruction::Neg(_) |
            Instruction::Binary(..) | Instruction::BoolConstant(_) | Instruction::Compare(..) |
            Instruction::Not(_) | Instruction::Boolean(..) | Instruction::Select(..) |
            Instruction::IntConstant(_) | Instruction::IntNeg(_) | Instruction::IntBinary(..) |
            Instruction::IntCompare(..) | Instruction::ToF32(_) | Instruction::TableRead { .. } |
            Instruction::TableReadWrap { .. } | Instruction::TableLerpWrap { .. } |
            Instruction::TableCycle { .. } | Instruction::InputChannel(_) |
            Instruction::Unary(..) | Instruction::Pair(..) => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackFpReason {
    CompletionUnsupported,
    UnsupportedTarget,
    Lowering,
    PublicWrapperProfile,
    Layout,
    EventFrame,
    SsaRequired,
    RingDelaysUnsupported,
    ImmutableTablesRequired,
    StereoRequired,
    RingTapUnsupported,
    LlvmIrEmission,
}

impl CallbackFpReason {
    pub fn code(self) -> &'static str {
        match self {
            Self::CompletionUnsupported => "completion-unsupported",
            Self::UnsupportedTarget => "unsupported-target",
            Self::Lowering => "lowering",
            Self::PublicWrapperProfile => "public-wrapper-profile",
            Self::Layout => "layout",
            Self::EventFrame => "event-frame",
            Self::SsaRequired => "ssa-required",
            Self::RingDelaysUnsupported => "ring-delays-unsupported",
            Self::ImmutableTablesRequired => "immutable-tables-required",
            Self::StereoRequired => "stereo-required",
            Self::RingTapUnsupported => "ring-tap-unsupported",
            Self::LlvmIrEmission => "llvm-ir-emission",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackFpRefusal {
    pub reason: CallbackFpReason,
    pub message: String,
}

impl CallbackFpRefusal {
    fn new(reason: CallbackFpReason, message: impl Into<String>) -> Self {
        Self { reason, message: message.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackFpEmission {
    pub public_state_bytes: u32,
    pub declared_event_frame_bytes: usize,
    pub ir_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackFpReport {
    pub processor: String,
    pub outcome: std::result::Result<CallbackFpEmission, CallbackFpRefusal>,
}

impl CallbackFpReport {
    pub fn json(&self, source_path: Option<&str>) -> String {
        use crate::diagnostics::quoted;

        let source = source_path.map(quoted).unwrap_or_else(|| "null".into());
        let (decision, emission, refusal) = match &self.outcome {
            Ok(facts) => ("applied", format!(concat!(
                "{{\"public_state_bytes\":{},\"declared_event_frame_bytes\":{},\"llvm_ir_sha256\":{}}}"
            ), facts.public_state_bytes, facts.declared_event_frame_bytes, quoted(&facts.ir_sha256)), "null".into()),
            Err(error) => ("refused", "null".into(), format!(
                "{{\"code\":{},\"message\":{}}}", quoted(error.reason.code()), quoted(&error.message)
            )),
        };
        format!(concat!(
            "{{\"schema\":\"musicalqcompiler.callback-fp-decision\",\"version\":1,",
            "\"processor\":{},\"source_path\":{},\"language_revision\":{},",
            "\"route\":\"public-llvm-o3-ssa-stereo-events\",\"decision\":{},",
            "\"scope\":\"in-memory-llvm-ir\",\"emission\":{},\"refusal\":{}}}"
        ), quoted(&self.processor), source, quoted(LANGUAGE_REVISION), quoted(decision), emission, refusal)
    }
}

/// Inspect the exact explicit LLVM O3 callback-scoped event route through textual IR.
pub fn inspect_callback_fp(program: &Program) -> CallbackFpReport {
    let outcome = prepare_callback_fp(program).map(|(_, layout, declared_event_frame_bytes, ir)| CallbackFpEmission {
        public_state_bytes: layout.state_bytes,
        declared_event_frame_bytes,
        ir_sha256: musicalqlang::table_resource::sha256(ir.as_bytes()),
    });
    CallbackFpReport { processor: program.name.clone(), outcome }
}

fn prepare_callback_fp(program: &Program)
    -> std::result::Result<(Plan, Layout, usize, String), CallbackFpRefusal>
{
    crate::completion::require_program_none(program)
        .map_err(|error| CallbackFpRefusal::new(CallbackFpReason::CompletionUnsupported, error))?;
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err(CallbackFpRefusal::new(CallbackFpReason::UnsupportedTarget, "public modules require Windows x64"));
    }
    let plan = lower_with_storage(program, Storage::Ssa)
        .map_err(|error| CallbackFpRefusal::new(CallbackFpReason::Lowering, error))?;
    let profile = if plan.channels.is_some() {
        crate::native::require_public_channels_with(&plan, true)
    } else {
        crate::native::require_public_mono_with(&plan, true, true)
    };
    profile.map_err(|error| CallbackFpRefusal::new(CallbackFpReason::PublicWrapperProfile, error))?;
    let layout = Layout::new_ssa(program, &plan)
        .map_err(|error| CallbackFpRefusal::new(CallbackFpReason::Layout, error))?;
    let frame = event_frame_bytes(&plan, &layout)
        .map_err(|error| CallbackFpRefusal::new(CallbackFpReason::EventFrame, error))?;
    let ir = emit_llvm_callback_fp_events(&plan, &layout)?;
    Ok((plan, layout, frame, ir))
}

/// Explicit storage/event opt-ins; existing entry points retain legacy bytes.
pub fn build_with_options(program: &Program, backend: Backend, directory: &Path, opt: u8, events: bool, storage: Storage) -> Result<Artifact> {
    build_with_literals(program, backend, directory, opt, events, storage, llvm::Literals::Legacy)
}

/// Public interning is separate from storage and event selection. No fallback.
pub fn build_with_literals(program: &Program, backend: Backend, directory: &Path, opt: u8, events: bool, storage: Storage, literals: llvm::Literals) -> Result<Artifact> {
    build_with_llvm_options(program, backend, directory, opt, events, storage, LlvmOptions { literals, ..LlvmOptions::default() })
}

pub fn build_with_llvm_options(program: &Program, backend: Backend, directory: &Path, opt: u8, events: bool, storage: Storage, options: LlvmOptions) -> Result<Artifact> {
    build_inner(program, backend, directory, opt, events, storage, options, TableRoute::Refuse)
}

/// CL19 (Claude): a table-bearing Program needs the SSA wrapper, whose body is the LLVM block or the lanes kernel.
pub(crate) const PUBLIC_TABLES_NEED_SSA: &str = "a public module with tables is built by --backend llvm or llvm-lanes with --public-storage ssa; no fallback";

/// CL19 (Claude): the public factory for a Program with tables, beside the entry points above, which keep refusing
/// one (C028). It builds what `build_with_llvm_options` builds for `Backend::Llvm` or `Backend::LlvmLanes` with SSA
/// storage, with or without the event pair, for one channel or several. Each table is a read-only constant of the
/// module, as on the internal table route (`artifact::build_llvm_tables`), and the same two checks run before the
/// build is accepted: the language's own object audit of every `aud_table_N`, and no writable section in the
/// linked image. A table is not state: the public state, its layout and header word 3 are those of the same
/// Program without its tables, which is what the language's own modules do. A Program without tables builds as
/// `build_with_llvm_options` builds it.
pub fn build_tables(program: &Program, backend: Backend, directory: &Path, opt: u8, events: bool, options: LlvmOptions) -> Result<Artifact> {
    if program.tables.is_empty() { return build_inner(program, backend, directory, opt, events, Storage::Ssa, options, TableRoute::Refuse); }
    if !matches!(backend, Backend::Llvm | Backend::LlvmLanes(_)) { return Err(PUBLIC_TABLES_NEED_SSA.into()); }
    build_inner(program, backend, directory, opt, events, Storage::Ssa, options, TableRoute::Llvm)
}

/// Build the opt-in LLVM O3 stereo table event experiment using one DSP-mode
/// transition per nonempty callback.
pub fn build_stereo_table_events_with_callback_fp(program: &Program, directory: &Path) -> Result<Artifact> {
    build_inner(program, Backend::Llvm, directory, 3, true, Storage::Ssa, LlvmOptions::default(), TableRoute::LlvmCallbackFp)
}

/// Build the six-export public Native Legacy module with immutable tables.
/// Stereo modules use the ordinary planar process entry.
pub fn build_native_tables(program: &Program, directory: &Path, opt: u8) -> Result<Artifact> {
    build_inner(program, Backend::Native, directory, opt, false, Storage::Legacy, LlvmOptions::default(), TableRoute::Native)
}

pub(crate) const NATIVE_STEREO_TABLE_STEM: &str = "stereo-public";

/// Build the eight-export public Native Legacy module with immutable tables.
/// Stereo modules use the planar process entries.
pub fn build_native_tables_with_events(program: &Program, directory: &Path, opt: u8) -> Result<Artifact> {
    build_inner(program, Backend::Native, directory, opt, true, Storage::Legacy, LlvmOptions::default(), TableRoute::Native)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TableRoute { Refuse, Llvm, LlvmCallbackFp, Native }

fn metadata_fields(abi: &str, backend: Backend, opt: u8, layout: &Layout, declared_frame: usize, maximum: usize, events: bool) -> String {
    format!("{{\n  \"schema\":1,\n  \"compiler\":\"musicalqcompiler\",\n  \"abi\":\"{abi}\",\n  \"backend\":\"{}\",\n  \"llvm_opt\":{opt},\n  \"language_revision\":\"{LANGUAGE_REVISION}\",\n  \"public_state_bytes\":{},\n  \"layout_fingerprint\":{},\n  \"declared_native_frame\":{declared_frame},\n  \"actual_maximum_stack_bytes\":{maximum},\n  \"event_extension\":{events},\n  \"fallback\":false,\n  \"numerical_policy\":\"strict-f32-ftz-daz-full-mxcsr-restore\"",
        backend.name(), layout.state_bytes, layout.fingerprint)
}

fn ring_metadata_fields(plan: &Plan, layout: &Layout) -> String {
    if plan.delays.is_empty() { return String::new(); }
    format!(",\n  \"delay_storage\":\"rings-in-state\",\n  \"delay_count\":{},\n  \"ring_words\":{},\n  \"header_words\":{}",
            plan.delays.len(), plan.ring_words(), layout.header_words())
}

fn channel_metadata_fields(program: &Program, plan: &Plan, layout: &Layout, events: bool) -> String {
    let counts = plan.channels.as_ref().expect("admitted public channel Plan");
    let names = |names: Vec<&str>| names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(",");
    let input_names = names(program.inputs.iter().map(String::as_str).collect());
    let output_names = names(program.outputs.iter().map(|output| output.name.as_str()).collect());
    let rings = ring_metadata_fields(plan, layout);
    let event_export = if events { ",\n  \"process_events_export\":\"aud_process_channels_events\"" } else { "" };
    format!(",\n  \"input_channels\":{},\n  \"output_channels\":{},\n  \"input_names\":[{input_names}],\n  \"output_names\":[{output_names}],\n  \"process_export\":\"aud_process_channels\"{event_export}{rings}",
            counts.inputs, counts.outputs.len())
}

pub(crate) fn native_planar_ring_metadata(program: &Program, plan: &Plan, layout: &Layout, opt: u8,
    events: bool, admitted_stack: usize) -> String {
    let abi = if events { "aud-v1-eight-exports-channels" } else { "aud-v1-six-exports-channels" };
    let frame = native_public::stereo_frame_bytes(plan, events);
    let prefix = metadata_fields(abi, Backend::Native, opt, layout, frame, admitted_stack, events);
    let channels = channel_metadata_fields(program, plan, layout, events);
    format!("{prefix}{channels}\n}}\n")
}

/// Canonical metadata for both an admitted Native table build and its cache hit.
pub(crate) fn native_table_metadata(layout: &Layout, opt: u8, admitted: &crate::table_audit::PublicLinkedTableFacts,
    object: &[u8], image: &[u8]) -> String {
    let events = admitted.event_unwind.is_some();
    let abi = if events { "aud-v1-eight-exports" } else { "aud-v1-six-exports" };
    // The exact prologs and corresponding unwind records were just checked.
    let frame = layout.frame_bytes + if events { 32 } else { 0 };
    let prefix = metadata_fields(abi, Backend::Native, opt, layout, frame, frame, events);
    let event_sites = if events {
        let count = admitted.sites.iter().filter(|site| site.entry == "aud_process_events").count();
        format!(",\n  \"event_table_read_sites\":{count}")
    } else { String::new() };
    let tables = native_table_fields(admitted, object, image, "public-native");
    format!("{prefix}{tables}{event_sites}\n}}\n")
}

fn native_table_fields(admitted: &crate::table_audit::PublicLinkedTableFacts, object: &[u8], image: &[u8], stem: &str) -> String {
    let table_bytes = admitted.resources.iter().map(|resource| resource.bytes).sum::<u32>();
    let object_sha = musicalqlang::table_resource::sha256(object);
    let image_sha = musicalqlang::table_resource::sha256(image);
    format!(",\n  \"public_storage\":\"legacy\",\n  \"table_count\":{},\n  \"table_bytes\":{table_bytes},\n  \"table_read_sites\":{},\n  \"table_address_audit\":\"public-native-coff-pe-rel32\",\n  \"table_object_sha256\":\"{object_sha}\",\n  \"table_image_sha256\":\"{image_sha}\",\n  \"table_link_map\":\"{stem}.map\"",
        admitted.resources.len(), admitted.sites.len())
}

pub(crate) fn native_stereo_table_metadata(program: &Program, plan: &Plan, layout: &Layout, opt: u8,
    admitted: &crate::table_audit::PublicLinkedTableFacts, object: &[u8], image: &[u8]) -> String {
    let events = admitted.event_unwind.is_some();
    let frame = native_public::stereo_frame_bytes(plan, events);
    let abi = if events { "aud-v1-eight-exports-channels" } else { "aud-v1-six-exports-channels" };
    let prefix = metadata_fields(abi, Backend::Native, opt, layout, frame, frame, events);
    let tables = native_table_fields(admitted, object, image, NATIVE_STEREO_TABLE_STEM);
    let event_fields = if events {
        let ordinary_sites = admitted.sites.iter().filter(|site| site.entry == "aud_process_channels").count();
        let event_sites = admitted.sites.iter().filter(|site| site.entry == "aud_process_channels_events").count();
        format!(",\n  \"process_events_export\":\"aud_process_channels_events\",\n  \"ordinary_table_read_sites\":{ordinary_sites},\n  \"event_table_read_sites\":{event_sites}")
    } else { String::new() };
    let inputs = program.inputs.iter().map(|name| crate::cache::quote(name)).collect::<Vec<_>>().join(",");
    let outputs = program.outputs.iter().map(|output| crate::cache::quote(&output.name)).collect::<Vec<_>>().join(",");
    let rings = ring_metadata_fields(plan, layout);
    format!("{prefix}{tables},\n  \"input_channels\":{},\n  \"output_channels\":{},\n  \"input_names\":[{inputs}],\n  \"output_names\":[{outputs}],\n  \"process_export\":\"aud_process_channels\"{event_fields}{rings}\n}}\n", program.inputs.len(), program.outputs.len())
}

/// The public build family selected after CLI option validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildMode { Standard, NativeTables, CallbackFp }

/// Source-level settings for the Program and layout used by a public build.
#[derive(Clone, Copy, Debug)]
pub struct BuildSelection {
    pub backend: Backend,
    pub opt: u8,
    pub events: bool,
    pub storage: Storage,
    pub options: LlvmOptions,
    pub mode: BuildMode,
}

enum BuildAdmissionError {
    Lowering(LoweringError),
    Profile { code: &'static str, message: String, location: Option<LoweringError> },
}

impl BuildAdmissionError {
    fn profile(code: &'static str, message: impl Into<String>, location: Option<LoweringError>) -> Self {
        Self::Profile { code, message: message.into(), location }
    }

    fn legacy(self) -> String {
        match self {
            Self::Lowering(error) => error.legacy(),
            Self::Profile { message, .. } => message,
        }
    }

    fn diagnostic(self, source_path: &str) -> Diagnostic {
        match self {
            Self::Lowering(error) => error.diagnostic(source_path),
            Self::Profile { code, message, location } => {
                let (primary, related) = location.map_or((None, Vec::new()), |error| {
                    let diagnostic = error.diagnostic(source_path);
                    (diagnostic.primary, diagnostic.related)
                });
                Diagnostic { code, severity: "error", phase: "public-admission",
                    source_path: source_path.into(), message, primary, related }
            }
        }
    }
}

impl From<String> for BuildAdmissionError {
    fn from(message: String) -> Self { Self::profile("MQC-B0000", message, None) }
}

impl From<&str> for BuildAdmissionError {
    fn from(message: &str) -> Self { Self::from(message.to_owned()) }
}

/// Compile a file once and use its source map for the builder's admission errors.
/// A successful result is the exact Program to pass to the selected factory.
pub fn check_build_file(source: &str, entry: Option<&str>, source_path: &Path,
    source_root: Option<&Path>, selection: BuildSelection) -> std::result::Result<Program, Diagnostic>
{
    let file = crate::load_program_file(source, entry, source_path, source_root)
        .map_err(|error| error.diagnostic(source_path, source_root))?;
    file.with_diagnostic(source_path, source_root, |program, label| {
        let result = (|| {
            let table_route = match selection.mode {
                BuildMode::CallbackFp => {
                    if selection.backend != Backend::Llvm || selection.opt != 3 || !selection.events
                        || selection.storage != Storage::Ssa || selection.options != LlvmOptions::default()
                    {
                        return Err("callback-scoped floating point needs the public LLVM O3 SSA event profile".into());
                    }
                    TableRoute::LlvmCallbackFp
                }
                BuildMode::NativeTables => {
                    if selection.backend != Backend::Native || selection.storage != Storage::Legacy
                        || selection.options != LlvmOptions::default()
                    {
                        return Err("public Native tables need the Native Legacy profile".into());
                    }
                    TableRoute::Native
                }
                BuildMode::Standard if program.tables.is_empty() => TableRoute::Refuse,
                BuildMode::Standard => {
                    if selection.storage != Storage::Ssa
                        || !matches!(selection.backend, Backend::Llvm | Backend::LlvmLanes(_))
                    {
                        return Err(BuildAdmissionError::profile("MQC-B0005", PUBLIC_TABLES_NEED_SSA, None));
                    }
                    TableRoute::Llvm
                }
            };
            prepare_build(program, selection.backend, selection.opt, selection.events, selection.storage,
                          selection.options, table_route)
        })();
        result.map(|_| ()).map_err(|error| error.diagnostic(label))
    })?;
    Ok(file.into_program())
}

#[allow(clippy::too_many_arguments)]
fn prepare_build(program: &Program, backend: Backend, opt: u8, events: bool, storage: Storage,
    options: LlvmOptions, table_route: TableRoute)
    -> std::result::Result<(Plan, Layout, Option<String>), BuildAdmissionError>
{
    let callback_fp = table_route == TableRoute::LlvmCallbackFp;
    if !callback_fp { crate::completion::require_program_none(program)?; }
    if table_route == TableRoute::Refuse && !program.tables.is_empty() {
        return Err(crate::native::TABLE_EMISSION_UNSUPPORTED.into());
    }
    let native_tables = table_route == TableRoute::Native;
    let tables = matches!(table_route, TableRoute::Llvm | TableRoute::LlvmCallbackFp);
    if !callback_fp && !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("public modules require Windows x64".into());
    }
    if opt != 0 && opt != 3 { return Err("LLVM optimization must be 0 or 3".into()); }
    let literals = options.literals;
    let lanes = matches!(backend, Backend::LlvmLanes(_));
    let pack_outputs = matches!(backend, Backend::LlvmLanes(lane) if lane.pack_outputs);
    if pack_outputs && events { return Err("packed output lanes require the six-export public ABI".into()); }
    if options.recompute_copy_pointers && (!(backend == Backend::Llvm || lanes) || storage != Storage::Ssa) {
        return Err("recomputed public pointers require llvm with SSA storage; no fallback".into());
    }
    if storage == Storage::Compact && backend != Backend::Native {
        return Err("compact public storage requires native; no backend fallback".into());
    }
    if storage == Storage::Ssa && backend != Backend::Llvm && !lanes {
        return Err("SSA public storage requires llvm; no backend fallback".into());
    }
    if lanes && storage != Storage::Ssa {
        return Err("public llvm-lanes requires --public-storage ssa; no backend fallback".into());
    }
    if backend == Backend::NativeAllocated {
        return Err("public native-allocated is unsupported; explicitly choose native or llvm".into());
    }
    if literals == llvm::Literals::Interned && (backend != Backend::Llvm || storage != Storage::Ssa) {
        return Err("interned public literals require llvm with SSA storage; no fallback".into());
    }
    if callback_fp {
        let (plan, layout, _, ir) = prepare_callback_fp(program).map_err(|cause| cause.message)?;
        return Ok((plan, layout, Some(ir)));
    }

    let (plan, fixed_refusal) = select_plan(program, storage).map_err(BuildAdmissionError::Lowering)?;
    if native_tables && plan.channels.is_some() {
        crate::native::require_stereo_table_plan(&plan)?;
    } else if native_tables {
        if !plan.delays.is_empty() {
            return Err(BuildAdmissionError::profile("MQC-B0003", crate::native::RING_EMISSION_UNSUPPORTED, fixed_refusal));
        }
        crate::native::require_mono_table_plan(&plan)?;
    } else if plan.channels.is_some() {
        if backend == Backend::Native && storage == Storage::Legacy {
            crate::native::require_table_free_allowing_rings(&plan)?;
            if native_public::stereo_frame_bytes(&plan, events) >= MAX_STACK_BYTES {
                return Err("public Native planar stack must be below 4096 bytes".into());
            }
        } else if backend != Backend::Llvm && !lanes {
            return Err(BuildAdmissionError::profile("MQC-B0004", crate::native::CHANNEL_EMISSION_UNSUPPORTED, None));
        } else {
            if storage != Storage::Ssa {
                return Err(BuildAdmissionError::profile("MQC-B0002", PUBLIC_CHANNELS_NEED_SSA, None));
            }
            crate::native::require_public_channels_with(&plan, tables)?;
        }
    } else if !plan.delays.is_empty() {
        if backend != Backend::Llvm && !lanes {
            return Err(BuildAdmissionError::profile("MQC-B0003", crate::native::RING_EMISSION_UNSUPPORTED, fixed_refusal));
        }
        if storage != Storage::Ssa {
            return Err(BuildAdmissionError::profile("MQC-B0001", PUBLIC_RINGS_NEED_SSA, fixed_refusal));
        }
        crate::native::require_public_mono_with(&plan, true, tables)?;
    } else if tables {
        crate::native::require_public_mono_with(&plan, true, true)?;
    } else {
        crate::native::require_table_free(&plan)?;
    }
    let layout = Layout::for_build(program, &plan, storage, backend)?;
    if events { event_frame_bytes(&plan, &layout)?; }
    Ok((plan, layout, None))
}

#[allow(clippy::too_many_arguments)]
fn build_inner(program: &Program, backend: Backend, directory: &Path, opt: u8, events: bool, storage: Storage, options: LlvmOptions, table_route: TableRoute) -> Result<Artifact> {
    let (plan, layout, callback_fp_ir) = prepare_build(program, backend, opt, events, storage, options, table_route)
        .map_err(BuildAdmissionError::legacy)?;
    let callback_fp = table_route == TableRoute::LlvmCallbackFp;
    let native_tables = table_route == TableRoute::Native;
    let tables = matches!(table_route, TableRoute::Llvm | TableRoute::LlvmCallbackFp);
    let literals = options.literals;
    let lanes = matches!(backend, Backend::LlvmLanes(_));
    let pack_outputs = matches!(backend, Backend::LlvmLanes(lane) if lane.pack_outputs);
    let channels = plan.channels.is_some();
    let native_stereo = native_tables && channels;
    let native_table_object = native_tables.then(|| {
        if native_stereo && events { native_public::encode_stereo_tables_with_events(&plan, &layout) }
        else if native_stereo { native_public::encode_stereo_tables(&plan, &layout) }
        else if events { native_public::encode_tables_with_events(&plan, &layout) }
        else { native_public::encode_tables(&plan, &layout) }
    }).transpose()?;
    fs::create_dir_all(directory).map_err(|e|e.to_string())?;
    let directory=fs::canonicalize(directory).map_err(|e|e.to_string())?;
    let stem = if native_stereo { NATIVE_STEREO_TABLE_STEM.to_string() } else { format!("public-{}", backend.name()) };
    let output = crate::output::Output::begin(&directory, &stem)?;
    let base=directory.join(stem); let object=base.with_extension("obj");let dll=base.with_extension("dll");
    let mut log=String::new();
    let emitted=(||->Result<usize>{
        for name in ["clang","lld-link"] {let version=run(name,&["--version".into()],&mut log)?; if !version.lines().next().is_some_and(|line|line.contains("22.1.8")){return Err(format!("{name} must be pinned to22.1.8"));}}
        fs::write(base.with_extension("plan"),plan.dump()).map_err(|e|e.to_string())?;
        fs::write(base.with_extension("program.txt"),program.dump()).map_err(|e|e.to_string())?;
        fs::write(base.with_extension("descriptor.bin"),module::descriptor(&plan)?).map_err(|e|e.to_string())?;
        if let Some(context)=&layout.compact { fs::write(base.with_extension("compact.txt"),context.report(&plan)?).map_err(|e|e.to_string())?; }
        let mut plain_native = None;
        match backend {
            Backend::Native=>{
                let encoded = if let Some(encoded) = &native_table_object { encoded } else {
                    plain_native.insert(if events { native_public::encode_with_events(&plan,&layout)? }
                        else { native_public::encode(&plan,&layout)? })
                };
                fs::write(&object,&encoded.object).map_err(|e|e.to_string())?;
                fs::write(base.with_extension("bin"),&encoded.bytes).map_err(|e|e.to_string())?;
                fs::write(base.with_extension("s"),&encoded.assembly).map_err(|e|e.to_string())?;
            }
            Backend::Llvm|Backend::LlvmLanes(_)=>{let ir=base.with_extension("ll");
                let text=if let Some(text) = callback_fp_ir { text } else { match backend {
                    Backend::LlvmLanes(lane_options)=>{
                        fs::write(base.with_extension("lanes.txt"),crate::lanes::plan(&plan,lane_options)?.dump()).map_err(|e|e.to_string())?;
                        if events {emit_lanes_events_inner(&plan,&layout,lane_options,options,tables)?}else{emit_lanes_inner(&plan,&layout,lane_options,options,tables)?}
                    }
                    _=>if events {emit_llvm_events_inner(&plan,&layout,options,tables)?}else{emit_llvm_inner(&plan,&layout,options,tables)?},
                }};
                fs::write(&ir,text).map_err(|e|e.to_string())?;
                let common=vec!["--target=x86_64-pc-windows-msvc".into(),"-march=x86-64".into(),"-ffp-contract=off".into(),"-fomit-frame-pointer".into(),format!("-O{opt}"),"-x".into(),"ir".into()];
                let mut args=common.clone();args.extend(["-mno-incremental-linker-compatible".into(), "-c".into(),ir.display().to_string(),"-o".into(),object.display().to_string()]);run("clang",&args,&mut log)?;
                let mut args=common;args.extend(["-S".into(),"-emit-llvm".into(),ir.display().to_string(),"-o".into(),base.with_extension("optimized.ll").display().to_string()]);run("clang",&args,&mut log)?;}
            Backend::NativeAllocated=>unreachable!(),
        }
        let disassembly=run("llvm-objdump",&["-d".into(),"--x86-asm-syntax=intel".into(),object.display().to_string()],&mut log)?;
        fs::write(base.with_extension("disassembly.txt"),&disassembly).map_err(|e|e.to_string())?;
        // Claude's llvm-lanes body is SSE2 only, as the descriptor says (CL06 review, m2). Refused here, before the link,
        // so the output keeper records the attempt as rejected (CL06 follow-up review, N2).
        if lanes { if let Some(line)=disassembly.lines().find(|line|crate::llvm_lanes::vex(line)) {
            return Err(format!("public llvm-lanes module holds a VEX instruction under an SSE2 descriptor: `{}`", line.trim()));
        } }
        if pack_outputs && !disassembly.lines().any(crate::llvm_lanes::packed_arithmetic) {
            return Err("packed output lanes emitted no packed arithmetic".into());
        }
        let context_bookkeeping = if backend == Backend::Native && channels { native_public::stereo_frame_bytes(&plan, events) }
            else if events { event_frame_bytes(&plan, &layout)? } else { layout.frame_bytes };
        let diagnostic = crate::public_object::inspect(&fs::read(&object).map_err(|e|e.to_string())?, &disassembly, context_bookkeeping);
        let diagnostic_path = base.with_extension("object-diagnostics.json");
        fs::write(&diagnostic_path, diagnostic.json()).map_err(|e|e.to_string())?;
        if disassembly.lines().any(|line|line.split_whitespace().any(|word|matches!(word,"call"|"callq"))){return Err(format!("public module contains a helper call or stack probe; emission rejected{}; see {}", diagnostic.rejection_detail(), diagnostic_path.display()));}
        let mut args=vec!["/dll".into(),"/noentry".into(),"/nodefaultlib".into(),"/machine:x64".into(),"/timestamp:0".into(),"/nxcompat".into(),"/dynamicbase".into(),format!("/out:{}",dll.display()),object.display().to_string()];let exports:&[&str]=if channels && events {&CHANNEL_EVENT_EXPORTS}else if channels {&CHANNEL_EXPORTS}else if events {&EVENT_EXPORTS}else{&EXPORTS};args.extend(exports.iter().map(|name|format!("/export:{name}")));
        let map = base.with_extension("map");
        if native_tables {
            args.extend(["/opt:noref".into(), format!("/map:{}", map.display())]);
        }
        run("lld-link",&args,&mut log)?;
        let headers=run("llvm-readobj",&["--file-headers".into(),"--coff-exports".into(),"--coff-imports".into(),"--unwind".into(),dll.display().to_string()],&mut log)?;
        fs::write(base.with_extension("headers.txt"),&headers).map_err(|e|e.to_string())?;
        if headers.contains("Import {"){return Err("public DLL imports a runtime function".into());}
        // Compiler-owned parser checks complete actual unwind stack extent,
        // mandatory export RVAs and absence of imports before this returns.
        let image=fs::read(&dll).map_err(|e|e.to_string())?;
        let maximum = if let Some(encoding) = &plain_native {
            if fs::read(&object).map_err(|e| e.to_string())? != encoding.object {
                return Err("the linked public Native build no longer has its exact emitted object".into());
            }
            crate::public_image::verify_native_encoding(&image, encoding, events)?
        } else if channels && events { crate::public_image::verify_channels_with_events(&image)? }
        else if channels { crate::public_image::verify_channels(&image)? }
        else if events { crate::public_image::verify_with_events(&image)? }
        else { crate::public_image::verify(&image)? };
        let abi = if channels && events { "aud-v1-eight-exports-channels" } else if channels { "aud-v1-six-exports-channels" } else if events { "aud-v1-eight-exports" } else { "aud-v1-six-exports" };
        let declared_frame = context_bookkeeping;
        let fields = metadata_fields(abi, backend, opt, &layout, declared_frame, maximum, events);
        fs::write(base.with_extension("metadata.json"), format!("{fields}\n}}\n")).map_err(|e| e.to_string())?;
        if let Some(context)=&layout.compact {
            let metadata=base.with_extension("metadata.json");
            let original=fs::read_to_string(&metadata).map_err(|e|e.to_string())?;
            let ending="\n}\n";
            let prefix=original.strip_suffix(ending).ok_or("public metadata boundary missing")?;
            fs::write(metadata,format!("{prefix},\n  \"public_storage\":\"compact\",\n  \"scratch_words\":{},\n  \"context_words\":{},\n  \"legacy_context_words\":{},\n  \"legacy_native_frame\":{},\n  \"compact_report\":\"public-native.compact.txt\"\n}}\n",context.scratch_words,layout.context_words(&plan),plan.context_words(),((plan.context_words()*4+15)&!15)+72)).map_err(|e|e.to_string())?;
        }
        if storage == Storage::Ssa {
            let metadata = base.with_extension("metadata.json");
            let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
            let literal_name = match literals { llvm::Literals::Legacy => "legacy", llvm::Literals::Interned => "interned" };
            let scope = if literals == llvm::Literals::Interned { ",\n  \"literal_scope\":\"public-ssa-block-only-exact-u32-first-occurrence\"" } else { "" };
            fs::write(metadata, format!("{prefix},\n  \"public_storage\":\"ssa\",\n  \"context_words\":{},\n  \"legacy_context_words\":{},\n  \"llvm_literals\":\"{literal_name}\"{scope}\n}}\n", layout.context_words(&plan), plan.context_words())).map_err(|e| e.to_string())?;
        }
        if channels {
            let metadata = base.with_extension("metadata.json");
            let text = if backend == Backend::Native && !plan.delays.is_empty() {
                native_planar_ring_metadata(program, &plan, &layout, opt, events, maximum)
            } else {
                let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
                let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
                let fields = channel_metadata_fields(program, &plan, &layout, events);
                format!("{prefix}{fields}\n}}\n")
            };
            fs::write(metadata, text).map_err(|e| e.to_string())?;
        }
        if plan.channels.is_none() && !plan.delays.is_empty() {
            // CL14: where a one-channel module's delay lines are, as CL12 records it for a multichannel one.
            let metadata = base.with_extension("metadata.json");
            let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
            fs::write(metadata, format!("{prefix},\n  \"delay_storage\":\"rings-in-state\",\n  \"delay_count\":{},\n  \"ring_words\":{},\n  \"header_words\":{}\n}}\n", plan.delays.len(), plan.ring_words(), layout.header_words())).map_err(|e| e.to_string())?;
        }
        if tables {
            // CL19: the tables' storage is checked before the build is accepted, and recorded, as on the internal
            // table route.
            let record = crate::artifact::audit_llvm_tables(&plan, &object, &dll)?;
            let metadata = base.with_extension("metadata.json");
            let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
            fs::write(metadata, format!("{prefix}{record}\n}}\n")).map_err(|e| e.to_string())?;
        }
        if let Some(encoded) = &native_table_object {
            let mapping = fs::read_to_string(&map).map_err(|e| e.to_string())?;
            let retained_object = fs::read(&object).map_err(|e| e.to_string())?;
            if retained_object != encoded.object { return Err("public Native table object changed during construction".into()); }
            let admitted = if native_stereo && events {
                crate::table_audit::audit_prepared_stereo_event_linked(&plan, &layout, &encoded.object, &image, &mapping)?
            } else if native_stereo {
                crate::table_audit::audit_prepared_stereo_linked(&plan, &layout, &encoded.object, &image, &mapping)?
            } else if events {
                crate::table_audit::audit_public_event_linked(&plan, &layout, &encoded.object, &image, &mapping)?
            } else {
                crate::table_audit::audit_public_linked(&plan, &layout, &encoded.object, &image, &mapping)?
            };
            let metadata = if native_stereo {
                native_stereo_table_metadata(program, &plan, &layout, opt, &admitted, &encoded.object, &image)
            } else { native_table_metadata(&layout, opt, &admitted, &encoded.object, &image) };
            fs::write(base.with_extension("metadata.json"), metadata).map_err(|e| e.to_string())?;
        }
        if options.recompute_copy_pointers {
            let metadata = base.with_extension("metadata.json");
            let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
            fs::write(metadata, format!("{prefix},\n  \"public_llvm_recompute_pointers\":true\n}}\n")).map_err(|e| e.to_string())?;
        }
        if callback_fp {
            let metadata = base.with_extension("metadata.json");
            let original = fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
            let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
            fs::write(metadata, format!("{prefix},\n  \"public_llvm_callback_fp\":true\n}}\n")).map_err(|e| e.to_string())?;
        }
        Ok(maximum)
    })();
    let logged = fs::write(base.with_extension("commands.txt"),log).map_err(|e|e.to_string());
    output.finish(crate::output::logged(emitted, logged))?;
    Ok(Artifact{dll,object,plan,layout,backend})
}

#[cfg(test)]
#[path = "../tests/support/c053_numeric.rs"]
mod completion_numeric_tests;

#[cfg(test)]
#[path = "../tests/support/c245_callback_fp.rs"]
mod callback_fp_tests;
