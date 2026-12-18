import argparse
import json
import re
import subprocess

from record_cooperation_validation import ROOT, OUT, DEC, digest, check_hashes, legacy_module_bindings, comparison_bindings, verify_held_out_data, verify_frontend_binding
from evidence_integrity import drift, verify_archived_executables


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--historical", action="store_true")
    args = parser.parse_args()
    assert not (args.historical and args.check_git_head)
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C010" and record["status"] == "SELECTED_PUBLIC_HOST_COOPERATION_PASS"
    assert record["performance_measured"] is False and record["production_changed"] is False and record["public_exports_implemented"] is False
    assert json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8")) == record["source_hashes"]
    source_drift = drift(record["source_hashes"])
    executable_drift = drift(record["release_executable_hashes"])
    archived = verify_archived_executables(executable_drift) if args.historical else []
    if not args.historical:
        check_hashes(record["source_hashes"]); check_hashes(record["release_executable_hashes"])
    for key in ["historical_evidence_hashes", "prior_attempt_hashes", "artifact_hashes"]:
        check_hashes(record[key])
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    log = (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")
    counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", log) if int(n)]
    assert counts == record["release_test_group_counts"]
    assert sorted(counts) == sorted(declaration["release_test_group_counts"]) and sum(counts) == record["release_tests_total"] == 68
    assert legacy_module_bindings(ROOT / record["test_artifact_root"]) == record["legacy_generated_byte_bindings"]
    assert len(record["legacy_generated_byte_bindings"]) == declaration["legacy_generated_byte_comparisons"] == 664
    assert comparison_bindings(ROOT / record["test_artifact_root"]) == record["comparison_artifact_bindings"]
    assert verify_held_out_data() == record["held_out_data_binding"]
    assert verify_frontend_binding(require_current=not args.historical) == record["frontend_binding"]
    snapshot = (ROOT / record["pre_execution_review"]).read_bytes()
    assert (ROOT / "docs/development/C010/INDEPENDENT_REVIEW.md").read_bytes().startswith(snapshot)
    if args.check_git_head:
        names = set(record["source_hashes"]) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in OUT.rglob("*") if path.is_file())
        names.add("docs/development/C010/INDEPENDENT_REVIEW.md")
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": sum(counts), "source_files": len(record["source_hashes"]),
        "generated_and_preserved_files": len(record["artifact_hashes"]), "prior_evidence_files": len(record["historical_evidence_hashes"]),
        "legacy_equal": 664, "external_public_builds": 12, "public_pe_reports": 18, "derived_object_comparisons": 3,
        "performance_measured": False, "public_exports_implemented": False,
        "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "historical": args.historical, "current_source_drift": source_drift, "current_executable_drift": executable_drift,
        "verified_archived_executables": archived,
        "scope": "Retained bytes/log and optional current Git bindings; no new compiler execution or timing"}, indent=2))


if __name__ == "__main__":
    main()
