use super::{Encoding, CHANNEL_EMISSION_UNSUPPORTED};
use crate::{plan::{Instruction, Plan, ScalarType}, Result};

#[derive(Clone, Copy)]
pub(super) enum TapPolicy { LiteralI32, I32, F32AndI32 }

#[derive(Clone, Copy)]
pub(super) struct RingLayout {
    capacity: u32,
    base: u8,
    head: u32,
    history: u32,
    write: Option<usize>,
}

impl RingLayout {
    pub(super) fn admit_mono(plan: &Plan, policy: TapPolicy) -> Result<(Vec<Self>, Vec<ScalarType>)> {
        if plan.channels.is_some() {
            return Err(CHANNEL_EMISSION_UNSUPPORTED.into());
        }
        Self::admit(plan, policy)
    }

    pub(super) fn admit(plan: &Plan, policy: TapPolicy) -> Result<(Vec<Self>, Vec<ScalarType>)> {
        Self::admit_placed(plan, policy, false)
    }

    pub(super) fn admit_public(plan: &Plan) -> Result<(Vec<Self>, Vec<ScalarType>)> {
        Self::admit_placed(plan, TapPolicy::F32AndI32, true)
    }

    fn admit_placed(plan: &Plan, policy: TapPolicy, public: bool) -> Result<(Vec<Self>, Vec<ScalarType>)> {
        let types = plan.value_types()?;
        if plan.delays.is_empty() {
            return Err("the Native ring encoder requires a delay".into());
        }
        for value in &plan.values {
            if let Instruction::Tap { distance, .. } = value.instruction {
                match policy {
                    TapPolicy::LiteralI32 if !matches!(plan.values[distance].instruction, Instruction::IntConstant(_)) =>
                        return Err("the Native literal ring encoder requires direct i32 literal distances".into()),
                    TapPolicy::I32 if types[distance] != ScalarType::I32 =>
                        return Err("the Native integer ring encoder requires i32 tap distances".into()),
                    _ => (),
                }
            }
        }
        let mut layouts = Vec::with_capacity(plan.delays.len());
        // Public RDX points at parameters, followed by all cursors, then
        // all histories. Internal RCX points at the interleaved context.
        let base = if public { 2 } else { 1 };
        let first_word = if public { plan.parameter_initial.len() + plan.delays.len() } else { plan.ring_start_word() };
        let mut at = u32::try_from(first_word * 4).map_err(|_| "Native ring offset overflow")?;
        for (index, delay) in plan.delays.iter().enumerate() {
            let (head, history) = if public {
                let head = u32::try_from((plan.parameter_initial.len() + index) * 4).map_err(|_| "Native ring head offset overflow")?;
                (head, at)
            } else { (at, at.checked_add(4).ok_or("Native ring history offset overflow")?) };
            layouts.push(Self { capacity: delay.capacity, base, head, history, write: delay.write });
            at = history.checked_add(delay.capacity * 4).ok_or("Native ring end offset overflow")?;
        }
        Ok((layouts, types))
    }

    fn r8_constant(e: &mut Encoding, value: u32) {
        let mut bytes = [0x41, 0xb8, 0, 0, 0, 0];
        bytes[2..].copy_from_slice(&value.to_le_bytes());
        e.instruction(&bytes, &format!("mov r8d, {value}"));
    }

    fn normalize_index(self, e: &mut Encoding) {
        Self::r8_constant(e, self.capacity);
        e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
        // CF keeps valid indices. An out-of-range head uses zero for the
        // current access and is advanced from zero at commit.
        e.instruction(&[0x45, 0x19, 0xc0], "sbb r8d, r8d");
        e.instruction(&[0x44, 0x21, 0xc0], "and eax, r8d");
    }

    pub(super) fn read_literal(self, e: &mut Encoding, distance: i32) {
        let back = distance.clamp(1, self.capacity as i32) as u32;
        self.head_access(e, false);
        self.normalize_index(e);
        Self::r8_constant(e, back);
        self.load_history(e, 0);
    }

    pub(super) fn read_i32(self, e: &mut Encoding, offset: u32) {
        e.eax_load(offset);
        self.read_eax_i32(e, 1, 0);
    }

    pub(super) fn read_eax_i32(self, e: &mut Encoding, scratch: u8, destination: u8) {
        Self::r8_constant(e, 1);
        e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
        e.instruction(&[0x41, 0x0f, 0x4c, 0xc0], "cmovl eax, r8d");
        Self::r8_constant(e, self.capacity);
        e.instruction(&[0x44, 0x39, 0xc0], "cmp eax, r8d");
        e.instruction(&[0x41, 0x0f, 0x4f, 0xc0], "cmovg eax, r8d");
        self.read_clamped(e, scratch, destination);
    }

    pub(super) fn read_f32(self, e: &mut Encoding, offset: u32) {
        e.load(0, 1, offset);
        self.read_xmm_f32(e, 0, 1);
    }

    pub(super) fn read_xmm_f32(self, e: &mut Encoding, destination: u8, scratch: u8) {
        // Put the bound second. MAXSS then gives one for a NaN distance,
        // and MINSS clips positive infinity to the exact f32 capacity.
        for (bits, opcode, name) in [(1.0f32.to_bits(), 0x5f, "maxss"),
            ((self.capacity as f32).to_bits(), 0x5d, "minss")] {
            let mut immediate = [0xb8, 0, 0, 0, 0];
            immediate[1..].copy_from_slice(&bits.to_le_bytes());
            e.instruction(&immediate, &format!("mov eax, {bits}"));
            e.instruction(&[0x66, 0x0f, 0x6e, 0xc0 | (scratch << 3)], &format!("movd xmm{scratch}, eax"));
            e.instruction(&[0xf3, 0x0f, opcode, 0xc0 | (destination << 3) | scratch], &format!("{name} xmm{destination}, xmm{scratch}"));
        }
        // The enclosing entry sets nearest-even rounding. The clamped
        // finite range fits exactly within the signed conversion bounds.
        e.instruction(&[0xf3, 0x0f, 0x2d, 0xc0 | destination], &format!("cvtss2si eax, xmm{destination}"));
        self.read_clamped(e, scratch, destination);
    }

    fn read_clamped(self, e: &mut Encoding, scratch: u8, destination: u8) {
        // Preserve the clamped integer while R8D normalizes the head.
        e.instruction(&[0x66, 0x0f, 0x6e, 0xc0 | (scratch << 3)], &format!("movd xmm{scratch}, eax"));
        self.head_access(e, false);
        self.normalize_index(e);
        e.instruction(&[0x66, 0x41, 0x0f, 0x7e, 0xc0 | (scratch << 3)], &format!("movd r8d, xmm{scratch}"));
        self.load_history(e, destination);
    }

    fn load_history(self, e: &mut Encoding, destination: u8) {
        e.instruction(&[0x44, 0x29, 0xc0], "sub eax, r8d");
        let mut wrapped = [0x44, 0x8d, 0x80, 0, 0, 0, 0];
        wrapped[3..].copy_from_slice(&self.capacity.to_le_bytes());
        e.instruction(&wrapped, &format!("lea r8d, [rax + {}]", self.capacity));
        // LEA preserves the borrow from SUB. Add capacity when the tap
        // distance exceeds the head.
        e.instruction(&[0x41, 0x0f, 0x42, 0xc0], "cmovb eax, r8d");
        self.history_access(e, false, destination);
    }

    fn history_access(self, e: &mut Encoding, store: bool, register: u8) {
        let mut bytes = [0xf3, 0x0f, if store { 0x11 } else { 0x10 }, 0x84 | (register << 3), 0x80 | self.base, 0, 0, 0, 0];
        bytes[5..].copy_from_slice(&self.history.to_le_bytes());
        let address = format!("dword ptr [{} + rax*4 + {}]", super::register_name(self.base), self.history);
        let assembly = if store { format!("movss {address}, xmm{register}") } else { format!("movss xmm{register}, {address}") };
        e.instruction(&bytes, &assembly);
    }

    fn head_access(self, e: &mut Encoding, store: bool) {
        let mut bytes = [if store { 0x89 } else { 0x8b }, 0x80 | self.base, 0, 0, 0, 0];
        bytes[2..].copy_from_slice(&self.head.to_le_bytes());
        let address = format!("dword ptr [{} + {}]", super::register_name(self.base), self.head);
        let assembly = if store { format!("mov {address}, eax") } else { format!("mov eax, {address}") };
        e.instruction(&bytes, &assembly);
    }

    pub(super) fn commit(self, e: &mut Encoding, scratch_offset: impl Fn(usize) -> u32) {
        let Some(write) = self.write else { return; };
        self.head_access(e, false);
        self.normalize_index(e);
        e.load(0, 1, scratch_offset(write));
        self.commit_word(e, 0);
    }

    pub(super) fn commit_register(self, e: &mut Encoding, source: u8) {
        self.head_access(e, false);
        self.normalize_index(e);
        self.commit_word(e, source);
    }

    fn commit_word(self, e: &mut Encoding, source: u8) {
        self.history_access(e, true, source);
        e.instruction(&[0xff, 0xc0], "inc eax");
        self.normalize_index(e);
        self.head_access(e, true);
    }
}
