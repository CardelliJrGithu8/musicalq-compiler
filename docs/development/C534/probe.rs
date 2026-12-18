use std::{fs, path::Path};

use musicalqcompiler::{
    emit_native_completion_legacy_table_effect,
    plan::{Plan, ScalarType},
    public::Layout,
    reference::Evaluator,
    table_audit::audit_public_completion_table_object,
};

const SOURCE: &str = include_str!("lerp_cycle.aud");
const STEPS: [f32; 4] = [0., 0.25, 1., -0.5];
const TAILS: [f32; 3] = [0.5, 0.25, -0.25];
const INPUTS: [f32; 8] = [-1., 0.25, 0.75, -0.125, 0.5, 0., 1., -0.25];

fn interpolate(left: f32, right: f32, fraction: f32) -> f32 {
    if fraction <= 0. { left }
    else if fraction >= 1. { right }
    else { left + (right - left) * fraction }
}

fn cell(n: i32, input: f32) -> f32 {
    let index = n.rem_euclid(4) as usize;
    let step = interpolate(STEPS[index], STEPS[(index+1) % STEPS.len()], input);
    let position = (input - input.floor()) * TAILS.len() as f32;
    let index = position.floor() as usize;
    let turn = interpolate(TAILS[index], TAILS[(index+1) % TAILS.len()], position - index as f32);
    step + turn
}

fn witness(plan: &Plan) -> Vec<u8> {
    let mut captures = Vec::new();
    for start in [-11i32, -3, -2, 0, 2, i32::MAX-2, i32::MIN] {
        for rotation in 0..INPUTS.len() {
            for initially_set in [false, true] {
                let mut case = plan.clone();
                case.state_initial[0] = start as u32;
                case.state_initial[1] = u32::from(initially_set);
                let mut evaluator = Evaluator::new(&case);
                let (mut n, mut gate, mut held) = (start, initially_set, 0.0);
                for frame in 0..64 {
                    let inputs = INPUTS[(frame + rotation) % INPUTS.len()];
                    if frame == 0 || frame == 33 {
                        evaluator.parameters_mut()[0] = if frame == 0 { 2.5 } else { 1.5 };
                    }
                    if frame == 1 || frame == 63 {
                        evaluator.parameters_mut()[1] = if frame == 1 { -1.0 } else { 2.0 };
                    }
                    let value = cell(n, inputs);
                    let expected = ((inputs + value) + held).to_bits();
                    let flags = 1 + 2 * u32::from(value > 0.5 && gate);
                    let sample = evaluator.tick(&case, inputs, 48000.).to_bits();
                    held = TAILS[n.clamp(0, 2) as usize];
                    gate = !gate;
                    n = n.wrapping_add(1);
                    let committed: Vec<_> = evaluator.state().iter().map(|value| value.to_bits()).collect();
                    let report = evaluator.completion().words();
                    assert_eq!(sample, expected);
                    assert_eq!(committed, [n as u32, u32::from(gate), held.to_bits()]);
                    assert_eq!(report, [flags, (if frame < 33 { 2.5f32 } else { 1.5f32 }).to_bits(),
                                       (if (1..63).contains(&frame) { -1.0f32 } else { 2.0f32 }).to_bits(), 0]);
                    for word in [inputs.to_bits(), sample, n as u32, u32::from(gate), held.to_bits(),
                                 report[0], report[1], report[2], report[3]] {
                        captures.extend_from_slice(&word.to_le_bytes());
                    }
                }
            }
        }
    }
    captures
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let out = Path::new(&args[1]);
    let source = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = Plan::lower(&source).unwrap();
    let layout = Layout::new(&source, &plan).unwrap();
    let types = plan.persistent_types().unwrap();
    assert_eq!(&types[..3], [ScalarType::I32, ScalarType::Bool, ScalarType::F32]);
    assert_eq!(plan.state_initial, [(-3i32) as u32, 1, 0]);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (52, 28, Some(36)));
    for events in [false, true] {
        let mode = if events { "events" } else { "ordinary" };
        let emitted = emit_native_completion_legacy_table_effect(&source, events).unwrap();
        let facts = audit_public_completion_table_object(&plan, &layout, events, &emitted.object).unwrap();
        assert_eq!(facts.sites.len(), if events { 6 } else { 3 });
        fs::write(out.join(format!("{mode}.coff")), emitted.object).unwrap();
        fs::write(out.join(format!("{mode}.facts")), format!("{facts:#?}\n")).unwrap();
    }
    fs::write(out.join("layout.txt"), format!("{} {} {} {}\n", layout.state_bytes, layout.parameter_offset,
                                           layout.completion_offset(&plan).unwrap(), layout.fingerprint)).unwrap();
    fs::write(out.join("reference.bin"), witness(&plan)).unwrap();
}
