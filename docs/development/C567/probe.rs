use musicalqcompiler::{emit_llvm_planar_table_ring_completion, module, public::{self, Layout, Storage}};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod qualified {
    include!("combined-probe.rs");

    pub fn text(inputs: usize, outputs: usize) -> String { fixture::text(inputs, outputs) }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut inventory = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let text = qualified::text(inputs, outputs);
            let program = musicalqlang::compile(&text, None).unwrap();
            let (plan, layout) = Layout::for_planar_table_ring_completion(&program).unwrap();
            assert_eq!(layout.storage, Storage::Ssa);
            assert_eq!((layout.state_bytes, layout.header_words(), layout.parameter_offset,
                        layout.completion_offset(&plan), layout.context_words(&plan)),
                       (116, 5, 32, Some(100), 9));
            layout.verify_program(&program, &plan).unwrap();
            assert!(Layout::for_planar_table_completion(&program).is_err());
            assert!(Layout::for_planar_completion(&program).is_err());
            assert!(Layout::for_native_planar_table_completion(&program).is_err());
            assert!(public::emit_llvm(&plan, &layout).is_err() && public::emit_llvm_with_events(&plan, &layout).is_err());
            if (inputs, outputs) == (3, 2) {
                let changed = musicalqlang::compile(&text.replace("0.25, -0.5]", "0.25, -0.375]"), None).unwrap();
                let (_, other) = Layout::for_planar_table_ring_completion(&changed).unwrap();
                assert_eq!(layout.fingerprint, other.fingerprint);
                assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
                fs::write(out.join("sidechain-table-ring.aud"), &text).unwrap();
                fs::write(out.join("sidechain-table-ring.descriptor"), module::descriptor(&plan).unwrap()).unwrap();
            }
            for events in [false, true] {
                let ir = emit_llvm_planar_table_ring_completion(&program, events).unwrap();
                assert!(ir.contains("\ndefine i32 @aud_process_channels("));
                assert!(!ir.contains("\ndefine i32 @aud_process("));
                assert_eq!(ir.contains("\ndefine i32 @aud_process_channels_events("), events);
                assert_eq!(ir.contains("\ndefine i32 @aud_query_events("), events);
                assert!(ir.contains("\ndefine i32 @aud_completion_read_v1("));
                assert!(ir.contains("@aud_table_0 = internal constant [4 x i32]"));
                assert!(ir.contains("@aud_table_1 = internal constant [3 x i32]"));
                assert!(ir.contains("%ring_head_ptr0 = getelementptr i8, ptr %parameters, i64 16"));
                assert!(ir.contains("%ring_head_ptr1 = getelementptr i8, ptr %parameters, i64 20"));
                assert!(ir.contains("%ring_base0 = getelementptr i8, ptr %parameters, i64 24"));
                assert!(ir.contains("%ring_base1 = getelementptr i8, ptr %parameters, i64 52"));
                assert!(ir.find("store volatile i32 %completion_flags").unwrap() < ir.find("%ring_slot0 =").unwrap());
                writeln!(inventory, "{inputs}\t{outputs}\t{}\t{}\t{}", u8::from(events),
                    layout.fingerprint, sha256(ir.as_bytes())).unwrap();
                if matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8)) {
                    let mode = if events { "events" } else { "ordinary" };
                    fs::write(out.join(format!("{inputs}x{outputs}-tables-rings-{mode}.ll")), ir).unwrap();
                }
            }
        }
    }
    fs::write(out.join("coverage.tsv"), inventory).unwrap();
}
