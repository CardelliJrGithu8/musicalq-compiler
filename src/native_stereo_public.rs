//! Native planar processes with ordinary and direct event entry points.
use super::{emit_apply_events, emit_body, emit_event_record_scan, native, Body, EventSlots, Layout, Plan, Result,
    TableBody, Writer, FP_MODE, R8, R9, R10, R11, RCX, RDX, RSP};

const STATE: u32 = 0;
const STATE_END: u32 = 8;
const SAMPLE_BYTES: u32 = 16;
const FRAMES: u32 = 24;
const CONTEXT: u32 = 96;
const EVENT_CONTEXT: u32 = 128;
const EVENT_END: u32 = 104;
const EVENTS: EventSlots = EventSlots { list: 96, count: 112, cursor: 116, frame: 120 };

#[derive(Clone, Copy)]
struct Plane {
    pointer: u32,
    end: u32,
    name: &'static str,
}

const INPUTS: [Plane; 2] = [Plane { pointer: 32, end: 64, name: "left" }, Plane { pointer: 40, end: 72, name: "right" }];
const OUTPUTS: [Plane; 2] = [Plane { pointer: 48, end: 80, name: "left" }, Plane { pointer: 56, end: 88, name: "right" }];
const EXTRA_INPUTS: [&str; 6] = ["key", "in4", "in5", "in6", "in7", "in8"];
const EXTRA_OUTPUTS: [&str; 6] = ["out3", "out4", "out5", "out6", "out7", "out8"];

pub(super) fn frame_bytes(plan: &Plan) -> usize {
    let channels = plan.channels.as_ref().expect("admitted Native planar channels");
    let (inputs, outputs) = (channels.inputs as usize, channels.outputs.len());
    let sample_bytes = inputs.max(outputs) * 4;
    let extra_slots = 16 * (inputs.saturating_sub(2) + outputs.saturating_sub(2));
    // Eight bytes after the aligned scratch keeps the Win64 frame aligned.
    CONTEXT as usize + extra_slots + ((plan.ring_start_word() * 4 + sample_bytes + 15) & !15) + 8
}

fn planes(first: [Plane; 2], extra_names: &[&'static str], count: usize, next: &mut u32) -> Vec<Plane> {
    let mut slots = first[..count.min(2)].to_vec();
    for &name in extra_names.iter().take(count.saturating_sub(2)) {
        slots.push(Plane { pointer: *next, end: *next + 8, name });
        *next += 16;
    }
    slots
}

fn snapshot_array(w: &mut Writer, array: u8, planes: &[Plane]) {
    for (index, plane) in planes.iter().enumerate() {
        w.load(R10, array, index as u32 * 8, true);
        w.store(R10, RSP, plane.pointer, true);
    }
}

fn validate_span(w: &mut Writer, plane: &Plane, valid: &str) {
    w.load(R8, RSP, plane.pointer, true);
    w.pointer(R8, "badbuffers");
    w.load(0, RSP, SAMPLE_BYTES, true);
    w.add_register(0, R8);
    w.cmp_register(0, R11, true);
    w.branch(Some(7), "badbuffers");
    w.store(0, RSP, plane.end, true);
    w.cmp_register(0, RCX, true);
    w.branch(Some(6), valid);
    w.cmp_memory(R8, RSP, STATE_END, true);
    w.branch(Some(3), valid);
    w.branch(None, "badbuffers");
    w.label(valid);
}

fn validate_pair(w: &mut Writer, first: &Plane, second: &Plane, permit_same: bool, valid: &str) {
    w.load(0, RSP, first.pointer, true);
    w.load(R10, RSP, second.pointer, true);
    if permit_same {
        w.cmp_register(0, R10, true);
        w.branch(Some(4), valid);
    }
    w.cmp_memory(0, RSP, second.end, true);
    w.branch(Some(3), valid);
    w.cmp_memory(R10, RSP, first.end, true);
    w.branch(Some(3), valid);
    w.branch(None, "badbuffers");
    w.label(valid);
}

fn advance(w: &mut Writer, plane: &Plane) {
    w.imm(0, R9, 4, true, "add");
    w.store(R9, RSP, plane.pointer, true);
}

fn validate_events(plan: &Plan, frame: usize, w: &mut Writer) {
    // Win64 places the fifth and sixth arguments in the caller's frame.
    w.load(R10, RSP, frame as u32 + 48, false);
    w.store(R10, RSP, EVENTS.count, false);
    w.cmp_immediate(R10, 4096, false);
    w.branch(Some(7), "badevents");
    w.cmp_immediate(R10, 0, false);
    w.branch(Some(4), "events_valid");
    w.cmp_immediate(R9, 0, false);
    w.branch(Some(4), "badevents");
    w.load(R10, RSP, frame as u32 + 40, true);
    w.store(R10, RSP, EVENTS.list, true);
    w.pointer(R10, "badevents");
    w.load(0, RSP, EVENTS.count, false);
    w.multiply_small(0, 0, 12);
    w.add_register(0, R10);
    w.cmp_register(0, R11, true);
    w.branch(Some(7), "badevents");
    w.store(0, RSP, EVENT_END, true);
    w.cmp_register(0, RCX, true);
    w.branch(Some(6), "events_state_separate");
    w.cmp_memory(R10, RSP, STATE_END, true);
    w.branch(Some(3), "events_state_separate");
    w.branch(None, "badevents");
    w.label("events_state_separate");
    emit_event_record_scan(plan, EVENTS, w);
    w.label("events_valid");
}

fn validate_event_outputs(w: &mut Writer, outputs: &[Plane]) {
    // Do this after validating and snapshotting the planar arguments.
    w.cmp_memory_immediate(RSP, EVENTS.count, 0);
    w.branch(Some(4), "events_outputs_valid");
    w.load(0, RSP, EVENT_END, true);
    w.load(R10, RSP, EVENTS.list, true);
    for output in outputs {
        let separate = format!("events_{}_separate", output.name);
        w.cmp_memory(0, RSP, output.pointer, true);
        w.branch(Some(6), &separate);
        w.cmp_memory(R10, RSP, output.end, true);
        w.branch(Some(3), &separate);
        w.branch(None, "badevents");
        w.label(&separate);
    }
    w.label("events_outputs_valid");
}

pub(super) fn emit_process(plan: &Plan, layout: &Layout, frame: usize, events: bool, body: Body, w: &mut Writer) -> Result<Option<TableBody>> {
    let entry = if events { "aud_process_channels_events" } else { "aud_process_channels" };
    let channels = plan.channels.as_ref().ok_or("missing Native planar channels")?;
    let mut context = if events { EVENT_CONTEXT } else { CONTEXT };
    // Keep the first two slots in their existing places. Extra slots extend
    // the header in input/output order before the scratch context.
    let inputs = planes(INPUTS, &EXTRA_INPUTS, channels.inputs as usize, &mut context);
    let outputs = planes(OUTPUTS, &EXTRA_OUTPUTS, channels.outputs.len(), &mut context);
    w.start(entry, frame);
    w.store(RCX, RSP, STATE, true);
    w.store(R9, RSP, FRAMES, false);
    w.state(layout);
    w.store(0, RSP, STATE_END, true);
    w.cmp_memory(R9, RCX, 4, false);
    w.branch(Some(7), "badframes");
    if events { validate_events(plan, frame, w); }
    w.cmp_immediate(R9, 0, false);
    w.branch(Some(4), "success");

    // Validate each used array before reading either. An array can reside in
    // an output plane, so the loop uses only the saved pointers.
    for (array, count) in [(RDX, inputs.len()), (R8, outputs.len())] {
        if count == 0 { continue; }
        w.extent(array, count as u32 * 8, "badbuffers");
        w.test_alignment(array, 7);
        w.branch(Some(5), "badbuffers");
    }
    snapshot_array(w, RDX, &inputs);
    snapshot_array(w, R8, &outputs);
    w.move_register(0, R9, false);
    w.emit(&[0x48, 0xc1, 0xe0, 2], "shl rax, 2");
    w.store(0, RSP, SAMPLE_BYTES, true);
    let input_spans = inputs.iter().map(|plane| (plane, "input"));
    let output_spans = outputs.iter().map(|plane| (plane, "output"));
    for (plane, kind) in input_spans.chain(output_spans) {
        // The checked address is below 2^47 and byte extent is <= 16384.
        // Their addition cannot wrap before comparing against the user limit.
        validate_span(w, plane, &format!("{}_{kind}_valid", plane.name));
    }
    for (index, first) in outputs.iter().enumerate() {
        for second in &outputs[index + 1..] {
            let label = if first.name == "left" && second.name == "right" { "outputs_disjoint".into() }
                else { format!("{}_{}_disjoint", first.name, second.name) };
            validate_pair(w, first, second, false, &label);
        }
    }
    for input in &inputs {
        for output in &outputs {
            validate_pair(w, input, output, true, &format!("{}_{}_valid", input.name, output.name));
        }
    }
    if events { validate_event_outputs(w, &outputs); }

    let completion = body.completion_profile().is_some();
    w.import_public_state(plan, layout, completion, context)?;
    w.load(R8, RSP, STATE, true);
    w.lea(RDX, R8, layout.parameter_offset);
    w.lea(RCX, RSP, context);
    if !events { w.load(R11, RSP, FRAMES, false); }
    w.scalar_memory(true, 3, R8, 8);
    if events {
        w.store_immediate(RSP, EVENTS.cursor, 0);
        w.store_immediate(RSP, EVENTS.frame, 0);
    }
    w.mxcsr(false, layout.saved_mode_offset(plan));
    w.store_immediate(RCX, layout.mode_offset(plan), FP_MODE);
    w.mxcsr(true, layout.mode_offset(plan));

    // Completion owns the four words following MXCSR. The planar sample
    // staging area begins after those words in both the wrapper and body.
    let samples = plan.ring_start_word() as u32 * 4;
    w.label("loop");
    if events { emit_apply_events(plan, EVENTS, w); }
    for (index, plane) in inputs.iter().enumerate() {
        w.load(R9, RSP, plane.pointer, true);
        w.load(0, R9, 0, false);
        w.store(0, RCX, samples + index as u32 * 4, false);
        advance(w, plane);
    }
    let table_body = if body.uses_tables() {
        emit_body(plan, layout, body, entry, w)?
    } else {
        native::emit_planar_scratch_body(plan, &mut w.encoding, completion.then_some(layout))?;
        None
    };
    for (index, plane) in outputs.iter().enumerate() {
        w.load(R9, RSP, plane.pointer, true);
        w.load(0, RCX, samples + index as u32 * 4, false);
        w.store(0, R9, 0, false);
        advance(w, plane);
    }
    if events {
        w.load(0, RSP, EVENTS.frame, false);
        w.imm(0, 0, 1, false, "add");
        w.store(0, RSP, EVENTS.frame, false);
        w.cmp_memory(0, RSP, FRAMES, false);
        w.branch(Some(2), "loop");
    } else {
        w.emit(&[0x41, 0xff, 0xcb], "dec r11d");
        w.branch(Some(5), "loop");
    }
    w.mxcsr(true, layout.saved_mode_offset(plan));
    w.load(R8, RSP, STATE, true);
    for slot in 0..plan.state_initial.len() as u32 {
        w.load(0, RCX, slot * 4, false);
        w.store(0, R8, layout.header_words() as u32 * 4 + slot * 4, false);
    }
    if completion {
        let source = layout.report_offset(plan).ok_or("private Native planar completion tail absent")?;
        let target = layout.completion_offset(plan).ok_or("public Native planar completion tail absent")?;
        for word in 0..4 {
            w.load(0, RCX, source + word * 4, false);
            w.store(0, R8, target + word * 4, false);
        }
    }

    w.label("success");
    w.status(0);
    w.branch(None, "return");
    w.label("badstate");
    w.status(1);
    w.branch(None, "return");
    w.label("badframes");
    w.status(2);
    w.branch(None, "return");
    if events {
        w.label("badevents");
        w.status(4);
        w.branch(None, "return");
    }
    w.label("badbuffers");
    w.status(3);
    w.label("return");
    w.functions.last_mut().unwrap().epilog_start = Some(w.encoding.bytes.len() as u32);
    w.imm(0, RSP, frame as u32, true, "add");
    w.ret();
    w.finish();
    Ok(table_body)
}

pub(super) fn audit_frame_body(plan: &Plan, text: &[u8], body: &TableBody) -> Result<()> {
    let mut relocations = body.relocations.clone();
    for entry in &mut relocations {
        entry.offset = entry.offset.checked_sub(body.start).ok_or("stereo table address precedes body")?;
    }
    crate::table_audit::audit_stereo_table_frame(plan, &text[body.start as usize..body.end as usize], &relocations)?;
    Ok(())
}

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c228_native_stereo_wrapper.rs"]
mod tests;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c231_native_stereo_admission.rs"]
mod admission_tests;

#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
#[path = "../tests/support/c234_native_stereo_event_object.rs"]
mod event_tests;
