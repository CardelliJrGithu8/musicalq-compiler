#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use std::{path::Path, process::{Command, Output}};

fn inspect(source: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_audioc"))
        .arg("inspect")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(source))
        .args(["--decision-report", "callback-fp"])
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn callback_fp_cli_matches_held_ir_and_reports_refusals() {
    for (source, fingerprint) in [
        ("docs/development/C238/mixed.aud", "866bef90eb993f3a536f1bbaf49a954bfab0833e21659f0d6dada684fd4e02cf"),
        ("docs/development/C231/alternate.aud", "f205c8f3a6fb12561944974f0ccb257ce1586890b3a6676eb80e94d104f14795"),
    ] {
        let output = inspect(source, &[]);
        assert!(output.status.success(), "{:?}", output);
        assert!(output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.contains("\"decision\":\"applied\""));
        assert!(text.contains(&format!("\"llvm_ir_sha256\":\"{fingerprint}\"")));
        assert!(text.contains("\"refusal\":null"));
    }
    let output = inspect("docs/development/C209/public_tables.aud", &[]);
    assert!(output.status.success(), "{:?}", output);
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("\"emission\":null"));
    assert!(text.contains("\"code\":\"stereo-required\""));
    for flags in [["--llvm-opt", "0"], ["--public-llvm-callback-fp", "off"], ["--abi", "internal"]] {
        let incompatible = inspect("docs/development/C238/mixed.aud", &flags);
        assert!(!incompatible.status.success());
        assert!(incompatible.stdout.is_empty());
        assert!(String::from_utf8(incompatible.stderr).unwrap().contains("selects a fixed route"));
    }
}
