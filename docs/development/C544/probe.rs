use std::{fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_ring_delay_effect, emit_native_completion_legacy_fixed_delay_effect,
    emit_native_completion_ring_delay_effect, module::descriptor, public::{Layout, Storage},
};

const SOURCE: &str = include_str!("ring-effect.aud");

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let (native_plan, native) = Layout::for_native_ring_delay_completion(&program).unwrap();
    let (llvm_plan, llvm) = Layout::for_ring_delay_completion(&program).unwrap();
    assert_eq!(native.storage, Storage::Legacy);
    assert_eq!(llvm.storage, Storage::Ssa);
    let geometry = (native.state_bytes, native.parameter_offset, native.completion_offset(&native_plan), native.fingerprint);
    assert_eq!(geometry, (100, 24, Some(84), 0x0017c23e));
    assert_eq!(geometry, (llvm.state_bytes, llvm.parameter_offset, llvm.completion_offset(&llvm_plan), llvm.fingerprint));
    assert!(native.context_words(&native_plan) > llvm.context_words(&llvm_plan));
    let words = descriptor(&native_plan).unwrap();
    assert_eq!(words, descriptor(&llvm_plan).unwrap());
    native.verify_program(&program, &native_plan).unwrap();
    let altered = musicalqlang::compile(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"), None).unwrap();
    let (_, other) = Layout::for_native_ring_delay_completion(&altered).unwrap();
    assert_eq!(other.fingerprint, native.fingerprint);
    assert!(native.verify_program(&altered, &native_plan).unwrap_err().contains("certificate differs"));
    assert!(musicalqcompiler::native_public::encode(&native_plan, &native).is_err());
    assert!(musicalqcompiler::native_public::encode_with_events(&native_plan, &native).is_err());

    fs::write(out.join("processor.descriptor"), words).unwrap();
    let fixed = musicalqlang::compile(include_str!("delay-effect.aud"), None).unwrap();
    let long = musicalqlang::compile(&SOURCE.replace("history: f32[7]", "history: f32[96000]"), None).unwrap();
    let (long_plan, long_layout) = Layout::for_native_ring_delay_completion(&long).unwrap();
    assert_eq!((long_layout.state_bytes, long_layout.completion_offset(&long_plan)), (384_072, Some(384_056)));
    assert_eq!(long_layout.frame_bytes, native.frame_bytes);
    let mut frames = String::new();
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let emitted = emit_native_completion_ring_delay_effect(&program, events).unwrap();
        assert_eq!(emitted.stack_bytes, native.frame_bytes + if events { 32 } else { 0 });
        assert_eq!(emitted.functions.len(), if events { 10 } else { 8 });
        assert_eq!(emit_native_completion_ring_delay_effect(&long, events).unwrap().stack_bytes, emitted.stack_bytes);
        frames.push_str(&format!("{mode} {}\n", emitted.stack_bytes));
        fs::write(out.join(format!("{mode}.coff")), emitted.object).unwrap();
        fs::write(out.join(format!("{mode}.s")), emitted.assembly).unwrap();
        fs::write(out.join(format!("{mode}.bin")), emitted.bytes).unwrap();
        fs::write(out.join(format!("{mode}.ll")), emit_llvm_completion_ring_delay_effect(&program, events).unwrap()).unwrap();
        fs::write(out.join(format!("fixed-{mode}.coff")),
            emit_native_completion_legacy_fixed_delay_effect(&fixed, events).unwrap().object).unwrap();
    }
    fs::write(out.join("frames.txt"), frames).unwrap();
    emit_native_completion_ring_delay_effect(&fixed, false).expect("literal taps in the Native ring route");
}
