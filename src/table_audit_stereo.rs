//! Exact decoder for the planar wrappers. Inputs are admitted layout
//! and raw object bytes. The Native encoder and its listing are not used.
use super::{adjust_stack, align16, audit_frame, decode_public_publication, require, Code, ReadSite};
use crate::{plan::{Plan, ScalarType}, public::{Layout, MAGIC, MAX_FRAMES, MAX_STACK_BYTES}, Result};

fn jump(code: &mut Code<'_>, opcode: u8) -> Result<i64> {
    let (end, delta) = if opcode == 0xe9 { code.relative_branch(&[opcode])? } else { code.branch(opcode)? };
    Ok(end as i64 + i64::from(delta))
}

#[derive(Default)]
struct Exits([Vec<i64>; 5]);

impl Exits {
    fn jump(&mut self, code: &mut Code<'_>, opcode: u8, status: usize) -> Result<()> {
        self.0[status].push(jump(code, opcode)?);
        Ok(())
    }

    fn status(&self, code: &mut Code<'_>, status: usize) -> Result<()> {
        require(self.0[status].iter().all(|&target| target == code.at as i64), "stereo status branch target")?;
        code.mem(&[0xb8], status as u32)
    }
}

enum Pointer { State, Inputs, Outputs, Events }

impl Pointer {
    fn guard(&self, code: &mut Code<'_>, exits: &mut Exits, status: usize) -> Result<()> {
        let (minimum, alignment, limit): (&[u8], &[u8], &[u8]) = match self {
            Self::State => (&[0x48, 0x81, 0xf9], &[0xf7, 0xc1], &[0x4c, 0x39, 0xd9]),
            Self::Inputs => (&[0x48, 0x81, 0xfa], &[0xf7, 0xc2], &[0x4c, 0x39, 0xda]),
            Self::Outputs => (&[0x49, 0x81, 0xf8], &[0x41, 0xf7, 0xc0], &[0x4d, 0x39, 0xd8]),
            Self::Events => (&[0x49, 0x81, 0xfa], &[0x41, 0xf7, 0xc2], &[0x4d, 0x39, 0xda]),
        };
        code.mem(minimum, 65536)?;
        exits.jump(code, 0x82, status)?;
        code.mem(alignment, 3)?;
        exits.jump(code, 0x85, status)?;
        code.take(&[0x49, 0xbb])?;
        code.take(&(1u64 << 47).to_le_bytes())?;
        code.take(limit)?;
        exits.jump(code, 0x83, status)
    }

    fn extent(&self, code: &mut Code<'_>, exits: &mut Exits, status: usize, bytes: u32) -> Result<()> {
        self.guard(code, exits, status)?;
        let lea: &[u8] = match self {
            Self::State => &[0x48, 0x8d, 0x81],
            Self::Inputs => &[0x48, 0x8d, 0x82],
            Self::Outputs => &[0x49, 0x8d, 0x80],
            Self::Events => &[0x49, 0x8d, 0x82],
        };
        code.mem(lea, bytes)?;
        code.take(&[0x4c, 0x39, 0xd8])?;
        exits.jump(code, 0x87, status)
    }
}

fn rate(code: &mut Code<'_>, exits: &mut Exits) -> Result<()> {
    for (bound, opcode) in [(8000f32, 0x82), (192000f32, 0x87)] {
        code.mem(&[0x41, 0x81, 0xfa], bound.to_bits())?;
        exits.jump(code, opcode, 1)?;
    }
    Ok(())
}

fn cmp_edx(code: &mut Code<'_>, value: u32) -> Result<()> {
    if value <= 127 { code.take(&[0x83, 0xfa, value as u8]) }
    else { code.mem(&[0x81, 0xfa], value) }
}

fn state_guard(code: &mut Code<'_>, exits: &mut Exits, layout: &Layout) -> Result<()> {
    Pointer::State.extent(code, exits, 1, layout.state_bytes)?;
    for (field, word) in [(0, MAGIC), (12, layout.fingerprint)] {
        code.mem(&[0x81, 0xb9], field)?;
        code.take(&word.to_le_bytes())?;
        exits.jump(code, 0x85, 1)?;
    }
    if layout.exact_size() {
        if layout.state_bytes <= 127 {
            code.mem(&[0x83, 0xb9], 16)?;
            code.take(&[layout.state_bytes as u8])?;
        } else {
            code.mem(&[0x81, 0xb9], 16)?;
            code.take(&layout.state_bytes.to_le_bytes())?;
        }
        exits.jump(code, 0x85, 1)?;
    }
    code.mem(&[0x44, 0x8b, 0x91], 4)?;
    code.take(&[0x41, 0x83, 0xfa, 1])?;
    exits.jump(code, 0x82, 1)?;
    code.mem(&[0x41, 0x81, 0xfa], MAX_FRAMES)?;
    exits.jump(code, 0x87, 1)?;
    code.mem(&[0x44, 0x8b, 0x91], 8)?;
    rate(code, exits)
}

fn clear_rings(code: &mut Code<'_>, plan: &Plan, layout: &Layout) -> Result<()> {
    if plan.delays.is_empty() { return Ok(()); }
    code.mem(&[0x48, 0x8d, 0x81], layout.parameter_offset + plan.parameter_initial.len() as u32 * 4)?;
    code.mem(&[0x41, 0xba], plan.ring_words() as u32)?;
    let clear = code.at;
    code.mem(&[0xc7, 0x80], 0)?;
    code.take(&[0; 4])?;
    code.take(&[0x48, 0x83, 0xc0, 4, 0x41, 0x83, 0xea, 1])?;
    require(jump(code, 0x85)? == clear as i64, "stereo ring clear loop edge")
}

pub(super) fn audit_lifecycle(plan: &Plan, layout: &Layout, text: &[u8], starts: &[usize]) -> Result<()> {
    let parameter_count = plan.parameter_initial.len() as u32;
    let (inputs, outputs) = plan.channels.as_ref().map_or((u32::from(plan.has_input), 1),
        |channels| (channels.inputs, channels.outputs.len() as u32));
    for (index, bounds) in starts.windows(2).enumerate() {
        let end = bounds[1];
        let mut code = Code { bytes: &text[..end], at: bounds[0], sites: Vec::new() };
        let mut exits = Exits::default();
        match index {
            0 => {
                Pointer::State.extent(&mut code, &mut exits, 1, 48)?;
                cmp_edx(&mut code, 48)?;
                exits.jump(&mut code, 0x82, 1)?;
                for (slot, word) in [1, 48, layout.state_bytes, 4, parameter_count, inputs,
                    outputs, MAX_FRAMES, 0, 0, 8000, 192000].into_iter().enumerate() {
                    code.immediate(slot as u32 * 4, word)?;
                }
            }
            1 => {
                Pointer::State.extent(&mut code, &mut exits, 1, layout.state_bytes)?;
                cmp_edx(&mut code, layout.state_bytes)?;
                exits.jump(&mut code, 0x82, 1)?;
                code.take(&[0x66, 0x41, 0x0f, 0x7e, 0xd2])?;
                rate(&mut code, &mut exits)?;
                code.take(&[0x41, 0x83, 0xf9, 1])?;
                exits.jump(&mut code, 0x82, 1)?;
                code.mem(&[0x41, 0x81, 0xf9], MAX_FRAMES)?;
                exits.jump(&mut code, 0x87, 1)?;
                code.immediate(0, MAGIC)?;
                code.mem(&[0x44, 0x89, 0x89], 4)?;
                code.mem(&[0x44, 0x89, 0x91], 8)?;
                code.immediate(12, layout.fingerprint)?;
                if layout.exact_size() { code.immediate(16, layout.state_bytes)?; }
                for (slot, &word) in plan.state_initial.iter().chain(&plan.parameter_initial).enumerate() {
                    code.immediate((layout.header_words() + slot) as u32 * 4, word)?;
                }
                clear_rings(&mut code, plan, layout)?;
                clear_report(&mut code, plan, layout)?;
            }
            2 => {
                state_guard(&mut code, &mut exits, layout)?;
                for (slot, &word) in plan.state_initial.iter().enumerate() {
                    code.immediate((layout.header_words() + slot) as u32 * 4, word)?;
                }
                clear_rings(&mut code, plan, layout)?;
                clear_report(&mut code, plan, layout)?;
            }
            3 => {
                state_guard(&mut code, &mut exits, layout)?;
                code.immediate(0, 0)?;
            }
            4 => {
                state_guard(&mut code, &mut exits, layout)?;
                cmp_edx(&mut code, parameter_count)?;
                exits.jump(&mut code, 0x83, 2)?;
                code.take(&[0x89, 0xd0, 0x48, 0xc1, 0xe0, 2, 0x48, 0x01, 0xc8])?;
                code.store(2, 0, layout.parameter_offset)?;
            }
            _ => unreachable!("five audited stereo lifecycle functions"),
        }
        exits.status(&mut code, 0)?;
        code.take(&[0xc3])?;
        if index == 4 {
            exits.status(&mut code, 2)?;
            code.take(&[0xc3])?;
        }
        exits.status(&mut code, 1)?;
        code.take(&[0xc3])?;
        require(code.at == end, "stereo lifecycle function extent")?;
    }
    Ok(())
}

fn clear_report(code: &mut Code<'_>, plan: &Plan, layout: &Layout) -> Result<()> {
    if let Some(report) = layout.completion_offset(plan) {
        for word in 0..4 {
            code.immediate(report + word * 4, 0)?;
        }
    }
    Ok(())
}

fn cmp_parameter_count(code: &mut Code<'_>, count: u32) -> Result<()> {
    if count <= 127 { code.take(&[0x83, 0xf8, count as u8]) }
    else { code.mem(&[0x3d], count) }
}

fn event_preflight(code: &mut Code<'_>, exits: &mut Exits, frame: u32, parameter_count: u32) -> Result<()> {
    code.mem(&[0x44, 0x8b, 0x94, 0x24], frame + 48)?;
    code.mem(&[0x44, 0x89, 0x94, 0x24], 112)?;
    code.mem(&[0x41, 0x81, 0xfa], 4096)?;
    exits.jump(code, 0x87, 4)?;
    code.take(&[0x41, 0x83, 0xfa, 0])?;
    let no_events = jump(code, 0x84)?;
    code.take(&[0x41, 0x83, 0xf9, 0])?;
    exits.jump(code, 0x84, 4)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], frame + 40)?;
    code.mem(&[0x4c, 0x89, 0x94, 0x24], 96)?;
    Pointer::Events.guard(code, exits, 4)?;
    code.mem(&[0x8b, 0x84, 0x24], 112)?;
    code.take(&[0x48, 0x6b, 0xc0, 12, 0x4c, 0x01, 0xd0, 0x4c, 0x39, 0xd8])?;
    exits.jump(code, 0x87, 4)?;
    code.mem(&[0x48, 0x89, 0x84, 0x24], 104)?;
    code.take(&[0x48, 0x39, 0xc8])?;
    let before = jump(code, 0x86)?;
    code.mem(&[0x4c, 0x3b, 0x94, 0x24], 8)?;
    let after = jump(code, 0x83)?;
    exits.jump(code, 0xe9, 4)?;
    require([before, after] == [code.at as i64; 2], "stereo event/state span branches")?;
    code.mem(&[0xc7, 0x84, 0x24], 120)?;
    code.take(&[0; 4])?;
    code.mem(&[0x44, 0x8b, 0x9c, 0x24], 112)?;
    let scan = code.at;
    code.mem(&[0x41, 0x8b, 0x82], 0)?;
    code.take(&[0x44, 0x39, 0xc8])?;
    exits.jump(code, 0x83, 4)?;
    code.mem(&[0x3b, 0x84, 0x24], 120)?;
    exits.jump(code, 0x82, 4)?;
    code.mem(&[0x89, 0x84, 0x24], 120)?;
    code.mem(&[0x41, 0x8b, 0x82], 4)?;
    cmp_parameter_count(code, parameter_count)?;
    exits.jump(code, 0x83, 4)?;
    code.take(&[0x49, 0x83, 0xc2, 12, 0x41, 0xff, 0xcb])?;
    require(jump(code, 0x85)? == scan as i64, "stereo event preflight loop edge")?;
    require(no_events == code.at as i64, "stereo zero-event preflight branch")
}

fn event_output_spans(code: &mut Code<'_>, exits: &mut Exits, outputs: &[(u32, u32)]) -> Result<()> {
    code.mem(&[0x83, 0xbc, 0x24], 112)?;
    code.take(&[0])?;
    let empty = jump(code, 0x84)?;
    code.mem(&[0x48, 0x8b, 0x84, 0x24], 104)?;
    code.mem(&[0x4c, 0x8b, 0x94, 0x24], 96)?;
    for &(slot, end) in outputs {
        code.mem(&[0x48, 0x3b, 0x84, 0x24], slot)?;
        let before = jump(code, 0x86)?;
        code.mem(&[0x4c, 0x3b, 0x94, 0x24], end)?;
        let after = jump(code, 0x83)?;
        exits.jump(code, 0xe9, 4)?;
        require([before, after] == [code.at as i64; 2], "stereo event/output span branches")?;
    }
    require(empty == code.at as i64, "stereo zero-event output branch")
}

fn preflight(code: &mut Code<'_>, exits: &mut Exits, layout: &Layout, inputs: &[(u32, u32)], outputs: &[(u32, u32)],
    events: Option<(u32, u32)>) -> Result<()> {
    code.mem(&[0x48, 0x89, 0x8c, 0x24], 0)?;
    code.mem(&[0x44, 0x89, 0x8c, 0x24], 24)?;
    state_guard(code, exits, layout)?;
    code.mem(&[0x48, 0x89, 0x84, 0x24], 8)?;
    code.mem(&[0x44, 0x3b, 0x89], 4)?;
    exits.jump(code, 0x87, 2)?;
    if let Some((frame, parameter_count)) = events { event_preflight(code, exits, frame, parameter_count)?; }
    code.take(&[0x41, 0x83, 0xf9, 0])?;
    exits.jump(code, 0x84, 0)?;
    if !inputs.is_empty() {
        Pointer::Inputs.extent(code, exits, 3, inputs.len() as u32 * 8)?;
        code.mem(&[0xf7, 0xc2], 7)?;
        exits.jump(code, 0x85, 3)?;
    }
    Pointer::Outputs.extent(code, exits, 3, outputs.len() as u32 * 8)?;
    code.mem(&[0x41, 0xf7, 0xc0], 7)?;
    exits.jump(code, 0x85, 3)?;

    // Read each declared pointer exactly once before any sample store.
    for (index, &(slot, _)) in inputs.iter().enumerate() {
        code.mem(&[0x4c, 0x8b, 0x92], index as u32 * 8)?;
        code.mem(&[0x4c, 0x89, 0x94, 0x24], slot)?;
    }
    for (index, &(slot, _)) in outputs.iter().enumerate() {
        code.mem(&[0x4d, 0x8b, 0x90], index as u32 * 8)?;
        code.mem(&[0x4c, 0x89, 0x94, 0x24], slot)?;
    }
    code.take(&[0x44, 0x89, 0xc8, 0x48, 0xc1, 0xe0, 2])?;
    code.mem(&[0x48, 0x89, 0x84, 0x24], 16)?;
    for &(slot, end) in inputs.iter().chain(outputs) {
        code.mem(&[0x4c, 0x8b, 0x84, 0x24], slot)?;
        Pointer::Outputs.guard(code, exits, 3)?;
        code.mem(&[0x48, 0x8b, 0x84, 0x24], 16)?;
        code.take(&[0x4c, 0x01, 0xc0, 0x4c, 0x39, 0xd8])?;
        exits.jump(code, 0x87, 3)?;
        code.mem(&[0x48, 0x89, 0x84, 0x24], end)?;
        code.take(&[0x48, 0x39, 0xc8])?;
        let before = jump(code, 0x86)?;
        code.mem(&[0x4c, 0x3b, 0x84, 0x24], 8)?;
        let after = jump(code, 0x83)?;
        exits.jump(code, 0xe9, 3)?;
        require([before, after] == [code.at as i64; 2], "stereo state/span branch target")?;
    }
    // Reject output overlap. For each input/output pair allow exact alias
    // or disjoint half-open extents. Shared inputs are left alone.
    let output_pairs = outputs.iter().enumerate().flat_map(|(i, &first)| {
        outputs[i + 1..].iter().map(move |&second| (first, second, false))
    });
    let input_pairs = inputs.iter().flat_map(|&input| outputs.iter().map(move |&output| (input, output, true)));
    for ((first, first_end), (second, second_end), allow_equal) in output_pairs.chain(input_pairs) {
        code.mem(&[0x48, 0x8b, 0x84, 0x24], first)?;
        code.mem(&[0x4c, 0x8b, 0x94, 0x24], second)?;
        let exact = if allow_equal {
            code.take(&[0x4c, 0x39, 0xd0])?;
            Some(jump(code, 0x84)?)
        } else { None };
        code.mem(&[0x48, 0x3b, 0x84, 0x24], second_end)?;
        let after = jump(code, 0x83)?;
        code.mem(&[0x4c, 0x3b, 0x94, 0x24], first_end)?;
        let before = jump(code, 0x83)?;
        exits.jump(code, 0xe9, 3)?;
        require([before, after] == [code.at as i64; 2] && exact.is_none_or(|target| target == code.at as i64),
            "stereo alias branch target")?;
    }
    if events.is_some() { event_output_spans(code, exits, outputs)?; }
    Ok(())
}

fn apply_events(code: &mut Code<'_>, parameter_count: u32) -> Result<()> {
    let apply = code.at;
    code.mem(&[0x44, 0x8b, 0x94, 0x24], 116)?;
    code.mem(&[0x44, 0x3b, 0x94, 0x24], 112)?;
    let exhausted = jump(code, 0x83)?;
    code.take(&[0x44, 0x89, 0xd0, 0x48, 0x6b, 0xc0, 12])?;
    code.mem(&[0x4c, 0x8b, 0x8c, 0x24], 96)?;
    code.take(&[0x49, 0x01, 0xc1])?;
    code.mem(&[0x44, 0x8b, 0x9c, 0x24], 120)?;
    code.mem(&[0x41, 0x8b, 0x81], 0)?;
    code.take(&[0x44, 0x39, 0xd8])?;
    let later = jump(code, 0x87)?;
    let earlier = jump(code, 0x82)?;
    code.mem(&[0x41, 0x8b, 0x81], 4)?;
    cmp_parameter_count(code, parameter_count)?;
    let bad_index = jump(code, 0x83)?;
    code.mem(&[0x45, 0x8b, 0x91], 8)?;
    code.take(&[0x48, 0xc1, 0xe0, 2, 0x48, 0x01, 0xd0])?;
    code.mem(&[0x44, 0x89, 0x90], 0)?;
    require([earlier, bad_index] == [code.at as i64; 2], "stereo event skip branches")?;
    code.mem(&[0x8b, 0x84, 0x24], 116)?;
    code.take(&[0x83, 0xc0, 1])?;
    code.mem(&[0x89, 0x84, 0x24], 116)?;
    require(jump(code, 0xe9)? == apply as i64, "stereo event application loop edge")?;
    require([exhausted, later] == [code.at as i64; 2], "stereo event-to-frame branches")
}

pub(super) fn audit_process(plan: &Plan, layout: &Layout, text: &[u8], unwind: &[u8],
    process: usize, start: usize, end: usize, events: bool) -> Result<(Vec<ReadSite>, usize)> {
    let samples = plan.mode_offset() + 4 + if plan.completion.is_some() { 16 } else { 0 };
    let channels = plan.channels.as_ref().ok_or("missing planar Plan channels")?;
    let (input_count, output_count) = (channels.inputs as usize, channels.outputs.len());
    let base = if events { 128 } else { 96 };
    let extra_inputs = input_count.saturating_sub(2) as u32;
    let extra_end = extra_inputs + output_count.saturating_sub(2) as u32;
    let slot = |index| (base + 16 * index, base + 16 * index + 8);
    let inputs: Vec<_> = [(32, 64), (40, 72)].into_iter().chain((0..extra_inputs).map(slot)).take(input_count).collect();
    let outputs: Vec<_> = [(48, 80), (56, 88)].into_iter().chain((extra_inputs..extra_end).map(slot)).take(output_count).collect();
    let context = base + 16 * extra_end;
    let sample_end = samples as usize + input_count.max(output_count) * 4;
    let frame = align16(sample_end)? + context as usize + 8;
    require(frame < MAX_STACK_BYTES && layout.context_words(plan) * 4 == samples as usize, "planar table frame bound")?;
    let at = audit_frame(text, unwind, process, frame as u32)?;
    let mut code = Code { bytes: text, at, sites: Vec::new() };
    let mut exits = Exits::default();
    let parameter_count = plan.parameter_initial.len() as u32;
    preflight(&mut code, &mut exits, layout, &inputs, &outputs, events.then_some((frame as u32, parameter_count)))?;
    let state_types = plan.completion.map(|_| plan.persistent_types()).transpose()?;
    for slot in 0..plan.state_initial.len() {
        code.mem(&[0x8b, 0x81], (layout.header_words() + slot) as u32 * 4)?;
        if state_types.as_ref().is_some_and(|types| types[slot] == ScalarType::Bool) {
            // A raw public bool slot is a truth value for the completion DAG.
            code.take(&[0x85, 0xc0, 0x0f, 0x95, 0xc0, 0x0f, 0xb6, 0xc0])?;
        }
        code.mem(&[0x89, 0x84, 0x24], context + slot as u32 * 4)?;
    }
    code.mem(&[0x4c, 0x8b, 0x84, 0x24], 0)?;
    code.mem(&[0x49, 0x8d, 0x90], layout.parameter_offset)?;
    code.mem(&[0x48, 0x8d, 0x8c, 0x24], context)?;
    if !events { code.mem(&[0x44, 0x8b, 0x9c, 0x24], 24)?; }
    code.load(3, 8, 8)?;
    if events {
        for slot in [116, 120] {
            code.mem(&[0xc7, 0x84, 0x24], slot)?;
            code.take(&[0; 4])?;
        }
    }
    code.mode(plan)?;
    let loop_start = code.at;
    if events { apply_events(&mut code, parameter_count)?; }
    for (lane, &(slot, _)) in inputs.iter().enumerate() {
        code.mem(&[0x4c, 0x8b, 0x8c, 0x24], slot)?;
        code.mem(&[0x41, 0x8b, 0x81], 0)?;
        code.mem(&[0x89, 0x81], samples + lane as u32 * 4)?;
        code.take(&[0x49, 0x83, 0xc1, 4])?;
        code.mem(&[0x4c, 0x89, 0x8c, 0x24], slot)?;
    }
    require(code.at == start, "stereo table body entry")?;
    code.body_mode(plan, if events { "aud_process_channels_events" } else { "aud_process_channels" }, true)?;
    require(code.at == end, "stereo table body exit")?;
    for (lane, &(slot, _)) in outputs.iter().enumerate() {
        code.mem(&[0x4c, 0x8b, 0x8c, 0x24], slot)?;
        code.mem(&[0x8b, 0x81], samples + lane as u32 * 4)?;
        code.mem(&[0x41, 0x89, 0x81], 0)?;
        code.take(&[0x49, 0x83, 0xc1, 4])?;
        code.mem(&[0x4c, 0x89, 0x8c, 0x24], slot)?;
    }
    if events {
        code.mem(&[0x8b, 0x84, 0x24], 120)?;
        code.take(&[0x83, 0xc0, 1])?;
        code.mem(&[0x89, 0x84, 0x24], 120)?;
        code.mem(&[0x3b, 0x84, 0x24], 24)?;
        require(jump(&mut code, 0x82)? == loop_start as i64, "stereo event frame loop edge")?;
    } else {
        code.take(&[0x41, 0xff, 0xcb])?;
        require(jump(&mut code, 0x85)? == loop_start as i64, "stereo loop back edge")?;
    }
    let reload = decode_public_publication(&mut code, plan, layout)?;
    let mut returns = Vec::new();
    let statuses: &[usize] = if events { &[0, 1, 2, 4, 3] } else { &[0, 1, 2, 3] };
    for &status in statuses {
        exits.status(&mut code, status)?;
        if status != 3 { returns.push(jump(&mut code, 0xe9)?); }
    }
    require(returns.iter().all(|&target| target == code.at as i64), "stereo return branch target")?;
    code.take(&adjust_stack(frame as u32, 0xc4))?;
    code.take(&[0xc3])?;
    require(code.at == text.len(), "stereo process extent")?;
    Ok((code.sites, reload))
}
