import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess

from analyze_batch_benchmark import analyze
from evidence_integrity import drift, verify_archived_executables

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C004/evidence"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check_hashes(hashes):
    for relative, expected in hashes.items():
        path = ROOT / relative
        assert path.is_file() and digest(path) == expected, relative


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true", help="Also bind recorded source/protocol/evidence bytes to HEAD")
    parser.add_argument("--historical", action="store_true", help="Verify preserved C004 data while reporting current compiler/executable drift")
    arguments = parser.parse_args()
    if arguments.historical and arguments.check_git_head:
        parser.error("Historical source cannot be rebound to current HEAD")
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C004"
    assert record["status"] == "EXECUTION_AND_RAW_PROTOCOL_PASS"
    frozen = json.loads((OUT / "pre-execution-hashes.json").read_text(encoding="utf-8"))
    assert frozen == record["declaration_and_harness_hashes_frozen_before_execution"]
    for hashes in [frozen, record["artifact_hashes"]]:
        check_hashes(hashes)
    source_drift = drift(record["source_hashes"])
    executable_drift = drift({record["benchmark_executable"]: record["benchmark_executable_sha256"]})
    archived = verify_archived_executables(executable_drift) if arguments.historical else []
    if not arguments.historical:
        assert not source_drift and not executable_drift, [source_drift, executable_drift]
    commands = [record["baseline_integrity"], record["baseline_integrity_after"],
                record["independent_analyzer_controls"], record["release_build"], *record["runs"]]
    for command in commands:
        assert command["exit_code"] == 0
        assert digest(ROOT / command["log"]) == command["log_sha256"]
    assert [value["name"] for value in record["runs"]] == ["full-pinned", "native-order-ambient", "native-order-pinned-repeat"]
    summaries = []
    pinned_cpu = record["same_processor_for_pinned_repeat"]
    for run, scope, pinned in zip(record["runs"], ["full", "native-order", "native-order"], [True, False, True]):
        raw = ROOT / run["raw_file"]
        assert digest(raw) == run["raw_sha256"]
        analysis_file = ROOT / run["analysis_file"]
        assert digest(analysis_file) == run["analysis_sha256"]
        summary = analyze(raw)
        assert summary == json.loads(analysis_file.read_text(encoding="utf-8"))
        assert summary["scope"] == scope
        assert summary["affinity"]["selected_processor"] == (pinned_cpu if pinned else None)
        summaries.append(summary)
    for key in ["measured_batch_intervals", "measured_checked_callbacks", "measured_source_frames", "preflight_output_frames_per_arm"]:
        assert record[key] == sum(value[key] for value in summaries)
    if arguments.check_git_head:
        paths = set(record["source_hashes"]) | set(frozen)
        paths.add(Path(__file__).resolve().relative_to(ROOT).as_posix())
        paths.update(path.relative_to(ROOT).as_posix() for path in OUT.iterdir() if path.is_file())
        for relative in sorted(paths):
            committed = subprocess.run(["git", "show", f"HEAD:{relative}"], cwd=ROOT, capture_output=True, check=True).stdout
            assert committed.replace(b"\r\n", b"\n") == (ROOT / relative).read_bytes().replace(b"\r\n", b"\n"), relative
    print(json.dumps({"status": "HISTORICAL_EVIDENCE_PASS" if arguments.historical else "PASS", "runs": len(summaries), "source_files": len(record["source_hashes"]),
                      "generated_and_raw_files": len(record["artifact_hashes"]), "same_pinned_processor": pinned_cpu,
                      "measured_batch_intervals": record["measured_batch_intervals"],
                      "clock_admitted_cases": sum(case["all_comparisons_clock_resolved"] for value in summaries for case in value["cases"]),
                      "current_sources_and_evidence_match_git_head": True if arguments.check_git_head else None,
                      "current_source_and_executable_bytes_match": not source_drift and not executable_drift,
                      "current_source_drift": source_drift, "current_executable_drift": executable_drift,
                      "verified_archived_executables": archived,
                      "scope": "Preserved byte/log integrity and deterministic independent reanalysis of frozen raw pairs only; historical mode reports current drift. No new measurement or compiler test execution."}, indent=2))


if __name__ == "__main__":
    main()
