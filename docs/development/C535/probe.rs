use std::{fs, path::Path};

use musicalqcompiler::{emit_llvm_completion_legacy_table_effect, public::{EVENT_EXPORTS, EXPORTS}};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let out = Path::new(&args[1]);
    for (source, label) in [(include_str!("lerp_cycle.aud"), "extended"), (include_str!("table_effect.aud"), "baseline")] {
        let program = musicalqlang::compile(source, None).unwrap();
        for (events, mode) in [(false, "ordinary"), (true, "events")] {
            let ir = emit_llvm_completion_legacy_table_effect(&program, events).unwrap();
            let mut expected = if events { EVENT_EXPORTS.as_slice() } else { EXPORTS.as_slice() }.to_vec();
            expected.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
            expected.sort_unstable();
            let mut exports: Vec<_> = ir.lines().filter_map(|line| {
                line.strip_prefix("define i32 @").map(|function| function.split_once('(').unwrap().0)
            }).collect();
            exports.sort_unstable();
            assert_eq!(exports, expected);
            fs::write(out.join(format!("{label}-{mode}.ll")), ir).unwrap();
        }
    }
}
