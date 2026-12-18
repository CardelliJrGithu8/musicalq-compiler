//! Optional public event functions. Immutable event lists have deterministic
//! semantics; volatile rereads remain index-bounded and guarantee progress.
use crate::{plan::Plan, public::{self, Layout}, Result};
use std::fmt::Write;

pub(crate) fn emit(plan: &Plan, layout: &Layout, s: String, recompute_copy_pointers: bool) -> Result<String> {
    crate::completion::require_none(plan)?;
    emit_inner(plan, layout, s, recompute_copy_pointers, false)
}

pub(crate) fn emit_completion(plan: &Plan, layout: &Layout, s: String, profile: crate::completion_body::Profile) -> Result<String> {
    crate::completion_body::admit_profile(plan, layout, profile)?;
    public::event_frame_bytes(plan, layout)?;
    emit_inner(plan, layout, s, false, true)
}

fn emit_inner(plan: &Plan, layout: &Layout, mut s: String, recompute_copy_pointers: bool, completion: bool) -> Result<String> {
    // Reuse the exact compiler-owned six-export buffer preflight. Any emitter
    // shape change must fail offline rather than silently lose a validation.
    let process = s.rfind("\ndefine i32 @aud_process(").ok_or("missing public process definition")?;
    let body = &s[process..];
    let start = body.find("buffers:\n").ok_or("missing public buffer preflight")?;
    let end = body[start..].find("execute:\n").ok_or("missing public execute label")? + start;
    let buffers = body[start..end + "execute:\n".len()].to_owned();

    query(&mut s);
    s.push_str("\ndefine i32 @aud_process_events(ptr %state, ptr %input, ptr %output, i32 %frames, ptr %events, i32 %count) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n");
    writeln!(s, "  %context = alloca [{} x i32], align 16\n  %block = alloca [24 x i8], align 8", layout.context_words(plan)).unwrap();
    public::state_guard(&mut s, layout);
    limits(&mut s, "buffers");
    event_extent(&mut s);
    s.push_str("  %earlyoutaddr = ptrtoint ptr %output to i64\n  %earlyframes64 = zext i32 %frames to i64\n  %earlyextent = mul i64 %earlyframes64, 4\n  %earlyoutend = add i64 %earlyoutaddr, %earlyextent\n  %eventbeforeout = icmp ule i64 %eventend, %earlyoutaddr\n  %eventafterout = icmp uge i64 %eventsaddr, %earlyoutend\n  %eventoutok = or i1 %eventbeforeout, %eventafterout\n  %ea = and i1 %eventsok, %eventnooverflow\n  %eb = and i1 %eventhigh, %eventstateok\n  %ec = and i1 %ea, %eb\n  %eventplacementok = and i1 %ec, %eventoutok\n  br i1 %eventplacementok, label %preflight_start, label %badevents\n");
    record_preflight(&mut s, plan.parameter_initial.len(), "buffers");
    s.push_str(&buffers);
    for slot in 0..plan.state_initial.len() {
        writeln!(s, "  %pub{slot} = getelementptr i32, ptr %state, i64 {}\n  %old{slot} = load i32, ptr %pub{slot}, align 4\n  %ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  store i32 %old{slot}, ptr %ctx{slot}, align 4", layout.header_words() + slot).unwrap();
    }
    writeln!(s, "  %params = getelementptr i8, ptr %state, i64 {}", layout.parameter_offset).unwrap();
    s.push_str("  %rateptr = getelementptr i32, ptr %state, i64 2\n  %ratebits = load i32, ptr %rateptr, align 4\n  %outfield = getelementptr i8, ptr %block, i64 8\n  %framesfield = getelementptr i8, ptr %block, i64 16\n  %ratefield = getelementptr i8, ptr %block, i64 20\n  store i32 %ratebits, ptr %ratefield, align 4\n  br label %segment_start\n");
    segments(&mut s, plan.parameter_initial.len());
    if plan.has_input {
        s.push_str("  %inputsegment = getelementptr float, ptr %input, i64 %start64\n  store ptr %inputsegment, ptr %block, align 8\n");
    } else {
        s.push_str("  store ptr %input, ptr %block, align 8\n");
    }
    s.push_str("  %outputsegment = getelementptr float, ptr %output, i64 %start64\n  store ptr %outputsegment, ptr %outfield, align 8\n");
    segment_call(&mut s);
    // CL14 (Claude): the state slots follow the layout's header, 5 words when the state holds rings; 4 otherwise,
    // which is every module this emitted before.
    public::copy_out(&mut s, plan, layout.header_words(), recompute_copy_pointers);
    if completion {
        public::publish_completion(&mut s, plan, layout)?;
    }
    s.push_str("  br label %done\ndone:\n  ret i32 0\n}\n");
    Ok(s)
}

pub(crate) fn query(s: &mut String) {
    s.push_str("\ndefine i32 @aud_query_events(ptr %out, i32 %bytes) nounwind uwtable {\nentry:\n");
    public::placement(s, "query", "%out", 20);
    s.push_str("  %enough = icmp uge i32 %bytes, 20\n  %ok = and i1 %queryok, %enough\n  br i1 %ok, label %write, label %invalid\ninvalid:\n  ret i32 1\nwrite:\n");
    for (i, word) in [1, 20, 12, 4, 4096].iter().enumerate() {
        writeln!(s, "  %q{i} = getelementptr i32, ptr %out, i64 {i}\n  store i32 {word}, ptr %q{i}, align 4").unwrap();
    }
    s.push_str("  ret i32 0\n}\n");
}

pub(crate) fn limits(s: &mut String, buffer_label: &str) {
    write!(s, "  %capacityptr = getelementptr i32, ptr %state, i64 1\n  %capacity = load i32, ptr %capacityptr, align 4\n  %within = icmp ule i32 %frames, %capacity\n  br i1 %within, label %event_count, label %badframes\nbadframes:\n  ret i32 2\nevent_count:\n  %countok = icmp ule i32 %count, 4096\n  br i1 %countok, label %empty_test, label %badevents\nbadevents:\n  ret i32 4\nempty_test:\n  %empty = icmp eq i32 %frames, 0\n  %noevents = icmp eq i32 %count, 0\n  br i1 %empty, label %zero, label %event_pointer_test\nzero:\n  br i1 %noevents, label %done, label %badevents\nevent_pointer_test:\n  br i1 %noevents, label %{buffer_label}, label %event_extent\nevent_extent:\n").unwrap();
}

pub(crate) fn event_extent(s: &mut String) {
    public::placement(s, "events", "%events", 12);
    s.push_str("  %count64 = zext i32 %count to i64\n  %eventbytes = mul i64 %count64, 12\n  %eventend = add i64 %eventsaddr, %eventbytes\n  %eventnooverflow = icmp uge i64 %eventend, %eventsaddr\n  %eventhigh = icmp ule i64 %eventend, 140737488355328\n  %eventbeforestate = icmp ule i64 %eventend, %stateaddr\n  %eventafterstate = icmp uge i64 %eventsaddr, %stateend\n  %eventstateok = or i1 %eventbeforestate, %eventafterstate\n");
}

pub(crate) fn record_preflight(s: &mut String, parameters: usize, buffer_label: &str) {
    s.push_str("preflight_start:\n  br label %preflight\npreflight:\n  %pre_cursor = phi i32 [0, %preflight_start], [%pre_next, %pre_continue]\n  %pre_last = phi i32 [0, %preflight_start], [%pre_offset, %pre_continue]\n  %pre_cursor64 = zext i32 %pre_cursor to i64\n  %pre_displacement = mul i64 %pre_cursor64, 12\n  %pre_record = getelementptr i8, ptr %events, i64 %pre_displacement\n  %pre_offset = load volatile i32, ptr %pre_record, align 4\n  %pre_indexptr = getelementptr i8, ptr %pre_record, i64 4\n  %pre_index = load volatile i32, ptr %pre_indexptr, align 4\n  %pre_offsetok = icmp ult i32 %pre_offset, %frames\n  %pre_orderok = icmp uge i32 %pre_offset, %pre_last\n");
    writeln!(s, "  %pre_indexok = icmp ult i32 %pre_index, {parameters}").unwrap();
    write!(s, "  %pre_a = and i1 %pre_offsetok, %pre_orderok\n  %pre_ok = and i1 %pre_a, %pre_indexok\n  br i1 %pre_ok, label %pre_continue, label %badevents\npre_continue:\n  %pre_next = add i32 %pre_cursor, 1\n  %pre_complete = icmp eq i32 %pre_next, %count\n  br i1 %pre_complete, label %{buffer_label}, label %preflight\n").unwrap();
}

pub(crate) fn segments(s: &mut String, parameters: usize) {
    s.push_str("segment_start:\n  %start = phi i32 [0, %execute], [%segment_end, %segment_finished]\n  %outer_cursor = phi i32 [0, %execute], [%cursor_after, %segment_finished]\n  br label %apply_events\napply_events:\n  %cursor = phi i32 [%outer_cursor, %segment_start], [%next_cursor, %apply_next]\n  %has_event = icmp ult i32 %cursor, %count\n  br i1 %has_event, label %read_event, label %events_exhausted\nread_event:\n  %cursor64 = zext i32 %cursor to i64\n  %displacement = mul i64 %cursor64, 12\n  %record = getelementptr i8, ptr %events, i64 %displacement\n  %offset = load volatile i32, ptr %record, align 4\n  %consume = icmp ule i32 %offset, %start\n  br i1 %consume, label %consume_event, label %segment_ready_future\nconsume_event:\n  %indexptr = getelementptr i8, ptr %record, i64 4\n  %index = load volatile i32, ptr %indexptr, align 4\n  %same_frame = icmp eq i32 %offset, %start\n");
    writeln!(s, "  %indexok = icmp ult i32 %index, {parameters}").unwrap();
    s.push_str("  %apply = and i1 %same_frame, %indexok\n  br i1 %apply, label %write_event, label %apply_next\nwrite_event:\n  %valueptr = getelementptr i8, ptr %record, i64 8\n  %valuebits = load volatile i32, ptr %valueptr, align 4\n  %index64 = zext i32 %index to i64\n  %destination = getelementptr i32, ptr %params, i64 %index64\n  store i32 %valuebits, ptr %destination, align 4\n  br label %apply_next\napply_next:\n  %next_cursor = add i32 %cursor, 1\n  br label %apply_events\nevents_exhausted:\n  br label %segment\nsegment_ready_future:\n  %offsetwithin = icmp ult i32 %offset, %frames\n  %bounded_end = select i1 %offsetwithin, i32 %offset, i32 %frames\n  br label %segment\nsegment:\n  %cursor_after = phi i32 [%cursor, %events_exhausted], [%cursor, %segment_ready_future]\n  %segment_end = phi i32 [%frames, %events_exhausted], [%bounded_end, %segment_ready_future]\n  %length = sub i32 %segment_end, %start\n  %start64 = zext i32 %start to i64\n");
}

pub(crate) fn segment_call(s: &mut String) {
    segment_call_with_body(s, "mq_public_body_v1");
}

pub(crate) fn segment_call_with_body(s: &mut String, body: &str) {
    writeln!(s, "  store i32 %length, ptr %framesfield, align 4\n  call void @{body}(ptr %context, ptr %params, ptr %block) strictfp\n  %finished = icmp eq i32 %segment_end, %frames\n  br i1 %finished, label %finish_copy, label %segment_finished\nsegment_finished:\n  br label %segment_start\nfinish_copy:").unwrap();
}
