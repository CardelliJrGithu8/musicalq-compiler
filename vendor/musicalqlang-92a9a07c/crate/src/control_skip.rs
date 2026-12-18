use crate::ir::{Node, Op, Program, Rate};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

pub(crate) type Atom = (usize, bool);

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub guards: Vec<Vec<Atom>>,
    pub order: Vec<usize>,
    pub rates: Vec<Rate>,
    users: Vec<Vec<usize>>,
    roots: Vec<bool>,
    pub dropped_cyclic_atoms: usize,
}

fn merge(target: &mut Option<BTreeSet<Atom>>, incoming: &BTreeSet<Atom>) {
    if let Some(existing) = target {
        existing.retain(|atom| incoming.contains(atom));
    } else {
        *target = Some(incoming.clone());
    }
}

fn schedule(nodes: &[Node], guards: &mut [Vec<Atom>]) -> (Vec<usize>, usize) {
    let mut dropped = 0;
    loop {
        let mut pending = vec![0; nodes.len()];
        let mut users = vec![Vec::new(); nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            let dependencies: BTreeSet<_> = node
                .op
                .deps()
                .into_iter()
                .chain(guards[index].iter().map(|(condition, _)| *condition))
                .collect();
            pending[index] = dependencies.len();
            for dependency in dependencies {
                users[dependency].push(index);
            }
        }
        let mut queue: BinaryHeap<_> = pending
            .iter()
            .enumerate()
            .filter(|(_, count)| **count == 0)
            .map(|(index, _)| Reverse(index))
            .collect();
        let mut order = Vec::with_capacity(nodes.len());
        while let Some(Reverse(index)) = queue.pop() {
            order.push(index);
            for user in &users[index] {
                pending[*user] -= 1;
                if pending[*user] == 0 {
                    queue.push(Reverse(*user));
                }
            }
        }
        if order.len() == nodes.len() {
            return (order, dropped);
        }
        let before = dropped;
        for (index, count) in pending.iter().enumerate() {
            if *count != 0 {
                dropped += guards[index].len();
                guards[index].clear();
            }
        }
        assert!(dropped > before);
    }
}

impl Plan {
    pub fn new(program: &Program) -> Self {
        let mut roots: Vec<_> = program.outputs.iter().map(|output| output.node).collect();
        roots.extend(
            program
                .writes
                .iter()
                .chain(&program.delay_writes)
                .map(|write| write.value),
        );
        roots.extend(program.scratch_writes.iter().flat_map(crate::ir::ScratchWrite::roots));
        for group in &program.voices {
            roots.extend(&group.sums);
            for voice in &group.voices {
                roots.extend(&voice.outputs);
                roots.extend(voice.rest);
                if let Some(completion) = &voice.completion {
                    roots.extend(completion.roots());
                }
            }
        }
        if let Some(completion) = &program.completion {
            roots.extend(completion.roots());
        }
        let mut selectors = BTreeSet::new();
        for write in &program.writes {
            let mut pending = vec![write.value];
            let mut seen = BTreeSet::new();
            while let Some(index) = pending.pop() {
                if !seen.insert(index) {
                    continue;
                }
                if let Op::Select(_, yes, no) = program.nodes[index].op {
                    if [yes, no].iter().any(
                        |arm| matches!(program.nodes[*arm].op,Op::State(slot) if slot==write.slot),
                    ) {
                        selectors.insert(index);
                    }
                    pending.extend([yes, no]);
                }
            }
        }
        Self::from_selected(&program.nodes, &roots, Some(&selectors))
    }

    fn from_nodes(nodes: &[Node], roots: &[usize]) -> Self {
        Self::from_selected(nodes, roots, None)
    }

    fn from_selected(nodes: &[Node], roots: &[usize], selectors: Option<&BTreeSet<usize>>) -> Self {
        let mut demand: Vec<Option<BTreeSet<Atom>>> = vec![None; nodes.len()];
        for root in roots {
            merge(&mut demand[*root], &BTreeSet::new());
        }
        for index in (0..nodes.len()).rev() {
            let parent = demand[index].clone().unwrap_or_default();
            if matches!(nodes[index].op, Op::Select(..))
                && selectors.is_none_or(|set| set.contains(&index))
            {
                let Op::Select(condition, yes, no) = nodes[index].op else {
                    unreachable!()
                };
                merge(&mut demand[condition], &parent);
                let mut selected = parent.clone();
                selected.insert((condition, true));
                merge(&mut demand[yes], &selected);
                let mut rejected = parent;
                rejected.insert((condition, false));
                merge(&mut demand[no], &rejected);
            } else {
                for dependency in nodes[index].op.deps() {
                    merge(&mut demand[dependency], &parent);
                }
            }
        }
        let mut guards: Vec<Vec<Atom>> = nodes
            .iter()
            .zip(demand)
            .map(|(node, atoms)| {
                if matches!(node.op, Op::Constant(_) | Op::State(_)) {
                    Vec::new()
                } else {
                    atoms.unwrap_or_default().into_iter().collect()
                }
            })
            .collect();
        let (order, dropped_cyclic_atoms) = schedule(nodes, &mut guards);
        let mut users = vec![Vec::new(); nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            let dependencies: BTreeSet<_> = node
                .op
                .deps()
                .into_iter()
                .chain(guards[index].iter().map(|(condition, _)| *condition))
                .collect();
            for dependency in dependencies {
                users[dependency].push(index);
            }
        }
        let mut root_flags = vec![false; nodes.len()];
        for root in roots {
            root_flags[*root] = true;
        }
        let mut rates: Vec<_> = nodes.iter().map(|node| node.rate).collect();
        for index in &order {
            for dependency in nodes[*index]
                .op
                .deps()
                .into_iter()
                .chain(guards[*index].iter().map(|(condition, _)| *condition))
            {
                rates[*index] = rates[*index].max(rates[dependency]);
            }
        }
        Self {
            guards,
            order,
            rates,
            users,
            roots: root_flags,
            dropped_cyclic_atoms,
        }
    }

    pub fn active(&self) -> bool {
        self.guards.iter().any(|atoms| !atoms.is_empty())
    }

    pub fn guarded(&self, index: usize) -> bool {
        !self.guards[index].is_empty()
    }

    pub fn rate(&self, index: usize) -> Rate {
        self.rates[index]
    }

    pub fn live_out(&self, index: usize, region: &BTreeSet<usize>) -> bool {
        self.roots[index] || self.users[index].iter().any(|user| !region.contains(user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Rate, Type, Value};
    use crate::Span;

    fn node(op: Op, ty: Type) -> Node {
        Node {
            op,
            ty,
            rate: Rate::Sample,
            span: Span::default(),
            owner: None,
        }
    }

    #[test]
    fn shared_roots_cancel_conditional_demand() {
        let program = crate::compile("processor P{input x:sample;param gate:f32=0.0;state kept:f32=0.0;output out:sample;process{let k=x*3.0;when gate>0.0{kept<-k;}out=k+kept;}}",None).unwrap();
        let plan = Plan::new(&program);
        let product = program
            .nodes
            .iter()
            .position(|node| matches!(&node.op, Op::Binary(op, _, _) if op=="*"))
            .unwrap();
        assert!(!plan.guarded(product));
        assert_eq!(plan.dropped_cyclic_atoms, 0);
    }

    #[test]
    fn ordinary_output_selects_do_not_create_control_regions() {
        let program=crate::compile("processor P{input x:sample;param p:f32=0.5;output out:sample;process{out=select(p>0.0,x*3.0,x);}}",None).unwrap();
        assert!(!Plan::new(&program).active());
    }

    #[test]
    fn nested_parameter_and_prepare_work_retains_all_guards() {
        let program = crate::compile("processor P{param a:f32=0.0;param b:f32=0.0;param x:f32=0.5;state kept:f32=0.0;output out:sample;process{when a>0.0{when b>0.0{kept<-x*sample_rate;}}out=kept;}}",None).unwrap();
        let plan = Plan::new(&program);
        let product = program
            .nodes
            .iter()
            .position(|node| matches!(&node.op, Op::Binary(op, _, _) if op=="*"))
            .unwrap();
        assert_eq!(plan.guards[product].len(), 2);
        assert_eq!(program.nodes[product].rate, Rate::Parameter);
        assert_eq!(plan.rate(product), Rate::Parameter);
        assert!(plan.active());
        assert!(program
            .nodes
            .iter()
            .enumerate()
            .any(|(index, node)| matches!(node.op, Op::SampleRate) && plan.guarded(index)));
    }

    #[test]
    fn sample_guard_changes_execution_placement_without_relabeling_ir() {
        let program = crate::compile("processor P{param p:f32=0.5;state kept:f32=0.0;output out:sample;process{when every(16){kept<-p*sample_rate;}out=kept;}}",None).unwrap();
        let plan = Plan::new(&program);
        let product = program
            .nodes
            .iter()
            .position(|node| matches!(&node.op, Op::Binary(op, _, _) if op=="*"))
            .unwrap();
        assert_eq!(program.nodes[product].rate, Rate::Parameter);
        assert_eq!(plan.rate(product), Rate::Sample);
        assert!(program
            .nodes
            .iter()
            .enumerate()
            .any(|(index, node)| matches!(node.op, Op::SampleRate)
                && plan.rate(index) == Rate::Sample));
        for (index, node) in program.nodes.iter().enumerate() {
            for dependency in node
                .op
                .deps()
                .into_iter()
                .chain(plan.guards[index].iter().map(|(condition, _)| *condition))
            {
                assert!(plan.rate(index) >= plan.rate(dependency));
            }
        }
        program.verify().unwrap();
    }

    #[test]
    fn late_predicates_are_scheduled_before_earlier_producers() {
        let program = crate::compile("processor P{input x:sample;state kept:f32=0.0;output out:sample;process{let k=tan(x);when every(4){kept<-k;}out=kept;}}",None).unwrap();
        let plan = Plan::new(&program);
        let mut positions = vec![0; program.nodes.len()];
        for (position, index) in plan.order.iter().enumerate() {
            positions[*index] = position;
        }
        let mut reordered = 0;
        for (index, atoms) in plan.guards.iter().enumerate() {
            for (condition, _) in atoms {
                assert!(positions[*condition] < positions[index]);
                reordered += usize::from(*condition > index);
            }
        }
        assert!(reordered > 0);
    }

    #[test]
    fn cyclic_artificial_guard_edges_fall_back_without_changing_dependencies() {
        let nodes = vec![
            node(Op::State(0), Type::Bool),
            node(Op::State(1), Type::Bool),
        ];
        let mut guards = vec![vec![(1, true)], vec![(0, true)]];
        let (order, dropped) = schedule(&nodes, &mut guards);
        assert_eq!(order, [0, 1]);
        assert_eq!(dropped, 2);
        assert!(guards.iter().all(Vec::is_empty));
    }

    #[test]
    fn region_boundaries_preserve_roots_and_external_guard_uses() {
        let nodes = vec![
            node(Op::State(0), Type::Bool),
            node(Op::Parameter(1), Type::I32),
            node(Op::Constant(Value::I32(3)), Type::I32),
            node(Op::Binary("*".into(), 1, 2), Type::I32),
            node(Op::Constant(Value::I32(0)), Type::I32),
            node(Op::Select(0, 3, 4), Type::I32),
        ];
        let plan = Plan::from_nodes(&nodes, &[5]);
        let region = BTreeSet::from([1, 3]);
        assert!(!plan.live_out(1, &region));
        assert!(plan.live_out(3, &region));
        assert!(plan.live_out(5, &BTreeSet::from([5])));
        assert!(plan.live_out(0, &BTreeSet::from([0])));
    }

    fn evaluate(
        nodes: &[Node],
        roots: &[usize],
        inputs: &[Value],
        plan: Option<&Plan>,
    ) -> (Vec<u32>, usize) {
        let mut values: Vec<_> = nodes
            .iter()
            .map(|node| match node.ty {
                Type::Bool => Value::Bool(false),
                Type::I32 => Value::I32(0),
                Type::F32 => Value::F32(0.0),
            })
            .collect();
        let natural: Vec<_> = (0..nodes.len()).collect();
        let order = plan.map_or(natural.as_slice(), |plan| plan.order.as_slice());
        let mut executed = 0;
        for index in order {
            if plan.is_some_and(|plan| {
                plan.guards[*index]
                    .iter()
                    .any(|(condition, arm)| values[*condition] != Value::Bool(*arm))
            }) {
                continue;
            }
            values[*index] = match &nodes[*index].op {
                Op::Constant(value) => *value,
                Op::State(slot) | Op::Parameter(slot) => inputs[*slot],
                Op::Select(condition, yes, no) => {
                    if values[*condition] == Value::Bool(true) {
                        values[*yes]
                    } else {
                        values[*no]
                    }
                }
                Op::Binary(op, a, b) => match (values[*a], values[*b], op.as_str()) {
                    (Value::I32(a), Value::I32(b), "+") => Value::I32(a.wrapping_add(b)),
                    (Value::I32(a), Value::I32(b), "*") => Value::I32(a.wrapping_mul(b)),
                    (Value::I32(a), Value::I32(b), "<") => Value::Bool(a < b),
                    (Value::Bool(a), Value::Bool(b), "&&") => Value::Bool(a && b),
                    (Value::Bool(a), Value::Bool(b), "||") => Value::Bool(a || b),
                    _ => panic!(),
                },
                _ => panic!(),
            };
            executed += 1;
        }
        (
            roots.iter().map(|index| values[*index].bits()).collect(),
            executed,
        )
    }

    #[test]
    fn each_mandatory_root_prevents_a_real_false_arm_error() {
        let nodes = vec![
            node(Op::State(0), Type::Bool),
            node(Op::Parameter(1), Type::I32),
            node(Op::Constant(Value::I32(3)), Type::I32),
            node(Op::Binary("*".into(), 1, 2), Type::I32),
            node(Op::Constant(Value::I32(0)), Type::I32),
            node(Op::Select(0, 3, 4), Type::I32),
        ];
        let roots = [5, 3];
        let inputs = [Value::Bool(false), Value::I32(7)];
        let expected = evaluate(&nodes, &roots, &inputs, None).0;
        assert_eq!(
            evaluate(
                &nodes,
                &roots,
                &inputs,
                Some(&Plan::from_nodes(&nodes, &roots))
            )
            .0,
            expected
        );
        assert_ne!(
            evaluate(
                &nodes,
                &roots,
                &inputs,
                Some(&Plan::from_nodes(&nodes, &[5]))
            )
            .0,
            expected
        );
    }

    fn random(state: &mut u64, count: usize) -> usize {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state as usize % count
    }

    #[test]
    fn generated_graphs_match_eager_observables_for_all_boolean_assignments() {
        let mut evaluations = (0, 0);
        for seed in 0..256 {
            let mut rng = 0x4352303031u64 + seed;
            let mut nodes: Vec<_> = (0..6)
                .map(|slot| node(Op::State(slot), Type::Bool))
                .collect();
            nodes.extend((6..10).map(|slot| node(Op::Parameter(slot), Type::I32)));
            for _ in 0..96 {
                let bools: Vec<_> = nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| node.ty == Type::Bool)
                    .map(|(index, _)| index)
                    .collect();
                let integers: Vec<_> = nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| node.ty == Type::I32)
                    .map(|(index, _)| index)
                    .collect();
                let (op, ty) = match random(&mut rng, 6) {
                    0 => (
                        Op::Select(
                            bools[random(&mut rng, bools.len())],
                            integers[random(&mut rng, integers.len())],
                            integers[random(&mut rng, integers.len())],
                        ),
                        Type::I32,
                    ),
                    1 => (
                        Op::Select(
                            bools[random(&mut rng, bools.len())],
                            bools[random(&mut rng, bools.len())],
                            bools[random(&mut rng, bools.len())],
                        ),
                        Type::Bool,
                    ),
                    2 => (
                        Op::Binary(
                            "+".into(),
                            integers[random(&mut rng, integers.len())],
                            integers[random(&mut rng, integers.len())],
                        ),
                        Type::I32,
                    ),
                    3 => (
                        Op::Binary(
                            "*".into(),
                            integers[random(&mut rng, integers.len())],
                            integers[random(&mut rng, integers.len())],
                        ),
                        Type::I32,
                    ),
                    4 => (
                        Op::Binary(
                            "<".into(),
                            integers[random(&mut rng, integers.len())],
                            integers[random(&mut rng, integers.len())],
                        ),
                        Type::Bool,
                    ),
                    _ => (
                        Op::Binary(
                            "&&".into(),
                            bools[random(&mut rng, bools.len())],
                            bools[random(&mut rng, bools.len())],
                        ),
                        Type::Bool,
                    ),
                };
                nodes.push(node(op, ty));
            }
            let roots: Vec<_> = (0..7)
                .map(|_| nodes.len() - 1 - random(&mut rng, 32))
                .collect();
            let plan = Plan::from_nodes(&nodes, &roots);
            let selected: BTreeSet<_> = nodes
                .iter()
                .enumerate()
                .filter(|(index, node)| index % 2 == 0 && matches!(node.op, Op::Select(..)))
                .map(|(index, _)| index)
                .collect();
            let partial = Plan::from_selected(&nodes, &roots, Some(&selected));
            let mut positions = vec![0; nodes.len()];
            for (position, index) in plan.order.iter().enumerate() {
                positions[*index] = position;
            }
            for (index, node) in nodes.iter().enumerate() {
                for dependency in node
                    .op
                    .deps()
                    .into_iter()
                    .chain(plan.guards[index].iter().map(|(condition, _)| *condition))
                {
                    assert!(positions[dependency] < positions[index]);
                }
            }
            for assignment in 0..64u32 {
                let mut inputs: Vec<_> = (0..6)
                    .map(|bit| Value::Bool(assignment & (1 << bit) != 0))
                    .collect();
                inputs.extend((0..4).map(|index| {
                    Value::I32(
                        assignment
                            .wrapping_mul(0x9e3779b9)
                            .wrapping_add(index * 0x1234567) as i32,
                    )
                }));
                let eager = evaluate(&nodes, &roots, &inputs, None);
                let guarded = evaluate(&nodes, &roots, &inputs, Some(&plan));
                assert_eq!(guarded.0, eager.0, "seed={seed} assignment={assignment}");
                assert_eq!(
                    evaluate(&nodes, &roots, &inputs, Some(&partial)).0,
                    eager.0,
                    "selected seed={seed} assignment={assignment}"
                );
                evaluations.0 += eager.1;
                evaluations.1 += guarded.1;
            }
        }
        assert!(evaluations.0 > evaluations.1);
    }
}
