use super::{conjunction, range_check, EVENT_BYTES};
use crate::ir::{SampleAddress, SampleBankShape};
use std::fmt::Write;

pub(super) fn read(s: &mut String, node: usize, lane: u32, index: &str, address: SampleAddress) {
    let prefix = format!("sb.{node}");
    match address {
        SampleAddress::Clamp => writeln!(s,
            "  %{prefix}.last = sub i32 %sample_frames, 1\n  %{prefix}.low = icmp slt i32 {index}, 0\n  %{prefix}.nonnegative = select i1 %{prefix}.low, i32 0, i32 {index}\n  %{prefix}.high = icmp sgt i32 %{prefix}.nonnegative, %{prefix}.last\n  %{prefix}.selected = select i1 %{prefix}.high, i32 %{prefix}.last, i32 %{prefix}.nonnegative"
        ).unwrap(),
        SampleAddress::Wrap => wrap(s, &prefix, index),
    }
    writeln!(s, "  %{prefix}.slot = getelementptr ptr, ptr %planes, i64 {lane}\n  %{prefix}.plane = load ptr, ptr %{prefix}.slot, align 8\n  %{prefix}.offset = zext i32 %{prefix}.selected to i64\n  %{prefix}.ptr = getelementptr i32, ptr %{prefix}.plane, i64 %{prefix}.offset\n  %{prefix}.word = load i32, ptr %{prefix}.ptr, align 4\n  %v{node} = bitcast i32 %{prefix}.word to float").unwrap();
}

fn wrap(s: &mut String, name: &str, index: &str) {
    writeln!(s, "  %{name}.sign = ashr i32 {index}, 31\n  %{name}.signed.bits = xor i32 {index}, %{name}.sign\n  %{name}.magnitude = sub i32 %{name}.signed.bits, %{name}.sign").unwrap();
    let mut remainder = String::from("0");
    for bit in (0..32).rev() {
        let step = format!("{name}.wrap.{bit}");
        writeln!(s, "  %{step}.bits = lshr i32 %{name}.magnitude, {bit}\n  %{step}.bit = and i32 %{step}.bits, 1\n  %{step}.shift = shl i32 {remainder}, 1\n  %{step}.append = or i32 %{step}.shift, %{step}.bit\n  %{step}.limit = icmp uge i32 %{step}.append, %sample_frames\n  %{step}.reduced = sub i32 %{step}.append, %sample_frames\n  %{step}.remainder = select i1 %{step}.limit, i32 %{step}.reduced, i32 %{step}.append").unwrap();
        remainder = format!("%{step}.remainder");
    }
    writeln!(s, "  %{name}.negative = icmp slt i32 {index}, 0\n  %{name}.nonzero = icmp ne i32 {remainder}, 0\n  %{name}.reverse = and i1 %{name}.negative, %{name}.nonzero\n  %{name}.corrected = sub i32 %sample_frames, {remainder}\n  %{name}.selected = select i1 %{name}.reverse, i32 %{name}.corrected, i32 {remainder}").unwrap();
}

pub(super) fn query(s: &mut String, shape: SampleBankShape) {
    s.push_str("\ndefine dllexport i32 @aud_query_sample_bank_v1(ptr %out, i32 %size) {\nentry:\n  %enough = icmp uge i32 %size, 32\n");
    range_check(s, "sb.q", "out", 3, "32");
    s.push_str("  %valid = and i1 %enough, %sb.qok\n  br i1 %valid, label %write, label %bad\nbad:\n  ret i32 1\nwrite:\n");
    for (index, word) in shape.query_words().into_iter().enumerate() {
        writeln!(s, "  %sb.q{index} = getelementptr i32, ptr %out, i64 {index}\n  store i32 {word}, ptr %sb.q{index}, align 4").unwrap();
    }
    s.push_str("  ret i32 0\n}\n");
}

fn apart(s: &mut String, left: &str, right: &str) -> String {
    let prefix = format!("{left}.{right}");
    writeln!(s, "  %{prefix}.before = icmp ule i64 %{left}end, %{right}addr\n  %{prefix}.after = icmp ule i64 %{right}end, %{left}addr\n  %{prefix}.apart = or i1 %{prefix}.before, %{prefix}.after").unwrap();
    format!("%{prefix}.apart")
}

pub(super) fn preflight(s: &mut String, shape: SampleBankShape, input_count: usize, output_count: usize) {
    let lane_count = shape.query_words()[2];
    writeln!(s, "  %sb.events.addr = ptrtoint ptr %events to i64\n  %sb.events.count = zext i32 %nevents to i64\n  %sb.events.bytes = mul i64 %sb.events.count, {EVENT_BYTES}\n  %sb.events.end = add i64 %sb.events.addr, %sb.events.bytes\n  %sb.eaddr = select i1 %evnone, i64 0, i64 %sb.events.addr\n  %sb.eend = select i1 %evnone, i64 0, i64 %sb.events.end\n  %sb.lanes.ok = icmp eq i32 %lane_count, {lane_count}\n  %sb.frames.ok = icmp sgt i32 %sample_frames, 0\n  %sb.frames64 = zext i32 %sample_frames to i64\n  %sb.lane.bytes = mul i64 %sb.frames64, 4").unwrap();
    range_check(s, "sb.table", "planes", 7, &(8 * u64::from(lane_count)).to_string());
    let mut spans = vec![String::from("s"), String::from("sb.e"), String::from("oarr")];
    if input_count != 0 {
        spans.push(String::from("iarr"));
    }
    spans.extend((0..output_count).map(|channel| format!("oc{channel}")));
    let mut table_checks: Vec<_> = ["%sb.lanes.ok", "%sb.frames.ok", "%sb.tableok"].into_iter().map(String::from).collect();
    table_checks.extend(spans.iter().map(|span| apart(s, "sb.table", span)));
    conjunction(s, "sb.table.check.", &table_checks, "sb.table.valid");
    s.push_str("  br i1 %sb.table.valid, label %sb.scan, label %badbank\nsb.scan:\n  %sb.lane = phi i64 [ 0, %segments ], [ %sb.next, %sb.advance ]\n  %sb.slot = getelementptr ptr, ptr %planes, i64 %sb.lane\n  %sb.plane = load volatile ptr, ptr %sb.slot, align 8\n");
    range_check(s, "sb.data", "sb.plane", 3, "%sb.lane.bytes");
    spans.push(String::from("sb.table"));
    let mut data_checks = vec![String::from("%sb.dataok")];
    data_checks.extend(spans.iter().map(|span| apart(s, "sb.data", span)));
    conjunction(s, "sb.data.check.", &data_checks, "sb.data.valid");
    writeln!(s, "  br i1 %sb.data.valid, label %sb.advance, label %badbank\nsb.advance:\n  %sb.next = add i64 %sb.lane, 1\n  %sb.more = icmp ult i64 %sb.next, {lane_count}\n  br i1 %sb.more, label %sb.scan, label %sb.ready\nbadbank:\n  ret i32 6\nsb.ready:").unwrap();
}
