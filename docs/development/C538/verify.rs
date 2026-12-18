use std::{fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_legacy_fixed_delay_effect, emit_native_completion_legacy_fixed_delay_effect,
    module::descriptor, plan::Plan, public::Layout,
};

const SOURCE: &str = include_str!("delay-effect.aud");

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3);
    let repaired = args[1] == "repaired";
    assert!(repaired || args[1] == "qualified");
    let output = Path::new(&args[2]);
    let original = musicalqlang::compile(SOURCE, None).unwrap();
    let (plan, layout) = Layout::for_fixed_delay_completion(&original).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (64, 40, Some(48)));
    layout.verify(&plan).unwrap();
    let result = layout.verify_program(&original, &plan);
    if repaired {
        result.unwrap();
        let altered = musicalqlang::compile(&SOURCE.replace("tap(history, 2 + 2)", "tap(history, 3)"), None).unwrap();
        let (other_plan, other_layout) = Layout::for_fixed_delay_completion(&altered).unwrap();
        assert_eq!(layout.fingerprint, other_layout.fingerprint);
        other_layout.verify_program(&altered, &other_plan).unwrap();
        let crossed = layout.verify_program(&altered, &plan).unwrap_err();
        assert!(crossed.contains("certificate differs"), "{crossed}");
        assert!(layout.verify_program(&original, &other_plan).unwrap_err().contains("certificate"));
        assert!(Plan::lower(&original).unwrap_err().contains("delay"));
        assert!(Layout::new(&original, &plan).unwrap_err().contains("delay"));
        fs::write(output.join("verification.txt"), format!("original accepted\nchanged accepted with its own Plan\n{crossed}\n")).unwrap();
    } else {
        let refusal = result.unwrap_err();
        assert!(refusal.contains("needs SSA storage") && refusal.contains("no fallback"), "{refusal}");
        fs::write(output.join("verification.txt"), refusal).unwrap();
    }
    fs::write(output.join("processor.descriptor"), descriptor(&plan).unwrap()).unwrap();
    for (events, label) in [(false, "ordinary"), (true, "events")] {
        let native = emit_native_completion_legacy_fixed_delay_effect(&original, events).unwrap();
        let llvm = emit_llvm_completion_legacy_fixed_delay_effect(&original, events).unwrap();
        fs::write(output.join(format!("{label}.coff")), native.object).unwrap();
        fs::write(output.join(format!("{label}.s")), native.assembly).unwrap();
        fs::write(output.join(format!("{label}.ll")), llvm).unwrap();
    }
}
