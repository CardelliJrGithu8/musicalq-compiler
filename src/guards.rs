//! CL04 guards: per-frame work that only the true arm of a select needs runs only on frames whose condition is true.
//!
//! The language's control blocks (D024) lower each state update in `when c { ... }` to `select(c, new, old)`, and
//! nothing else in the block reaches past those selects. So on a frame where `c` is false the block's work cannot
//! be observed, and a compiler may skip it. This module finds such work from the Plan alone, for any select, as CL02
//! finds a resting vector's work: nothing in `Program` marks a block.
//!
//! For a condition `c`, its guarded set is the largest set of per-frame items (scalar values and lane classes) such
//! that every use of every item is the true arm (operand 1) of a select on `c`, or a use by another item of the set.
//! Commits, the output and rest tests are uses outside any set. A scalar condition reaches lane selects as a
//! broadcast; a lane-class condition guards classes only, and its work runs when any real lane of `c` is true.
//!
//! Guards must nest: of two sets that overlap without one containing the other, the smaller is dropped. A set is
//! split into one guard per region it lies in (the frame body, or a vector's rest skip). A guard is dropped when its
//! condition is computed inside a region that does not enclose it, or when it would make its level's schedule
//! cyclic. Its items then run unguarded, as before CL04.
use crate::lanes::{operands, Cond, Guard, Item, LanePlan, Operand, Place, Region, Unit};
use crate::plan::{Instruction, Plan};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// One use of an item: its user (None for a commit, the output or a rest test) and, when the use is the true arm of
/// a select, that select's condition.
#[derive(Clone, Copy, Debug)]
struct Use { user: Option<Item>, guard: Option<Cond> }

/// Items that are never guarded: reads of state, parameters, the input and the rate, and literals. They cost a
/// register or a load, and state reads are the false arms the selects keep.
fn guardable(plan: &Plan, lanes: &LanePlan, item: Item) -> bool {
    let value = match item { Item::Scalar(i) => i, Item::Class(c) => lanes.classes[c].members[0] };
    !matches!(plan.values[value].instruction, Instruction::State(_) | Instruction::Parameter(_) | Instruction::Input
        | Instruction::InputChannel(_) | Instruction::SampleRate | Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_))
}

/// Selects that hold a state: `select(c, new, old)` where `old` reads the state the select is committed to, directly
/// or as the true arm of another such select on the same state. That is the shape of every state update in a `when`
/// block (D024), nested blocks included. A resting voice's commit wraps the update the other way round,
/// `select(rest, old, new)` (D017); the walk passes through it to the update inside.
fn holds(plan: &Plan) -> HashSet<usize> {
    let mut holds = HashSet::new();
    let reads = |v: usize, slot: usize| matches!(plan.values[v].instruction, Instruction::State(s) if s == slot);
    for (slot, value) in &plan.writes {
        let mut v = *value;
        while let Instruction::Select(_, a, b) = plan.values[v].instruction {
            if reads(b, *slot) && !reads(a, *slot) { holds.insert(v); v = a; }
            else if reads(a, *slot) && !reads(b, *slot) { v = b; }
            else { break; }
        }
    }
    holds
}

/// Every use of every per-frame item, and for each user the positions of its uses in the used items' lists.
/// A use is guarded when it is the true arm of a select that holds a state, or of any select under `selects`.
fn uses(plan: &Plan, lanes: &LanePlan) -> (HashMap<Item, Vec<Use>>, HashMap<Item, Vec<(Item, usize)>>) {
    let holds = holds(plan);
    let guarding = |v: usize| lanes.options.selects || holds.contains(&v);
    let mut uses: HashMap<Item, Vec<Use>> = HashMap::new();
    let mut reads: HashMap<Item, Vec<(Item, usize)>> = HashMap::new();
    let mut add = |used: Item, user: Option<Item>, guard: Option<Cond>| {
        let list = uses.entry(used).or_default();
        list.push(Use { user, guard });
        if let Some(user) = user { reads.entry(user).or_default().push((used, list.len() - 1)); }
    };
    for (i, value) in plan.values.iter().enumerate() {
        // A dead value is not computed (CL05), so it is no user.
        if lanes.place[i] != Place::Scalar || lanes.invariant[i] || !lanes.live[i] { continue; }
        for (p, o) in operands(&value.instruction).into_iter().enumerate() {
            let Some(used) = lanes.item_of(o) else { continue };
            let guard = match value.instruction {
                Instruction::Select(c, ..) if p == 1 && lanes.place[c] == Place::Scalar && guarding(i) => Some(Cond::Scalar(c)),
                _ => None,
            };
            add(used, Some(Item::Scalar(i)), guard);
        }
    }
    for (c, class) in lanes.classes.iter().enumerate() {
        if class.invariant || !lanes.class_live(c) { continue; }
        let select = matches!(plan.values[class.members[0]].instruction, Instruction::Select(..))
            && class.members[..class.real].iter().all(|m| guarding(*m));
        for (p, operand) in lanes.operands[c].iter().enumerate() {
            // A gathered condition is one scalar per lane: no single condition to branch on.
            let guard = if select && p == 1 {
                match lanes.operands[c][0] {
                    Operand::Uniform(s) if lanes.place[s] == Place::Scalar => Some(Cond::Scalar(s)),
                    Operand::Class(cc) => Some(Cond::Class(cc)),
                    Operand::Uniform(_) | Operand::Gather(_) => None,
                }
            } else { None };
            for used in lanes.operand_items(*operand) { add(used, Some(Item::Class(c)), guard); }
        }
    }
    for (_, value) in &plan.writes { if let Some(item) = lanes.item_of(*value) { add(item, None, None); } }
    // CL13: every output channel and every ring write is read every frame.
    for value in crate::lanes::outputs(plan).into_iter().chain(crate::lanes::ring_writes(plan)) {
        if let Some(item) = lanes.item_of(value) { add(item, None, None); }
    }
    for skip in &lanes.skips { add(Item::Class(skip.rest), None, None); }
    (uses, reads)
}

fn cond_item(lanes: &LanePlan, cond: Cond) -> Option<Item> {
    match cond { Cond::Scalar(s) => lanes.item_of(s), Cond::Class(c) => (!lanes.classes[c].invariant).then_some(Item::Class(c)) }
}

/// The largest set of items whose every use is the true arm of a select on `cond` or a use by the set itself.
fn guarded(plan: &Plan, lanes: &LanePlan, cond: Cond, uses: &HashMap<Item, Vec<Use>>, reads: &HashMap<Item, Vec<(Item, usize)>>) -> BTreeSet<Item> {
    let own = cond_item(lanes, cond);
    let mut inside: HashSet<Item> = uses.iter()
        .filter(|(item, list)| Some(**item) != own && guardable(plan, lanes, **item) && list.iter().all(|u| u.user.is_some())
            && (matches!(cond, Cond::Scalar(_)) || matches!(item, Item::Class(_))))
        .map(|(item, _)| *item).collect();
    let mut bad: HashMap<Item, usize> = inside.iter()
        .map(|item| (*item, uses[item].iter().filter(|u| u.guard != Some(cond) && !u.user.is_some_and(|y| inside.contains(&y))).count()))
        .collect();
    let mut work: Vec<Item> = bad.iter().filter(|(_, n)| **n > 0).map(|(item, _)| *item).collect();
    while let Some(item) = work.pop() {
        if !inside.remove(&item) { continue; }
        for (used, index) in reads.get(&item).into_iter().flatten() {
            if uses[used][*index].guard != Some(cond) && inside.contains(used) {
                let count = bad.entry(*used).or_default();
                *count += 1;
                if *count == 1 { work.push(*used); }
            }
        }
    }
    inside.into_iter().collect()
}

/// The zone an item lies in before guards: its vector's rest skip, or the frame body.
fn zone(lanes: &LanePlan, item: Item) -> Region {
    match item { Item::Class(c) => lanes.skip_of.get(&c).map_or(Region::Top, |k| Region::Rest(*k)), Item::Scalar(_) => Region::Top }
}

/// True when the units scheduled at `level` form no cycle.
fn acyclic(plan: &Plan, lanes: &LanePlan, level: Region) -> Option<Vec<usize>> {
    let units = lanes.level_units(plan, level);
    let mut waiting: Vec<usize> = units.iter().map(|(_, _, deps)| deps.len()).collect();
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); units.len()];
    for (u, (_, _, deps)) in units.iter().enumerate() { for d in deps { users[*d].push(u); } }
    let mut ready: Vec<usize> = (0..units.len()).filter(|u| waiting[*u] == 0).collect();
    let mut done = 0;
    while let Some(u) = ready.pop() {
        done += 1;
        for &v in &users[u] { waiting[v] -= 1; if waiting[v] == 0 { ready.push(v); } }
    }
    if done == units.len() { return None; }
    // Guards left waiting are on a cycle or behind one. A waiting region (a rest skip or a guard) may wait only because
    // a guard inside it branches on a condition computed outside it, so those inner guards are named too.
    let mut stuck = Vec::new();
    for (u, (_, unit, _)) in units.iter().enumerate() {
        if waiting[u] == 0 { continue; }
        let Unit::Region(region) = *unit else { continue };
        if let Region::Guard(g) = region { stuck.push(g); }
        stuck.extend(lanes.nested_guards(region).into_iter()
            .filter(|h| cond_item(lanes, lanes.guards[*h].cond).is_some_and(|ci| lanes.lift(ci, region).is_none())));
    }
    Some(stuck)
}

pub fn plan(plan: &Plan, lanes: &mut LanePlan) {
    let (uses, reads) = uses(plan, lanes);
    let conds: BTreeSet<Cond> = uses.values().flatten().filter_map(|u| u.guard).collect();
    let minimum = usize::from(lanes.options.guard_min.max(1));
    let mut sets: Vec<(Cond, BTreeSet<Item>)> = conds.iter()
        .map(|c| (*c, guarded(plan, lanes, *c, &uses, &reads)))
        .filter(|(_, set)| set.len() >= minimum).collect();
    sets.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    // Keep a nested family: a set that overlaps a larger one must lie strictly inside it.
    let mut kept: Vec<(Cond, BTreeSet<Item>)> = Vec::new();
    let mut overlapping = 0;
    for (cond, set) in sets {
        if kept.iter().any(|(_, k)| !k.is_disjoint(&set) && !(set.len() < k.len() && set.is_subset(k))) { overlapping += 1; continue; }
        kept.push((cond, set));
    }
    // Innermost condition of each item, and each condition's enclosing condition; larger sets come first.
    let mut innermost: HashMap<Item, usize> = HashMap::new();
    for (g, (_, set)) in kept.iter().enumerate() { for item in set { innermost.insert(*item, g); } }
    let enclosing: Vec<Option<usize>> = (0..kept.len()).map(|g| (0..g).rev().find(|h| kept[g].1.is_subset(&kept[*h].1))).collect();
    // One guard per condition and zone.
    let mut part: BTreeMap<(usize, Region), usize> = BTreeMap::new();
    let mut guards: Vec<Guard> = Vec::new();
    for (g, (cond, set)) in kept.iter().enumerate() {
        let zones: BTreeSet<Region> = set.iter().map(|i| zone(lanes, *i)).collect();
        for z in zones {
            let parent = match enclosing[g] { Some(h) => Region::Guard(part[&(h, z)]), None => z };
            part.insert((g, z), guards.len());
            guards.push(Guard { cond: *cond, parent, items: Vec::new(), boundary: Vec::new() });
        }
    }
    let mut region = lanes.region.clone();
    for (item, g) in &innermost {
        let p = part[&(*g, zone(lanes, *item))];
        guards[p].items.push(*item);
        region.insert(*item, Region::Guard(p));
    }
    for guard in &mut guards { guard.items.sort_unstable(); }
    let mut alive = vec![true; guards.len()];
    let (mut unavailable, mut cyclic) = (0, 0);
    // Drop a guard: its items and inner guards move to its parent.
    let drop = |p: usize, guards: &mut Vec<Guard>, region: &mut HashMap<Item, Region>, alive: &mut Vec<bool>| {
        alive[p] = false;
        let parent = guards[p].parent;
        for item in std::mem::take(&mut guards[p].items) {
            match parent { Region::Top => { region.remove(&item); } r => { region.insert(item, r); } }
            if let Region::Guard(q) = parent { guards[q].items.push(item); guards[q].items.sort_unstable(); }
        }
        for guard in guards.iter_mut() { if guard.parent == Region::Guard(p) { guard.parent = parent; } }
    };
    loop {
        // A guard's condition must be computed in its parent region or a region around it.
        let mut changed = false;
        for p in 0..guards.len() {
            if !alive[p] { continue; }
            let Some(ci) = cond_item(lanes, guards[p].cond) else { continue };
            let at = region.get(&ci).copied().unwrap_or(Region::Top);
            let mut level = Some(guards[p].parent);
            let mut found = false;
            while let Some(l) = level {
                if l == at { found = true; break; }
                level = match l { Region::Top => None, Region::Rest(_) => Some(Region::Top), Region::Guard(q) => Some(guards[q].parent) };
            }
            if !found { drop(p, &mut guards, &mut region, &mut alive); unavailable += 1; changed = true; }
        }
        if changed { continue; }
        // Each level's units must order acyclically.
        let (view_guards, view_region) = compact(&guards, &region, &alive);
        let view = LanePlan { guards: view_guards, region: view_region, ..lanes.clone() };
        let mut levels = vec![Region::Top];
        levels.extend((0..lanes.skips.len()).map(Region::Rest));
        levels.extend((0..view.guards.len()).map(Region::Guard));
        let live: Vec<usize> = (0..guards.len()).filter(|p| alive[*p]).collect();
        let cycles: Vec<Vec<usize>> = levels.iter().filter_map(|l| acyclic(plan, &view, *l)).collect();
        if cycles.is_empty() { break; }
        let mut stuck: Vec<usize> = cycles.into_iter().flatten().map(|g| live[g]).collect();
        // A cycle always passes through a guard or a region waiting on a nested condition, so `stuck` names one. Should
        // it ever name none, every guard goes: CL02's schedule, which has no guards, is acyclic.
        if stuck.is_empty() { if live.is_empty() { break; } stuck = live.clone(); }
        for p in stuck { if alive[p] { drop(p, &mut guards, &mut region, &mut alive); cyclic += 1; } }
    }
    // A guard left with no items and no inner guard would only branch around nothing; inner guards come later.
    for p in (0..guards.len()).rev() {
        if alive[p] && guards[p].items.is_empty() && !(0..guards.len()).any(|q| alive[q] && guards[q].parent == Region::Guard(p)) {
            drop(p, &mut guards, &mut region, &mut alive);
        }
    }
    let (guards, region) = compact(&guards, &region, &alive);
    lanes.guards = guards;
    lanes.region = region;
    // A guard's merged items: those of its subtree used outside it.
    for g in 0..lanes.guards.len() {
        let within = |item: &Item| {
            let mut r = lanes.region_of(*item);
            loop { if r == Region::Guard(g) { return true; } match lanes.parent(r) { Some(p) => r = p, None => return false } }
        };
        let mut boundary: Vec<Item> = lanes.region.keys().filter(|i| within(i))
            .filter(|i| uses.get(i).into_iter().flatten().any(|u| !u.user.is_some_and(|y| within(&y)))).copied().collect();
        boundary.sort_unstable();
        lanes.guards[g].boundary = boundary;
    }
    let items: usize = lanes.guards.iter().map(|g| g.items.len()).sum();
    lanes.remarks.push(format!("blocks: {} select conditions, {} guards over {} conditions, {items} items guarded; dropped {overlapping} overlapping sets, {unavailable} guards whose condition comes later, {cyclic} guards on a cycle",
        conds.len(), lanes.guards.len(), lanes.guards.iter().map(|g| g.cond).collect::<BTreeSet<_>>().len()));
}

/// The live guards, renumbered, and the region map pointing at the new numbers.
fn compact(guards: &[Guard], region: &HashMap<Item, Region>, alive: &[bool]) -> (Vec<Guard>, HashMap<Item, Region>) {
    let index: HashMap<usize, usize> = (0..guards.len()).filter(|p| alive[*p]).enumerate().map(|(new, old)| (old, new)).collect();
    let renumber = |r: Region| match r { Region::Guard(p) => Region::Guard(index[&p]), other => other };
    let live = (0..guards.len()).filter(|p| alive[*p]).map(|p| Guard { parent: renumber(guards[p].parent), ..guards[p].clone() }).collect();
    (live, region.iter().map(|(item, r)| (*item, renumber(*r))).collect())
}
