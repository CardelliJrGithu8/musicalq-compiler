from hashlib import sha256
import argparse
import json
from pathlib import Path
import subprocess

from evidence_integrity import drift, verify_archived_executables

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C003/evidence"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check_hashes(hashes):
    for relative, expected in hashes.items():
        path = ROOT / relative
        assert path.is_file() and digest(path) == expected, relative


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--record-release-files", action="store_true", help="Record local CLI/example executable and encoder-oracle file identities after the successful C003 run")
    parser.add_argument("--check-git-head", action="store_true", help="Also compare tested runtime/source files with HEAD, normalizing Git text line endings")
    parser.add_argument("--historical", action="store_true", help="Verify preserved C003 evidence while reporting changed current source/executable bytes")
    arguments = parser.parse_args()
    if arguments.historical and (arguments.check_git_head or arguments.record_release_files):
        parser.error("Historical evidence cannot be rebound to current HEAD or replace recorded executables")
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["status"] == "PASS" and record["passing_tests"] == {
        "encoder_units": 3, "processing_integration": 13, "module_boundary": 4}
    source_drift = drift(record["source_hashes"])
    if not arguments.historical:
        assert not source_drift, source_drift
    if arguments.check_git_head:
        for relative in record["source_hashes"]:
            committed = subprocess.run(["git", "show", f"HEAD:{relative}"], cwd=ROOT, capture_output=True, check=True).stdout
            assert committed.replace(b"\r\n", b"\n") == (ROOT / relative).read_bytes().replace(b"\r\n", b"\n"), relative
    check_hashes(record["artifact_hashes"])
    check_hashes(record["historical_C002_record_hashes"])
    commands = [record["tests"], record["release_build"], record["benchmark"], *record["cli"]["runs"]]
    for command in commands:
        assert command["exit_code"] == 0
        assert digest(ROOT / command["log"]) == command["log_sha256"]
    assert digest(OUT / "benchmark-results.json") == record["benchmark"]["raw_sha256"]
    benchmark = json.loads((OUT / "benchmark-results.json").read_text(encoding="utf-8"))
    assert len(benchmark["cases"]) == 24
    assert all(len(comparison["samples"]) == 768 for case in benchmark["cases"] for comparison in case["comparisons"])
    release_path = OUT / "release-files.json"
    if arguments.record_release_files:
        assert not release_path.exists(), "Refusing to overwrite previously recorded release file identities"
        paths = [ROOT / "target/release/audioc.exe", ROOT / "target/release/examples/block_benchmark.exe"]
        for directory in (ROOT / "artifacts/conformance").glob("block-encoder-*"):
            paths.extend(path for path in directory.rglob("*") if path.is_file())
        assert len(paths) > 2
        release = {"schema": 1, "recorded_after_successful_test_run": True,
                   "hashes": {path.relative_to(ROOT).as_posix(): digest(path) for path in paths},
                   "scope": "Supplementary byte identities, not another execution or timing run."}
        release_path.write_text(json.dumps(release, indent=2) + "\n", encoding="utf-8")
    release = json.loads(release_path.read_text(encoding="utf-8"))
    release_drift = drift(release["hashes"])
    archived = verify_archived_executables(release_drift) if arguments.historical else []
    if not arguments.historical:
        assert not release_drift, release_drift
    print(json.dumps({"status": "HISTORICAL_EVIDENCE_PASS" if arguments.historical else "PASS", "source_files_bound_to_execution": len(record["source_hashes"]),
                      "current_artifacts": len(record["artifact_hashes"]), "release_and_encoder_files": len(release["hashes"]),
                      "tests": 20, "timed_callbacks": 110592,
                      "tested_sources_match_git_head": True if arguments.check_git_head else None,
                      "current_source_and_release_bytes_match": not source_drift and not release_drift,
                      "current_source_drift": source_drift, "current_release_drift": release_drift,
                      "verified_archived_executables": archived,
                      "scope": "Preserved byte/log integrity only; historical mode reports current drift explicitly. No new test/benchmark execution or broad correctness claim."}, indent=2))


if __name__ == "__main__":
    main()
