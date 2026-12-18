use musicalqcompiler::{emit_native_completion_legacy, emit_native_completion_legacy_events,
    plan::Plan, public::Layout, LANGUAGE_REVISION};
use std::{fs, io::Write, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C144/F03-latched_01.aud");

#[test]
fn construct_standalone_f03_ordinary() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let program = musicalqlang::compile(SOURCE, Some("Latched")).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (52, 24, Some(36)));

    let ordinary = emit_native_completion_legacy(&program).unwrap();
    let events = emit_native_completion_legacy_events(&program).unwrap();
    let mut names = ordinary.functions.iter().map(|function| function.name).collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(names, ["aud_completion_info_v1", "aud_completion_read_v1", "aud_prepare",
        "aud_process", "aud_query", "aud_release", "aud_reset", "aud_set_param"]);
    for function in &ordinary.functions {
        let peer = events.functions.iter().find(|peer| peer.name == function.name).unwrap();
        assert_eq!((function.prolog_bytes, function.stack_bytes), (peer.prolog_bytes, peer.stack_bytes));
        assert_eq!(ordinary.bytes[function.start as usize..function.end as usize],
            events.bytes[peer.start as usize..peer.end as usize], "{}", function.name);
    }

    let Some(out) = std::env::var_os("MUSICALQ_C309_OUT").map(PathBuf::from) else { return; };
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    let functions = ordinary.functions.iter().map(|item| format!("{} {} {} {} {} {:?}\n", item.name,
        item.start, item.end, item.prolog_bytes, item.stack_bytes, item.epilog_start)).collect::<String>();
    for (name, bytes) in [("f03.aud", SOURCE.as_bytes()), ("f03-native-ordinary.obj", ordinary.object.as_slice()),
        ("f03-native-ordinary.bin", ordinary.bytes.as_slice()), ("f03-native-ordinary.s", ordinary.assembly.as_bytes()),
        ("f03-native-ordinary.functions.txt", functions.as_bytes()), ("f03-native-events.obj", events.object.as_slice())] {
        assert!(bytes.len() <= 65536);
        let path = out.join(name);
        let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
        file.write_all(bytes).unwrap();
        file.sync_all().unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
