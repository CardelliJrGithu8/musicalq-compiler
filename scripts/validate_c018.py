"""Read-only C018 source/archive/whole-byte/IR validator; no generated execution."""
import argparse
import json
import subprocess
from record_c018 import ROOT, OUT, ART, PREVIOUS, PREVIOUS_SHA, STATUS, digest, relative, hashes, check_hashes, source_paths, historical_paths, pointer_bindings, control_bindings


def main():
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--historical", action="store_true")
    group.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--require-independent-review", action="store_true")
    args = parser.parse_args()
    path = OUT/"validation.json"; record = json.loads(path.read_text(encoding="utf-8"))
    assert record["status"] == STATUS and record["release_tests_total"] == sum(record["release_test_group_counts"]) == 109
    for key in ["artifact_hashes","historical_evidence_hashes","executables"]: check_hashes(record[key])
    assert control_bindings() == record["control_hashes"]
    assert hashes(historical_paths()) == record["historical_evidence_hashes"]
    assert hashes(p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery") == record["artifact_hashes"]
    assert digest(PREVIOUS) == PREVIOUS_SHA == record["predecessor"]["sha256"]
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); prefix = previous["test_artifact_root"]+"/"
    expected = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and n.endswith((".bin",".dll"))}
    bindings = record["legacy_generated_byte_bindings"]
    assert len(bindings) == 918 and {b["previous_path"]:b["sha256"] for b in bindings} == expected
    for binding in bindings:
        assert binding["path"] == record["test_artifact_root"]+"/"+binding["previous_path"].removeprefix(prefix)
        assert digest(ROOT/binding["path"]) == binding["sha256"]
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name,item in record["source_archive"].items(): assert digest(ROOT/item["path"]) == item["sha256"] == record["source_hashes"][name]
    snapshot = ROOT/record["attempt"]/"pre-execution-review.md"
    assert "C018_SOURCE_PROTOCOL_ACCEPTED" in snapshot.read_text(encoding="utf-8")
    assert json.loads((snapshot.parent/"pre-execution-hashes.json").read_text(encoding="utf-8")) == record["source_hashes"]
    if not args.historical:
        check_hashes(record["source_hashes"])
        assert hashes(source_paths()+[snapshot]) == record["source_hashes"]
    for command in record["commands"]: assert command["exit_code"] == 0 and digest(ROOT/command["log"]) == command["sha256"]
    read_source = lambda name:(ROOT/record["source_archive"][name]["path"]).read_bytes()
    assert pointer_bindings(ROOT/record["test_artifact_root"], read_source) == record["pointer_artifact_bindings"]
    if args.require_independent_review:
        assert "C018_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in (OUT.parent/"INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
        for filename,status in [("root-machine-check.json","C018_MACHINE_CHECK_PASS"),("independent-review.json","C018_INDEPENDENT_REVIEW_PASS")]:
            receipt = json.loads((OUT/filename).read_text(encoding="utf-8"))
            assert receipt["status"] == status and receipt["validation_sha256"] == digest(path)
            check_hashes(receipt["evidence_hashes"])
    if args.check_git_head:
        checked = {n:v for n,v in record["source_hashes"].items() if not n.startswith("artifacts/")}
        for file in OUT.parent.rglob("*"):
            if file.is_file() and "__pycache__" not in file.parts and file.suffix != ".pyc": checked[relative(file)] = digest(file)
        for name,value in checked.items():
            content = subprocess.check_output(["git","show",f"HEAD:{name}"],cwd=ROOT)
            from hashlib import sha256
            assert sha256(content).hexdigest() == value, name
    print(json.dumps({"status":"C018_RETAINED_VALIDATION_PASS","tests":109,"inherited_equal":918,"source_files":len(record["source_hashes"]),"candidate_dlls":13,"independent_required":args.require_independent_review}))


if __name__ == "__main__": main()
