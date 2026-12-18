//! Check raw frontend voice annotations before lowering their already expanded graph.
//! They do not authorize scheduling, regrouping, lazy execution or a different mix.
use crate::Result;
use musicalqlang::ir::{Op, Program, Value, VoiceGroup};
use std::collections::HashSet;

fn owned(owner: &str, member: &str) -> bool {
    owner == member || owner.strip_prefix(member).is_some_and(|tail| tail.starts_with('.'))
}

fn exact_members(actual: &[usize], expected: impl Iterator<Item = usize>) -> bool {
    let actual_set: HashSet<_> = actual.iter().copied().collect();
    actual_set.len() == actual.len() && actual_set == expected.collect()
}

/// Walk the dependency cone of `roots`, checking each node numbered `floor` or above; nodes below `floor` are not
/// entered.
fn visit(program: &Program, roots: impl IntoIterator<Item = usize>, floor: usize, mut check: impl FnMut(&Op) -> Result<()>) -> Result<()> {
    let mut pending: Vec<_> = roots.into_iter().collect();
    let mut seen = vec![false; program.nodes.len()];
    while let Some(id) = pending.pop() {
        if seen[id] || id < floor { continue; }
        seen[id] = true;
        let op = &program.nodes[id].op;
        check(op)?;
        pending.extend(op.deps());
    }
    Ok(())
}

/// Where a well-formed fold starts: its +0.0 constant. The frontend evaluates a group's arguments before it creates
/// that constant, and expands every voice after it; constant folding rewrites nodes in place and dead-code
/// elimination keeps their order. So every parent value a voice receives is numbered below it. 0 when the chain is
/// not a well-formed fold, which keeps every walk whole; `verify` then refuses the chain as before.
fn fold_start(program: &Program, group: &VoiceGroup) -> usize {
    // CL09: a group has one sum per voice output (language D028), every sum a fold from the one +0.0 the group
    // shares, so the first sum's chain finds it. `verify` checks that the others reach the same node.
    let Some(&first) = group.sums.first() else { return 0 };
    let mut sum = first;
    for voice in group.voices.iter().rev() {
        sum = match (program.nodes.get(sum).map(|node| &node.op), voice.rest) {
            (Some(Op::Select(c, prior, _)), Some(rest)) if *c == rest => *prior,
            (Some(Op::Binary(op, prior, _)), None) if op == "+" => *prior,
            _ => return 0,
        };
    }
    match program.nodes.get(sum).map(|node| &node.op) {
        Some(Op::Constant(Value::F32(value))) if value.to_bits() == 0 => sum,
        _ => 0,
    }
}

pub(crate) fn verify(program: &Program, rings: bool) -> Result<()> {
    let mut groups = HashSet::new();
    let mut members = HashSet::new();
    let mut sums = HashSet::new();
    let mut claimed_states = HashSet::new();
    let mut claimed_parameters = HashSet::new();
    for group in &program.voices {
        let bad = |message: &str| format!("invalid compiler voice metadata '{}': {message}", group.name);
        if !groups.insert(&group.name) { return Err(bad("duplicate group")); }
        if !exact_members(&group.shared, program.params.iter().enumerate()
            .filter(|(_, slot)| owned(&slot.owner, &group.name)).map(|(i, _)| i)) {
            // Voice owners have an immediate '[' suffix, so owned() excludes notes.
            return Err(bad("shared parameter membership"));
        }
        for parameter in &group.shared {
            if !claimed_parameters.insert(*parameter) { return Err(bad("parameter appears in multiple groups")); }
        }
        let all_states: HashSet<_> = group.voices.iter().flat_map(|voice| voice.states.iter().copied()).collect();
        let all_notes: HashSet<_> = group.notes.iter().flatten().copied().collect();
        let indexed_prefix = format!("{}[", group.name);
        let indexed_states: HashSet<_> = program.states.iter().enumerate()
            .filter(|(_, slot)| slot.owner.starts_with(&indexed_prefix)).map(|(i, _)| i).collect();
        let indexed_notes: HashSet<_> = program.params.iter().enumerate()
            .filter(|(_, slot)| slot.owner.starts_with(&indexed_prefix)).map(|(i, _)| i).collect();
        if all_states != indexed_states || all_notes != indexed_notes {
            return Err(bad("orphan indexed storage"));
        }
        let all_delays: HashSet<_> = group.voices.iter().flat_map(|voice| voice.delays.iter().copied()).collect();
        if rings && all_delays != program.delays.iter().enumerate()
            .filter(|(_, delay)| delay.owner.starts_with(&indexed_prefix)).map(|(i, _)| i).collect() {
            return Err(bad("orphan indexed delay"));
        }
        // CL09 (language D028): one fold per voice output. `chain[j]` walks sum j backwards through the voices.
        if group.sums.is_empty() { return Err(bad("a group needs at least one sum")); }
        let mut chain: Vec<usize> = group.sums.clone();
        for (index, (voice, notes)) in group.voices.iter().zip(&group.notes).enumerate().rev() {
            if voice.outputs.len() != chain.len() { return Err(bad("each voice needs one output per sum")); }
            if voice.owner != format!("{}[{index}]", group.name) { return Err(bad("noncanonical voice owner")); }
            if !members.insert(&voice.owner) { return Err(bad("duplicate voice owner")); }
            if !rings && !voice.delays.is_empty() { return Err(bad("delay state is unsupported")); }
            if rings && !exact_members(&voice.delays, program.delays.iter().enumerate()
                .filter(|(_, delay)| owned(&delay.owner, &voice.owner)).map(|(i, _)| i)) {
                return Err(bad("voice delay membership"));
            }
            if rings && voice.rest.is_some() && !voice.delays.is_empty() { return Err(bad("a voice with a rest clause may not own delays")); }
            if !exact_members(&voice.states, program.states.iter().enumerate()
                .filter(|(_, slot)| owned(&slot.owner, &voice.owner)).map(|(i, _)| i)) {
                return Err(bad("voice state membership"));
            }
            if !exact_members(notes, program.params.iter().enumerate()
                .filter(|(_, slot)| slot.owner == voice.owner).map(|(i, _)| i)) {
                return Err(bad("voice note membership"));
            }
            for slot in &voice.states {
                if !claimed_states.insert(*slot) { return Err(bad("state appears in multiple voices")); }
            }
            for slot in notes {
                if !claimed_parameters.insert(*slot) { return Err(bad("note appears in multiple voices/groups")); }
            }
            // A fold node belongs to one voice of one group. Two sums of the same voice may be the same node (two
            // outputs that are one value add to the same prior), so a node is claimed once per voice step.
            let mut step: Vec<usize> = Vec::new();
            for (sum, output) in chain.iter_mut().zip(&voice.outputs) {
                if !step.contains(sum) { if !sums.insert(*sum) { return Err(bad("reused fold node")); } step.push(*sum); }
                let (prior, added) = if let Some(rest) = voice.rest {
                    match program.nodes[*sum].op {
                        Op::Select(c, prior, added) if c == rest => (prior, added),
                        _ => return Err(bad("rest contribution must retain prior sum")),
                    }
                } else { (usize::MAX, *sum) };
                let previous = match &program.nodes[added].op {
                    Op::Binary(op, a, b) if op == "+" && b == output && (voice.rest.is_none() || *a == prior) => *a,
                    _ => return Err(bad("voice mix must be ordered left addition")),
                };
                if voice.rest.is_some() && !step.contains(&added) {
                    if !sums.insert(added) { return Err(bad("reused gated addition")); }
                    step.push(added);
                }
                *sum = previous;
            }
            let mine: HashSet<_> = voice.states.iter().copied().collect();
            let notes: HashSet<_> = notes.iter().copied().collect();
            let writes: Vec<_> = program.writes.iter().filter(|write| mine.contains(&write.slot)).collect();
            if let Some(rest) = voice.rest {
                // Language D021: a rest condition may read the voice's inputs, which are the parent's values of
                // this tick. They are numbered below the fold's start, so the walk stops there and checks only what
                // the voice itself reads. (Claude, 2026-11-11; see CODEX HANDOFF.md.)
                visit(program, [rest], fold_start(program, group), |op| match op {
                    Op::Input(_) | Op::Tap(..) => Err(bad("rest reads input/delay")),
                    // Language D039: a rest clause may ask the voice's own modules whether they rest, so it reads
                    // their states as well as the voice's. Another voice's or the parent's state is still refused.
                    // (Claude, CL20, 2026-11-15; see CODEX HANDOFF.md.)
                    Op::State(slot) if !mine.contains(slot) => Err(bad("rest reads foreign/child state")),
                    Op::Parameter(slot) if !notes.contains(slot)
                        && !(group.shared.contains(slot) && owned(&program.params[*slot].owner, &group.name)) => Err(bad("rest reads foreign/child parameter")),
                    _ => Ok(()),
                })?;
                for write in &writes {
                    match program.nodes[write.value].op {
                        Op::Select(c, held, _) if c == rest && matches!(program.nodes[held].op, Op::State(slot) if slot == write.slot) => {},
                        _ => return Err(bad("resting state commit must hold its own old word")),
                    }
                }
            }
            let own_delays: HashSet<_> = voice.delays.iter().copied().collect();
            let rings_written = program.delay_writes.iter().filter(|write| own_delays.contains(&write.slot)).map(|write| write.value);
            visit(program, voice.outputs.iter().copied().chain(writes.iter().map(|write| write.value)).chain(rings_written), 0, |op| match op {
                Op::State(slot) if all_states.contains(slot) && !mine.contains(slot) => Err(bad("voice reads sibling state")),
                Op::Tap(delay, _) if rings && all_delays.contains(delay) && !own_delays.contains(delay) => Err(bad("voice reads sibling delay")),
                Op::Parameter(slot) if all_notes.contains(slot) && !notes.contains(slot) => Err(bad("voice reads sibling note")),
                _ => Ok(()),
            })?;
        }
        let start = chain[0];
        if !matches!(program.nodes[start].op, Op::Constant(Value::F32(value)) if value.to_bits() == 0) {
            return Err(bad("voice fold must start at positive zero"));
        }
        if chain.iter().any(|sum| *sum != start) {
            return Err(bad("every sum of a group must fold from the one positive zero the group shares"));
        }
    }
    Ok(())
}
