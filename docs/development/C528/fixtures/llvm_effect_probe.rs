use std::{fs, path::Path};

fn main() {
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let output = Path::new(&args[1]);
    let generator = musicalqlang::compile(include_str!("incoming.aud"), None).unwrap();
    let ordinary = musicalqcompiler::emit_llvm_completion_legacy(&generator).unwrap();
    let events = musicalqcompiler::emit_llvm_completion_legacy_events(&generator).unwrap();
    fs::write(output.join("generator-ordinary.ll"), ordinary).unwrap();
    fs::write(output.join("generator-events.ll"), events).unwrap();

    #[cfg(effect_candidate)]
    {
        use musicalqcompiler::{emit_llvm_completion_legacy_effect, emit_native_completion_legacy_effect,
            public::{EXPORTS, EVENT_EXPORTS}};
        let effect = musicalqlang::compile(include_str!("mono_effect.aud"), None).unwrap();
        for events in [false, true] {
            let label = if events { "effect-events" } else { "effect-ordinary" };
            let ir = emit_llvm_completion_legacy_effect(&effect, events).unwrap();
            let companion = emit_native_completion_legacy_effect(&effect, events).unwrap();
            assert_eq!(ir, emit_llvm_completion_legacy_effect(&effect, events).unwrap());
            for fact in ["%sample = load volatile float, ptr %sample_ptr",
                          "@llvm.experimental.constrained.fadd.f32(", "%exactalias = icmp eq i64",
                          "%completion_word3 = load i32, ptr %completion_src3"] {
                assert!(ir.contains(fact), "{label}: {fact}");
            }
            let mut expected = (if events { EVENT_EXPORTS.as_slice() } else { EXPORTS.as_slice() }).to_vec();
            expected.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
            expected.sort_unstable();
            let mut exports: Vec<_> = ir.lines().filter_map(|line| line.strip_prefix("define i32 @"))
                .map(|line| line.split_once('(').unwrap().0).collect();
            exports.sort_unstable();
            assert_eq!(exports, expected);
            assert!(emit_llvm_completion_legacy_effect(&generator, events).err().unwrap().contains("mono input"));
            let mut table = effect.clone();
            table.tables.push(musicalqlang::ir::TableResource { id: 0, name: "unused".into(), elements: vec![0] });
            assert!(emit_llvm_completion_legacy_effect(&table, events).err().unwrap().contains("table-free"));
            let mut no_report = effect.clone();
            no_report.completion = None;
            assert!(emit_llvm_completion_legacy_effect(&no_report, events).err().unwrap().contains("completion declaration"));
            fs::write(output.join(format!("{label}.ll")), ir).unwrap();
            fs::write(output.join(format!("{label}.obj")), companion.object).unwrap();
        }
        assert!(musicalqcompiler::emit_llvm_completion_legacy(&effect).err().unwrap().contains("input-free"));
        assert!(musicalqcompiler::emit_llvm_completion_legacy_events(&effect).err().unwrap().contains("input-free"));
    }
}
