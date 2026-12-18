use musicalqcompiler::{emit_llvm_completion_table_ring_effect, module, public::{Layout, Storage}};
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
    let (plan, layout) = Layout::for_table_ring_completion_effect(&program).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert!(layout.exact_size());
    assert_eq!(layout.state_bytes as usize, program.state_bytes());
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (88, 24, Some(72)));
    layout.verify_program(&program, &plan).unwrap();
    let changed = musicalqlang::compile(&source.replace("0.5, -0.25", "0.75, -0.25"), None).unwrap();
    let (changed_plan, changed_layout) = Layout::for_table_ring_completion_effect(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify(&changed_plan).is_err() && layout.verify_program(&changed, &plan).is_err());
    assert!(Layout::for_ring_delay_completion(&program).is_err());
    assert!(Layout::for_native_ring_delay_completion(&program).is_err());
    assert!(Layout::for_planar_table_ring_completion(&program).is_err());
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let ir = emit_llvm_completion_table_ring_effect(&program, events).unwrap();
        assert!(ir.contains("@aud_table_0 = internal constant [3 x i32]"));
        assert!(ir.contains("define i32 @aud_process("));
        assert!(ir.contains("define i32 @aud_completion_read_v1("));
        assert!(ir.contains("%size_valid = icmp eq i32 %state_bytes, 88"));
        assert!(!ir.contains("define i32 @aud_process_channels"));
        assert_eq!(ir.contains("define i32 @aud_process_events("), events);
        assert!(musicalqcompiler::emit_llvm_completion_ring_delay_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_llvm_completion_legacy_table_effect(&program, events).is_err());
        fs::write(out.join(format!("{mode}.ll")), ir).unwrap();
    }
    fs::write(out.join("effect.aud"), source).unwrap();
    fs::write(out.join("effect.descriptor"), module::descriptor(&plan).unwrap()).unwrap();
    println!("88 state bytes, report at 72, same-fingerprint changed resource refused");
}
