use std::{fs, path::Path};

use musicalqcompiler::{plan::Plan, public::Layout};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let out = Path::new(&args[1]);
    let source = include_str!("delay-effect.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    program.verify().unwrap();
    assert_eq!(program.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [1, 4]);
    assert_eq!(program.delay_writes.len(), 2);
    assert!(program.completion.is_some());
    let ordinary = Plan::lower(&program).unwrap_err();
    assert!(ordinary.contains("delay"), "{ordinary}");
    fs::write(out.join("ordinary-refusal.txt"), ordinary).unwrap();

    // Remove only the completion observation as a control. It isolates the
    // composition gate from the existing bounded fixed-delay lowering.
    let mut delays_only = program.clone();
    delays_only.completion = None;
    let baseline = Plan::lower(&delays_only).unwrap();
    assert_eq!(baseline.state_initial, [1, 0, 0, 0, 0, 0]);
    assert!(baseline.delays.is_empty());
    assert_eq!(baseline.writes.len(), 6);
    let layout = Layout::new(&delays_only, &baseline).unwrap();
    assert_eq!(layout.state_bytes, 48);
    fs::write(out.join("existing-fixed-state.txt"), format!("{:?} {:?}\n", baseline.state_initial, baseline.writes)).unwrap();
    let no_delays = source.replace("completion oldest > 0.5 && gate,", "completion x > 0.5 && gate,")
        .replace("    delay near: f32[1];\n", "").replace("    delay history: f32[4];\n", "")
        .replace("let recent = tap(near, 1);", "let recent = x;").replace("let oldest = tap(history, 2 + 2);", "let oldest = x;")
        .replace("        near <- x;\n", "").replace("        history <- recent;\n", "");
    let completion_only = musicalqlang::compile(&no_delays, None).unwrap();
    assert!(Plan::lower(&completion_only).unwrap().completion.is_some());
    for events in [false, true] {
        let mode = if events { "events" } else { "ordinary" };
        let native = musicalqcompiler::emit_native_completion_legacy_effect(&program, events).err().expect("Native delay refusal");
        let llvm = musicalqcompiler::emit_llvm_completion_legacy_effect(&program, events).unwrap_err();
        assert!(native.contains("delay") && llvm.contains("delay"));
        fs::write(out.join(format!("{mode}-completion-refusals.txt")), format!("{native}\n{llvm}\n")).unwrap();
        fs::write(out.join(format!("{mode}-control.coff")),
                  musicalqcompiler::emit_native_completion_legacy_effect(&completion_only, events).unwrap().object).unwrap();
        fs::write(out.join(format!("{mode}-control.ll")),
                  musicalqcompiler::emit_llvm_completion_legacy_effect(&completion_only, events).unwrap()).unwrap();
    }
}
