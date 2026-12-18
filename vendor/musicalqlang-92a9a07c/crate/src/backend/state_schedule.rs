use super::*;
use crate::control_skip::Plan;

pub(super) fn eligible(program: &Program) -> bool {
    program.completion.is_some()
        && program.scratch.is_empty()
        && !program.writes.is_empty()
}

pub(super) fn build(
    lowering: Lowering,
    program: &Program,
    directory: &Path,
    name: &str,
    opt: u8,
    family: NativeFamily<'_>,
) -> Result<(Artifacts, bool), String> {
    let attempt = lowering.build_selected_family(
        program, directory, name, opt, true, &[], NativeRateProfile::NativeV1, family,
    );
    let refusal = match attempt {
        Ok(artifacts) => return Ok((artifacts, false)),
        Err(refusal @ AttemptError::StackLimit { .. })
            if Path::new(name).file_name().is_some_and(|leaf| leaf == name) && eligible(program) =>
        {
            refusal
        }
        Err(error) => return Err(error.to_string()),
    };

    let rejected = directory.join("stack-rejected");
    fs::create_dir(&rejected).map_err(|error| error.to_string())?;
    for suffix in [".ll", ".optimized.ll", ".s"] {
        let leaf = format!("{name}{suffix}");
        fs::rename(directory.join(&leaf), rejected.join(&leaf)).map_err(|error| error.to_string())?;
    }
    let reason = format!("scalar state stores scheduled after last old-value read following stack-limit rejection: {refusal}");
    Lowering { schedule: true, ..lowering }
        .build_selected_family(
            program, directory, name, opt, true, &[reason], NativeRateProfile::NativeV1, family,
        )
        .map(|artifacts| (artifacts, true))
        .map_err(|error| error.to_string())
}

enum Step {
    Expression(usize),
    Guarded(Vec<usize>),
}

impl Step {
    fn nodes(&self) -> &[usize] {
        match self {
            Self::Expression(index) => std::slice::from_ref(index),
            Self::Guarded(indices) => indices,
        }
    }
}

fn steps(program: &Program, hoisted: bool, plan: Option<&Plan>) -> Vec<Step> {
    let Some(plan) = plan else {
        return (0..program.nodes.len()).map(Step::Expression).collect();
    };
    let batches = conditional::batches(program, plan, false, |rate| !hoisted || rate == Rate::Sample);
    let mut steps = Vec::new();
    for batch in batches {
        if plan.guarded(batch[0]) {
            steps.push(Step::Guarded(batch));
        } else {
            steps.extend(batch.into_iter().map(Step::Expression));
        }
    }
    steps
}

fn commit_points<'a>(program: &'a Program, steps: &[Step], plan: Option<&Plan>) -> Vec<Vec<&'a crate::ir::Write>> {
    let end = steps.len();
    let mut definition = vec![0; program.nodes.len()];
    let mut last = vec![0; program.states.len()];
    let mut mark_read = |id: usize, at: usize| {
        if let Op::State(slot) = program.nodes[id].op {
            last[slot] = last[slot].max(at);
        }
    };
    for (index, step) in steps.iter().enumerate() {
        for &node in step.nodes() {
            definition[node] = index;
            for input in program.nodes[node].op.deps() {
                mark_read(input, index);
            }
            if let Some(plan) = plan {
                for &(predicate, _) in &plan.guards[node] {
                    mark_read(predicate, index);
                }
            }
        }
    }
    for output in &program.outputs {
        mark_read(output.node, end);
    }
    let report = program.completion.as_ref().unwrap();
    for root in [report.complete, report.on_token, report.off_token] {
        mark_read(root, end);
    }
    for write in &program.writes {
        mark_read(write.value, end);
    }

    let mut commits = vec![Vec::new(); end + 1];
    for write in &program.writes {
        let ready = if matches!(program.nodes[write.value].op, Op::State(_)) {
            end
        } else {
            definition[write.value]
        };
        commits[ready.max(last[write.slot])].push(write);
    }
    commits
}

pub(super) fn body(lowering: &Lowering, text: &mut String, program: &Program, plan: Option<&Plan>) {
    let steps = steps(program, lowering.hoist, plan);
    let commits = commit_points(program, &steps, plan);
    let mut loaded: Vec<_> = program.nodes.iter().enumerate()
        .map(|(index, node)| lowering.hoist && plan.map_or(node.rate, |plan| plan.rate(index)) != Rate::Sample)
        .collect();
    for (index, step) in steps.iter().enumerate() {
        match step {
            Step::Expression(expr) => {
                let node = &program.nodes[*expr];
                if !loaded[*expr] && !matches!(node.op, Op::State(_) | Op::Parameter(_)) {
                    for input in node.op.deps() {
                        load_once(text, program, &mut loaded, input);
                    }
                    node_ir(text, program, *expr, false);
                    loaded[*expr] = true;
                }
            }
            Step::Guarded(group) => {
                let plan = plan.unwrap();
                for &(condition, _) in &plan.guards[group[0]] {
                    load_once(text, program, &mut loaded, condition);
                }
                for &expr in group {
                    for input in program.nodes[expr].op.deps() {
                        if !group.contains(&input) {
                            load_once(text, program, &mut loaded, input);
                        }
                    }
                }
                conditional::region(text, program, group, false, plan);
                for &expr in group {
                    loaded[expr] = true;
                }
            }
        }
        for write in &commits[index] {
            load_once(text, program, &mut loaded, write.value);
            lowering.per_frame_write(text, program, write);
        }
    }
    let report = program.completion.as_ref().unwrap();
    for root in [report.complete, report.on_token, report.off_token] {
        load_once(text, program, &mut loaded, root);
    }
    for output in &program.outputs {
        load_once(text, program, &mut loaded, output.node);
    }
    completion_capture(text, program, false);
    output_stores(text, program, false);
    let terminal = commits.last().unwrap();
    for write in terminal {
        load_once(text, program, &mut loaded, write.value);
    }
    for write in terminal {
        lowering.per_frame_write(text, program, write);
    }
}
