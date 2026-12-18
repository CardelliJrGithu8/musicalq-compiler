use musicalqcompiler::{
    emit_llvm_completion_ring_delay_effect, emit_llvm_completion_ring_delay_generator,
    emit_native_completion_ring_delay_effect, emit_native_completion_ring_delay_generator,
    module, public::{Layout, Storage},
};
use std::{fs, path::Path};

const SOURCE: &str = include_str!("generator-rings.aud");

fn main() {
    let out = std::env::args_os().nth(1).expect("output directory");
    let out = Path::new(&out);
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let (llvm_plan, llvm) = Layout::for_generator_ring_delay_completion(&program).unwrap();
    let (native_plan, native) = Layout::for_native_generator_ring_delay_completion(&program).unwrap();
    assert_eq!((llvm.storage, native.storage), (Storage::Ssa, Storage::Legacy));
    for (plan, layout) in [(&llvm_plan, &llvm), (&native_plan, &native)] {
        assert!(!plan.has_input && plan.channels.is_none() && plan.tables.is_empty());
        assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(plan)), (100, 24, Some(84)));
        layout.verify_program(&program, plan).unwrap();
    }
    let fingerprint = musicalqlang::backend::module_identity(&program).unwrap();
    assert_eq!((llvm.fingerprint, native.fingerprint), (fingerprint, fingerprint));
    let descriptor = module::descriptor(&native_plan).unwrap();
    assert_eq!(descriptor, module::descriptor(&llvm_plan).unwrap());
    fs::write(out.join("processor.descriptor"), descriptor).unwrap();
    fs::write(out.join("layout.txt"), format!("100 24 84 {fingerprint}\n")).unwrap();

    let changed = musicalqlang::compile(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"), None).unwrap();
    let (changed_plan, changed_layout) = Layout::for_native_generator_ring_delay_completion(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, fingerprint);
    assert!(native.verify(&changed_plan).is_err());
    let long = musicalqlang::compile(&SOURCE.replace("history: f32[7]", "history: f32[96000]"), None).unwrap();
    let (long_plan, long_layout) = Layout::for_native_generator_ring_delay_completion(&long).unwrap();
    assert_eq!((long_layout.state_bytes, long_layout.completion_offset(&long_plan)), (384_072, Some(384_056)));
    assert!(musicalqcompiler::native_public::encode(&native_plan, &native).is_err());
    assert!(musicalqcompiler::public::emit_llvm(&llvm_plan, &llvm).is_err());

    let effect = musicalqlang::compile(include_str!("ring-effect.aud"), None).unwrap();
    let mut frames = String::new();
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let encoded = emit_native_completion_ring_delay_generator(&program, events).unwrap();
        assert_eq!(encoded.stack_bytes, native.frame_bytes + if events { 32 } else { 0 });
        assert_eq!(encoded.functions.len(), if events { 10 } else { 8 });
        assert_eq!(emit_native_completion_ring_delay_generator(&long, events).unwrap().stack_bytes, encoded.stack_bytes);
        frames.push_str(&format!("{mode} {}\n", encoded.stack_bytes));
        fs::write(out.join(format!("{mode}.coff")), encoded.object).unwrap();
        fs::write(out.join(format!("{mode}.s")), encoded.assembly).unwrap();
        fs::write(out.join(format!("{mode}.bin")), encoded.bytes).unwrap();
        fs::write(out.join(format!("{mode}.ll")), emit_llvm_completion_ring_delay_generator(&program, events).unwrap()).unwrap();
        fs::write(out.join(format!("effect-{mode}.ll")), emit_llvm_completion_ring_delay_effect(&effect, events).unwrap()).unwrap();
        fs::write(out.join(format!("effect-{mode}.coff")), emit_native_completion_ring_delay_effect(&effect, events).unwrap().object).unwrap();
    }
    fs::write(out.join("frames.txt"), frames).unwrap();
}
