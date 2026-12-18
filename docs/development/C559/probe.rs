use musicalqcompiler::{emit_llvm_completion_legacy_table_effect, emit_llvm_planar_completion,
    emit_llvm_planar_table_completion, module, public::{self, Layout, Storage}};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod fixture {
    include!("reference-probe.rs");

    pub fn text(inputs: usize, outputs: usize) -> String { source(inputs, outputs) }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut coverage = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let text = fixture::text(inputs, outputs);
            let program = musicalqlang::compile(&text, None).unwrap();
            let (plan, layout) = Layout::for_planar_table_completion(&program).unwrap();
            assert_eq!(layout.storage, Storage::Ssa);
            assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan), layout.context_words(&plan)),
                       (56, 28, Some(40), 9));
            layout.verify_program(&program, &plan).unwrap();
            assert!(public::emit_llvm(&plan, &layout).is_err() && public::emit_llvm_with_events(&plan, &layout).is_err());
            let selected = matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8));
            for events in [false, true] {
                let module = emit_llvm_planar_table_completion(&program, events).unwrap();
                assert!(module.contains("\ndefine i32 @aud_process_channels("));
                assert!(!module.contains("\ndefine i32 @aud_process("));
                assert_eq!(module.contains("\ndefine i32 @aud_process_channels_events("), events);
                assert_eq!(module.contains("\ndefine i32 @aud_query_events("), events);
                assert!(module.contains("\ndefine i32 @aud_completion_read_v1("));
                assert!(module.contains("@aud_table_0 = internal constant [4 x i32] [i32 -2147483648, i32 1056964608, i32 -1098907648, i32 1061158912], section \".rdata$MQ0000\", align 4"));
                assert!(module.contains("@aud_table_1 = internal constant [3 x i32] [i32 -2147483648, i32 1048576000, i32 -1090519040], section \".rdata$MQ0001\", align 4"));
                assert!(module.contains("@llvm.used = appending global [2 x ptr] [ptr @aud_table_0, ptr @aud_table_1]"));
                assert!(module.contains("getelementptr [4 x i32], ptr @aud_table_0"));
                assert!(module.contains("getelementptr [3 x i32], ptr @aud_table_1"));
                assert!(module.find("store volatile i32 %completion_flags").unwrap() < module.find("%commit_dst0 =").unwrap());
                writeln!(coverage, "{inputs}\t{outputs}\t{}\t{}\t{}", u8::from(events), layout.fingerprint, sha256(module.as_bytes())).unwrap();
                if selected {
                    let mode = if events { "events" } else { "ordinary" };
                    fs::write(out.join(format!("{inputs}x{outputs}-tables-{mode}.ll")), module).unwrap();
                }
            }
            if (inputs, outputs) == (3, 2) {
                let changed = musicalqlang::compile(&text.replace("0.25, -0.5]", "0.25, -0.375]"), None).unwrap();
                let (_, other) = Layout::for_planar_table_completion(&changed).unwrap();
                assert_eq!(layout.fingerprint, other.fingerprint);
                assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
                fs::write(out.join("sidechain-table.aud"), &text).unwrap();
                fs::write(out.join("sidechain-table.descriptor"), module::descriptor(&plan).unwrap()).unwrap();
            }
        }
    }
    let old_ring = musicalqlang::compile(include_str!("sidechain-ring.aud"), None).unwrap();
    let old_table = musicalqlang::compile(include_str!("lerp_cycle.aud"), None).unwrap();
    for (events, ring, table) in [
        (false, "7d586b506c414d468532cff10343c3396adf74d45c1d85b6cd72c55c6b1115d6", "bc90b13a999531b540b579328a5cb6ac2b58d47a38dbede7051ced6bbadd6ac3"),
        (true, "885cd3cc6c417df0a6b926e9412d3dc21008227212147a19b87686532e1ac6f9", "807fdb095084975eea090d2a8ff8a3db51e9a7b177660e2d0b3e9e67c9b1be4f"),
    ] {
        assert_eq!(sha256(emit_llvm_planar_completion(&old_ring, events).unwrap().as_bytes()), ring);
        assert_eq!(sha256(emit_llvm_completion_legacy_table_effect(&old_table, events).unwrap().as_bytes()), table);
    }
    fs::write(out.join("coverage.tsv"), coverage).unwrap();
}
