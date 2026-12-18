"""Read-only C021 archive/dependency/generated-byte validation; no code execution."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from record_c021 import ROOT, OUT, PREVIOUS, PREVIOUS_SHA, STATUS, EXPECTED_TESTS, digest, relative, hashes, check_hashes, source_paths, historical_paths, artifact_paths, binary_controls, emission_controls, diagnostic_bindings, lifecycle_bindings, analysis_bindings, check_analysis


def main():
    parser = argparse.ArgumentParser(); group = parser.add_mutually_exclusive_group()
    group.add_argument("--historical",action="store_true"); group.add_argument("--check-git-head",action="store_true")
    parser.add_argument("--require-independent-review",action="store_true"); args = parser.parse_args()
    path = OUT/"validation.json"; record = json.loads(path.read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C021" and record["status"] == STATUS
    assert record["release_tests_total"] == sum(record["release_test_group_counts"]) == EXPECTED_TESTS
    assert record["analysis_only"] and not record["plan_modified"] and not record["admission_changed"] and not record["default_changed"] and not record["fallback"]
    for key in ["artifact_hashes","historical_evidence_hashes","executables"]: check_hashes(record[key])
    assert hashes(historical_paths()) == record["historical_evidence_hashes"] and hashes(artifact_paths()) == record["artifact_hashes"]
    assert digest(PREVIOUS) == PREVIOUS_SHA == record["predecessor"]["sha256"]
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); prefix = previous["test_artifact_root"]+"/"
    for name,expected in [("legacy_generated_byte_bindings",binary_controls(previous)),("unchanged_public_emission_bindings",emission_controls(previous))]:
        assert {row["previous_path"]:row["sha256"] for row in record[name]} == expected
        for row in record[name]:
            assert row["path"] == record["test_artifact_root"]+"/"+row["previous_path"].removeprefix(prefix)
            assert digest(ROOT/row["path"]) == row["sha256"]
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name,item in record["source_archive"].items(): assert digest(ROOT/item["path"]) == item["sha256"] == record["source_hashes"][name]
    snapshot = ROOT/record["attempt"]/"pre-execution-review.md"
    assert "C021_SOURCE_PROTOCOL_ACCEPTED" in snapshot.read_text(encoding="utf-8")
    assert json.loads((snapshot.parent/"pre-execution-hashes.json").read_text(encoding="utf-8")) == record["source_hashes"]
    assert json.loads((snapshot.parent/"pre-execution-tools.json").read_text(encoding="utf-8")) == {"hashes":record["tool_hashes"],"versions":record["tool_versions"]}
    if not args.historical:
        check_hashes(record["source_hashes"]); assert hashes(source_paths()+[snapshot]) == record["source_hashes"]
    for command in record["commands"]:
        assert command["exit_code"] == command["expected_exit_code"] and digest(ROOT/command["log"]) == command["sha256"]
    root = ROOT/record["test_artifact_root"]
    assert diagnostic_bindings(root) == record["diagnostic_bindings"] and len(record["diagnostic_bindings"]) == 70
    assert lifecycle_bindings(root) == record["lifecycle_bindings"] and len(record["lifecycle_bindings"]) == 371
    assert analysis_bindings(root) == record["analysis_bindings"]
    assert [x["name"] for x in record["analysis_requests"]] == ["analyze-gain","inspect-gain","analyze-poly","inspect-poly","invalid-source","invalid-policy","invalid-public"]
    for row in record["analysis_requests"]:
        command = record["commands"][row["command_index"]]
        assert command["exit_code"] == row["expected_exit_code"]
        for key in ["stdout","stderr","input"]:
            if row[key] is not None: assert digest(ROOT/row[key]["path"]) == row[key]["sha256"]
        assert not (ROOT/row["out_directory"]).exists() and not (ROOT/row["tool_directory"]).exists()
        if row["name"].startswith("analyze-"): check_analysis(json.loads((ROOT/row["stdout"]["path"]).read_text(encoding="utf-8")))
    if args.require_independent_review:
        assert "C021_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in (OUT.parent/"INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
        receipt = json.loads((OUT/"independent-review.json").read_text(encoding="utf-8"))
        assert receipt["status"] == "C021_INDEPENDENT_REVIEW_PASS" and receipt["validation_sha256"] == digest(path)
        check_hashes(receipt["evidence_hashes"])
    if args.check_git_head:
        checked = dict(record["source_hashes"])
        for file in OUT.parent.rglob("*"):
            if file.is_file() and "__pycache__" not in file.parts and file.suffix != ".pyc": checked[relative(file)] = digest(file)
        for name,value in checked.items(): assert sha256(subprocess.check_output(["git","show",f"HEAD:{name}"],cwd=ROOT)).hexdigest() == value,name
    print(json.dumps({"status":"C021_RETAINED_VALIDATION_PASS","tests":EXPECTED_TESTS,"inherited_equal":955,"emissions":187,"analyses":5,"cli_requests":7,"independent_required":args.require_independent_review}))


if __name__ == "__main__": main()
