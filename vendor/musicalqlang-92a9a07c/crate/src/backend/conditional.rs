use super::*;
use crate::control_skip::Plan;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn batches(
    p: &Program,
    plan: &Plan,
    hoist: bool,
    keep: impl Fn(Rate) -> bool,
) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in &plan.order {
        if !keep(plan.rate(*i)) || (hoist && matches!(p.nodes[*i].op, Op::State(_))) {
            continue;
        }
        if let Some(group) = groups.last_mut() {
            if plan.guards[group[0]] == plan.guards[*i] {
                group.push(*i);
                continue;
            }
        }
        groups.push(vec![*i]);
    }
    groups
}

pub(super) fn region(s: &mut String, p: &Program, group: &[usize], hoist: bool, plan: &Plan) {
    let first = group[0];
    if !plan.guarded(first) {
        for i in group {
            node_ir(s, p, *i, hoist);
        }
        return;
    }
    let members: BTreeSet<_> = group.iter().copied().collect();
    let live: BTreeSet<_> = group
        .iter()
        .copied()
        .filter(|i| plan.live_out(*i, &members))
        .collect();
    writeln!(s, "  br label %cg{first}.check\ncg{first}.check:").unwrap();
    let mut predicate = String::from("true");
    for (k, (condition, arm)) in plan.guards[first].iter().enumerate() {
        let original = operand(p, *condition, hoist);
        let value = if *arm {
            original
        } else {
            writeln!(s, "  %cg{first}.not{k} = xor i1 {original}, true").unwrap();
            format!("%cg{first}.not{k}")
        };
        writeln!(s, "  %cg{first}.gate{k} = and i1 {predicate}, {value}").unwrap();
        predicate = format!("%cg{first}.gate{k}");
    }
    writeln!(
        s,
        "  br i1 {predicate}, label %cg{first}.run, label %cg{first}.join\ncg{first}.run:"
    )
    .unwrap();
    let mut aliases = BTreeMap::new();
    let incoming: BTreeSet<_> = group
        .iter()
        .flat_map(|i| p.nodes[*i].op.deps())
        .filter(|i| !members.contains(i))
        .collect();
    for dependency in incoming {
        let original = operand(p, dependency, hoist);
        let alias = opaque_alias(
            s,
            p.nodes[dependency].ty,
            &format!("cg{first}.d{dependency}"),
            &original,
        );
        aliases.insert(dependency, alias);
    }
    for i in group {
        let mut body = String::new();
        node_ir_inner(&mut body, p, *i, hoist, &aliases);
        let definition = format!("%v{i} =");
        assert_eq!(body.matches(&definition).count(), 1);
        let raw_name = format!("cg{first}.value{i}");
        s.push_str(&body.replace(&definition, &format!("%{raw_name} =")));
        let value = if p.nodes[*i].op.deps().is_empty() {
            opaque_alias(
                s,
                p.nodes[*i].ty,
                &format!("cg{first}.leaf{i}"),
                &format!("%{raw_name}"),
            )
        } else {
            format!("%{raw_name}")
        };
        aliases.insert(*i, value);
    }
    writeln!(s, "  br label %cg{first}.join\ncg{first}.join:").unwrap();
    for i in live {
        let zero = match p.nodes[i].ty {
            Type::F32 => literal(Value::F32(0.0)),
            Type::I32 => literal(Value::I32(0)),
            Type::Bool => literal(Value::Bool(false)),
        };
        writeln!(
            s,
            "  %v{i} = phi {} [ {zero}, %cg{first}.check ], [ {}, %cg{first}.run ]",
            ty(p.nodes[i].ty),
            aliases[&i]
        )
        .unwrap();
    }
}

fn opaque_alias(s: &mut String, kind: Type, name: &str, original: &str) -> String {
    let constraint = if kind == Type::F32 { "=x,0" } else { "=r,0" };
    let kind = ty(kind);
    writeln!(
        s,
        "  %{name} = call {kind} asm sideeffect \"\", \"{constraint}\"({kind} {original}) #0"
    )
    .unwrap();
    format!("%{name}")
}

pub(super) fn stage(
    s: &mut String,
    p: &Program,
    plan: &Plan,
    hoist: bool,
    keep: impl Fn(Rate) -> bool,
) {
    for batch in batches(p, plan, hoist, keep) {
        region(s, p, &batch, hoist, plan);
    }
}
