use musicalqcompiler::{
    emit_llvm_completion_legacy, emit_llvm_completion_legacy_events,
    public::{self, Layout, Storage},
    LANGUAGE_REVISION,
};
use std::{env, fs::OpenOptions, io::Write, path::Path};

const SOURCE: &str = include_str!("../docs/development/C144/F03-latched_01.aud");
const ORDINARY_EXPORTS: [&str; 8] = [
    "aud_query",
    "aud_prepare",
    "aud_reset",
    "aud_release",
    "aud_set_param",
    "aud_process",
    "aud_completion_info_v1",
    "aud_completion_read_v1",
];
const EVENT_EXPORTS: [&str; 2] = ["aud_query_events", "aud_process_events"];

fn write_new(path: &Path, bytes: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .unwrap();
    file.write_all(bytes.as_ref()).unwrap();
    file.sync_all().unwrap();
}

#[test]
fn f03_emits_exact_ordinary_and_event_entry_families() {
    assert_eq!(
        LANGUAGE_REVISION,
        "92a9a07c04f36af034839e90415157a72ad70714"
    );
    let program = musicalqlang::compile(SOURCE, Some("Latched")).unwrap();
    let plan = public::lower_with_storage(&program, Storage::Legacy).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!(
        (
            layout.state_bytes,
            layout.parameter_offset,
            layout.completion_offset(&plan)
        ),
        (52, 24, Some(36))
    );
    assert_eq!(
        (
            plan.values.len(),
            &plan.state_initial[..],
            &plan.parameter_initial[..]
        ),
        (18, &[0; 2][..], &[0; 3][..])
    );
    assert_eq!(plan.writes, [(0, 7), (1, 12)]);
    assert_eq!(plan.completion.unwrap().roots(), [16, 7, 12]);
    assert_eq!(plan.output, 17);
    let ordinary = emit_llvm_completion_legacy(&program).unwrap();
    let events = emit_llvm_completion_legacy_events(&program).unwrap();
    for (ir, has_events) in [(&ordinary, false), (&events, true)] {
        for name in ORDINARY_EXPORTS {
            assert_eq!(
                ir.matches(&format!("define i32 @{name}(")).count(),
                1,
                "{name}"
            );
        }
        for name in EVENT_EXPORTS {
            assert_eq!(
                ir.matches(&format!("define i32 @{name}(")).count(),
                usize::from(has_events),
                "{name}"
            );
        }
    }
    if let Some(root) = env::var_os("C181_EMISSION_OUT") {
        let root = Path::new(&root);
        assert!(root.is_absolute());
        std::fs::create_dir(root).unwrap();
        write_new(&root.join("f03.aud"), SOURCE);
        write_new(&root.join("f03.program.txt"), program.dump());
        write_new(&root.join("f03.plan"), plan.dump());
        write_new(&root.join("f03.ordinary.ll"), ordinary);
        write_new(&root.join("f03.events.ll"), events);
    }
}
