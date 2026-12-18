//! Build through the normal public entry points and verify the qualified image by digest.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{public, table_audit};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf, process::Command};

const SOURCE: &str = include_str!("../docs/development/C209/public_tables.aud");
const OBJECT: &str = "f07bd27857e1577315f4eca99dfe8fe09fe5da0310681146f379dd7cc007aab9";
const IMAGE: &str = "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25";

#[test]
fn event_factory_and_cli_reproduce_the_native_qualified_image() {
    let root = env::var_os("C216_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-public-table-event-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let source = root.join("tables.aud");
    fs::write(&source, SOURCE).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let built = public::build_native_tables_with_events(&program, &root.join("library"), 3).unwrap();
    let object = fs::read(&built.object).unwrap();
    let image = fs::read(&built.dll).unwrap();
    let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
    assert_eq!(sha256(&object), OBJECT);
    assert_eq!(sha256(&image), IMAGE);
    let facts = table_audit::audit_public_event_linked(&built.plan, &built.layout, &object, &image, &map).unwrap();
    assert_eq!((facts.exports.len(), facts.resources.len(), facts.sites.len()), (8, 2, 8));
    assert!(facts.event_unwind.is_some());

    let cli = root.join("cli");
    let process = Command::new(env!("CARGO_BIN_EXE_audioc"))
        .args(["build"]).arg(&source)
        .args(["--abi", "public", "--backend", "native", "--public-native-tables", "on",
            "--public-events", "on", "--llvm-opt", "0", "--out"]).arg(&cli).output().unwrap();
    fs::write(root.join("cli.stdout"), &process.stdout).unwrap();
    fs::write(root.join("cli.stderr"), &process.stderr).unwrap();
    assert!(process.status.success(), "{}", String::from_utf8_lossy(&process.stderr));
    assert_eq!(fs::read(cli.join("public-native.obj")).unwrap(), object);
    assert_eq!(fs::read(cli.join("public-native.dll")).unwrap(), image);
    assert_eq!(fs::read_to_string(cli.join("public-native.map")).unwrap(), map);
    let meta = fs::read_to_string(cli.join("public-native.metadata.json")).unwrap();
    for expected in ["\"abi\":\"aud-v1-eight-exports\"", "\"event_extension\":true",
        "\"table_read_sites\":8", "\"event_table_read_sites\":4",
        &format!("\"table_object_sha256\":\"{OBJECT}\""),
        &format!("\"table_image_sha256\":\"{IMAGE}\"")] {
        assert!(meta.contains(expected), "{expected}");
    }

    let no_tables = musicalqlang::compile("processor Plain { output y: sample; process { y = 0.25; } }", None).unwrap();
    let refused = root.join("no-tables");
    assert!(public::build_native_tables_with_events(&no_tables, &refused, 3).err().unwrap().contains("require declared resources"));
    assert!(!refused.exists());
}
