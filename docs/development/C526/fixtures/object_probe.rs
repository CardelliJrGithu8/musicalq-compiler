use musicalqcompiler::native_public::PublicEncoding;
use std::{fs, path::Path};

fn save(output: &Path, name: &str, encoded: PublicEncoding) {
    fs::write(output.join(format!("{name}.obj")), encoded.object).unwrap();
    fs::write(output.join(format!("{name}.bin")), encoded.bytes).unwrap();
    fs::write(output.join(format!("{name}.s")), encoded.assembly).unwrap();
}

fn main() {
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let arguments: Vec<_> = std::env::args_os().collect();
    assert_eq!(arguments.len(), 2);
    let output = Path::new(&arguments[1]);
    let generator = musicalqlang::compile(include_str!("incoming.aud"), None).unwrap();
    save(output, "generator-ordinary", musicalqcompiler::emit_native_completion_legacy(&generator).unwrap());
    save(output, "generator-events", musicalqcompiler::emit_native_completion_legacy_events(&generator).unwrap());
    #[cfg(effect_candidate)]
    {
        use musicalqcompiler::{emit_native_completion_legacy_effect, public::{EVENT_EXPORTS, EXPORTS}};
        let effect = musicalqlang::compile(include_str!("mono_effect.aud"), None).unwrap();
        for events in [false, true] {
            let name = if events { "effect-events" } else { "effect-ordinary" };
            let encoded = emit_native_completion_legacy_effect(&effect, events).unwrap();
            let repeat = emit_native_completion_legacy_effect(&effect, events).unwrap();
            assert_eq!(encoded.object, repeat.object, "{name}");
            assert_eq!(encoded.bytes, repeat.bytes, "{name}");
            assert_eq!(encoded.assembly, repeat.assembly, "{name}");
            let mut names = (if events { EVENT_EXPORTS.as_slice() } else { EXPORTS.as_slice() }).to_vec();
            names.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
            assert_eq!(encoded.functions.iter().map(|f| f.name).collect::<Vec<_>>(), names);
            assert!(encoded.stack_bytes < 4096);
            assert!(emit_native_completion_legacy_effect(&generator, events).err().unwrap().contains("mono input"));
            let mut table = effect.clone();
            table.tables.push(musicalqlang::ir::TableResource { id: 0, name: "unused".into(), elements: vec![0] });
            assert!(emit_native_completion_legacy_effect(&table, events).err().unwrap().contains("table-free"));
            let mut no_report = effect.clone();
            no_report.completion = None;
            assert!(emit_native_completion_legacy_effect(&no_report, events).err().unwrap().contains("completion declaration"));
            save(output, name, encoded);
        }
        assert!(musicalqcompiler::emit_native_completion_legacy(&effect).err().unwrap().contains("input-free"));
        assert!(musicalqcompiler::emit_native_completion_legacy_events(&effect).err().unwrap().contains("input-free"));
    }
}
