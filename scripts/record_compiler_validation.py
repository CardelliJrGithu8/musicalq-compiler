from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/research/compiler-review-2026-10-01/compiler-evidence"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def main():
    if (OUT / "validation.json").exists():
        raise SystemExit("C002 execution evidence is frozen. Record current development with scripts/record_development_validation.py instead of overwriting the historical snapshot.")
    OUT.mkdir(parents=True, exist_ok=True)
    llvm = Path("C:/Program Files/LLVM/bin")
    versions = {}
    for name, executable in [("rustc", "rustc"), ("cargo", "cargo")] + [
        (name, str(llvm / f"{name}.exe"))
        for name in ["clang", "lld-link", "llvm-objdump", "llvm-readobj"]
    ]:
        result = subprocess.run([executable, "--version"], cwd=ROOT, capture_output=True, text=True)
        assert result.returncode == 0, (name, result.stderr)
        versions[name] = result.stdout.strip()
    command = ["cargo", "test", "--release", "--offline", "--locked", "--", "--test-threads=1"]
    started = time.time()
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    log = result.stdout + result.stderr
    (OUT / "cargo-test.log").write_text(log, encoding="utf-8", newline="\n")
    paths = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "rust-toolchain.toml"]
    paths += sorted((ROOT / "src").glob("*.rs"))
    paths += sorted((ROOT / "tests").glob("*.rs"))
    paths += sorted((ROOT / "examples").glob("*.aud"))
    paths += [Path(__file__).resolve(), ROOT / "scripts/env.ps1"]
    artifacts = sorted((ROOT / "artifacts/conformance").rglob("*"))
    evidence = {
        "schema": 1, "date": "2026-10-01", "command": command,
        "platform": platform.platform(), "architecture": platform.machine(),
        "tool_versions": versions, "exit_code": result.returncode,
        "elapsed_seconds_for_test_run_not_benchmark": round(time.time() - started, 3),
        "expected_integration_tests": 8,
        "expected_result_seen": "test result: ok. 8 passed; 0 failed" in log,
        "source_hashes": {p.relative_to(ROOT).as_posix(): digest(p) for p in paths},
        "artifact_hashes": {p.relative_to(ROOT).as_posix(): digest(p) for p in artifacts if p.is_file()},
        "log_sha256": digest(OUT / "cargo-test.log"),
        "scope": "Executed Windows x64 scalar kernel subset on this machine, native and LLVM O0/O3. Selected differential and analytical cases, encoder bytes and processing-thread Rust allocator checks. Not an exhaustive semantic proof, independent frontend oracle, public event/module ABI, plugin/DAW integration, cross-platform validation, benchmark, or hard real-time guarantee.",
    }
    (OUT / "validation.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in evidence.items() if k not in {"source_hashes", "artifact_hashes", "tool_versions"}}, indent=2))
    if result.returncode or not evidence["expected_result_seen"]:
        print(log)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
