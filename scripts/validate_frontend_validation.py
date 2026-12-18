import argparse
import json
import subprocess

from record_frontend_validation import ROOT, OUT, digest, check_hashes, legacy_module_bindings, verify_held_out_data, expected_cli_payload, verify_frontend_binding
from evidence_integrity import drift, verify_archived_executables


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--historical", action="store_true")
    args = parser.parse_args()
    assert not (args.historical and args.check_git_head), "Historical evidence cannot claim current source binding"
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C009" and record["status"] == "SELECTED_FRONTEND_COMPATIBILITY_PASS"
    assert record["performance_measured"] is False
    assert json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8")) == record["source_hashes"]
    declaration = json.loads((ROOT / "docs/development/C009/declaration.json").read_text(encoding="utf-8"))
    assert digest(ROOT / "docs/development/C009/held-out.aud") == declaration["held_out_source_sha256"]
    assert digest(ROOT / "docs/development/C009/held-out.json") == declaration["held_out_oracle_sha256"]
    assert sorted(record["release_test_group_counts"]) == sorted(declaration["release_test_group_counts"])
    assert record["release_tests_total"] == sum(record["release_test_group_counts"])
    assert len(record["legacy_generated_byte_bindings"]) == declaration["legacy_generated_byte_comparisons"]
    source_drift = drift(record["source_hashes"])
    executable_drift = drift(record["release_executable_hashes"])
    archived = verify_archived_executables(executable_drift) if args.historical else []
    if not args.historical:
        check_hashes(record["source_hashes"])
        check_hashes(record["release_executable_hashes"])
    for key in ["historical_evidence_hashes", "prior_attempt_hashes", "artifact_hashes"]:
        check_hashes(record[key])
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    import re
    test_log = (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")
    counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", test_log) if int(n)]
    assert counts == record["release_test_group_counts"]
    assert legacy_module_bindings(ROOT / record["test_artifact_root"]) == record["legacy_generated_byte_bindings"]
    assert verify_held_out_data() == record["held_out_data_binding"]
    assert verify_frontend_binding() == record["frontend_binding"]
    snapshot = (ROOT / record["pre_execution_review"]).read_bytes()
    assert (ROOT / "docs/development/C009/INDEPENDENT_REVIEW.md").read_bytes().startswith(snapshot)
    wavs = record["cli"]["wav_hashes"]
    assert record["cli"]["frames_each"] == declaration["cli_frames_each"] == 480
    from hashlib import sha256
    assert record["cli"]["independent_period4_payload_sha256"] == sha256(expected_cli_payload()).hexdigest()
    assert record["cli"]["all_eight_wav_byte_equal"] and len(wavs) == 8 and len(set(wavs.values())) == 1
    assert all(len((ROOT / name).read_bytes()) == 44 + 480 * 4 for name in wavs)
    assert all((ROOT / name).read_bytes()[44:] == expected_cli_payload() for name in wavs)
    if args.check_git_head:
        names = set(record["source_hashes"]) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in OUT.rglob("*") if path.is_file())
        names.add("docs/development/C009/INDEPENDENT_REVIEW.md")
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": record["release_tests_total"], "source_files": len(record["source_hashes"]),
        "generated_and_preserved_files": len(record["artifact_hashes"]), "prior_evidence_files": len(record["historical_evidence_hashes"]),
        "performance_measured": False, "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "historical": args.historical, "current_source_drift": source_drift, "current_executable_drift": executable_drift,
        "verified_archived_executables": archived,
        "scope": "Retained bytes/log and optional current Git bindings only. Historical mode reports current drift and verifies archived executables; no new compiler execution or timing."}, indent=2))


if __name__ == "__main__":
    main()
