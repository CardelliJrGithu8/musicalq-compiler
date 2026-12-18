use super::{conjunction, host_time_query_words, range_check};
use std::fmt::Write;

pub(super) fn query(s: &mut String, mask: u8) {
    s.push_str("\ndefine dllexport i32 @aud_query_host_time_v1(ptr %out, i32 %size) {\nentry:\n  %enough = icmp uge i32 %size, 32\n");
    range_check(s, "htquery", "out", 3, "32");
    s.push_str("  %valid = and i1 %enough, %htqueryok\n  br i1 %valid, label %write, label %bad\nbad:\n  ret i32 1\nwrite:\n");
    for (index, word) in host_time_query_words(mask).into_iter().enumerate() {
        writeln!(s, "  %q{index} = getelementptr i32, ptr %out, i64 {index}\n  store i32 {word}, ptr %q{index}, align 4").unwrap();
    }
    s.push_str("  ret i32 0\n}\n");
}

pub(super) fn before_events(s: &mut String, inputs: usize, outputs: usize) {
    s.push_str("  %ht.ev.addr = ptrtoint ptr %events to i64\n  %ht.ev.count = zext i32 %nevents to i64\n  %ht.ev.bytes = mul i64 %ht.ev.count, 12\n  %ht.ev.end = add i64 %ht.ev.addr, %ht.ev.bytes\n  %ht.ev.start.protected = select i1 %evnone, i64 0, i64 %ht.ev.addr\n  %ht.ev.end.protected = select i1 %evnone, i64 0, i64 %ht.ev.end\n");
    let mut ranges = vec![("%saddr".to_string(), "%send".to_string()),
                          ("%oarraddr".to_string(), "%oarrend".to_string()),
                          ("%ht.ev.start.protected".to_string(), "%ht.ev.end.protected".to_string())];
    if inputs != 0 {
        ranges.push(("%iarraddr".to_string(), "%iarrend".to_string()));
    }
    for channel in 0..outputs {
        ranges.push((format!("%oc{channel}addr"), format!("%oc{channel}end")));
    }
    let spans: Vec<_> = ranges.iter().map(|(start, end)| (start.as_str(), end.as_str())).collect();
    extents(s, &spans, "ht.scan.begin", "badcontext");
    s.push_str("badcontext:\n  ret i32 6\nht.scan.begin:\n");
    words(s, "ht.scan.begin", "ht.accepted", "badcontext");
    s.push_str("ht.accepted:\n");
}

pub(super) fn extents(
    s: &mut String,
    spans: &[(&str, &str)],
    success: &str,
    refused: &str,
) {
    s.push_str("  %ht.ext.frames = zext i32 %frames to i64\n  %ht.ext.bytes = mul i64 %ht.ext.frames, 20\n");
    range_check(s, "htrow", "rows", 3, "%ht.ext.bytes");
    let mut conditions = vec!["%htrowok".to_string()];
    for (index, (start, end)) in spans.iter().enumerate() {
        writeln!(s,
            "  %ht.span.before.{index} = icmp ule i64 %htrowend, {start}\n  %ht.span.after.{index} = icmp ule i64 {end}, %htrowaddr\n  %ht.span.apart.{index} = or i1 %ht.span.before.{index}, %ht.span.after.{index}"
        ).unwrap();
        conditions.push(format!("%ht.span.apart.{index}"));
    }
    conjunction(s, "ht.span.", &conditions, "ht.ext.ok");
    writeln!(s, "  br i1 %ht.ext.ok, label %{success}, label %{refused}").unwrap();
}

pub(super) fn words(s: &mut String, from: &str, success: &str, refused: &str) {
    writeln!(s, "  br label %ht.rows\nht.rows:\n  %ht.i = phi i32 [ 0, %{from} ], [ %ht.next, %ht.advance ]").unwrap();
    s.push_str("  %ht.i64 = zext i32 %ht.i to i64\n  %ht.word = mul i64 %ht.i64, 5\n");
    for (offset, name) in [(0, "flags"), (1, "tempo"), (2, "beat"), (3, "phase")] {
        writeln!(s, "  %ht.{name}.index = add i64 %ht.word, {offset}\n  %ht.{name}.ptr = getelementptr i32, ptr %rows, i64 %ht.{name}.index\n  %ht.{name} = load i32, ptr %ht.{name}.ptr, align 4").unwrap();
    }
    s.push_str("  %ht.unknown.flags = and i32 %ht.flags, -16\n  %ht.flags.known = icmp eq i32 %ht.unknown.flags, 0\n  %ht.play.bits = and i32 %ht.flags, 6\n  %ht.play.ok = icmp ne i32 %ht.play.bits, 4\n  %ht.flags.ok = and i1 %ht.flags.known, %ht.play.ok\n");
    s.push_str("  %ht.tempo.flag = and i32 %ht.flags, 1\n  %ht.tempo.valid = icmp ne i32 %ht.tempo.flag, 0\n  %ht.tempo.low = icmp uge i32 %ht.tempo, 8388608\n  %ht.tempo.high = icmp ule i32 %ht.tempo, 2139095039\n  %ht.tempo.normal = and i1 %ht.tempo.low, %ht.tempo.high\n  %ht.tempo.zero = icmp eq i32 %ht.tempo, 0\n  %ht.tempo.ok = select i1 %ht.tempo.valid, i1 %ht.tempo.normal, i1 %ht.tempo.zero\n");
    s.push_str("  %ht.beat.flag = and i32 %ht.flags, 8\n  %ht.beat.valid = icmp ne i32 %ht.beat.flag, 0\n  %ht.phase.low = icmp uge i32 %ht.phase, 8388608\n  %ht.phase.high = icmp ule i32 %ht.phase, 1065353215\n  %ht.phase.normal = and i1 %ht.phase.low, %ht.phase.high\n  %ht.phase.zero = icmp eq i32 %ht.phase, 0\n  %ht.phase.ok = or i1 %ht.phase.normal, %ht.phase.zero\n  %ht.beat.zero = icmp eq i32 %ht.beat, 0\n  %ht.beat.missing = and i1 %ht.beat.zero, %ht.phase.zero\n  %ht.beat.ok = select i1 %ht.beat.valid, i1 %ht.phase.ok, i1 %ht.beat.missing\n");
    s.push_str("  %ht.words.partial = and i1 %ht.flags.ok, %ht.tempo.ok\n  %ht.words.ok = and i1 %ht.words.partial, %ht.beat.ok\n");
    writeln!(s, "  br i1 %ht.words.ok, label %ht.advance, label %{refused}\nht.advance:\n  %ht.next = add i32 %ht.i, 1\n  %ht.more = icmp ult i32 %ht.next, %frames\n  br i1 %ht.more, label %ht.rows, label %{success}").unwrap();
}
