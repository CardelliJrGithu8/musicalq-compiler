//! The normal compiler entry points reproduce the admitted C210 image offline.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{artifact::Backend, public, table_audit};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf, process::Command};

const SOURCE: &str = include_str!("../docs/development/C209/public_tables.aud");
const OBJECT: &str = "f5a82d503112a4e71e8e9f4ef701f76340fad84fce42b5f68bae7d624bc83c00";
const IMAGE: &str = "b4d15cab30e07e92eb49271f6665279fddcb70af93f1cc5a2f06add89d980afe";

#[test]
fn public_native_table_factory_and_cli_reproduce_the_admitted_image() {
    let root = env::var_os("C212_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-public-tables-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let source = root.join("public_tables.aud");
    fs::write(&source, SOURCE).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let library = root.join("library");
    let built = public::build_native_tables(&program, &library, 3).unwrap();
    let object = fs::read(&built.object).unwrap();
    let image = fs::read(&built.dll).unwrap();
    assert_eq!(sha256(&object), OBJECT);
    assert_eq!(sha256(&image), IMAGE);
    let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
    let facts = table_audit::audit_public_linked(&built.plan, &built.layout, &object, &image, &map).unwrap();
    assert_eq!((facts.exports.len(), facts.resources.len(), facts.sites.len()), (6, 2, 4));

    let cli = root.join("cli");
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(["build"]).arg(&source)
        .args(["--abi", "public", "--backend", "native", "--public-native-tables", "on", "--llvm-opt", "0", "--out"])
        .arg(&cli).output().unwrap();
    fs::write(root.join("cli.stdout"), &output.stdout).unwrap();
    fs::write(root.join("cli.stderr"), &output.stderr).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read(cli.join("public-native.obj")).unwrap(), object);
    assert_eq!(fs::read(cli.join("public-native.dll")).unwrap(), image);
    assert_eq!(fs::read_to_string(cli.join("public-native.map")).unwrap(), map);
    let meta = fs::read_to_string(cli.join("public-native.metadata.json")).unwrap();
    assert!(meta.contains(&format!("\"table_image_sha256\":\"{IMAGE}\""))
        && meta.contains("\"table_bytes\":20") && meta.contains("\"table_read_sites\":4"));

    let refused = root.join("refused");
    let old = public::build(&program, Backend::Native, &refused, 3);
    assert!(old.err().unwrap().contains("unsupported in C028") && !refused.exists());
    for (index, extra) in [vec![],
        vec!["--public-native-tables", "on", "--public-storage", "compact"]].into_iter().enumerate()
    {
        let attempt = Command::new(env!("CARGO_BIN_EXE_audioc")).args(["build"]).arg(&source)
            .args(["--abi", "public", "--backend", "native", "--out"]).arg(&refused)
            .args(extra).output().unwrap();
        fs::write(root.join(format!("guard-{index}.stderr")), &attempt.stderr).unwrap();
        assert!(!attempt.status.success() && !refused.exists());
        let stderr = String::from_utf8_lossy(&attempt.stderr);
        assert!(stderr.contains(if index == 0 { "a public module with tables" } else { "--public-native-tables on" }));
    }

    let unused = musicalqlang::compile(
        "table retained: f32[1] = [-0.0]; processor Unused { output y: sample; process { y = 0.25; } }", None
    ).unwrap();
    let unused = public::build_native_tables(&unused, &root.join("unused"), 3).unwrap();
    let word = fs::read(&unused.object).unwrap();
    let facts = table_audit::audit_public_object(&unused.plan, &unused.layout, &word).unwrap();
    assert!(facts.sites.is_empty() && facts.resources.len() == 1);
    assert_eq!(&word[facts.rdata_file_offset as usize..][..4], &0x8000_0000u32.to_le_bytes());

    let ordinary = musicalqlang::compile("processor Plain { output y: sample; process { y = 0.25; } }", None).unwrap();
    let absent = public::build_native_tables(&ordinary, &refused, 3);
    assert!(absent.err().unwrap().contains("require declared resources") && !refused.exists());
    public::build(&ordinary, Backend::Native, &library, 3).unwrap();
    assert!(!library.join("public-native.map").exists());
    let archived = library.join(".musicalq-history/public-native/attempt-000002/previous/public-native.map");
    assert_eq!(fs::read_to_string(archived).unwrap(), map);
}
