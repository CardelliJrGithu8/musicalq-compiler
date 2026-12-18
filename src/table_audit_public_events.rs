//! Independent decoder for the fixed public Native event wrapper.
use super::{adjust_stack, audit_frame, bad, decode_public_publication, require, Code, ReadSite};
use crate::{plan::Plan, public::Layout, Result};

#[derive(Clone, Copy)]
enum Label {
    BadState, BadFrames, BadEvents, BadBuffers, Success, Return,
    EventStateSeparate, EventOutputSeparate, ValidateEvents, EventsValid,
    OutputSeparate, InputSeparate, BuffersValid, ApplyEvents, AdvanceEvent, Tick,
}

struct Branches {
    targets: [Option<usize>; Label::Tick as usize + 1],
    pending: Vec<(Label, i64)>,
}

impl Branches {
    fn new() -> Self { Self { targets: [None; Label::Tick as usize + 1], pending: Vec::new() } }

    fn label(&mut self, code: &Code<'_>, label: Label) {
        self.targets[label as usize] = Some(code.at);
    }

    fn branch(&mut self, code: &mut Code<'_>, condition: Option<u8>, label: Label) -> Result<()> {
        let (after, delta) = match condition {
            Some(opcode) => code.branch(opcode)?,
            None => code.relative_branch(&[0xe9])?,
        };
        self.pending.push((label, after as i64 + delta as i64));
        Ok(())
    }

    fn verify(self) -> Result<()> {
        for (label, target) in self.pending {
            let expected = self.targets[label as usize].ok_or_else(|| bad("unbound public event branch"))?;
            require(target == expected as i64, "public event branch target")?;
        }
        Ok(())
    }
}

/// Check the full width/alignment guard, using explicit register encodings.
fn pointer(code: &mut Code<'_>, branch: &mut Branches, register: u8, fail: Label) -> Result<()> {
    let (cmp_min, test, cmp_limit): (&[u8], &[u8], &[u8]) = match register {
        1 => (&[0x48, 0x81, 0xf9], &[0xf7, 0xc1], &[0x4c, 0x39, 0xd9]),
        2 => (&[0x48, 0x81, 0xfa], &[0xf7, 0xc2], &[0x4c, 0x39, 0xda]),
        8 => (&[0x49, 0x81, 0xf8], &[0x41, 0xf7, 0xc0], &[0x4d, 0x39, 0xd8]),
        10 => (&[0x49, 0x81, 0xfa], &[0x41, 0xf7, 0xc2], &[0x4d, 0x39, 0xda]),
        _ => return Err(bad("unsupported public event pointer register")),
    };
    code.mem(cmp_min, 65_536)?;
    branch.branch(code, Some(0x82), fail)?;
    code.mem(test, 3)?;
    branch.branch(code, Some(0x85), fail)?;
    code.take(&[0x49, 0xbb])?;
    code.take(&(1u64 << 47).to_le_bytes())?;
    code.take(cmp_limit)?;
    branch.branch(code, Some(0x83), fail)
}

fn extent(code: &mut Code<'_>, branch: &mut Branches, bytes: u32) -> Result<()> {
    pointer(code, branch, 1, Label::BadState)?;
    code.mem(&[0x48, 0x8d, 0x81], bytes)?;
    code.take(&[0x4c, 0x39, 0xd8])?;
    branch.branch(code, Some(0x87), Label::BadState)
}

pub(super) fn audit_query(text: &[u8], start: usize, end: usize) -> Result<()> {
    let mut code = Code { bytes: &text[..end], at: start, sites: Vec::new() };
    let mut branches = Branches::new();
    extent(&mut code, &mut branches, 20)?;
    code.take(&[0x83, 0xfa, 20])?;
    branches.branch(&mut code, Some(0x82), Label::BadState)?;
    for (index, word) in [1, 20, 12, 4, 4096].into_iter().enumerate() {
        code.immediate(index as u32 * 4, word)?;
    }
    code.mem(&[0xb8], 0)?;
    code.take(&[0xc3])?;
    branches.label(&code, Label::BadState);
    code.mem(&[0xb8], 1)?;
    code.take(&[0xc3])?;
    require(code.at == end, "public event query extent")?;
    branches.verify()
}

fn cmp_parameter_count(code: &mut Code<'_>, count: u32) -> Result<()> {
    if count <= 127 { code.take(&[0x83, 0xf8, count as u8]) }
    else { code.mem(&[0x3d], count) }
}

fn buffer(code: &mut Code<'_>, branches: &mut Branches, output: bool) -> Result<()> {
    let (register, add, cmp, separate, end_slot): (u8, &[u8], &[u8], Label, u32) = if output {
        (8, &[0x4c, 0x01, 0xc0], &[0x4d, 0x39, 0xd0], Label::OutputSeparate, 48)
    } else {
        (2, &[0x48, 0x01, 0xd0], &[0x4c, 0x39, 0xd2], Label::InputSeparate, 40)
    };
    pointer(code, branches, register, Label::BadBuffers)?;
    code.take(&[0x44, 0x89, 0xc8, 0x48, 0xc1, 0xe0, 2])?;
    code.take(add)?;
    code.take(&[0x4c, 0x39, 0xd8])?;
    branches.branch(code, Some(0x87), Label::BadBuffers)?;
    code.mem(&[0x48, 0x89, 0x84, 0x24], end_slot)?;
    code.take(&[0x48, 0x39, 0xc8])?;
    branches.branch(code, Some(0x86), separate)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], 32)?;
    code.take(cmp)?;
    branches.branch(code, Some(0x83), separate)?;
    branches.branch(code, None, Label::BadBuffers)?;
    branches.label(code, separate);
    Ok(())
}

fn save_arguments(code: &mut Code<'_>) -> Result<()> {
    for (rex, modrm, slot) in [(0x48, 0x8c, 0), (0x48, 0x94, 8), (0x4c, 0x84, 16), (0x44, 0x8c, 24)] {
        code.mem(&[rex, 0x89, modrm, 0x24], slot)?;
    }
    Ok(())
}

fn state_guard(code: &mut Code<'_>, branches: &mut Branches, layout: &Layout) -> Result<()> {
    use Label::*;
    extent(code, branches, layout.state_bytes)?;
    for (field, word) in [(0, 0x4155_4401), (12, layout.fingerprint)] {
        code.mem(&[0x81, 0xb9], field)?;
        code.take(&word.to_le_bytes())?;
        branches.branch(code, Some(0x85), BadState)?;
    }
    if layout.exact_size() {
        if layout.state_bytes <= 127 {
            code.mem(&[0x83, 0xb9], 16)?;
            code.take(&[layout.state_bytes as u8])?;
        } else {
            code.mem(&[0x81, 0xb9], 16)?;
            code.take(&layout.state_bytes.to_le_bytes())?;
        }
        branches.branch(code, Some(0x85), BadState)?;
    }
    code.mem(&[0x44, 0x8b, 0x91], 4)?;
    code.take(&[0x41, 0x83, 0xfa, 1])?;
    branches.branch(code, Some(0x82), BadState)?;
    code.mem(&[0x41, 0x81, 0xfa], 4096)?;
    branches.branch(code, Some(0x87), BadState)?;
    code.mem(&[0x44, 0x8b, 0x91], 8)?;
    for (rate, opcode) in [(8000.0f32, 0x82), (192000.0, 0x87)] {
        code.mem(&[0x41, 0x81, 0xfa], rate.to_bits())?;
        branches.branch(code, Some(opcode), BadState)?;
    }
    code.mem(&[0x48, 0x89, 0x84, 0x24], 32)?;
    code.mem(&[0x41, 0x81, 0xf9], 4096)?;
    branches.branch(code, Some(0x87), BadFrames)?;
    code.mem(&[0x44, 0x3b, 0x89], 4)?;
    branches.branch(code, Some(0x87), BadFrames)
}

fn buffers(code: &mut Code<'_>, branches: &mut Branches, plan: &Plan) -> Result<()> {
    use Label::*;
    buffer(code, branches, true)?;
    if plan.has_input {
        buffer(code, branches, false)?;
        code.take(&[0x4c, 0x39, 0xc2])?;
        branches.branch(code, Some(0x84), BuffersValid)?;
        code.take(&[0x4c, 0x39, 0xc0])?;
        branches.branch(code, Some(0x86), BuffersValid)?;
        code.mem(&[0x4c, 0x8b, 0x94, 0x24], 48)?;
        code.take(&[0x49, 0x39, 0xd2])?;
        branches.branch(code, Some(0x86), BuffersValid)?;
        branches.branch(code, None, BadBuffers)?;
    }
    branches.label(code, BuffersValid);
    Ok(())
}

fn import_state(code: &mut Code<'_>, plan: &Plan, layout: &Layout, context: u32) -> Result<()> {
    let types = if plan.completion.is_some() { plan.persistent_types()? } else { Vec::new() };
    for slot in 0..plan.state_initial.len() as u32 {
        code.mem(&[0x8b, 0x81], (layout.header_words() as u32 + slot) * 4)?;
        if types.get(slot as usize) == Some(&crate::plan::ScalarType::Bool) {
            code.take(&[0x85, 0xc0, 0x0f, 0x95, 0xc0, 0x0f, 0xb6, 0xc0])?;
        }
        code.mem(&[0x89, 0x84, 0x24], context + slot * 4)?;
    }
    Ok(())
}

pub(super) fn audit_ordinary_preflight(plan: &Plan, layout: &Layout, text: &[u8], start: usize, end: usize,
    statuses: [usize; 4]) -> Result<()> {
    use Label::*;
    let mut code = Code { bytes: &text[..end], at: start, sites: Vec::new() };
    let mut branches = Branches::new();
    save_arguments(&mut code)?;
    state_guard(&mut code, &mut branches, layout)?;
    code.take(&[0x41, 0x83, 0xf9, 0])?;
    branches.branch(&mut code, Some(0x84), Success)?;
    buffers(&mut code, &mut branches, plan)?;
    import_state(&mut code, plan, layout, 64)?;
    require(code.at == end, "public ordinary table preflight extent")?;
    for (label, position) in [Success, BadState, BadFrames, BadBuffers].into_iter().zip(statuses) {
        branches.targets[label as usize] = Some(position);
    }
    branches.verify()
}

fn preflight(code: &mut Code<'_>, branches: &mut Branches, plan: &Plan, layout: &Layout, frame: u32) -> Result<()> {
    use Label::*;
    save_arguments(code)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], frame + 40)?;
    code.mem(&[0x4c, 0x89, 0x94, 0x24], 56)?;
    code.mem(&[0x44, 0x8b, 0x94, 0x24], frame + 48)?;
    code.mem(&[0x44, 0x89, 0x94, 0x24], 64)?;
    state_guard(code, branches, layout)?;
    code.mem(&[0x44, 0x8b, 0x94, 0x24], 64)?;
    code.mem(&[0x41, 0x81, 0xfa], 4096)?;
    branches.branch(code, Some(0x87), BadEvents)?;
    code.take(&[0x41, 0x83, 0xfa, 0])?;
    branches.branch(code, Some(0x84), EventsValid)?;
    code.take(&[0x41, 0x83, 0xf9, 0])?;
    branches.branch(code, Some(0x84), BadEvents)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], 56)?;
    pointer(code, branches, 10, BadEvents)?;
    code.mem(&[0x8b, 0x84, 0x24], 64)?;
    code.take(&[0x48, 0x6b, 0xc0, 12, 0x4c, 0x01, 0xd0, 0x4c, 0x39, 0xd8])?;
    branches.branch(code, Some(0x87), BadEvents)?;
    code.take(&[0x48, 0x39, 0xc8])?;
    branches.branch(code, Some(0x86), EventStateSeparate)?;
    code.mem(&[0x4c, 0x8b, 0x9c, 0x24], 32)?;
    code.take(&[0x4d, 0x39, 0xda])?;
    branches.branch(code, Some(0x83), EventStateSeparate)?;
    branches.branch(code, None, BadEvents)?;
    branches.label(code, EventStateSeparate);
    code.take(&[0x4c, 0x39, 0xc0])?;
    branches.branch(code, Some(0x86), EventOutputSeparate)?;
    code.take(&[0x44, 0x89, 0xc8, 0x48, 0xc1, 0xe0, 2, 0x4c, 0x01, 0xc0, 0x4c, 0x39, 0xd0])?;
    branches.branch(code, Some(0x86), EventOutputSeparate)?;
    branches.branch(code, None, BadEvents)?;
    branches.label(code, EventOutputSeparate);
    code.mem(&[0xc7, 0x84, 0x24], 80)?;
    code.take(&[0; 4])?;
    code.mem(&[0x44, 0x8b, 0x9c, 0x24], 64)?;
    branches.label(code, ValidateEvents);
    code.mem(&[0x41, 0x8b, 0x82], 0)?;
    code.take(&[0x44, 0x39, 0xc8])?;
    branches.branch(code, Some(0x83), BadEvents)?;
    code.mem(&[0x3b, 0x84, 0x24], 80)?;
    branches.branch(code, Some(0x82), BadEvents)?;
    code.mem(&[0x89, 0x84, 0x24], 80)?;
    code.mem(&[0x41, 0x8b, 0x82], 4)?;
    cmp_parameter_count(code, plan.parameter_initial.len() as u32)?;
    branches.branch(code, Some(0x83), BadEvents)?;
    code.take(&[0x49, 0x83, 0xc2, 12, 0x41, 0xff, 0xcb])?;
    branches.branch(code, Some(0x85), ValidateEvents)?;
    branches.label(code, EventsValid);
    code.take(&[0x41, 0x83, 0xf9, 0])?;
    branches.branch(code, Some(0x84), Success)?;
    buffers(code, branches, plan)
}

pub(super) fn audit_process(plan: &Plan, layout: &Layout, text: &[u8], unwind: &[u8],
    process: usize, start: usize, end: usize) -> Result<(Vec<ReadSite>, usize)> {
    use Label::*;
    let frame = (layout.frame_bytes + 32) as u32;
    require(frame < 4096, "public event frame bound")?;
    let at = audit_frame(text, unwind, process, frame)?;
    let mut code = Code { bytes: text, at, sites: Vec::new() };
    let mut branches = Branches::new();
    preflight(&mut code, &mut branches, plan, layout, frame)?;
    import_state(&mut code, plan, layout, 96)?;
    code.mem(&[0x4c, 0x8b, 0x84, 0x24], 0)?;
    code.mem(&[0x49, 0x8d, 0x90], layout.parameter_offset)?;
    code.mem(&[0x48, 0x8d, 0x8c, 0x24], 96)?;
    code.load(3, 8, 8)?;
    for slot in [72, 80] {
        code.mem(&[0xc7, 0x84, 0x24], slot)?;
        code.take(&[0; 4])?;
    }
    code.mode(plan)?;
    branches.label(&code, ApplyEvents);
    code.mem(&[0x44, 0x8b, 0x94, 0x24], 72)?;
    code.mem(&[0x44, 0x3b, 0x94, 0x24], 64)?;
    branches.branch(&mut code, Some(0x83), Tick)?;
    code.take(&[0x44, 0x89, 0xd0, 0x48, 0x6b, 0xc0, 12])?;
    code.mem(&[0x4c, 0x8b, 0x8c, 0x24], 56)?;
    code.take(&[0x49, 0x01, 0xc1])?;
    code.mem(&[0x44, 0x8b, 0x9c, 0x24], 80)?;
    code.mem(&[0x41, 0x8b, 0x81], 0)?;
    code.take(&[0x44, 0x39, 0xd8])?;
    branches.branch(&mut code, Some(0x87), Tick)?;
    branches.branch(&mut code, Some(0x82), AdvanceEvent)?;
    code.mem(&[0x41, 0x8b, 0x81], 4)?;
    cmp_parameter_count(&mut code, plan.parameter_initial.len() as u32)?;
    branches.branch(&mut code, Some(0x83), AdvanceEvent)?;
    code.mem(&[0x45, 0x8b, 0x91], 8)?;
    code.take(&[0x48, 0xc1, 0xe0, 2, 0x48, 0x01, 0xd0])?;
    code.mem(&[0x44, 0x89, 0x90], 0)?;
    branches.label(&code, AdvanceEvent);
    code.mem(&[0x8b, 0x84, 0x24], 72)?;
    code.take(&[0x83, 0xc0, 1])?;
    code.mem(&[0x89, 0x84, 0x24], 72)?;
    branches.branch(&mut code, None, ApplyEvents)?;
    branches.label(&code, Tick);
    code.mem(&[0x4c, 0x8b, 0x8c, 0x24], 8)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], 16)?;
    if plan.has_input { code.load(2, 9, 0)?; }
    require(code.at == start, "public event table body entry")?;
    code.body_public_mono(plan, "aud_process_events", layout)?;
    require(code.at == end, "public event table body exit")?;
    code.store(0, 10, 0)?;
    if plan.has_input {
        code.take(&[0x49, 0x83, 0xc1, 4])?;
        code.mem(&[0x4c, 0x89, 0x8c, 0x24], 8)?;
    }
    code.take(&[0x49, 0x83, 0xc2, 4])?;
    code.mem(&[0x4c, 0x89, 0x94, 0x24], 16)?;
    code.mem(&[0x8b, 0x84, 0x24], 80)?;
    code.take(&[0x83, 0xc0, 1])?;
    code.mem(&[0x89, 0x84, 0x24], 80)?;
    code.mem(&[0x3b, 0x84, 0x24], 24)?;
    branches.branch(&mut code, Some(0x82), ApplyEvents)?;
    let reload = decode_public_publication(&mut code, plan, layout)?;
    for (label, value) in [(Success, 0), (BadState, 1), (BadFrames, 2), (BadEvents, 4), (BadBuffers, 3)] {
        branches.label(&code, label);
        code.mem(&[0xb8], value)?;
        if value != 3 { branches.branch(&mut code, None, Return)?; }
    }
    branches.label(&code, Return);
    code.take(&adjust_stack(frame, 0xc4))?;
    code.take(&[0xc3])?;
    require(code.at == text.len(), "public event table process tail extent")?;
    branches.verify()?;
    Ok((code.sites, reload))
}
