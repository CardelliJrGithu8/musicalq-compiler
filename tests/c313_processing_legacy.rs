use std::{path::PathBuf, process::Command};

#[test]
fn public_legacy_event_report_cli() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/development/C123/fixtures/public_child_delay_01.aud");
    let analyze = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_audioc")).arg("analyze").arg(&source)
        .args(["--processor", "Parent"]).args(args).output().unwrap();
    let report = analyze(&["--analysis", "processing-legacy-events", "--analysis-frames", "4096", "--analysis-events", "5"]);
    assert!(report.status.success(), "{}", String::from_utf8_lossy(&report.stderr));
    assert!(report.stderr.is_empty());
    let report = String::from_utf8(report.stdout).unwrap();
    for field in ["\"scope\":\"llvm-legacy-event-source-effects\"", "\"status\":\"permitted\"", "\"state_bytes\":44",
                  "\"request\":{\"frames\":4096,\"events\":5}", "\"physical_stack_bytes\":null", "\"runtime_permitted\":false"] {
        assert!(report.contains(field), "missing {field}");
    }
    let larger = analyze(&["--analysis", "processing-legacy-events", "--analysis-events", "4097"]);
    assert_eq!(larger.status.code(), Some(1));
    assert!(larger.stdout.is_empty());
    assert!(String::from_utf8(larger.stderr).unwrap().contains("\"status\":\"violation\""));
    let completion = analyze(&["--analysis", "processing"]);
    assert_eq!(completion.status.code(), Some(1));
    assert!(completion.stdout.is_empty());
    assert!(String::from_utf8(completion.stderr).unwrap().contains("completion declaration"));
    let default = analyze(&[]);
    let explicit = analyze(&["--analysis", "dependencies"]);
    assert!(default.status.success() && explicit.status.success());
    assert_eq!(default.stdout, explicit.stdout);
}

#[test]
fn mono_table_ring_event_report_cli() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("docs/development/C583/mono-table-ring.aud");
    let analyze = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_audioc"))
        .arg("analyze").arg(&source).args(["--analysis", "processing-mono-table-ring-events"])
        .args(args).output().unwrap();
    for extra in [&[][..], &["--diagnostics", "json"][..]] {
        let result = analyze(extra);
        assert!(result.status.success() && result.stderr.is_empty(), "{}", String::from_utf8_lossy(&result.stderr));
        let report = String::from_utf8(result.stdout).unwrap();
        for field in ["\"scope\":\"llvm-mono-table-ring-completion-event-source-effects\"", "\"status\":\"permitted\"",
                      "\"state_bytes\":88", "\"runtime_permitted\":false", "immutable-table-address"] {
            assert!(report.contains(field), "missing {field}");
        }
    }
    let oversized = analyze(&["--analysis-events", "4097"]);
    assert_eq!(oversized.status.code(), Some(1));
    assert!(oversized.stdout.is_empty());
    assert!(String::from_utf8(oversized.stderr).unwrap().contains("\"status\":\"violation\""));
}

#[test]
fn generator_table_ring_event_report_cli() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let generator = root.join("docs/development/C596/generator-table-ring.aud");
    let effect = root.join("docs/development/C583/mono-table-ring.aud");
    let analyze = |source: &PathBuf, args: &[&str]| Command::new(env!("CARGO_BIN_EXE_audioc"))
        .arg("analyze").arg(source).args(["--analysis", "processing-generator-table-ring-events"])
        .args(args).output().unwrap();
    for extra in [&[][..], &["--diagnostics", "json"][..]] {
        let result = analyze(&generator, extra);
        assert!(result.status.success() && result.stderr.is_empty(), "{}", String::from_utf8_lossy(&result.stderr));
        let report = String::from_utf8(result.stdout).unwrap();
        for field in ["\"scope\":\"llvm-generator-table-ring-completion-event-source-effects\"",
            "\"status\":\"permitted\"", "\"state_bytes\":72", "\"runtime_permitted\":false", "immutable-table-address"] {
            assert!(report.contains(field), "missing {field}");
        }
    }
    let wrong = analyze(&effect, &["--diagnostics", "json"]);
    assert_eq!(wrong.status.code(), Some(1));
    assert!(wrong.stdout.is_empty());
    assert!(String::from_utf8(wrong.stderr).unwrap().contains("MQC-P0000"));
    let crossed = analyze(&generator, &["--backend", "native"]);
    assert_eq!(crossed.status.code(), Some(1));
    assert!(crossed.stdout.is_empty());
    assert!(String::from_utf8(crossed.stderr).unwrap().contains("selects the LLVM generator event body"));
    let oversized = analyze(&generator, &["--analysis-events", "4097"]);
    assert_eq!(oversized.status.code(), Some(1));
    assert!(oversized.stdout.is_empty());
    assert!(String::from_utf8(oversized.stderr).unwrap().contains("\"status\":\"violation\""));
}
