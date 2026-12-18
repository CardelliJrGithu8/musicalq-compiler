//! Exercise the maximum resource and require coherent metadata on every hit.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{artifact::Backend, cache::{Cache, Factory, Identity, Outcome, Request, Status}, public};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::{Path, PathBuf}};

const SOURCE: &str = include_str!("../docs/development/C217/boundary.aud");
const ARTIFACTS: [&str; 6] = ["public-native.obj", "public-native.dll", "public-native.map",
    "public-native.descriptor.bin", "public-native.plan", "public-native.metadata.json"];

fn snapshot(dir: &Path) -> Vec<Vec<u8>> {
    ARTIFACTS.into_iter().map(|name| fs::read(dir.join(name)).unwrap()).collect()
}

fn update_entry(entry: &Path, files: &[(&str, &[u8])]) {
    let manifest = entry.join("digests.txt");
    let mut text = fs::read_to_string(&manifest).unwrap();
    for (name, bytes) in files {
        let relative = format!("files/{name}");
        fs::write(entry.join(&relative), bytes).unwrap();
        let prior = text.lines().find(|line| line.ends_with(&format!("  {relative}"))).unwrap();
        text = text.replacen(prior, &format!("{}  {relative}", sha256(bytes)), 1);
    }
    fs::write(manifest, text).unwrap();
}

fn update_key(entry: &Path, bytes: &[u8]) {
    fs::write(entry.join("key.json"), bytes).unwrap();
    let manifest = entry.join("digests.txt");
    let text = fs::read_to_string(&manifest).unwrap();
    let prior = text.lines().find(|line| line.ends_with("  key.json")).unwrap();
    fs::write(manifest, text.replacen(prior, &format!("{}  key.json", sha256(bytes)), 1)).unwrap();
}

fn check_outcome(root: &Path, label: &str, outcome: Outcome, status: Status, expected: &[Vec<u8>]) -> Outcome {
    fs::write(root.join(format!("{label}.txt")), format!("{}\n", outcome.summary())).unwrap();
    assert_eq!(outcome.status, status, "{}", outcome.summary());
    assert!(snapshot(&outcome.directory) == expected, "{label}: output differs from direct build");
    outcome
}

#[test]
fn maximum_event_table_cache_binds_final_word_and_all_metadata() {
    let root = env::var_os("C220_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-table-cache-boundary-{}", std::process::id())));
    fs::create_dir(&root).unwrap();
    assert!(root.is_absolute());
    let mut original = musicalqlang::compile(SOURCE, Some("NativeEventBoundary")).unwrap();
    original.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    let mut modified = original.clone();
    *modified.tables[1].elements.last_mut().unwrap() = 32766.5f32.to_bits();
    let request = |program| Request::Public { program, backend: Backend::Native, opt: 3, events: true,
        storage: public::Storage::Legacy, options: public::LlvmOptions::default(), factory: Factory::NativeTables };
    let cache = Cache::open(&root.join("cache"), Identity::current().unwrap()).unwrap();
    let initial = request(&original);
    let alternate = request(&modified);
    let key = cache.key(&initial).unwrap();
    let other_key = cache.key(&alternate).unwrap();
    assert_eq!(key.abi, other_key.abi);
    assert_eq!(key.layout, other_key.layout);
    assert_ne!(key.descriptor, other_key.descriptor);
    assert_ne!(key.hash(), other_key.hash());

    let mut references = Vec::new();
    for (label, program, build) in [("original", &original, &initial), ("modified", &modified, &alternate)] {
        let direct = root.join(format!("{label}-direct"));
        public::build_native_tables_with_events(program, &direct, 3).unwrap();
        let contents = snapshot(&direct);
        for (scenario, status) in [("cold", Status::Miss("no entry".into())), ("warm", Status::Hit)] {
            let name = format!("{label}-{scenario}");
            let out = cache.build(build, &root.join(&name)).unwrap();
            if scenario == "cold" { assert!(out.stored.starts_with("stored "), "{}", out.summary()); }
            check_outcome(&root, &name, out, status, &contents);
        }
        references.push(contents);
    }
    let [direct, foreign] = references.as_slice() else { unreachable!("both references built") };
    assert_eq!(sha256(&direct[0]), "f994cbc69958e676d9a1fd7ac1244734089db596e68b12abb2bbe94e26ab60cd");
    assert_eq!(sha256(&direct[1]), "ff440fd84695d1cbbd5ae9287d8780b299589ed0c6119105db22d73aec5c1c3d");
    assert!(direct[0] != foreign[0] && direct[1] != foreign[1] && direct[2] == foreign[2]);
    let metadata = std::str::from_utf8(&direct[5]).unwrap();
    for fragment in ["\"abi\":\"aud-v1-eight-exports\"", "\"table_bytes\":262148", "\"table_read_sites\":8",
        "\"event_table_read_sites\":4"] {
        assert!(metadata.contains(fragment), "{fragment}");
    }
    let slot = cache.entry(&key);
    let recover = |label: &str, reason: &str, rejected: &[(&str, &[u8])]| {
        update_entry(&slot, rejected);
        let rebuilt = cache.build(&initial, &root.join(label)).unwrap();
        let refused = check_outcome(&root, label, rebuilt, Status::Miss(reason.into()), direct).quarantined.unwrap();
        for (name, bytes) in rejected { assert_eq!(fs::read(refused.join("files").join(name)).unwrap(), *bytes); }
        let hit = format!("{label}-warm");
        check_outcome(&root, &hit, cache.build(&initial, &root.join(&hit)).unwrap(), Status::Hit, direct);
    };
    recover("recovered-word", "native table audit: public resource word mismatch", &[
        (ARTIFACTS[0], &foreign[0]), (ARTIFACTS[1], &foreign[1]), (ARTIFACTS[5], &foreign[5]),
    ]);
    let changed_metadata = metadata.replacen("\"table_bytes\":262148", "\"table_bytes\":262144", 1);
    assert_ne!(changed_metadata, metadata);
    recover("recovered-metadata", "the stored Native table metadata differs from the admitted payload", &[
        (ARTIFACTS[5], changed_metadata.as_bytes()),
    ]);

    let canonical = key.json();
    assert!(canonical.len() > 512 * 1024);
    let bad_abi = canonical.replacen("aud-v1-eight-exports", "aud-v1-six-exports", 1);
    assert_ne!(bad_abi, canonical);
    let variants = [
        ("key-whitespace", format!(" {canonical}").into_bytes(), "key.json is not in its canonical form"),
        ("key-abi", bad_abi.into_bytes(), "key field abi differs"),
        ("key-truncated", canonical.as_bytes()[..canonical.len() / 2].to_vec(), "key.json cannot be read"),
        ("key-encoding", vec![0xff], "key.json is not UTF-8"),
    ];
    for (label, bytes, message) in variants {
        update_key(&slot, &bytes);
        let rebuilt = cache.build(&initial, &root.join(label)).unwrap();
        let quarantine = check_outcome(&root, label, rebuilt, Status::Miss(message.into()), direct).quarantined.unwrap();
        assert_eq!(fs::read(quarantine.join("key.json")).unwrap(), bytes);
        let hit = format!("{label}-warm");
        check_outcome(&root, &hit, cache.build(&initial, &root.join(&hit)).unwrap(), Status::Hit, direct);
    }
}
