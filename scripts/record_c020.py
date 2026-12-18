"""Root-owned C020 lifecycle campaign; freeze and retain every numbered attempt."""
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION
from record_c019 import diagnostic_bindings

OUT = ROOT / "docs/development/C020/evidence"
ART = ROOT / "artifacts/development-C020"
PREVIOUS = ROOT / "docs/development/C019/evidence/validation.json"
PREVIOUS_SHA = "211e3b0f586b1e71cedab33f773c3347b962916da6c3a9987e2c7f462863b64d"
STATUS = "SELECTED_EXACT_OUTPUT_REUSE_PASS"
EXPECTED_TESTS = 122


def source_paths():
    paths = [ROOT/name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md",
        "docs/development/C020/EXPERIMENT.md", "docs/development/C020/CONTRACT_AUDIT.md", "docs/development/C020/evidence/independent_reader.py"]]
    for directory, patterns in [("src",["*.rs"]),("tests",["*.rs"]),("examples",["*.rs","*.aud"]),("scripts",["*.py","*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT/directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json", "C013/poly.aud"]: paths.extend((ROOT/"docs/development").glob(pattern))
    return sorted(set(paths))


def historical_paths():
    return [p for n in range(3,20) for p in (ROOT/f"docs/development/C{n:03}/evidence").rglob("*")
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def lifecycle_bindings(regression):
    rows = []
    for path in sorted(regression.rglob("result.json")):
        if path.parent.parent.parent.name != ".musicalq-history": continue
        row = json.loads(path.read_text(encoding="utf-8"))
        assert row["schema"] == 1 and row["scope"] == "compiler-artifact"
        assert row["status"] in ["accepted", "rejected"]
        assert row["phase"] in ["preparation", "emission", "finalize"]
        assert row["attempt"] > 0 and isinstance(row["cleanup_complete"],bool) and isinstance(row["root_started"],bool)
        assert path.parent.name == f'attempt-{row["attempt"]:06}' and path.parent.parent.name == row["stem"]
        root = path.parent.parent.parent.parent
        assert root/row["history"] == path.parent
        if row["status"] == "accepted":
            assert row["phase"] == "finalize" and row["error"] is None and row["cleanup_complete"] and row["root_started"]
        else: assert isinstance(row["error"],str) and row["error"]
        rows.append({"path":relative(path),"sha256":digest(path),"status":row["status"],"phase":row["phase"],
            "stem":row["stem"],"attempt":row["attempt"],"cleanup_complete":row["cleanup_complete"]})
    assert rows and any(r["status"] == "rejected" for r in rows) and any(not r["cleanup_complete"] for r in rows)
    return rows


def artifact_paths():
    return [p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"]


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C020"
    review = OUT.parent/"INDEPENDENT_REVIEW.md"
    assert "C020_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    assert digest(PREVIOUS) == PREVIOUS_SHA
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    number = max([int(p.name[8:]) for base in [OUT,ART] for p in base.glob("attempt-*")]+[0])+1
    attempt = OUT/f"attempt-{number:02}"; art = ART/f"attempt-{number:02}"
    attempt.mkdir(parents=True); art.mkdir(parents=True)
    snapshot = attempt/"pre-execution-review.md"; shutil.copyfile(review,snapshot)
    frozen = hashes(source_paths()+[snapshot]); archive = {}
    for name,value in frozen.items():
        target = art/"sources"/name; target.parent.mkdir(parents=True,exist_ok=True); shutil.copyfile(ROOT/name,target)
        assert digest(target) == value; archive[name] = {"path":relative(target),"sha256":value}
    write_new(attempt/"pre-execution-hashes.json", frozen)
    historical = hashes(historical_paths())
    handoff = art/"incoming-handoff.md"; shutil.copyfile(ROOT/"CODEX HANDOFF.md",handoff)
    env = os.environ.copy(); env["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(art/"regression")
    commands = []; executables = {}
    def run(argv, name):
        result = subprocess.run([str(x) for x in argv],cwd=ROOT,env=env,capture_output=True,text=True)
        log = attempt/f"{name}.log"; log.write_text(result.stdout+result.stderr,encoding="utf-8")
        commands.append({"argv":[str(x) for x in argv],"exit_code":result.returncode,"log":relative(log),"sha256":digest(log)})
        assert result.returncode == 0, f"Retained failure: {relative(log)}"
        print(f"PASS {name}",flush=True); return result.stdout+result.stderr
    try:
        llvm = Path(os.environ.get("MUSICALQ_LLVM_BIN","C:/Program Files/LLVM/bin"))
        tool_hashes = {str(llvm/f"{name}.exe"):digest(llvm/f"{name}.exe") for name in ["clang","lld-link","llvm-objdump","llvm-readobj"]}
        assert tool_hashes == previous["tool_hashes"], "LLVM tool bytes differ from the C019 control toolchain"
        assert all(Path(shutil.which(name)).resolve() == (llvm/f"{name}.exe").resolve() for name in ["clang","lld-link","llvm-objdump","llvm-readobj"])
        versions = {name:run([llvm/f"{name}.exe","--version"], "version-"+name).strip() for name in ["clang","lld-link"]}
        assert all("22.1.8" in value for value in versions.values())
        write_new(attempt/"pre-execution-tools.json", {"hashes":tool_hashes,"versions":versions})
        run([sys.executable,"scripts/validate_c019.py","--historical","--require-independent-review"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc"],"cargo-build")
        source = ROOT/"target/release/audioc.exe"; target = art/"compiler/audioc.exe"
        target.parent.mkdir(); shutil.copyfile(source,target); executables[relative(target)] = digest(target)
        output = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(output); assert sum(counts) == EXPECTED_TESTS, counts
        assert digest(source) == digest(target), "Actual CLI differs from its frozen producing copy"
        prefix = previous["test_artifact_root"]+"/"
        expected = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and Path(n).suffix in [".bin",".dll"]}
        assert Counter(Path(n).suffix for n in expected) == {".bin":585,".dll":364}
        inherited = []
        for name,value in expected.items():
            path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value, name
            inherited.append({"path":relative(path),"previous_path":name,"sha256":value})
        emitted = []
        for name,value in previous["artifact_hashes"].items():
            if name.startswith(prefix) and Path(name).name.startswith("public-") and name.endswith((".ll",".descriptor.bin",".metadata.json")) and not name.endswith(".optimized.ll"):
                path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value, name
                emitted.append({"path":relative(path),"previous_path":name,"sha256":value})
        assert len(emitted) == 175
        reports = diagnostic_bindings(art/"regression")
        lifecycle = lifecycle_bindings(art/"regression")
        check_hashes(frozen); check_hashes(historical); check_hashes(executables)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/"CODEX HANDOFF.md") == digest(handoff)
        assert all(digest(Path(name)) == value for name,value in tool_hashes.items()), "Tool bytes changed during execution"
        record = {"schema":1,"decision":"C020","date":"2026-10-07","status":STATUS,
            "base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "source_hashes":frozen,"source_archive":archive,"historical_evidence_hashes":historical,
            "incoming_handoff":{"path":relative(handoff),"sha256":digest(handoff)},"attempt":relative(attempt),
            "predecessor":{"path":relative(PREVIOUS),"sha256":PREVIOUS_SHA},"test_artifact_root":relative(art/"regression"),
            "release_tests_total":EXPECTED_TESTS,"release_test_group_counts":counts,
            "legacy_generated_byte_bindings":inherited,"unchanged_public_emission_bindings":emitted,
            "diagnostic_bindings":reports,"lifecycle_bindings":lifecycle,"commands":commands,"executables":executables,
            "tool_hashes":tool_hashes,"tool_versions":versions,"frontend_revision":FRONTEND_REVISION,
            "lifecycle_only":True,"default_changed":False,"admission_changed":False,"fallback":False,
            "artifact_hashes":hashes(artifact_paths()),"audio_runtime_performance_measured":False,"compile_time_measured":False}
        write_new(OUT/"validation.json", record); write_new(attempt/"status.json", {"status":STATUS})
        print(json.dumps({"status":STATUS,"tests":EXPECTED_TESTS,"inherited_equal":len(inherited),"reports":len(reports),"lifecycle_receipts":len(lifecycle)}),flush=True)
    except Exception as error:
        write_new(attempt/"status.json", {"status":"REJECTED_RETAINED","error":str(error),"commands":commands,
            "source_hashes":frozen,"source_archive":archive,"retained_artifacts":hashes(p for p in art.rglob("*") if p.is_file())})
        raise


if __name__ == "__main__": main()
