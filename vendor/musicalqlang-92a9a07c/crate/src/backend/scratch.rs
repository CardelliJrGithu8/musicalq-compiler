use super::operand;
use crate::ir::Program;
use std::fmt::Write;

fn address(s: &mut String, name: &str, base: usize, last: u32, index: &str) {
    writeln!(s, "  %{name}.low = icmp slt i32 {index}, 0\n  %{name}.nonnegative = select i1 %{name}.low, i32 0, i32 {index}\n  %{name}.high = icmp ugt i32 %{name}.nonnegative, {last}\n  %{name}.selected = select i1 %{name}.high, i32 {last}, i32 %{name}.nonnegative\n  %{name}.index = zext i32 %{name}.selected to i64\n  %{name}.slot = add i64 %{name}.index, {base}\n  %{name}.word = getelementptr i32, ptr %state, i64 %{name}.slot").unwrap();
}

pub(super) fn read(s: &mut String, p: &Program, result: usize, slot: usize, index: &str) {
    let name = format!("sread.{result}");
    address(s, &name, p.scratch_word(slot), p.scratch[slot].capacity - 1, index);
    writeln!(s, "  %{name}.bits = load i32, ptr %{name}.word, align 4\n  %v{result} = bitcast i32 %{name}.bits to float").unwrap();
}

pub(super) fn reset(s: &mut String, p: &Program) {
    if p.scratch.is_empty() { return; }
    let first = p.scratch_word(0);
    let last = p.scratch_word(p.scratch.len());
    writeln!(s, "  br label %sreset.start\nsreset.start:\n  br label %sreset.loop\nsreset.loop:\n  %sreset.index = phi i64 [ {first}, %sreset.start ], [ %sreset.next, %sreset.loop ]\n  %sreset.word = getelementptr i32, ptr %state, i64 %sreset.index\n  store volatile i32 0, ptr %sreset.word, align 4\n  %sreset.next = add i64 %sreset.index, 1\n  %sreset.more = icmp ult i64 %sreset.next, {last}\n  br i1 %sreset.more, label %sreset.loop, label %sreset.done\nsreset.done:").unwrap();
}

pub(super) fn loop_tail(p: &Program, ordinary_tail: &'static str) -> &'static str {
    if p.scratch_writes.is_empty() { ordinary_tail } else { "swrite.done" }
}

pub(super) fn writes(s: &mut String, p: &Program, hoist: bool) {
    if p.scratch_writes.is_empty() { return; }
    for (index, write) in p.scratch_writes.iter().enumerate() {
        let name = format!("swrite.{index}");
        let mut guard = write.when.map(|predicate| operand(p, predicate, hoist));
        let enclosing_rests = p.voices.iter().flat_map(|group| &group.voices).filter_map(|voice| {
            let owns = write.owner == voice.owner || write.owner.strip_prefix(&voice.owner).is_some_and(|suffix| suffix.starts_with('.'));
            owns.then_some(voice.rest).flatten()
        });
        for (position, rest) in enclosing_rests.enumerate() {
            let active = format!("{name}.active.{position}");
            writeln!(s, "  %{active} = xor i1 {}, true", operand(p, rest, hoist)).unwrap();
            guard = Some(if let Some(previous) = guard {
                let joined = format!("{name}.guard.{position}");
                writeln!(s, "  %{joined} = and i1 {previous}, %{active}").unwrap();
                format!("%{joined}")
            } else {
                format!("%{active}")
            });
        }
        if let Some(guard) = &guard {
            writeln!(s, "  br i1 {guard}, label %{name}.write, label %{name}.next\n{name}.write:").unwrap();
        }
        let slot = write.slot;
        let offset = operand(p, write.index, hoist);
        address(s, &name, p.scratch_word(slot), p.scratch[slot].capacity - 1, &offset);
        writeln!(s, "  %{name}.bits = bitcast float {} to i32\n  store i32 %{name}.bits, ptr %{name}.word, align 4", operand(p, write.value, hoist)).unwrap();
        if guard.is_some() {
            writeln!(s, "  br label %{name}.next\n{name}.next:").unwrap();
        }
    }
    s.push_str("  br label %swrite.done\nswrite.done:\n");
}
