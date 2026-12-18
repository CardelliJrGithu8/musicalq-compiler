import argparse
import json
from pathlib import Path
import subprocess

from analyze_allocation_benchmark import analyze, analyze_runs
from record_allocation_benchmark import DECLARATION, OUT, ROOT, bind_raw_files, check_hashes, require, stable_artifacts
from evidence_integrity import drift, verify_archived_executables


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true", help="Bind recorded sources and stored evidence to HEAD without rerunning the campaign")
    parser.add_argument("--historical", action="store_true", help="Verify retained campaign while reporting current source/executable drift")
    arguments = parser.parse_args()
    require(not (arguments.historical and arguments.check_git_head), "Historical evidence cannot claim current source binding")
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    require(record["schema"] == 1 and record["decision"] == "C006" and record["status"] == "EXECUTION_AND_RAW_PROTOCOL_PASS", "Invalid C006 record")
    require(record["performance_measured"] is True and record["default_promotion"] is False and record["compiler_runtime_and_pin_unchanged"] is True, "Invalid scope")
    freeze = json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8"))
    require(freeze == record["source_hashes"], "Source freeze differs")
    source_drift = drift(record["source_hashes"])
    executable_hashes = {record["benchmark_executable"]: record["benchmark_executable_sha256"]}
    executable_drift = drift(executable_hashes)
    archived = verify_archived_executables(executable_drift) if arguments.historical else []
    if not arguments.historical:
        check_hashes(record["source_hashes"])
        check_hashes(executable_hashes)
    for key in ["historical_evidence_hashes", "artifact_hashes"]:
        check_hashes(record[key])
    check_hashes({record["hardware"]["log"]: record["hardware"]["log_sha256"]})
    for command in record["commands"]:
        require(command["exit_code"] == 0, "Command failed")
        check_hashes({command["log"]: command["log_sha256"]})
    declaration = json.loads(DECLARATION.read_text(encoding="utf-8"))
    require([run["name"] for run in record["runs"]] == declaration["run_names"] and [run["layout"] for run in record["runs"]] == declaration["run_layouts"], "Undeclared runs")
    raw_paths = []
    for run in record["runs"]:
        check_hashes({run["raw_file"]: run["raw_sha256"], run["analysis_file"]: run["analysis_sha256"]})
        path = ROOT / run["raw_file"]
        summary = analyze(path)
        require(bind_raw_files(path) == record["raw_identity_file_bindings"][run["name"]], "Raw identity/file/export binding differs")
        require(summary == json.loads((ROOT / run["analysis_file"]).read_text(encoding="utf-8")), "Analysis differs from raw data")
        require(summary["affinity"]["selected_processor"] == record["same_pinned_processor"], "CPU differs")
        raw_paths.append(path)
    check_hashes({record["combined_analysis"]: record["combined_analysis_sha256"]})
    combined = analyze_runs(raw_paths)
    require(combined == json.loads((ROOT / record["combined_analysis"]).read_text(encoding="utf-8")), "Combined interpretation differs")
    require(stable_artifacts(declaration) == record["cross_run_module_identity"], "Cross-run computation/module identity differs")
    if arguments.check_git_head:
        paths = set(record["source_hashes"])
        paths.update(name for name in record["historical_evidence_hashes"] if not name.endswith("benchmark-results.json"))
        paths.update(path.relative_to(ROOT).as_posix() for path in OUT.rglob("*") if path.is_file())
        for name in sorted(paths):
            committed = subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT)
            require(committed.replace(b"\r\n", b"\n") == (ROOT / name).read_bytes().replace(b"\r\n", b"\n"), f"HEAD differs: {name}")
    print(json.dumps({"status": "PASS", "runs": len(raw_paths), "source_files": len(record["source_hashes"]),
                      "generated_and_raw_files": len(record["artifact_hashes"]), "same_pinned_processor": record["same_pinned_processor"],
                      "historical": arguments.historical, "current_source_drift": source_drift,
                      "current_executable_drift": executable_drift, "verified_archived_executables": archived,
                      "current_sources_and_evidence_match_git_head": True if arguments.check_git_head else None,
                      "scope": "Retained byte/log integrity and deterministic exact-rational reanalysis; historical mode reports current code drift and does not bind old timing to current code. No new timing or compiler-test execution."}, indent=2))


if __name__ == "__main__":
    main()
