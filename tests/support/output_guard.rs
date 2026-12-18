//! C020 data-only lifecycle faults. Every "DLL" here is a labelled plain file;
//! no compiler, assembler, linker, loader or generated code runs in this module.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

// Independent expected namespace, including optional CLI and linker outputs.
const KNOWN: &[&str] = &["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt",
    "disassembly.txt", "ll", "optimized.ll", "bin", "s", "allocation.txt", "allocation.json", "program.txt",
    "object-diagnostics.json", "compact.txt", "lib", "exp", "source.aud", "wav", "build-state.json"];
const REQUIRED_FILES: &[&str] = &["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt", "disassembly.txt"];

fn fixture(name: &str) -> PathBuf {
    let root = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C020"))
        .join("output-lifecycle-unit").join(name);
    assert!(!root.exists(), "retained fixture must not be overwritten: {}", root.display());
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("FIXTURE.txt"), "DATA-ONLY filesystem lifecycle control. Fake DLL/bin/object bytes are never loaded or executed.\n").unwrap();
    root
}
fn child(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name); fs::create_dir(&path).unwrap(); path
}
fn bundle(root: &Path, stem: &str) -> BTreeMap<String, Vec<u8>> {
    KNOWN.iter().filter_map(|suffix| {
        let name = format!("{stem}.{suffix}"); let path = root.join(&name);
        path.exists().then(|| { assert!(path.is_file()); (name, fs::read(path).unwrap()) })
    }).collect()
}
fn payload(root: &Path, stem: &str) -> BTreeMap<String, Vec<u8>> {
    let mut files = bundle(root, stem); files.remove(&format!("{stem}.build-state.json")); files
}
fn write_bundle(root: &Path, stem: &str, label: &str, full: bool) {
    for suffix in if full { KNOWN } else { REQUIRED_FILES } {
        if *suffix != "build-state.json" {
            fs::write(root.join(format!("{stem}.{suffix}")), format!("DATA ONLY: {label} {stem}.{suffix}\n")).unwrap();
        }
    }
}
fn tree(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(root: &Path, at: &Path, rows: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path(); let metadata = fs::symlink_metadata(&path).unwrap();
            assert!(!metadata.file_type().is_symlink()); let relative = path.strip_prefix(root).unwrap().to_owned();
            if metadata.is_dir() { rows.insert(relative, None); walk(root, &path, rows); }
            else { assert!(metadata.is_file()); rows.insert(relative, Some(fs::read(path).unwrap())); }
        }
    }
    let mut rows = BTreeMap::new(); walk(root, root, &mut rows); rows
}
fn archive(root: &Path, number: usize) -> PathBuf {
    root.join(".musicalq-history/demo").join(format!("attempt-{number:06}"))
}
fn previous(root: &Path, number: usize, expected: &BTreeMap<String, Vec<u8>>) {
    let attempt = archive(root, number); assert_eq!(&bundle(&attempt.join("previous"), "demo"), expected);
    let listed: BTreeSet<_> = fs::read_to_string(attempt.join("previous-files.txt")).unwrap().lines().map(str::to_owned).collect();
    assert_eq!(listed, expected.keys().cloned().collect());
}
fn check(root: &Path, number: usize, status: &str, phase: &str, cleanup: bool, current: bool) {
    let path = archive(root, number).join("result.json"); let bytes = fs::read(&path).unwrap(); let text = std::str::from_utf8(&bytes).unwrap();
    for expected in ["\"schema\":1".to_owned(), "\"scope\":\"compiler-artifact\"".to_owned(),
        format!("\"status\":\"{status}\""), format!("\"phase\":\"{phase}\""), "\"stem\":\"demo\"".to_owned(),
        format!("\"attempt\":{number},"), format!("\"history\":\".musicalq-history/demo/attempt-{number:06}\""),
        format!("\"cleanup_complete\":{cleanup}"), "\"root_started\":true".to_owned()] {
        assert!(text.contains(&expected), "missing {expected} in {text}");
    }
    assert_eq!(text.contains("\"error\":null"), status == "accepted");
    if current { assert_eq!(fs::read(root.join("demo.build-state.json")).unwrap(), bytes); }
    assert!(!root.join(".demo.build-lock").exists());
}
fn retained(before: &BTreeMap<PathBuf, Option<Vec<u8>>>, after: &BTreeMap<PathBuf, Option<Vec<u8>>>) {
    for (path, bytes) in before { assert_eq!(after.get(path), Some(bytes), "retained history changed: {}", path.display()); }
}

#[test]
fn exact_namespace_snapshots_retire_optional_files_and_preserve_immutable_history() {
    let root = fixture("archive"); fs::create_dir_all(root.join("unrelated/empty")).unwrap();
    fs::write(root.join("unrelated/keep.dat"), [0, 255, 17]).unwrap();
    fs::write(root.join("demo.notes.txt"), "prefix matching does not imply ownership\n").unwrap();
    write_bundle(&root, "other", "other family", true); let other = bundle(&root, "other"); let unrelated = tree(&root.join("unrelated"));
    let first = Output::begin(&root, "demo").unwrap(); write_bundle(&root, "demo", "accepted one", true); first.finish(Ok(())).unwrap();
    check(&root, 1, "accepted", "finalize", true, true); let accepted = bundle(&root, "demo"); assert_eq!(accepted.len(), KNOWN.len());
    let first_history = tree(&archive(&root, 1));
    let second = Output::begin(&root, "demo").unwrap(); previous(&root, 2, &accepted);
    for suffix in KNOWN { if *suffix != "build-state.json" { assert!(!root.join(format!("demo.{suffix}")).exists()); } }
    fs::write(root.join("demo.obj"), "DATA ONLY: rejected object two\n").unwrap();
    fs::write(root.join("demo.commands.txt"), "DATA ONLY: rejected commands two\n").unwrap();
    let error = second.finish::<()>(Err("controlled emission rejection".into())).err().unwrap(); assert!(error.contains("controlled emission rejection"));
    check(&root, 2, "rejected", "emission", true, true); assert!(!root.join("demo.dll").exists()); assert!(!root.join("demo.metadata.json").exists());
    assert_eq!(tree(&archive(&root, 1)), first_history); let rejected = bundle(&root, "demo");
    let prior_history = tree(&root.join(".musicalq-history/demo"));
    let third = Output::begin(&root, "demo").unwrap(); previous(&root, 3, &rejected);
    write_bundle(&root, "demo", "accepted three", false); third.finish(Ok(())).unwrap();
    check(&root, 3, "accepted", "finalize", true, true);
    assert_eq!(bundle(&root, "demo").len(), REQUIRED_FILES.len() + 1);
    for suffix in KNOWN { if !REQUIRED_FILES.contains(suffix) && *suffix != "build-state.json" { assert!(!root.join(format!("demo.{suffix}")).exists()); } }
    retained(&prior_history, &tree(&root.join(".musicalq-history/demo")));
    assert_eq!(bundle(&root, "other"), other); assert_eq!(tree(&root.join("unrelated")), unrelated);
    assert_eq!(fs::read_to_string(root.join("demo.notes.txt")).unwrap(), "prefix matching does not imply ownership\n");
}

#[test]
fn namespace_conflicts_and_exclusive_locks_reject_without_mutating_prior_files() {
    let root = fixture("conflicts");
    let owned = child(&root, "owned-slot"); write_bundle(&owned, "demo", "prior files", false);
    fs::remove_file(owned.join("demo.obj")).unwrap(); fs::create_dir(owned.join("demo.obj")).unwrap();
    fs::write(owned.join("demo.obj/user.txt"), "keep this conflicting directory\n").unwrap(); let before = tree(&owned);
    assert!(Output::begin(&owned, "demo").err().unwrap().contains("unexpected file type")); assert_eq!(tree(&owned), before);
    for name in ["history-root", "history-family"] {
        let directory = child(&root, name); write_bundle(&directory, "demo", "prior files", false);
        if name == "history-root" { fs::write(directory.join(".musicalq-history"), "conflicting history file\n").unwrap(); }
        else { fs::create_dir(directory.join(".musicalq-history")).unwrap(); fs::write(directory.join(".musicalq-history/demo"), "conflicting family file\n").unwrap(); }
        let before = tree(&directory); assert!(Output::begin(&directory, "demo").err().unwrap().contains("unexpected file type")); assert_eq!(tree(&directory), before);
    }
    let existing = child(&root, "existing-lock"); write_bundle(&existing, "demo", "prior files", false);
    fs::write(existing.join(".demo.build-lock"), "external existing lock must remain\n").unwrap(); let before = tree(&existing);
    assert!(Output::begin(&existing, "demo").err().unwrap().contains("busy or lock unavailable")); assert_eq!(tree(&existing), before);
    let held = child(&root, "held-lock"); let active = Output::begin(&held, "demo").unwrap();
    fs::write(held.join("demo.obj"), "DATA ONLY: active object\n").unwrap(); let before = tree(&held);
    assert!(Output::begin(&held, "demo").err().unwrap().contains("busy or lock unavailable")); assert_eq!(tree(&held), before);
    let demo_history = tree(&held.join(".musicalq-history/demo")); let demo = bundle(&held, "demo");
    let independent = Output::begin(&held, "other").unwrap(); write_bundle(&held, "other", "independent other family", false); independent.finish(Ok(())).unwrap();
    assert_eq!(bundle(&held, "demo"), demo); assert_eq!(tree(&held.join(".musicalq-history/demo")), demo_history);
    let other = bundle(&held, "other"); let other_history = tree(&held.join(".musicalq-history/other")); drop(active);
    check(&held, 1, "rejected", "emission", true, true); assert_eq!(bundle(&held, "other"), other);
    assert_eq!(tree(&held.join(".musicalq-history/other")), other_history);
}

#[cfg(windows)]
#[test]
fn read_shared_but_delete_locked_prior_dll_is_preserved_with_explicit_preparation_failure() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = fixture("locked-dll"); let first = Output::begin(&root, "demo").unwrap();
    write_bundle(&root, "demo", "accepted before lock", true); first.finish(Ok(())).unwrap();
    let accepted = bundle(&root, "demo"); let accepted_payload = payload(&root, "demo"); let first_history = tree(&archive(&root, 1));
    // FILE_SHARE_READ | FILE_SHARE_WRITE permits snapshot reads, but omits
    // FILE_SHARE_DELETE. No loaded-module behavior is inferred from this file.
    let lock = OpenOptions::new().read(true).share_mode(3).open(root.join("demo.dll")).unwrap();
    let error = Output::begin(&root, "demo").err().unwrap(); assert!(error.contains("cannot clear owned output"), "{error}");
    previous(&root, 2, &accepted); check(&root, 2, "rejected", "preparation", false, true);
    assert_eq!(payload(&root, "demo"), accepted_payload); assert_eq!(tree(&archive(&root, 1)), first_history);
    assert!(!archive(&root, 2).join("rejected").exists()); let failed = bundle(&root, "demo"); let history = tree(&root.join(".musicalq-history/demo"));
    drop(lock); let recovery = Output::begin(&root, "demo").unwrap(); previous(&root, 3, &failed);
    write_bundle(&root, "demo", "accepted after lock", false); recovery.finish(Ok(())).unwrap();
    check(&root, 3, "accepted", "finalize", true, true); retained(&history, &tree(&root.join(".musicalq-history/demo")));
    assert!(!root.join("demo.source.aud").exists()); assert!(!root.join("demo.wav").exists());
    let copy_blocked = child(&root, "copy-blocked"); let first = Output::begin(&copy_blocked, "demo").unwrap();
    write_bundle(&copy_blocked, "demo", "accepted before copy failure", true); first.finish(Ok(())).unwrap();
    let accepted = bundle(&copy_blocked, "demo"); let accepted_payload = payload(&copy_blocked, "demo");
    let prior_history = tree(&archive(&copy_blocked, 1));
    // This handle denies other reads as well as deletion. The copy must fail
    // before the stable root is cleared or its current receipt is replaced.
    let held = OpenOptions::new().read(true).share_mode(0).open(copy_blocked.join("demo.dll")).unwrap();
    let error = Output::begin(&copy_blocked, "demo").err().unwrap(); assert!(error.contains("cannot snapshot"), "{error}"); drop(held);
    assert_eq!(bundle(&copy_blocked, "demo"), accepted); assert_eq!(payload(&copy_blocked, "demo"), accepted_payload);
    assert_eq!(tree(&archive(&copy_blocked, 1)), prior_history);
    let text = fs::read_to_string(archive(&copy_blocked, 2).join("result.json")).unwrap();
    for expected in ["\"status\":\"rejected\"", "\"phase\":\"preparation\"", "\"cleanup_complete\":true",
        "\"root_started\":false", "cannot snapshot"] { assert!(text.contains(expected), "missing {expected} in {text}"); }
    assert!(!archive(&copy_blocked, 2).join("previous-files.txt").exists(), "failed snapshot is not certified complete");
    assert!(!archive(&copy_blocked, 2).join("rejected").exists()); assert!(!copy_blocked.join(".demo.build-lock").exists());
}

#[test]
fn late_errors_missing_acceptance_files_receipt_conflicts_and_abandonment_never_accept() {
    let root = fixture("late-errors");
    let late = child(&root, "quarantine"); let attempt = Output::begin(&late, "demo").unwrap(); write_bundle(&late, "demo", "late rejection", false);
    let dll = fs::read(late.join("demo.dll")).unwrap(); let metadata = fs::read(late.join("demo.metadata.json")).unwrap();
    assert!(attempt.finish::<()>(Err("controlled late rejection".into())).err().unwrap().contains("controlled late rejection"));
    check(&late, 1, "rejected", "emission", true, true);
    assert_eq!(fs::read(archive(&late, 1).join("rejected/demo.dll")).unwrap(), dll);
    assert_eq!(fs::read(archive(&late, 1).join("rejected/demo.metadata.json")).unwrap(), metadata);
    assert!(!late.join("demo.dll").exists()); assert!(!late.join("demo.metadata.json").exists()); assert!(late.join("demo.obj").is_file());
    let missing = child(&root, "missing-required"); let attempt = Output::begin(&missing, "demo").unwrap(); write_bundle(&missing, "demo", "missing final header", false);
    fs::remove_file(missing.join("demo.headers.txt")).unwrap(); let error = attempt.finish(Ok(())).err().unwrap();
    assert!(error.contains("accepted output missing headers.txt")); check(&missing, 1, "rejected", "finalize", true, true);
    assert!(!missing.join("demo.dll").exists()); assert!(!missing.join("demo.metadata.json").exists());
    assert!(archive(&missing, 1).join("rejected/demo.dll").is_file());
    let receipt = child(&root, "receipt-directory"); let attempt = Output::begin(&receipt, "demo").unwrap(); write_bundle(&receipt, "demo", "receipt failure", false);
    fs::remove_file(receipt.join("demo.build-state.json")).unwrap(); fs::create_dir(receipt.join("demo.build-state.json")).unwrap();
    let error = attempt.finish(Ok(())).err().unwrap(); assert!(error.contains("cannot record current output state"), "{error}");
    check(&receipt, 1, "rejected", "finalize", false, false); assert!(receipt.join("demo.build-state.json").is_dir());
    assert!(!receipt.join("demo.dll").exists()); assert!(!receipt.join("demo.metadata.json").exists());
    assert!(archive(&receipt, 1).join("rejected/demo.dll").is_file());
    assert!(fs::read_to_string(archive(&receipt, 1).join("result.json")).unwrap().contains("cannot record current output state"));
    let logging = child(&root, "commands-directory"); let attempt = Output::begin(&logging, "demo").unwrap(); write_bundle(&logging, "demo", "commands log failure", false);
    fs::remove_file(logging.join("demo.commands.txt")).unwrap(); fs::create_dir(logging.join("demo.commands.txt")).unwrap();
    let log_error = fs::write(logging.join("demo.commands.txt"), "DATA ONLY: unavailable commands log\n").map_err(|error| error.to_string());
    assert!(log_error.is_err());
    let error = attempt.finish::<()>(logged(Err("first emission failure".into()), log_error)).err().unwrap();
    assert!(error.contains("first emission failure") && error.contains("cannot retain commands log"), "{error}");
    check(&logging, 1, "rejected", "emission", true, true);
    let saved = fs::read_to_string(archive(&logging, 1).join("result.json")).unwrap();
    assert!(saved.contains("first emission failure") && saved.contains("cannot retain commands log"));
    assert!(!logging.join("demo.dll").exists()); assert!(!logging.join("demo.metadata.json").exists());
    assert!(archive(&logging, 1).join("rejected/demo.dll").is_file());
    assert_eq!(logged(Ok(23), Ok(())), Ok(23));
    assert_eq!(logged::<()>(Err("unchanged failure".into()), Ok(())), Err("unchanged failure".into()));
    assert_eq!(logged(Ok(()), Err("log only".into())), Err("cannot retain commands log: log only".into()));
    let abandoned = child(&root, "abandoned"); let attempt = Output::begin(&abandoned, "demo").unwrap();
    fs::write(abandoned.join("demo.obj"), "DATA ONLY: abandoned partial object\n").unwrap(); drop(attempt);
    check(&abandoned, 1, "rejected", "emission", true, true);
    assert!(fs::read_to_string(archive(&abandoned, 1).join("result.json")).unwrap().contains("output attempt abandoned before completion"));
    assert!(abandoned.join("demo.obj").is_file()); assert!(!abandoned.join("demo.dll").exists());
}
