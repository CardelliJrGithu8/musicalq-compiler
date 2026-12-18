use std::{fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_legacy, emit_llvm_completion_legacy_effect,
    emit_llvm_completion_legacy_events, emit_llvm_completion_legacy_table_effect,
    emit_native_completion_legacy_effect,
    module::descriptor,
    plan::{Instruction, Plan},
    public::{Layout, EVENT_EXPORTS, EXPORTS},
    reference::Evaluator,
};

const SOURCE: &str = include_str!("table_effect.aud");
const STEPS: [f32; 4] = [0.0, 0.25, 1.0, -0.5];
const TAILS: [f32; 3] = [0.5, 0.25, -0.25];
const INPUTS: [f32; 8] = [-1.0, 0.25, 0.75, -0.125, 0.5, 0.0, 1.0, -0.25];

fn check_exports(ir: &str, events: bool) {
    let mut names: Vec<_> = ir.lines().filter_map(|line| line.strip_prefix("define i32 @"))
        .map(|line| line.split_once('(').unwrap().0).collect();
    names.sort_unstable();
    let mut needed = if events { EVENT_EXPORTS.as_slice() } else { EXPORTS.as_slice() }.to_vec();
    needed.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
    needed.sort_unstable();
    assert_eq!(names, needed);
}

fn evaluate(plan: &Plan, steps: [f32; 4]) -> Vec<u8> {
    let mut evaluator = Evaluator::new(plan);
    let mut previous = 0.0;
    let mut transcript = Vec::new();
    for n in -3i32..4093 {
        let frame = (n + 3) as usize;
        for (at, index, value) in [(0, 0, 0.5), (0, 0, 1.5), (2, 1, 0.25),
            (2048, 1, -0.5), (4095, 0, 2.0), (4095, 0, 3.0)]
        {
            if frame == at {
                evaluator.parameters_mut()[index] = value;
            }
        }
        let input = INPUTS[frame % INPUTS.len()];
        let cell = steps[n.rem_euclid(4) as usize];
        let expected = ((input + cell) + previous).to_bits();
        previous = TAILS[n.clamp(0, 2) as usize];
        let observed = evaluator.tick(plan, input, 48000.0).to_bits();
        let report = evaluator.completion().words();
        assert_eq!(observed, expected);
        assert_eq!(report[0], 1 + 2 * u32::from(cell > 0.5));
        assert_eq!(report[1], (if frame == 4095 { 3.0f32 } else { 1.5f32 }).to_bits());
        assert_eq!(report[2], (if frame < 2 { 2.0f32 } else if frame < 2048 { 0.25f32 } else { -0.5f32 }).to_bits());
        assert_eq!(report[3], 0);
        let state: Vec<_> = evaluator.state().iter().map(|word| word.to_bits()).collect();
        assert_eq!(state, [(n + 1) as u32, previous.to_bits()]);
        for word in [input.to_bits(), expected, state[0], state[1], report[0], report[1], report[2], report[3]] {
            transcript.extend_from_slice(&word.to_le_bytes());
        }
    }
    transcript
}

fn main() {
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let effect = musicalqlang::compile(SOURCE, None).unwrap();
    let altered_source = SOURCE.replace("0.25, 1.0, -0.5", "0.25, -1.0, -0.5");
    assert_ne!(altered_source, SOURCE);
    let altered = musicalqlang::compile(&altered_source, None).unwrap();
    let plan = Plan::lower(&effect).unwrap();
    let other = Plan::lower(&altered).unwrap();
    let layout = Layout::new(&effect, &plan).unwrap();
    let other_layout = Layout::new(&altered, &other).unwrap();
    let table_words = vec![STEPS.map(f32::to_bits).to_vec(), TAILS.map(f32::to_bits).to_vec()];
    assert_eq!(plan.tables, table_words);
    assert_eq!(plan.state_initial, [(-3i32) as u32, 0]);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (48, 24, Some(32)));
    assert_eq!(layout.fingerprint, other_layout.fingerprint);
    assert_ne!(descriptor(&plan).unwrap(), descriptor(&other).unwrap());
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::TableReadWrap { resource: 0, .. })));
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::TableRead { resource: 1, .. })));
    let reference = evaluate(&plan, STEPS);
    let modified = evaluate(&other, [0.0, 0.25, -1.0, -0.5]);
    assert_eq!(u32::from_le_bytes(reference[48..52].try_into().unwrap()), 3);
    assert_eq!(u32::from_le_bytes(modified[48..52].try_into().unwrap()), 1);
    fs::write(out.join("reference.bin"), reference).unwrap();
    fs::write(out.join("changed-reference.bin"), modified).unwrap();
    fs::write(out.join("state-layout.txt"), format!("{} {} {} {}\n", layout.state_bytes, layout.parameter_offset,
        layout.completion_offset(&plan).unwrap(), layout.fingerprint)).unwrap();
    fs::write(out.join("processor.plan"), plan.dump()).unwrap();
    fs::write(out.join("processor.ir"), effect.dump()).unwrap();
    fs::write(out.join("processor.descriptor"), descriptor(&plan).unwrap()).unwrap();
    fs::write(out.join("changed.descriptor"), descriptor(&other).unwrap()).unwrap();

    let generator = musicalqlang::compile(include_str!("incoming.aud"), None).unwrap();
    let mono = musicalqlang::compile(include_str!("mono_effect.aud"), None).unwrap();
    let mut missing = effect.clone();
    missing.completion = None;
    for events in [false, true] {
        let mode = if events { "events" } else { "ordinary" };
        let ir = emit_llvm_completion_legacy_table_effect(&effect, events).unwrap();
        assert_eq!(ir, emit_llvm_completion_legacy_table_effect(&effect, events).unwrap());
        check_exports(&ir, events);
        for pattern in [
            "@aud_table_0 = internal constant [4 x i32]",
            "@aud_table_1 = internal constant [3 x i32]",
            "@llvm.used = appending global [2 x ptr] [ptr @aud_table_0, ptr @aud_table_1]",
            "ptr @aud_table_0, i64", "ptr @aud_table_1, i64", "%completion_word3",
        ] {
            assert!(ir.contains(pattern), "{mode}: {pattern}");
        }
        let changed = emit_llvm_completion_legacy_table_effect(&altered, events).unwrap();
        assert_ne!(changed, ir);
        assert!(emit_llvm_completion_legacy_table_effect(&mono, events).unwrap_err().contains("immutable tables"));
        assert!(emit_llvm_completion_legacy_table_effect(&generator, events).unwrap_err().contains("mono input"));
        assert!(emit_llvm_completion_legacy_table_effect(&missing, events).unwrap_err().contains("completion declaration"));
        assert!(emit_llvm_completion_legacy_effect(&effect, events).unwrap_err().contains("table-free"));
        assert!(emit_native_completion_legacy_effect(&effect, events).err().unwrap().contains("table-free"));
        let generator_ir = if events { emit_llvm_completion_legacy_events(&generator) } else { emit_llvm_completion_legacy(&generator) };
        fs::write(out.join(format!("generator-{mode}.ll")), generator_ir.unwrap()).unwrap();
        fs::write(out.join(format!("mono-{mode}.ll")), emit_llvm_completion_legacy_effect(&mono, events).unwrap()).unwrap();
        fs::write(out.join(format!("native-{mode}.obj")), emit_native_completion_legacy_effect(&mono, events).unwrap().object).unwrap();
        fs::write(out.join(format!("table-{mode}.ll")), ir).unwrap();
        fs::write(out.join(format!("changed-{mode}.ll")), changed).unwrap();
    }
}
