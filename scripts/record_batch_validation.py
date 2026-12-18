from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import time

from analyze_batch_benchmark import analyze

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C004/evidence"
ARTIFACTS = ROOT / "artifacts/development-C004"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def relative(path):
    return path.relative_to(ROOT).as_posix()


def run(command, filename):
    started = time.perf_counter()
    result = subprocess.run([str(value) for value in command], cwd=ROOT, capture_output=True, text=True)
    log_path = OUT / filename
    log_path.write_text(result.stdout + result.stderr, encoding="utf-8", newline="\n")
    if result.returncode:
        raise RuntimeError(f"Command rejected ({result.returncode}); retained {log_path}\n{result.stdout}{result.stderr}")
    return {"command": [str(value) for value in command], "exit_code": result.returncode,
            "wall_seconds": time.perf_counter() - started, "log": relative(log_path), "log_sha256": digest(log_path)}


def main():
    assert not (OUT / "validation.json").exists(), "C004 evidence already recorded; refusing to overwrite it"
    assert not ARTIFACTS.exists(), "Use a fresh declared experiment rather than overwriting C004 data"
    OUT.mkdir(parents=True, exist_ok=True)
    baseline = run(["python", "scripts/validate_development.py", "--check-git-head"], "baseline-integrity.log")
    self_test_record = run(["python", "scripts/analyze_batch_benchmark.py", "--self-test"], "analyzer-controls.log")
    declared_hashes = {relative(path): digest(path) for path in [ROOT / "docs/development/C004/EXPERIMENT.md",
                       ROOT / "docs/development/C004/declaration.json", ROOT / "examples/batch_benchmark.rs",
                       ROOT / "scripts/analyze_batch_benchmark.py", Path(__file__).resolve()]}
    (OUT / "pre-execution-hashes.json").write_text(json.dumps(declared_hashes, indent=2) + "\n", encoding="utf-8")
    build = run(["cargo", "build", "--release", "--offline", "--locked", "--example", "batch_benchmark"], "release-build.log")
    executable = ROOT / "target/release/examples/batch_benchmark.exe"
    exe_hash_before = digest(executable)
    commands = []
    summaries = []
    selected_cpu = None
    for name, affinity, scope in [("full-pinned", "pinned", "full"),
                                  ("native-order-ambient", "ambient", "native-order"),
                                  ("native-order-pinned-repeat", "pinned", "native-order")]:
        directory = ARTIFACTS / name
        command = [executable, "--affinity", affinity, "--scope", scope, "--out", directory]
        if name == "native-order-pinned-repeat":
            assert selected_cpu is not None
            command.extend(["--cpu", str(selected_cpu)])
        print(f"Starting declared run {name}", flush=True)
        execution = run(command, f"{name}.log")
        raw = directory / "results.json"
        summary = analyze(raw)
        analysis_file = OUT / f"{name}-analysis.json"
        analysis_file.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        if name == "full-pinned":
            selected_cpu = summary["affinity"]["selected_processor"]
            assert selected_cpu is not None
        if name == "native-order-pinned-repeat":
            assert summary["affinity"]["selected_processor"] == selected_cpu
        commands.append({"name": name, **execution, "raw_file": relative(raw), "raw_sha256": digest(raw),
                         "analysis_file": relative(analysis_file), "analysis_sha256": digest(analysis_file)})
        summaries.append(summary)
        print(f"Verified {len(summary['cases'])} cases, QPC {summary['qpc_frequency_hz']} Hz, "
              f"resolution floor {summary['required_stratum_median_ticks']} ticks; "
              f"{sum(case['all_comparisons_clock_resolved'] for case in summary['cases'])} admitted", flush=True)
    assert digest(executable) == exe_hash_before
    for path, expected in declared_hashes.items():
        assert digest(ROOT / path) == expected, f"Declared source/protocol changed during execution: {path}"
    baseline_after = run(["python", "scripts/validate_development.py", "--check-git-head"], "baseline-integrity-after.log")
    runtime_paths = [ROOT / value for value in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/env.ps1"]]
    for directory, pattern in [("src", "*.rs"), ("tests", "*.rs"), ("examples", "*.aud"), ("examples", "*.rs")]:
        runtime_paths.extend(sorted((ROOT / directory).glob(pattern)))
    runtime_paths.extend([Path(__file__).resolve(), ROOT / "scripts/analyze_batch_benchmark.py"])
    record = {
        "schema": 1, "decision": "C004", "status": "EXECUTION_AND_RAW_PROTOCOL_PASS",
        "base_commit": subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip(),
        "platform": platform.platform(), "architecture": platform.machine(),
        "declaration_and_harness_hashes_frozen_before_execution": declared_hashes,
        "baseline_integrity": baseline, "baseline_integrity_after": baseline_after,
        "independent_analyzer_controls": self_test_record, "release_build": build,
        "benchmark_executable": relative(executable), "benchmark_executable_sha256": exe_hash_before,
        "runs": commands, "same_processor_for_pinned_repeat": selected_cpu,
        "measured_batch_intervals": sum(value["measured_batch_intervals"] for value in summaries),
        "measured_checked_callbacks": sum(value["measured_checked_callbacks"] for value in summaries),
        "measured_source_frames": sum(value["measured_source_frames"] for value in summaries),
        "preflight_output_frames_per_arm": sum(value["preflight_output_frames_per_arm"] for value in summaries),
        "source_hashes": {relative(path): digest(path) for path in runtime_paths},
        "artifact_hashes": {relative(path): digest(path) for path in sorted(ARTIFACTS.rglob("*")) if path.is_file()},
        "scope": "Bounded three-run measurement repair on unchanged C003 compiler/runtime. Differential horizon execution and independent raw arithmetic/classifier checks; not another compiler conformance campaign, individual callback tail bound, causal affinity proof, cross-backend ranking or new optimizer performance result. Instrument admission and benefit classifications remain separate from execution success."}
    (OUT / "validation.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"status": record["status"], "runs": 3, "same_pinned_processor": selected_cpu,
                      "measured_batch_intervals": record["measured_batch_intervals"],
                      "measured_checked_callbacks": record["measured_checked_callbacks"],
                      "measured_source_frames": record["measured_source_frames"]}, indent=2))


if __name__ == "__main__":
    main()
