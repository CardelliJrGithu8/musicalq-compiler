//! Cold, warm and rejection checks for the real compiler cache entry points.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::cache::parse_fields;
use musicalqlang::table_resource::sha256;
use std::{collections::BTreeMap, env, fs, path::{Path, PathBuf}, process::Command};

const SOURCE: &str = include_str!("../docs/development/C209/public_tables.aud");
const ARTIFACTS: [&str; 6] = [
    "public-native.obj", "public-native.dll", "public-native.map",
    "public-native.descriptor.bin", "public-native.plan", "public-native.metadata.json",
];

fn invoke(root: &Path, label: &str, source: &Path, cached: bool, events: bool) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
    command.arg("build").arg(source).args(["--abi", "public", "--backend", "native", "--public-native-tables", "on",
        "--public-events", if events { "on" } else { "off" }, "--out"]).arg(root.join(label));
    if cached { command.arg("--cache").arg(root.join("cache")); }
    let result = command.output().unwrap();
    fs::write(root.join(format!("{label}.stdout")), &result.stdout).unwrap();
    fs::write(root.join(format!("{label}.stderr")), &result.stderr).unwrap();
    assert!(result.status.success(), "{label}: {}", String::from_utf8_lossy(&result.stderr));
    String::from_utf8(result.stdout).unwrap()
}

fn entry(summary: &str) -> PathBuf {
    let receipt = summary.lines().find(|line| line.starts_with("cache: ")).unwrap();
    PathBuf::from(receipt.split_once("; entry ").unwrap().1.split(';').next().unwrap())
}

fn want_equal(root: &Path, reference: &str, actual: &str) {
    for name in ARTIFACTS {
        let left = fs::read(root.join(reference).join(name)).unwrap();
        let right = fs::read(root.join(actual).join(name)).unwrap();
        assert!(left == right, "{actual}/{name} differs from the direct build");
    }
}

fn put_payload(entry: &Path, name: &str, bytes: &[u8]) {
    let relative = format!("files/{name}");
    fs::write(entry.join(&relative), bytes).unwrap();
    let manifest = entry.join("digests.txt");
    let lines = fs::read_to_string(&manifest).unwrap();
    let old = lines.lines().find(|line| line.ends_with(&format!("  {relative}"))).unwrap();
    let new = format!("{}  {relative}", sha256(bytes));
    fs::write(manifest, lines.replacen(old, &new, 1)).unwrap();
}

fn set_metadata_digest(entry: &Path, field: &str, old: &[u8], new: &[u8]) {
    let name = "public-native.metadata.json";
    let metadata = fs::read_to_string(entry.join("files").join(name)).unwrap();
    let prior = format!("\"{field}\":\"{}\"", sha256(old));
    assert!(metadata.contains(&prior));
    let updated = metadata.replacen(&prior, &format!("\"{field}\":\"{}\"", sha256(new)), 1);
    put_payload(entry, name, updated.as_bytes());
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn pe_text(image: &[u8]) -> usize {
    let pe = u32_at(image, 0x3c) as usize;
    u32_at(image, pe + 24 + 240 + 20) as usize
}

#[test]
fn cli_caches_both_public_native_table_abis_and_recovers_refused_entries() {
    let root = env::var_os("C219_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-public-table-cache-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let original = root.join("original.aud");
    let modified = root.join("modified.aud");
    fs::write(&original, SOURCE).unwrap();
    let changed = SOURCE.replacen("0.25", "0.75", 1);
    assert_ne!(changed, SOURCE);
    fs::write(&modified, changed).unwrap();

    let mut entries = Vec::new();
    for (case, source, events) in [("ordinary", &original, false), ("event", &original, true), ("resource", &modified, true)] {
        let direct = format!("{case}-direct");
        let cold = format!("{case}-cold");
        let warm = format!("{case}-warm");
        invoke(&root, &direct, source, false, events);
        let first = invoke(&root, &cold, source, true, events);
        assert!(first.contains("cache: miss (no entry); stored "), "{first}");
        let slot = entry(&first);
        assert!(slot.starts_with(fs::canonicalize(root.join("cache")).unwrap()));
        assert!(slot.join("files/public-native.map").is_file());
        let second = invoke(&root, &warm, source, true, events);
        assert!(second.contains("cache: hit;"), "{second}");
        assert_eq!(entry(&second), slot);
        want_equal(&root, &direct, &cold);
        want_equal(&root, &direct, &warm);
        entries.push(slot);
    }
    assert!(entries.iter().enumerate().all(|(i, path)| !entries[..i].contains(path)));
    let keys: Vec<BTreeMap<String, String>> = entries.iter().map(|entry| {
        parse_fields(&fs::read_to_string(entry.join("key.json")).unwrap()).unwrap().into_iter().collect()
    }).collect();
    assert!(keys.iter().all(|key| key["factory"] == "native-tables" && key["backend"] == "native"));
    assert_ne!(keys[0]["abi"], keys[1]["abi"]);
    assert_eq!(keys[1]["abi"], keys[2]["abi"]);
    assert_eq!(keys[1]["layout"], keys[2]["layout"]);
    assert_ne!(keys[1]["descriptor"], keys[2]["descriptor"]);
    assert_eq!(sha256(&fs::read(root.join("ordinary-warm/public-native.dll")).unwrap()),
        "b4d15cab30e07e92eb49271f6665279fddcb70af93f1cc5a2f06add89d980afe");
    assert_eq!(sha256(&fs::read(root.join("event-warm/public-native.dll")).unwrap()),
        "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25");

    let slot = &entries[1];
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = musicalqcompiler::public::lower(&program).unwrap();
    let layout = musicalqcompiler::public::Layout::new(&program, &plan).unwrap();
    let object = fs::read(slot.join("files/public-native.obj")).unwrap();
    let image = fs::read(slot.join("files/public-native.dll")).unwrap();
    let map = fs::read_to_string(slot.join("files/public-native.map")).unwrap();
    let facts = musicalqcompiler::table_audit::audit_public_event_linked(&plan, &layout, &object, &image, &map).unwrap();
    let repair = |label: &str, field: &str, changed: &[u8], rejection: &str| {
        let text = invoke(&root, label, &original, true, true);
        assert!(text.contains(rejection) && text.contains("refused entry moved to "), "{text}");
        let quarantined = PathBuf::from(text.split_once("refused entry moved to ").unwrap().1.split(';').next().unwrap());
        assert_eq!(fs::read(quarantined.join("files").join(field)).unwrap(), changed);
        want_equal(&root, "event-direct", label);
        let hit_label = format!("{label}-warm");
        assert!(invoke(&root, &hit_label, &original, true, true).contains("cache: hit;"));
        want_equal(&root, "event-direct", &hit_label);
    };

    let mut redirected = image.clone();
    let event_site = facts.sites.iter().find(|site| site.entry == "aud_process_events").unwrap();
    let position = pe_text(&image) + (event_site.field_rva - facts.text_rva) as usize;
    let displacement = u32_at(&redirected, position).wrapping_add(4);
    redirected[position..position + 4].copy_from_slice(&displacement.to_le_bytes());
    put_payload(slot, "public-native.dll", &redirected);
    set_metadata_digest(slot, "table_image_sha256", &image, &redirected);
    repair("repaired-address", "public-native.dll", &redirected, "linked REL32 target/resource ID mismatch");

    let foreign = map.replace("public-native.obj", "foreign.obj");
    put_payload(slot, "public-native.map", foreign.as_bytes());
    repair("repaired-map", "public-native.map", foreign.as_bytes(), "map exact object/symbol anchor");

    // Change the declared latency in both object and image. The address audit
    // still joins their instructions, so the canonical emitter must refuse it.
    let text = facts.object.text_file_offset as usize;
    let pattern = [0xc7, 0x81, 32, 0, 0, 0, 0, 0, 0, 0];
    let offset = object[text..text + facts.object.process_offset as usize].windows(pattern.len())
        .position(|window| window == pattern).unwrap() + 6;
    let mut altered_object = object.clone();
    let mut altered_image = image.clone();
    altered_object[text + offset] = 1;
    altered_image[pe_text(&image) + offset] = 1;
    musicalqcompiler::table_audit::audit_public_event_linked(&plan, &layout, &altered_object, &altered_image, &map).unwrap();
    put_payload(slot, "public-native.obj", &altered_object);
    put_payload(slot, "public-native.dll", &altered_image);
    set_metadata_digest(slot, "table_object_sha256", &object, &altered_object);
    set_metadata_digest(slot, "table_image_sha256", &image, &altered_image);
    repair("repaired-query", "public-native.obj", &altered_object, "differs from the requested Program's exact encoding");
}
