import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess

from record_allocation_validation import inspect_allocations, verify_held_out_data
from evidence_integrity import drift, verify_archived_executables

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C005/evidence"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check_hashes(hashes):
    for relative, expected in hashes.items():
        path = ROOT / relative
        assert path.is_file() and digest(path) == expected, relative


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true", help="Bind current accepted sources/protocol/evidence to HEAD")
    parser.add_argument("--historical", action="store_true", help="Verify frozen evidence while reporting current source/executable drift")
    arguments = parser.parse_args()
    assert not (arguments.historical and arguments.check_git_head), "Historical evidence cannot claim current source binding"
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C005"
    assert record["status"] == "SELECTED_CORRECTNESS_PASS_PERFORMANCE_UNMEASURED" and record["performance_measured"] is False
    assert record["release_tests_total"] == 31 and record["passing_tests"] == {
        "encoder_and_allocation_units": 6, "allocation_integration": 8, "processing_integration": 13, "module_boundary": 4}
    freeze = json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8"))
    assert freeze == record["source_hashes"]
    source_drift = drift(record["source_hashes"])
    executable_drift = drift(record["release_executable_hashes"])
    archived = verify_archived_executables(executable_drift) if arguments.historical else []
    if not arguments.historical:
        check_hashes(record["source_hashes"])
        check_hashes(record["release_executable_hashes"])
    for key in ["historical_evidence_hashes", "artifact_hashes"]:
        check_hashes(record[key])
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    test_log = (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")
    for count in [6, 8, 13, 4]:
        assert f"test result: ok. {count} passed; 0 failed" in test_log
    assert inspect_allocations() == record["allocation_static_inspections"]
    assert verify_held_out_data() == record["held_out_data_binding"]
    wavs = record["cli"]["wav_hashes"]
    check_hashes(wavs)
    assert len(wavs) == 8 and len(set(wavs.values())) == 1 and record["cli"]["all_eight_wav_byte_equal"] is True
    held_out = json.loads((ROOT / "docs/development/C005/held-out.json").read_text(encoding="utf-8"))
    assert digest(ROOT / held_out["source_path"]) == held_out["source_sha256"]
    assert held_out["frames"] == 193
    if arguments.check_git_head:
        paths = set(record["source_hashes"])
        paths.update(relative for relative in record["historical_evidence_hashes"] if not relative.endswith("benchmark-results.json"))
        paths.update(path.relative_to(ROOT).as_posix() for path in OUT.rglob("*") if path.is_file())
        for relative in sorted(paths):
            committed = subprocess.run(["git", "show", f"HEAD:{relative}"], cwd=ROOT, capture_output=True, check=True).stdout
            assert committed.replace(b"\r\n", b"\n") == (ROOT / relative).read_bytes().replace(b"\r\n", b"\n"), relative
    print(json.dumps({"status": "PASS", "accepted_source_files": len(record["source_hashes"]),
                      "generated_and_preserved_files": len(record["artifact_hashes"]), "recorded_release_tests": 31,
                      "allocation_reports_independently_counted": len(record["allocation_static_inspections"]),
                      "held_out_frames": 193, "performance_measured": False,
                      "historical": arguments.historical, "current_source_drift": source_drift,
                      "current_executable_drift": executable_drift, "verified_archived_executables": archived,
                      "current_sources_and_evidence_match_git_head": True if arguments.check_git_head else None,
                      "scope": "Retained byte/log integrity and repeated static assembly counting; historical mode reports current code drift and does not bind current compiler correctness or performance. No new compiler execution, test or timing run."}, indent=2))


if __name__ == "__main__":
    main()
