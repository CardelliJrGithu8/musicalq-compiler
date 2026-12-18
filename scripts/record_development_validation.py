from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C003/evidence"
ARTIFACTS = ROOT / "artifacts/development-C003"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def run(command, filename):
    started = time.perf_counter()
    result = subprocess.run([str(value) for value in command], cwd=ROOT, capture_output=True, text=True)
    text = result.stdout + result.stderr
    (OUT / filename).write_text(text, encoding="utf-8", newline="\n")
    if result.returncode:
        raise RuntimeError(f"Command failed ({result.returncode}); preserved {filename}\n{text}")
    return {"command": [str(value) for value in command], "exit_code": result.returncode,
            "wall_seconds": time.perf_counter() - started, "log": str((OUT / filename).relative_to(ROOT)),
            "log_sha256": digest(OUT / filename)}, text


def main():
    assert not (OUT / "validation.json").exists(), "C003 is a frozen execution record; use a new decision folder"
    OUT.mkdir(parents=True, exist_ok=True)
    versions = {}
    for name in ["rustc", "cargo", "clang", "lld-link", "llvm-objdump", "llvm-readobj"]:
        executable = name if name in ["rustc", "cargo"] else str(Path("C:/Program Files/LLVM/bin") / f"{name}.exe")
        result = subprocess.run([executable, "--version"], cwd=ROOT, capture_output=True, text=True, check=True)
        versions[name] = result.stdout.strip()
    tests, log = run(["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"], "cargo-test-release.log")
    for count in [3, 13, 4]:
        assert f"test result: ok. {count} passed; 0 failed" in log, count
    print("Conformance gate: 3 encoder units + 13 processing tests + 4 module boundary tests passed", flush=True)
    build, _ = run(["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc", "--example", "block_benchmark"], "cargo-build-release.log")
    cli_records = []
    wav_files = []
    for backend, opt in [("native", 3), ("llvm", 0), ("llvm", 3)]:
        for kernel in ["tick", "block"]:
            name = f"{backend}{opt}-{kernel}"
            directory = ARTIFACTS / "cli" / name
            record, output = run([ROOT / "target/release/audioc.exe", "render", "examples/decay.aud", "--backend", backend,
                                  "--llvm-opt", opt, "--kernel", kernel, "--seconds", "0.01", "--out", directory], f"cli-{name}.log")
            assert "480 frames" in output
            cli_records.append(record)
            wav_files.append(directory / f"{backend}.wav")
    wav = wav_files[0].read_bytes()
    assert len(wav) == 44 + 480 * 4 and all(path.read_bytes() == wav for path in wav_files)
    print("CLI gate: all six 480-frame decay renders byte equal", flush=True)
    benchmark, _ = run([ROOT / "target/release/examples/block_benchmark.exe"], "benchmark.log")
    raw = ARTIFACTS / "benchmark/results.json"
    results = json.loads(raw.read_text(encoding="utf-8"))
    assert len(results["cases"]) == 24
    assert results["pairs_per_round"] == 256 and results["rounds"] == 3
    assert all(len(comparison["samples"]) == 768 for case in results["cases"] for comparison in case["comparisons"])
    source_files = [ROOT / value for value in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/env.ps1"]]
    for directory, pattern in [("src", "*.rs"), ("tests", "*.rs"), ("examples", "*.aud"), ("examples", "*.rs")]:
        source_files.extend(sorted((ROOT / directory).glob(pattern)))
    source_files.append(Path(__file__).resolve())
    retained_raw = OUT / "benchmark-results.json"
    retained_raw.write_bytes(raw.read_bytes())
    historical = ROOT / "docs/research/compiler-review-2026-10-01/compiler-evidence"
    evidence = {
        "schema": 1, "decision": "C003", "date": "2026-10-01", "status": "PASS",
        "platform": platform.platform(), "architecture": platform.machine(), "tool_versions": versions,
        "tests": tests, "passing_tests": {"encoder_units": 3, "processing_integration": 13, "module_boundary": 4},
        "release_build": build, "cli": {"runs": cli_records, "frames_each": 480, "all_six_wav_byte_equal": True,
                                        "wav_hashes": {str(path.relative_to(ROOT)).replace("\\", "/"): digest(path) for path in wav_files}},
        "benchmark": {**benchmark, "raw_sha256": digest(raw), "retained_raw": str(retained_raw.relative_to(ROOT)),
                      "cases": 24, "samples_per_arm_per_comparison": 768, "comparisons_per_case": 3,
                      "scope": "Fresh-state no-event callbacks at 48kHz; timer/order/A-A controls retained; no tail or DAW guarantee. LLVM block change combines SSA with dispatch removal."},
        "source_hashes": {str(path.relative_to(ROOT)).replace("\\", "/"): digest(path) for path in source_files},
        "artifact_hashes": {str(path.relative_to(ROOT)).replace("\\", "/"): digest(path)
                            for path in sorted(ARTIFACTS.rglob("*")) if path.is_file()},
        "historical_C002_record_hashes": {str(path.relative_to(ROOT)).replace("\\", "/"): digest(path)
                                          for path in historical.iterdir() if path.is_file()},
        "scope": "Actual generated Windows x64 native/LLVM O0/O3 modules, selected f32 semantics and module/host contract. Not full aud_* exports, independent frontend proof, hostile-DLL sandbox, DAW/KEEL, cross-platform or hard realtime validation. Source hashes bind the tested working tree; verify them against the final commit."}
    (OUT / "validation.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"status": "PASS", "passing_tests": evidence["passing_tests"], "cli_wav_equality": True,
                      "benchmark_cases": 24, "benchmark_wall_seconds": benchmark["wall_seconds"]}, indent=2))


if __name__ == "__main__":
    main()
