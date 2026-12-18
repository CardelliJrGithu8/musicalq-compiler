//! Preparatory completion query leaves. No generator module or loader is enabled.
use crate::{completion_body::Profile, plan::Plan, public::Layout, Result};
use std::fmt::Write;

pub use crate::completion_query_native::{Function, NativeQueries};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spec {
    pub(crate) state_bytes: u32,
    pub(crate) fingerprint: u32,
    pub(crate) report_offset: u32,
    pub(crate) on_parameter: u32,
    pub(crate) off_parameter: u32,
    pub(crate) exact_size: bool,
}

fn admit(plan: &Plan, layout: &Layout) -> Result<Spec> {
    admit_profile(plan, layout, Profile::Generator)
}

fn admit_profile(plan: &Plan, layout: &Layout, profile: Profile) -> Result<Spec> {
    layout.verify(plan)?;
    let observation = plan.completion.ok_or("completion queries require a verified observation")?;
    if layout.storage != profile.storage() || !profile.accepts(plan) {
        let scope = profile.description();
        return Err(format!("completion query leaves require {scope} {:?} storage; no fallback", profile.storage()));
    }
    let report_offset = layout.completion_offset(plan).ok_or("completion report offset absent")?;
    if report_offset.checked_add(16) != Some(layout.state_bytes) {
        return Err("completion query extent differs from certified public tail".into());
    }
    Ok(Spec { state_bytes: layout.state_bytes, fingerprint: layout.fingerprint, report_offset,
        on_parameter: u32::try_from(observation.on_parameter).map_err(|_| "completion on index overflow")?,
        off_parameter: u32::try_from(observation.off_parameter).map_err(|_| "completion off index overflow")?,
        exact_size: layout.exact_size() })
}

/// Original integer-only Win64 bytes and matching assembly for two query leaves.
/// These bytes have no process/lifecycle functions and are not a public module.
pub fn native(plan: &Plan, layout: &Layout) -> Result<NativeQueries> {
    crate::completion_query_native::encode(&admit(plan, layout)?)
}

pub(crate) fn native_for_public(plan: &Plan, layout: &Layout, profile: Profile) -> Result<NativeQueries> {
    crate::completion_query_native::encode(&admit_profile(plan, layout, profile)?)
}

fn placement(text: &mut String, name: &str, pointer: &str, extent: u32) {
    writeln!(text, "  %{name}_address = ptrtoint ptr {pointer} to i64\n  %{name}_alignment = and i64 %{name}_address, 3\n  %{name}_aligned = icmp eq i64 %{name}_alignment, 0\n  %{name}_low = icmp uge i64 %{name}_address, 65536\n  %{name}_end = add i64 %{name}_address, {extent}\n  %{name}_nonwrap = icmp uge i64 %{name}_end, %{name}_address\n  %{name}_high = icmp ule i64 %{name}_end, 140737488355328\n  %{name}_a = and i1 %{name}_aligned, %{name}_low\n  %{name}_b = and i1 %{name}_nonwrap, %{name}_high\n  %{name}_placed = and i1 %{name}_a, %{name}_b").unwrap();
}

/// Standalone strict integer IR for the Info/read leaf pair. No factory uses it.
pub fn llvm(plan: &Plan, layout: &Layout) -> Result<String> {
    emit_llvm(admit(plan, layout)?)
}

pub(crate) fn llvm_for_public(plan: &Plan, layout: &Layout, profile: Profile) -> Result<String> {
    emit_llvm(admit_profile(plan, layout, profile)?)
}

fn emit_llvm(spec: Spec) -> Result<String> {
    let mut text = String::from("target triple = \"x86_64-pc-windows-msvc\"\n\ndefine i32 @aud_completion_info_v1(ptr %out, i32 %size) nounwind uwtable {\nentry:\n  %sized = icmp eq i32 %size, 24\n  br i1 %sized, label %placement, label %bad_size\nbad_size:\n  ret i32 1\nplacement:\n");
    placement(&mut text, "out", "%out", 24);
    text.push_str("  br i1 %out_placed, label %write, label %bad_pointer\nbad_pointer:\n  ret i32 3\nwrite:\n");
    for (index, word) in [1,16,1,spec.on_parameter,spec.off_parameter,0].into_iter().enumerate() {
        writeln!(text, "  %word{index} = getelementptr i32, ptr %out, i64 {index}\n  store i32 {word}, ptr %word{index}, align 4").unwrap();
    }
    text.push_str("  ret i32 0\n}\n\ndefine i32 @aud_completion_read_v1(ptr %state, ptr %out, i32 %size) nounwind uwtable {\nentry:\n  %sized = icmp eq i32 %size, 16\n  br i1 %sized, label %state_placement, label %bad_size\nbad_size:\n  ret i32 1\nstate_placement:\n");
    placement(&mut text, "state", "%state", spec.state_bytes);
    text.push_str("  br i1 %state_placed, label %header, label %bad_pointer\nbad_pointer:\n  ret i32 3\nheader:\n  %magic = load i32, ptr %state, align 4\n  %cap_ptr = getelementptr i32, ptr %state, i64 1\n  %rate_ptr = getelementptr i32, ptr %state, i64 2\n  %fingerprint_ptr = getelementptr i32, ptr %state, i64 3\n  %cap = load i32, ptr %cap_ptr, align 4\n  %rate = load i32, ptr %rate_ptr, align 4\n  %fingerprint = load i32, ptr %fingerprint_ptr, align 4\n  %magic_valid = icmp eq i32 %magic, 1096107009\n  %cap_low = icmp uge i32 %cap, 1\n  %cap_high = icmp ule i32 %cap, 4096\n  %rate_low = icmp uge i32 %rate, 1174011904\n  %rate_high = icmp ule i32 %rate, 1211858944\n");
    writeln!(text, "  %fingerprint_valid = icmp eq i32 %fingerprint, {}", spec.fingerprint).unwrap();
    text.push_str("  %cap_valid = and i1 %cap_low, %cap_high\n  %rate_valid = and i1 %rate_low, %rate_high\n  %identity_valid = and i1 %magic_valid, %fingerprint_valid\n  %dimensions_valid = and i1 %cap_valid, %rate_valid\n  %prepared = and i1 %identity_valid, %dimensions_valid\n");
    if spec.exact_size {
        writeln!(text, "  br i1 %prepared, label %state_extent, label %unprepared\nstate_extent:\n  %size_ptr = getelementptr i32, ptr %state, i64 4\n  %state_bytes = load i32, ptr %size_ptr, align 4\n  %size_valid = icmp eq i32 %state_bytes, {}\n  br i1 %size_valid, label %out_placement, label %unprepared", spec.state_bytes).unwrap();
    } else {
        text.push_str("  br i1 %prepared, label %out_placement, label %unprepared\n");
    }
    text.push_str("unprepared:\n  ret i32 1\nout_placement:\n");
    placement(&mut text, "out", "%out", 16);
    text.push_str("  br i1 %out_placed, label %overlap, label %bad_pointer\noverlap:\n  %before_state = icmp ule i64 %out_end, %state_address\n  %after_state = icmp uge i64 %out_address, %state_end\n  %separate = or i1 %before_state, %after_state\n  br i1 %separate, label %copy, label %bad_pointer\ncopy:\n");
    for index in 0..4 {
        writeln!(text, "  %report{index} = getelementptr i32, ptr %state, i64 {}\n  %bits{index} = load i32, ptr %report{index}, align 4\n  %result{index} = getelementptr i32, ptr %out, i64 {index}\n  store i32 %bits{index}, ptr %result{index}, align 4", spec.report_offset/4+index).unwrap();
    }
    text.push_str("  ret i32 0\n}\n");
    Ok(text)
}

/// Closed raw object scope and actual unwind admission before linking/execution.
pub use crate::completion_query_object::ObjectAudit;
pub fn audit_object(object:&[u8],listing:&str)->Result<ObjectAudit>{crate::completion_query_object::verify(object,listing)}
