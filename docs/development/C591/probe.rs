use musicalqcompiler::{emit_llvm_completion_table_ring_generator, module, public::{Layout, Storage}};
use std::{fs, path::Path};

#[allow(dead_code)]
mod reference {
    include!("reference.rs");

    pub fn source() -> &'static str { SOURCE }
}

fn main() {
    let path = std::env::args_os().nth(1).unwrap();
    let out = Path::new(&path);
    let source = reference::source();
    let program = musicalqlang::compile(source, None).unwrap();
    let (plan, layout) = Layout::for_table_ring_completion_generator(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert!(layout.exact_size());
    assert!(!plan.has_input && plan.channels.is_none());
    assert_eq!(layout.state_bytes as usize, program.state_bytes());
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (72, 24, Some(56)));
    layout.verify_program(&program, &plan).unwrap();
    assert!(Layout::for_table_ring_completion_effect(&program).is_err());
    assert!(Layout::for_native_table_ring_completion_effect(&program).is_err());
    let changed = musicalqlang::compile(&source.replace("0.25, -0.5", "0.75, -0.5"), None).unwrap();
    let (changed_plan, changed_layout) = Layout::for_table_ring_completion_generator(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify(&changed_plan).is_err());
    assert!(layout.verify_program(&changed, &plan).is_err());
    fs::write(out.join("layout.txt"), format!("72 24 56 {}\n", layout.fingerprint)).unwrap();
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let ir = emit_llvm_completion_table_ring_generator(&program, events).unwrap();
        assert!(ir.contains("@aud_table_0 = internal constant [3 x i32]"));
        assert!(ir.contains("define i32 @aud_process("));
        assert!(ir.contains("%size_valid = icmp eq i32 %state_bytes, 72"));
        assert!(!ir.contains("%input_ptr = load") && !ir.contains("%inputsegment ="));
        assert_eq!(ir.contains("define i32 @aud_process_events("), events);
        assert!(musicalqcompiler::emit_llvm_completion_table_ring_effect(&program, events).is_err());
        fs::write(out.join(format!("{mode}.ll")), ir).unwrap();
    }
    fs::write(out.join("effect.aud"), source).unwrap();
    fs::write(out.join("effect.descriptor"), module::descriptor(&plan).unwrap()).unwrap();
    println!("72 state bytes, report at 56, input-free, same-fingerprint changed resource refused");
}
