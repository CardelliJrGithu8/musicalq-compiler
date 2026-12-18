use std::{collections::VecDeque, fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_legacy_effect, emit_llvm_completion_legacy_fixed_delay_effect,
    emit_native_completion_legacy_effect, emit_native_completion_legacy_fixed_delay_effect,
    module::descriptor, plan::{DelayPolicy, Plan}, public::Layout, reference::Evaluator,
};

const SOURCE: &str = include_str!("delay-effect.aud");
const INPUTS: [f32; 8] = [0.0, 1.0, -0.25, 0.0, 0.5, -1.0, 0.75, 0.0];

fn witness(plan: &Plan) -> Vec<u8> {
    let mut capture = Vec::new();
    for rotation in 0..INPUTS.len() {
        let mut actual = Evaluator::new(plan);
        let mut near = 0.0f32;
        let mut history = VecDeque::from([0.0f32; 4]);
        let mut gate = true;
        let mut parameters = [1.0f32, 2.0];
        for frame in 0..4096 {
            let input = INPUTS[(frame + rotation) % INPUTS.len()];
            if frame == 6 || frame == 4095 {
                parameters = if frame == 6 { [5.0, -3.0] } else { [7.0, 8.0] };
                actual.parameters_mut().copy_from_slice(&parameters);
            }
            let oldest = history.pop_back().unwrap();
            let pcm = ((input + oldest) + near).to_bits();
            let flags = 1 + 2 * u32::from(oldest > 0.5 && gate);
            let report = [flags, parameters[0].to_bits(), parameters[1].to_bits(), 0];
            history.push_front(near);
            near = input;
            gate = !gate;
            let state = [u32::from(gate), near.to_bits(), history[0].to_bits(), history[1].to_bits(),
                         history[2].to_bits(), history[3].to_bits()];
            assert_eq!(actual.tick(plan, input, 48000.).to_bits(), pcm, "rotation {rotation} frame {frame}");
            assert_eq!(actual.completion().words(), report, "rotation {rotation} frame {frame}");
            assert_eq!(actual.state().iter().map(|word| word.to_bits()).collect::<Vec<_>>(), state);
            if rotation == 0 && frame == 6 {
                assert_eq!(flags, 3);
                assert_ne!(history[3].to_bits(), oldest.to_bits(), "the crossing sample must distinguish old and new history");
            }
            for word in [input.to_bits(), pcm].into_iter().chain(state).chain(report) {
                capture.extend(word.to_le_bytes());
            }
        }
    }
    capture
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let (plan, layout) = Layout::for_fixed_delay_completion(&program).unwrap();
    assert_eq!(plan.state_initial, [1, 0, 0, 0, 0, 0]);
    assert_eq!(plan.writes.len(), 6);
    assert!(plan.delays.is_empty());
    let initial = (layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan));
    assert_eq!(initial, (64, 40, Some(48)));
    assert!(layout.verify(&plan).is_ok());
    assert!(Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap_err().contains("delay"));
    assert!(Layout::new(&program, &plan).unwrap_err().contains("delay"));
    let changed = musicalqlang::compile(&SOURCE.replace("tap(history, 2 + 2)", "tap(history, 3)"), None).unwrap();
    let (changed_plan, changed_layout) = Layout::for_fixed_delay_completion(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify(&changed_plan).unwrap_err().contains("certificate"));
    for (label, source) in [
        ("dynamic", SOURCE.replace("tap(history, 2 + 2)", "tap(history, to_i32(x))")),
        ("float", SOURCE.replace("tap(history, 2 + 2)", "tap(history, 3.5)")),
    ] {
        let compiled = musicalqlang::compile(&source, None).unwrap();
        let error = Layout::for_fixed_delay_completion(&compiled).unwrap_err();
        assert!(error.contains("delay"), "{label}: {error}");
        fs::write(out.join(format!("{label}.refusal")), error).unwrap();
    }
    fs::write(out.join("reference.bin"), witness(&plan)).unwrap();
    fs::write(out.join("processor.descriptor"), descriptor(&plan).unwrap()).unwrap();
    fs::write(out.join("layout.txt"), format!("{initial:?} {}\n", layout.fingerprint)).unwrap();
    let control = musicalqlang::compile(include_str!("control.aud"), None).unwrap();
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let native = emit_native_completion_legacy_fixed_delay_effect(&program, events).unwrap();
        let llvm = emit_llvm_completion_legacy_fixed_delay_effect(&program, events).unwrap();
        fs::write(out.join(format!("{mode}.coff")), native.object).unwrap();
        fs::write(out.join(format!("{mode}.s")), native.assembly).unwrap();
        fs::write(out.join(format!("{mode}.ll")), llvm).unwrap();
        assert!(emit_native_completion_legacy_effect(&program, events).err().unwrap().contains("delay"));
        assert!(emit_llvm_completion_legacy_effect(&program, events).unwrap_err().contains("delay"));
        fs::write(out.join(format!("{mode}-control.coff")), emit_native_completion_legacy_effect(&control, events).unwrap().object).unwrap();
        fs::write(out.join(format!("{mode}-control.ll")), emit_llvm_completion_legacy_effect(&control, events).unwrap()).unwrap();
    }
}
