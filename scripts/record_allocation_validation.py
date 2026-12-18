from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C005/evidence"
ARTIFACTS = ROOT / "artifacts/development-C005"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def relative(path):
    return path.relative_to(ROOT).as_posix()


def source_paths():
    paths = [ROOT / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/env.ps1",
             "scripts/record_allocation_validation.py", "scripts/validate_allocation_validation.py",
             "scripts/evidence_integrity.py", "scripts/validate_development.py", "scripts/validate_batch_validation.py",
             "scripts/record_development_validation.py",
             "docs/development/C005/EXPERIMENT.md", "docs/development/C005/held-out.aud", "docs/development/C005/held-out.json"]]
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]), ("examples", ["*.aud", "*.rs"])]:
        for pattern in patterns:
            paths.extend(sorted((ROOT / directory).rglob(pattern)))
    return sorted(set(paths))


def verify_held_out_data():
    manifest_path = ROOT / "docs/development/C005/held-out.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    data_path = ROOT / "tests/fixtures/held_out_data.rs"
    text = data_path.read_text(encoding="utf-8")
    assert digest(ROOT / manifest["source_path"]) == manifest["source_sha256"]
    assert f'pub const SOURCE_SHA256: &str = "{manifest["source_sha256"]}";' in text
    assert f'pub const MANIFEST_SHA256: &str = "{digest(manifest_path)}";' in text
    def array(name):
        match = re.search(rf"pub const {name}:.*?=\s*\[(.*?)\];", text, flags=re.S)
        assert match, name
        return [int(value, 0) for value in re.findall(r"0x[0-9a-fA-F]+|\b\d+\b", match[1])]
    for name, key in [("INPUT", "input_bits"), ("OUTPUT", "expected_output_bits"),
                      ("INITIAL_STATE", "initial_state_bits"), ("INITIAL_PARAMETERS", "initial_parameter_bits"),
                      ("FINAL_PARAMETERS", "expected_final_parameter_bits")]:
        assert array(name) == [int(value, 16) for value in manifest[key]], name
    assert array("STATES") == [int(value, 16) for state in manifest["expected_state_bits_after_each_frame"] for value in state]
    assert array("PARTITIONS") == manifest["partition_frames"]
    assert array("EVENTS") == [value for event in manifest["ordered_events"]
                               for value in [event["absolute_frame"], event["parameter"], int(event["value_bits"], 16)]]
    return {"status": "FROZEN_SOURCE_MANIFEST_AND_ALL_RUST_DATA_ARRAYS_MATCH", "manifest_sha256": digest(manifest_path),
            "rust_data_sha256": digest(data_path), "frames": manifest["frames"], "events": len(manifest["ordered_events"]),
            "partitions": len(manifest["partition_frames"]), "scope": "Independent transcription/binding check, not oracle derivation or native execution"}


def inspect_allocations():
    records = []
    for path in sorted(ARTIFACTS.rglob("*.allocation.json")):
        if any(part.startswith("failure-") for part in path.parts):
            continue
        report = json.loads(path.read_text(encoding="utf-8"))
        base = path.parent / path.name.removesuffix(".allocation.json")
        metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
        assert metadata["backend"] == "native-allocated" and metadata["fallback"] is False
        assert report["values"] == metadata["plan_values"] <= 16384
        assert report["value_registers"] == 4 and report["reserved_registers"] == ["xmm4", "xmm5"]
        assert report["register_requests"] <= report["values"] + report["use_occurrences"]
        assert report["register_candidates_examined"] <= 4 * report["register_requests"]
        assert report["scratch_reads"] == report["spill_reloads"]
        assert report["scratch_writes"] == report["spill_stores"] == len(report["spill_values"])
        assert len(set(report["spill_values"])) == len(report["spill_values"])
        assert all(0 <= value < report["values"] for value in report["spill_values"])
        lower = 4 * metadata["state_words"]
        upper = lower + 4 * metadata["plan_values"]
        assembly = base.with_suffix(".s").read_text(encoding="utf-8")
        bodies = assembly.split(".globl mq_process_v1")
        assert len(bodies) == 2
        counts = []
        for body in bodies:
            reads = writes = 0
            for line in body.splitlines():
                match = re.search(r"dword ptr \[rcx \+ (\d+)\]", line)
                if not match or not lower <= int(match[1]) < upper:
                    continue
                assert line.strip().startswith("movss "), line
                if line.strip().startswith("movss dword ptr"):
                    writes += 1
                else:
                    reads += 1
            assert (reads, writes) == (report["scratch_reads"], report["scratch_writes"]), relative(path)
            counts.append({"scratch_reads": reads, "scratch_writes": writes})
        records.append({"report": relative(path), "report_sha256": digest(path),
                        "independently_counted_tick_and_block": counts,
                        "peak_live_values": report["peak_live_values"], "spill_values": report["spill_values"]})
    assert records, "No generated allocation reports to inspect"
    return records


def main():
    assert not (OUT / "validation.json").exists(), "Refusing to overwrite completed C005 evidence"
    assert (OUT / "historical-executables.json").is_file(), "Archive prior executables before the first build"
    attempt_number = 1 + len(list(OUT.glob("attempt-*")))
    attempt = OUT / f"attempt-{attempt_number:02}"
    attempt.mkdir(parents=True)
    environment = os.environ.copy()
    environment["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(ARTIFACTS / "regression")
    frozen = {relative(path): digest(path) for path in source_paths()}
    historical = {relative(path): digest(path) for folder in [ROOT / "docs/development/C003/evidence", ROOT / "docs/development/C004/evidence"]
                  for path in sorted(folder.rglob("*")) if path.is_file()}
    (attempt / "pre-execution-hashes.json").write_text(json.dumps(frozen, indent=2) + "\n", encoding="utf-8")
    commands = []

    def run(command, name):
        started = time.perf_counter()
        result = subprocess.run([str(value) for value in command], cwd=ROOT, env=environment, capture_output=True, text=True)
        output = result.stdout + result.stderr
        log = attempt / f"{name}.log"
        log.write_text(output, encoding="utf-8", newline="\n")
        record = {"command": [str(value) for value in command], "exit_code": result.returncode,
                  "wall_seconds": time.perf_counter() - started, "log": relative(log), "log_sha256": digest(log)}
        commands.append(record)
        if result.returncode:
            raise RuntimeError(f"Command rejected ({result.returncode}); retained {relative(log)}\n{output}")
        return record, output

    try:
        held_out_binding = verify_held_out_data()
        run(["python", "scripts/validate_development.py", "--historical"], "historical-C003-before")
        run(["python", "scripts/validate_batch_validation.py", "--historical"], "historical-C004-before")
        tests, test_log = run(["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"], "cargo-test-release")
        counts = [int(value) for value in re.findall(r"test result: ok\. (\d+) passed; 0 failed", test_log) if int(value)]
        assert sorted(counts) == [4, 6, 8, 13], counts
        print("Correctness gate: 6 encoder/allocation units + 8 allocation + 13 processing + 4 boundary tests passed", flush=True)
        build, _ = run(["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc"], "cargo-build-cli")
        cli = []
        wavs = []
        for backend, opt in [("native", 3), ("native-allocated", 3), ("llvm", 0), ("llvm", 3)]:
            for kernel in ["tick", "block"]:
                name = f"{backend}{opt}-{kernel}"
                directory = ARTIFACTS / "cli" / name
                command, output = run([ROOT / "target/release/audioc.exe", "render", "examples/decay.aud", "--backend", backend,
                                      "--llvm-opt", opt, "--kernel", kernel, "--seconds", "0.01", "--out", directory], f"cli-{name}")
                assert "480 frames" in output
                cli.append(command)
                wavs.append(directory / f"{backend}.wav")
        wav = wavs[0].read_bytes()
        assert len(wav) == 44 + 480 * 4 and all(path.read_bytes() == wav for path in wavs)
        inspections = inspect_allocations()
        run(["python", "scripts/validate_development.py", "--historical"], "historical-C003-after")
        run(["python", "scripts/validate_batch_validation.py", "--historical"], "historical-C004-after")
        assert all(digest(ROOT / path) == expected for path, expected in frozen.items()), "Executed source/protocol changed during validation"
        assert all(digest(ROOT / path) == expected for path, expected in historical.items()), "Prior evidence was altered"
        versions = {}
        for name in ["rustc", "cargo", "clang", "lld-link"]:
            executable = name if name in ["rustc", "cargo"] else str(Path("C:/Program Files/LLVM/bin") / f"{name}.exe")
            versions[name] = subprocess.run([executable, "--version"], cwd=ROOT, env=environment, capture_output=True, text=True, check=True).stdout.strip()
        record = {"schema": 1, "decision": "C005", "date": "2026-10-02", "status": "SELECTED_CORRECTNESS_PASS_PERFORMANCE_UNMEASURED",
                  "base_commit": subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip(),
                  "platform": platform.platform(), "architecture": platform.machine(), "tool_versions": versions,
                  "attempt": relative(attempt), "pre_execution_freeze": relative(attempt / "pre-execution-hashes.json"),
                  "test_artifact_root": relative(ARTIFACTS / "regression"), "commands": commands,
                  "passing_tests": {"encoder_and_allocation_units": 6, "allocation_integration": 8, "processing_integration": 13, "module_boundary": 4},
                  "release_tests_total": 31, "tests": tests, "release_build": build,
                  "cli": {"runs": cli, "frames_each": 480, "all_eight_wav_byte_equal": True, "wav_hashes": {relative(path): digest(path) for path in wavs}},
                  "allocation_static_inspections": inspections, "source_hashes": frozen,
                  "held_out_data_binding": held_out_binding,
                  "historical_evidence_hashes": historical,
                  "artifact_hashes": {relative(path): digest(path) for path in sorted(ARTIFACTS.rglob("*")) if path.is_file()},
                  "release_executable_hashes": {relative(ROOT / "target/release/audioc.exe"): digest(ROOT / "target/release/audioc.exe")},
                  "performance_measured": False,
                  "scope": "Actual generated Windows x64 scratch/allocated native and LLVM O0/O3 tick/block execution, analytical pressure and frozen rational held-out oracle, selected numerical/event/ABI behavior. Opt-in compiler prototype only; no speedup, full frontend proof, aud_* compatibility, DAW/KEEL, cross-platform or hard-realtime proof."}
        (OUT / "validation.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
        (attempt / "status.json").write_text(json.dumps({"status": record["status"], "commands": commands}, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({"status": record["status"], "tests": 31, "cli_wav_equality": True,
                          "allocation_reports_independently_counted": len(inspections), "performance_measured": False}, indent=2))
    except Exception as error:
        failure = ARTIFACTS / f"failure-{attempt_number:02}"
        assert not failure.exists()
        failure.mkdir(parents=True)
        for path in sorted(ARTIFACTS.iterdir()):
            if path == failure or path.name.startswith("failure-") or path.name == "historical-executables":
                continue
            if path.is_dir():
                shutil.copytree(path, failure / path.name)
            else:
                shutil.copyfile(path, failure / path.name)
        for path in source_paths():
            destination = failure / "source" / relative(path)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, destination)
        (attempt / "status.json").write_text(json.dumps({"status": "REJECTED_RETAINED", "error": str(error), "commands": commands,
            "retained_failure_artifacts": {relative(path): digest(path) for path in sorted(failure.rglob("*")) if path.is_file()}}, indent=2) + "\n", encoding="utf-8")
        raise


if __name__ == "__main__":
    main()
