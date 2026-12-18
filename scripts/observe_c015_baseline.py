"""Retain predecessor public-Poly preflight; no candidate compilation."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C015/evidence/baseline"
ARTIFACTS = ROOT / "artifacts/development-C015/baseline"

def binding(path):
    return {"path": path.relative_to(ROOT).as_posix(), "sha256": sha256(path.read_bytes()).hexdigest()}

def main():
    assert not OUT.exists(), "Never overwrite a retained baseline"
    previous = json.loads((ROOT / "docs/development/C014/evidence/validation.json").read_text(encoding="utf-8"))
    cli = ROOT / previous["attempt_compiler_executable"]["path"]
    assert binding(cli) == previous["attempt_compiler_executable"]
    source = ROOT / "docs/development/C013/poly.aud"
    assert sha256(source.read_bytes()).hexdigest() == previous["source_hashes"][source.relative_to(ROOT).as_posix()]
    OUT.mkdir(parents=True); ARTIFACTS.mkdir(parents=True)
    saved_source = OUT / "source.aud"; saved_source.write_bytes(source.read_bytes())
    commands = []
    for opt in [0, 3]:
        for events in ["off", "on"]:
            label = f"llvm-o{opt}-events-{events}"
            destination = ARTIFACTS / label
            assert not destination.exists()
            command = [str(cli), "build", str(saved_source), "--processor", "Poly", "--abi", "public", "--backend", "llvm", "--llvm-opt", str(opt), "--public-events", events, "--out", str(destination)]
            output = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            stdout = OUT / f"{label}.stdout.txt"; stderr = OUT / f"{label}.stderr.txt"
            stdout.write_bytes(output.stdout); stderr.write_bytes(output.stderr)
            commands.append({"command": command, "exit_code": output.returncode, "stdout": binding(stdout), "stderr": binding(stderr),
                "requested_output": {"path": destination.relative_to(ROOT).as_posix(), "absent": not destination.exists()}})
            (OUT / "commands.json").write_text(json.dumps(commands, indent=2)+"\n", encoding="utf-8", newline="\n")
            assert output.returncode != 0 and b"public stack frame 8536 must be below 4096" in output.stderr
            assert not destination.exists(), "Old rejection must precede emission"
    paths = [path for path in OUT.rglob("*") if path.is_file()]
    record = {"status": "ACCEPTED_OLD_COMPILER_ADMISSION_OBSERVATION", "predecessor_cli": binding(cli),
        "bindings": {binding(path)["path"]: binding(path)["sha256"] for path in paths}, "commands": commands,
        "plan": {"values": 2049, "state_words": 64, "parameter_words": 37, "context_words": 2115, "legacy_frame": 8536},
        "scope": "Four unchanged old-CLI public LLVM preflight rejections. No candidate compilation, assembler, DLL load or timing."}
    (OUT / "validation.json").write_text(json.dumps(record, indent=2)+"\n", encoding="utf-8", newline="\n")
    print(json.dumps({"status":record["status"], "observations":len(commands), "legacy_frame":8536}))

if __name__ == "__main__":
    main()
