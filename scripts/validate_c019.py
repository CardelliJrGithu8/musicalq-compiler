"""Read-only C019 archive/report/generated-byte validation; never loads code."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from record_c019 import ROOT, OUT, ART, PREVIOUS, PREVIOUS_SHA, STATUS, EXPECTED_TESTS, digest, relative, hashes, check_hashes, source_paths, historical_paths, controls, control_hashes, diagnostic_bindings, check_report, normalized_object


def main():
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--historical", action="store_true")
    group.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--require-independent-review", action="store_true")
    args = parser.parse_args()
    path = OUT/"validation.json"; record = json.loads(path.read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C019" and record["status"] == STATUS
    assert record["release_tests_total"] == sum(record["release_test_group_counts"]) == EXPECTED_TESTS
    assert record["diagnostic_only"] is True and record["admission_changed"] is False and record["default_changed"] is False and record["fallback"] is False
    for key in ["artifact_hashes","historical_evidence_hashes","executables"]: check_hashes(record[key])
    assert control_hashes() == record["control_hashes"] and hashes(historical_paths()) == record["historical_evidence_hashes"]
    assert hashes(p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery") == record["artifact_hashes"]
    assert digest(PREVIOUS) == PREVIOUS_SHA == record["predecessor"]["sha256"]
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); prefix = previous["test_artifact_root"]+"/"
    expected = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and n.endswith((".bin",".dll"))}
    bindings = record["legacy_generated_byte_bindings"]
    assert len(bindings) == 949 and {b["previous_path"]:b["sha256"] for b in bindings} == expected
    emissions = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and Path(n).name.startswith("public-")
        and n.endswith((".ll",".descriptor.bin",".metadata.json")) and not n.endswith(".optimized.ll")}
    assert {b["previous_path"]:b["sha256"] for b in record["unchanged_public_emission_bindings"]} == emissions
    for binding in bindings + record["unchanged_public_emission_bindings"]:
        assert binding["path"] == record["test_artifact_root"]+"/"+binding["previous_path"].removeprefix(prefix)
        assert digest(ROOT/binding["path"]) == binding["sha256"]
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name,item in record["source_archive"].items(): assert digest(ROOT/item["path"]) == item["sha256"] == record["source_hashes"][name]
    snapshot = ROOT/record["attempt"]/"pre-execution-review.md"
    assert "C019_SOURCE_PROTOCOL_ACCEPTED" in snapshot.read_text(encoding="utf-8")
    assert json.loads((snapshot.parent/"pre-execution-hashes.json").read_text(encoding="utf-8")) == record["source_hashes"]
    assert json.loads((snapshot.parent/"pre-execution-tools.json").read_text(encoding="utf-8")) == {"hashes":record["tool_hashes"],"versions":record["tool_versions"]}
    if not args.historical:
        check_hashes(record["source_hashes"])
        assert hashes(source_paths()+[snapshot]) == record["source_hashes"]
    for command in record["commands"]: assert command["exit_code"] == 0 and digest(ROOT/command["log"]) == command["sha256"]
    assert diagnostic_bindings(ROOT/record["test_artifact_root"]) == record["diagnostic_bindings"]
    assert len(record["inspections"]) == 6
    for row,control in zip(record["inspections"],controls()):
        assert all(row[k] == v for k,v in control.items())
        report_path = ROOT/row["report"]; assert digest(report_path) == row["sha256"]
        report = json.loads(report_path.read_text(encoding="utf-8")); check_report(report)
        assert report["context_bookkeeping_bytes"] == row["context"] and bool(report["calls"]) == row["rejected"]
        base = ROOT/row["base"]
        if row["rejected"]:
            assert not base.with_suffix(".dll").exists()
            repeated = ROOT/record["test_artifact_root"]/"public-object-diagnostics"/(row["name"]+".object-diagnostics.json")
            assert repeated.read_bytes() == report_path.read_bytes()
        else:
            metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
            assert max(f["total_bytes"] for f in report["object_unwind_frames"]) == metadata["actual_maximum_stack_bytes"]
            current = ROOT/record["test_artifact_root"]/row["base"].removeprefix(prefix)
            assert report_path.read_bytes() == current.with_suffix(".object-diagnostics.json").read_bytes()
            assert normalized_object(base.with_suffix(".obj")) == normalized_object(current.with_suffix(".obj"))
    if args.require_independent_review:
        assert "C019_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in (OUT.parent/"INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
        receipt = json.loads((OUT/"independent-review.json").read_text(encoding="utf-8"))
        assert receipt["status"] == "C019_INDEPENDENT_REVIEW_PASS" and receipt["validation_sha256"] == digest(path)
        check_hashes(receipt["evidence_hashes"])
    if args.check_git_head:
        checked = dict(record["source_hashes"])
        for file in OUT.parent.rglob("*"):
            if file.is_file() and "__pycache__" not in file.parts and file.suffix != ".pyc": checked[relative(file)] = digest(file)
        for name,value in checked.items():
            content = subprocess.check_output(["git","show",f"HEAD:{name}"],cwd=ROOT)
            assert sha256(content).hexdigest() == value, name
    print(json.dumps({"status":"C019_RETAINED_VALIDATION_PASS","tests":EXPECTED_TESTS,"inherited_equal":949,
        "reports":len(record["diagnostic_bindings"]),"source_files":len(record["source_hashes"]),"independent_required":args.require_independent_review}))


if __name__ == "__main__": main()
