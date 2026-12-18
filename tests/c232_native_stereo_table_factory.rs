//! Verify direct builds, CLI cache hits and coherent resource quarantine.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{cache::parse_fields, public};
use musicalqlang::table_resource::sha256;
use std::{collections::BTreeMap, env, fs, path::{Path, PathBuf}, process::Command};

const ORIGINAL: &str = include_str!("../docs/development/C227/stereo_frame.aud");
const ALTERNATE: &str = include_str!("../docs/development/C231/alternate.aud");
const MIXED: &str = include_str!("../docs/development/C238/mixed.aud");
const FILES: [&str; 6] = ["obj", "dll", "map", "descriptor.bin", "plan", "metadata.json"];

fn path(dir: &Path, extension: &str) -> PathBuf { dir.join(format!("stereo-public.{extension}")) }

fn invoke(root: &Path, label: &str, source: &Path, opt_in: bool, events: bool, cached: bool, success: bool) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
    command.arg("build").arg(source).args(["--abi", "public", "--backend", "native", "--out"]).arg(root.join(label));
    if opt_in { command.args(["--public-native-tables", "on"]); }
    if events { command.args(["--public-events", "on"]); }
    if cached { command.arg("--cache").arg(root.join("cache")); }
    let output = command.output().unwrap();
    let report = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    fs::write(root.join(format!("{label}.txt")), &report).unwrap();
    assert_eq!(output.status.success(), success, "{report}");
    report
}

fn slot(report: &str) -> PathBuf {
    PathBuf::from(report.split_once("; entry ").unwrap().1.split(';').next().unwrap())
}

fn parity(root: &Path, reference: &str, candidate: &str) {
    for extension in FILES {
        assert!(fs::read(path(&root.join(reference), extension)).unwrap() == fs::read(path(&root.join(candidate), extension)).unwrap(),
            "{candidate}: {extension}");
    }
}

#[test]
fn stereo_cli_and_cache_reproduce_admitted_objects_and_quarantine_changed_resources() {
    let root = env::var_os("C232_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-stereo-table-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let mut entries = Vec::new();
    for (label, fixture, frame, bytes, hash) in [
        ("original", ORIGINAL, 200, 20, "4e19ff12f8c0c35f49a4456173ba844c5cb4e52e5052948fe72756706271bbcc"),
        ("alternate", ALTERNATE, 216, 36, "60738cfbcbfd83656311d75253d75c53e874d5b3f2643ff4d380acb34e5ba0b2"),
    ] {
        let source = root.join(format!("{label}.aud"));
        fs::write(&source, fixture).unwrap();
        let program = musicalqlang::compile(fixture, None).unwrap();
        let reference = format!("{label}-direct");
        let built = public::build_native_tables(&program, &root.join(&reference), 3).unwrap();
        assert_eq!(built.dll.file_name().unwrap(), "stereo-public.dll");
        assert_eq!(sha256(&fs::read(&built.dll).unwrap()), hash);
        let metadata = fs::read_to_string(built.dll.with_extension("metadata.json")).unwrap();
        for value in [format!("\"declared_native_frame\":{frame}"), format!("\"actual_maximum_stack_bytes\":{frame}"),
            format!("\"table_bytes\":{bytes}"), "\"abi\":\"aud-v1-six-exports-channels\"".into(),
            "\"input_channels\":2".into(), "\"output_channels\":2".into(), "\"table_read_sites\":2".into(),
            "\"process_export\":\"aud_process_channels\"".into(), "\"table_link_map\":\"stereo-public.map\"".into()] {
            assert!(metadata.contains(&value), "{value}");
        }
        let cold = format!("{label}-cold");
        let first = invoke(&root, &cold, &source, true, false, true, true);
        assert!(first.contains("cache: miss (no entry); stored "), "{first}");
        let entry = slot(&first);
        let warm = format!("{label}-warm");
        let second = invoke(&root, &warm, &source, true, false, true, true);
        assert!(second.contains("cache: hit;"), "{second}");
        assert_eq!(slot(&second), entry);
        let cli = format!("{label}-cli");
        invoke(&root, &cli, &source, true, false, false, true);
        for name in [cold, warm, cli] { parity(&root, &reference, &name); }
        let key: BTreeMap<String, String> = parse_fields(&fs::read_to_string(entry.join("key.json")).unwrap()).unwrap().into_iter().collect();
        assert_eq!(key["stem"], "stereo-public");
        assert_eq!(key["abi"], "public aud-v1-six-exports-channels");
        assert_eq!(key["factory"], "native-tables");
        entries.push(entry);
    }
    assert_ne!(entries[0], entries[1]);

    let mut foreign = musicalqlang::compile(ALTERNATE, None).unwrap();
    foreign.tables[0].elements[2] = 0.375f32.to_bits();
    let changed = root.join("changed-resource");
    public::build_native_tables(&foreign, &changed, 3).unwrap();
    let entry = &entries[1];
    let manifest = entry.join("digests.txt");
    let mut text = fs::read_to_string(&manifest).unwrap();
    for extension in ["obj", "dll", "map", "metadata.json"] {
        let relative = format!("files/stereo-public.{extension}");
        let new = fs::read(path(&changed, extension)).unwrap();
        let prior = text.lines().find(|line| line.ends_with(&format!("  {relative}"))).unwrap();
        text = text.replacen(prior, &format!("{}  {relative}", sha256(&new)), 1);
        fs::write(entry.join(&relative), new).unwrap();
    }
    fs::write(&manifest, text).unwrap();
    let alternate = root.join("alternate.aud");
    let repaired = invoke(&root, "repaired", &alternate, true, false, true, true);
    assert!(repaired.contains("public resource word mismatch"), "{repaired}");
    let quarantine = repaired.split_once("refused entry moved to ").unwrap().1.split(';').next().unwrap();
    assert_eq!(fs::read(Path::new(quarantine).join("files/stereo-public.dll")).unwrap(), fs::read(path(&changed, "dll")).unwrap());
    parity(&root, "alternate-direct", "repaired");
    let hit = invoke(&root, "repaired-warm", &alternate, true, false, true, true);
    assert!(hit.contains("cache: hit;"), "{hit}");
    parity(&root, "alternate-direct", "repaired-warm");

    let replaced = root.join("alternate-direct");
    let map = fs::read(path(&replaced, "map")).unwrap();
    public::build_native_tables(&foreign, &replaced, 3).unwrap();
    assert_eq!(fs::read(replaced.join(".musicalq-history/stereo-public/attempt-000002/previous/stereo-public.map")).unwrap(), map);
    let wrong_shape = root.join("wrong-shape.aud");
    let spare_outputs: String = (0..7).map(|n| format!(" output spare{n}: sample;")).collect();
    let spare_writes: String = (0..7).map(|n| format!("spare{n} = first; ")).collect();
    fs::write(&wrong_shape, ALTERNATE.replace("output edge: sample;", &format!("output edge: sample;{spare_outputs}"))
        .replace("index <- index - 2;", &format!("{spare_writes}index <- index - 2;"))).unwrap();
    for (label, source, opt_in, events, cached, reason) in [
        ("default-refusal", &alternate, false, false, false, "public module with tables"),
        ("shape-refusal", &wrong_shape, true, false, false, "a module has at most 8"),
        ("cached-event-shape-refusal", &wrong_shape, true, true, true, "a module has at most 8"),
    ] {
        let message = invoke(&root, label, source, opt_in, events, cached, false);
        assert!(message.contains(reason), "{message}");
        let directory = root.join(label);
        if cached && directory.is_dir() {
            // The cache opens its output directory before preparing the key.
            assert!(fs::read_dir(directory).unwrap().next().is_none(), "{label}");
        } else {
            assert!(!directory.exists(), "{label}");
        }
    }
}

fn text_offset(image: &[u8], text_rva: u32) -> usize {
    let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
    let pe = word(0x3c);
    let optional_size = u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let section = pe + 24 + optional_size;
    assert_eq!(&image[section..section + 8], b".text\0\0\0");
    assert_eq!(word(section + 12), text_rva as usize);
    word(section + 20)
}

fn replace_cached_image(entry: &Path, image: &[u8], metadata: &str) {
    let manifest = entry.join("digests.txt");
    let mut text = fs::read_to_string(&manifest).unwrap();
    for (extension, bytes) in [("dll", image), ("metadata.json", metadata.as_bytes())] {
        let relative = format!("files/stereo-public.{extension}");
        let prior = text.lines().find(|line| line.ends_with(&format!("  {relative}"))).unwrap();
        text = text.replacen(prior, &format!("{}  {relative}", sha256(bytes)), 1);
        fs::write(entry.join(relative), bytes).unwrap();
    }
    fs::write(&manifest, text).unwrap();
}

fn redirect_first_event_read(image: &mut [u8], facts: &musicalqcompiler::table_audit::PublicLinkedTableFacts) {
    let mut sites = facts.sites.iter().filter(|site| site.entry == "aud_process_channels_events");
    let left = sites.next().unwrap();
    let right = sites.next().unwrap();
    assert_ne!(left.target_rva, right.target_rva);
    let field = text_offset(image, facts.text_rva) + (left.field_rva - facts.text_rva) as usize;
    let displacement = |target| i32::try_from(i64::from(target) - i64::from(left.field_rva) - 4).unwrap().to_le_bytes();
    assert_eq!(image[field..field + 4], displacement(left.target_rva));
    image[field..field + 4].copy_from_slice(&displacement(right.target_rva));
}

#[test]
fn stereo_events_reproduce_admitted_images_and_quarantine_redirected_read() {
    let root = env::var_os("C237_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-stereo-table-events-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    for (label, fixture, frame, object_hash, image_hash) in [
        ("original", ORIGINAL, 232, "e555704362c8b8f3caa034aae190bcbb9cde9431e9c3953d6edcd4d3c82c0302",
            "4202584692f5814bddf94c024d728b64052e0a31210beece43bc258e792fca7a"),
        ("alternate", ALTERNATE, 248, "9e09f0815a11a4330749c79aac7abcc30a738b7ad12cb68ba2c45c2b68a9bfe3",
            "066eb470f2aaa33da4dfe27e970c0ddd8cdf8a8a47f8b586e0128d783ed2a39b"),
    ] {
        let source = root.join(format!("{label}.aud"));
        fs::write(&source, fixture).unwrap();
        let program = musicalqlang::compile(fixture, None).unwrap();
        let direct = format!("{label}-direct");
        let dir = root.join(&direct);
        let built = public::build_native_tables_with_events(&program, &dir, 3).unwrap();
        assert_eq!(built.dll, fs::canonicalize(&dir).unwrap().join("stereo-public.dll"));
        let object = fs::read(path(&dir, "obj")).unwrap();
        let mut image = fs::read(&built.dll).unwrap();
        assert_eq!(sha256(&object), object_hash);
        assert_eq!(sha256(&image), image_hash);
        let metadata = fs::read_to_string(path(&dir, "metadata.json")).unwrap();
        for field in [
            "\"abi\":\"aud-v1-eight-exports-channels\"".into(), "\"event_extension\":true".into(),
            "\"input_channels\":2".into(), "\"output_channels\":2".into(),
            format!("\"declared_native_frame\":{frame}"), format!("\"actual_maximum_stack_bytes\":{frame}"),
            "\"table_read_sites\":4".into(), "\"ordinary_table_read_sites\":2".into(), "\"event_table_read_sites\":2".into(),
            "\"process_export\":\"aud_process_channels\"".into(), "\"process_events_export\":\"aud_process_channels_events\"".into(),
            format!("\"table_object_sha256\":\"{object_hash}\""), format!("\"table_image_sha256\":\"{image_hash}\""),
            "\"table_link_map\":\"stereo-public.map\"".into(),
        ] {
            assert!(metadata.lines().any(|line| line.trim().trim_end_matches(',') == field), "{label}: {field}");
        }
        let cli = format!("{label}-cli");
        let cold = format!("{label}-cold");
        let warm = format!("{label}-warm");
        invoke(&root, &cli, &source, true, true, false, true);
        let first = invoke(&root, &cold, &source, true, true, true, true);
        let second = invoke(&root, &warm, &source, true, true, true, true);
        assert!(first.contains("cache: miss (no entry); stored "), "{first}");
        assert!(second.contains("cache: hit;"), "{second}");
        let entry = slot(&first);
        assert_eq!(slot(&second), entry);
        for name in [cli, cold, warm] { parity(&root, &direct, &name); }
        let key: BTreeMap<_, _> = parse_fields(&fs::read_to_string(entry.join("key.json")).unwrap()).unwrap().into_iter().collect();
        assert_eq!(key["abi"], "public aud-v1-eight-exports-channels");
        assert_eq!(key["factory"], "native-tables");
        assert_eq!(key["stem"], "stereo-public");
        if label != "alternate" { continue; }

        // Both profiles can occupy the same cache without substituting their
        // images even though they share the source, state layout and stem.
        let ordinary = invoke(&root, "ordinary-cold", &source, true, false, true, true);
        assert!(ordinary.contains("cache: miss (no entry); stored "), "{ordinary}");
        assert_ne!(slot(&ordinary), entry);
        assert_eq!(sha256(&fs::read(path(&root.join("ordinary-cold"), "dll")).unwrap()),
            "60738cfbcbfd83656311d75253d75c53e874d5b3f2643ff4d380acb34e5ba0b2");

        let plan = public::lower(&program).unwrap();
        let layout = public::Layout::new(&program, &plan).unwrap();
        let map = fs::read_to_string(path(&dir, "map")).unwrap();
        let admitted = musicalqcompiler::table_audit::audit_public_stereo_event_linked(&program, &plan, &layout, &object, &image, &map).unwrap();
        redirect_first_event_read(&mut image, &admitted);
        let changed_metadata = metadata.replace(image_hash, &sha256(&image));
        assert_ne!(changed_metadata, metadata);
        replace_cached_image(&entry, &image, &changed_metadata);
        let repaired = invoke(&root, "event-repaired", &source, true, true, true, true);
        assert!(repaired.contains("linked REL32 target/resource ID mismatch"), "{repaired}");
        let quarantine = repaired.split_once("refused entry moved to ").unwrap().1.split(';').next().unwrap();
        assert_eq!(fs::read(Path::new(quarantine).join("files/stereo-public.dll")).unwrap(), image);
        assert_eq!(fs::read(Path::new(quarantine).join("files/stereo-public.metadata.json")).unwrap(), changed_metadata.as_bytes());
        parity(&root, &direct, "event-repaired");
        let hit = invoke(&root, "event-repaired-warm", &source, true, true, true, true);
        assert!(hit.contains("cache: hit;"), "{hit}");
        parity(&root, &direct, "event-repaired-warm");
    }
}

#[test]
fn mixed_stereo_factory_and_cache_preserve_admitted_processes() {
    let root = env::var_os("C240_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-mixed-stereo-table-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let source = root.join("mixed.aud");
    fs::write(&source, MIXED).unwrap();
    let program = musicalqlang::compile(MIXED, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    let mut prior_slot = None;
    for (case, events, object_hash, image_hash) in [
        ("ordinary", false, "ab3af43828802af790edfad4e901783fbea6948655cb6d72f5b2b2628464fe47",
            "c23361a87c14ff240afd02379cff1bc3f91513ee7b4b280933b3e088b697a489"),
        ("events", true, "8649a7998a3c34887735c6ce30fe6f5bb7313e4ebf0e9eb5d72e7b6490dd4b59",
            "cafb142433a8a242ff42a0a1434aa6c097fdcee355201d6910c27912edefdf54"),
    ] {
        let direct = format!("{case}-direct");
        let dir = root.join(&direct);
        let built = if events { public::build_native_tables_with_events(&program, &dir, 3) }
            else { public::build_native_tables(&program, &dir, 3) }.unwrap();
        let object = fs::read(path(&dir, "obj")).unwrap();
        let mut image = fs::read(&built.dll).unwrap();
        assert_eq!(sha256(&object), object_hash);
        assert_eq!(sha256(&image), image_hash);
        let map = fs::read_to_string(path(&dir, "map")).unwrap();
        let admit = if events { musicalqcompiler::table_audit::audit_public_stereo_event_linked }
            else { musicalqcompiler::table_audit::audit_public_stereo_linked };
        let facts = admit(&program, &plan, &layout, &object, &image, &map).unwrap();
        assert_eq!(facts.sites.len(), if events { 8 } else { 4 });
        assert_eq!(facts.event_unwind.is_some(), events);
        let cli = format!("{case}-cli");
        let cold = format!("{case}-cold");
        let warm = format!("{case}-warm");
        invoke(&root, &cli, &source, true, events, false, true);
        let first = invoke(&root, &cold, &source, true, events, true, true);
        let hit = invoke(&root, &warm, &source, true, events, true, true);
        assert!(first.contains("cache: miss (no entry); stored "), "{first}");
        assert!(hit.contains("cache: hit;"), "{hit}");
        let entry = slot(&first);
        assert_eq!(slot(&hit), entry);
        for path in [cli, cold, warm] { parity(&root, &direct, &path); }
        if !events {
            prior_slot = Some(entry);
            continue;
        }
        assert_ne!(prior_slot.as_ref(), Some(&entry));

        let cycle = facts.object.sites.iter().find(|site| site.entry == "aud_process_channels_events"
            && matches!(plan.values[site.value].instruction, musicalqcompiler::plan::Instruction::TableCycle { .. })).unwrap();
        let code = text_offset(&image, facts.text_rva);
        let start = code + cycle.clamp_offset as usize;
        let end = code + cycle.relocation_offset as usize;
        let bound = [0x41, 0x81, 0xf8, 0, 0, 0x80, 0x4a];
        let offset = start + image[start..end].windows(bound.len()).position(|bytes| bytes == bound).unwrap();
        image[offset + 6] ^= 1;
        let metadata = fs::read_to_string(path(&dir, "metadata.json")).unwrap();
        let changed_metadata = metadata.replace(image_hash, &sha256(&image));
        assert_ne!(changed_metadata, metadata);
        replace_cached_image(&entry, &image, &changed_metadata);
        let repaired = invoke(&root, "event-repaired", &source, true, true, true, true);
        assert!(repaired.contains("linked instruction/descriptor changed outside REL32"), "{repaired}");
        let quarantine = repaired.split_once("refused entry moved to ").unwrap().1.split(';').next().unwrap();
        assert_eq!(fs::read(Path::new(quarantine).join("files/stereo-public.dll")).unwrap(), image);
        assert_eq!(fs::read(Path::new(quarantine).join("files/stereo-public.metadata.json")).unwrap(), changed_metadata.as_bytes());
        parity(&root, &direct, "event-repaired");
        let hit = invoke(&root, "event-repaired-warm", &source, true, true, true, true);
        assert!(hit.contains("cache: hit;"), "{hit}");
        parity(&root, &direct, "event-repaired-warm");
    }
}
