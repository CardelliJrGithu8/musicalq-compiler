"""One bounded root-owned C019 reporting campaign; preserve numbered failures."""
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION
from record_c017 import normalized_object

OUT = ROOT / "docs/development/C019/evidence"
ART = ROOT / "artifacts/development-C019"
PREVIOUS = ROOT / "docs/development/C018/evidence/validation.json"
PREVIOUS_SHA = "5421920f964d0ea86f8cb9763be2517d9b13bb1d96cc25367acc295827193e47"
STATUS = "SELECTED_PUBLIC_OBJECT_DIAGNOSTICS_PASS"
EXPECTED_TESTS = 116


def controls():
    old = "artifacts/development-C018/attempt-01/regression"
    return [
        {"name":"lifecycle-memset", "base":"artifacts/development-C015/attempt-02/regression/public-ssa/poly/ssa-O3-ordinary/public-llvm", "context":344, "rejected":True},
        {"name":"probe-ordinary", "base":"artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-ordinary/public-llvm", "context":344, "rejected":True},
        {"name":"probe-events", "base":"artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-events/public-llvm", "context":376, "rejected":True},
        {"name":"accepted-ordinary", "base":old+"/public-pointer-lifetimes/poly/recompute-O0-ordinary/public-llvm", "context":344, "rejected":False},
        {"name":"accepted-events", "base":old+"/public-pointer-lifetimes/poly/recompute-O0-events/public-llvm", "context":376, "rejected":False},
        {"name":"native-events", "base":old+"/public-compact/poly/native-events-O3/public-native", "context":712, "rejected":False},
    ]


def control_hashes():
    paths = []
    for control in controls():
        base = ROOT/control["base"]
        paths.extend(base.with_suffix(suffix) for suffix in [".obj", ".disassembly.txt"])
        if not control["rejected"]: paths.extend(base.with_suffix(suffix) for suffix in [".dll", ".metadata.json"])
        else: assert not base.with_suffix(".dll").exists()
    bound = hashes(paths)
    required = {
        controls()[0]["base"]+".obj":"91b6186607841f24f746f01e791731dcd0aae3b951055a194f50c7da6fdde994",
        controls()[1]["base"]+".obj":"923cfce99ba018764c1aea096138ac48047c141e222d83daf4df2481282f72c8",
        controls()[2]["base"]+".obj":"adcd81d287656c2547c0d3a80e8608b2ac19654d32d5f0dbd5185e86b78b6158",
    }
    assert all(bound[name] == value for name,value in required.items())
    return bound


def source_paths():
    paths = [ROOT/name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md",
        "docs/development/C019/EXPERIMENT.md", "docs/development/C019/CONTRACT_AUDIT.md"]]
    for directory, patterns in [("src",["*.rs"]),("tests",["*.rs"]),("examples",["*.rs","*.aud"]),("scripts",["*.py","*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT/directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json", "C013/poly.aud"]: paths.extend((ROOT/"docs/development").glob(pattern))
    return sorted(set(paths))


def historical_paths():
    return [p for n in range(3,19) for p in (ROOT/f"docs/development/C{n:03}/evidence").rglob("*")
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def check_report(report):
    assert report["schema"] == 1 and report["status"] == "complete" and report["diagnostic_error"] is None
    assert report["stack_source"] == "coff-unwind" and report["machine_instructions_verified"] is False
    assert report["linked_image_admission"] == "not-checked" and report["stack_bound_exclusive"] == 4096
    assert report["disassembly_call_count"] == len(report["calls"])
    assert report["prelink_call_gate"] == ("rejected" if report["calls"] else "passed")
    for frame in report["object_unwind_frames"]:
        assert frame["begin"] < frame["end"] and frame["allocation_bytes"] + frame["push_bytes"] == frame["total_bytes"]
    for call in report["calls"]:
        if call["classification"] in ["stack_probe","helper_call"]:
            assert call["relocation_type"] == 4 and call["evidence"] == "coff-e8-rel32-undefined-external"
            assert (call["symbol"] == "__chkstk") == (call["classification"] == "stack_probe")
        else: assert call["classification"] in ["indirect_call","unresolved_call"] and call["evidence"] == "disassembly-only"


def diagnostic_bindings(regression):
    rows = []
    for path in sorted(regression.rglob("public-*.object-diagnostics.json")):
        base = path.with_name(path.name.removesuffix(".object-diagnostics.json"))
        report = json.loads(path.read_text(encoding="utf-8")); check_report(report)
        obj = base.with_suffix(".obj"); listing = base.with_suffix(".disassembly.txt"); command = base.with_suffix(".commands.txt")
        assert obj.is_file() and listing.is_file() and command.is_file()
        lines = listing.read_text(encoding="utf-8").splitlines()
        assert sum(any(w in ["call","callq"] for w in line.split()) for line in lines) == report["disassembly_call_count"]
        dll = base.with_suffix(".dll")
        if report["calls"]:
            assert not dll.exists() and not any("lld-link" in line and '"/dll"' in line for line in command.read_text(encoding="utf-8").splitlines())
        else:
            assert dll.is_file()
            metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
            assert metadata["actual_maximum_stack_bytes"] == max(f["total_bytes"] for f in report["object_unwind_frames"])
            assert metadata["declared_native_frame"] == report["context_bookkeeping_bytes"]
            assert metadata["actual_maximum_stack_bytes"] < 4096 and metadata["fallback"] is False
        rows.append({"report":relative(path), "sha256":digest(path), "object":relative(obj), "call_count":len(report["calls"]), "accepted":not bool(report["calls"])})
    assert rows and any(r["call_count"] for r in rows) and any(r["accepted"] and r["object"].endswith("public-native.obj") for r in rows)
    # Each prior compiler-produced public metadata path must acquire a sidecar.
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); prefix = previous["test_artifact_root"]+"/"
    for name in previous["artifact_hashes"]:
        if name.startswith(prefix) and Path(name).name in ["public-llvm.metadata.json","public-native.metadata.json"]:
            stem = regression/name.removeprefix(prefix)
            assert stem.with_name(stem.name.removesuffix(".metadata.json")+".object-diagnostics.json").is_file(), name
    return rows


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C019"
    review = OUT.parent/"INDEPENDENT_REVIEW.md"
    assert "C019_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    assert digest(PREVIOUS) == PREVIOUS_SHA
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    bound_controls = control_hashes()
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
        assert tool_hashes == previous["tool_hashes"], "LLVM tool bytes differ from the C018 control toolchain"
        assert all(Path(shutil.which(name)).resolve() == (llvm/f"{name}.exe").resolve() for name in ["clang","lld-link","llvm-objdump","llvm-readobj"])
        versions = {name:run([llvm/f"{name}.exe","--version"], "version-"+name).strip() for name in ["clang","lld-link"]}
        assert all("22.1.8" in value for value in versions.values())
        write_new(attempt/"pre-execution-tools.json", {"hashes":tool_hashes,"versions":versions})
        run([sys.executable,"scripts/validate_c018.py","--historical","--require-independent-review"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc","--example","inspect_public_object"],"cargo-build")
        for source in [ROOT/"target/release/audioc.exe",ROOT/"target/release/examples/inspect_public_object.exe"]:
            target = art/"compiler"/source.name; target.parent.mkdir(exist_ok=True); shutil.copyfile(source,target); executables[relative(target)] = digest(target)
        output = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(output); assert sum(counts) == EXPECTED_TESTS, counts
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
        reports = diagnostic_bindings(art/"regression")
        inspected = []
        dest = art/"inspections"; dest.mkdir()
        for control in controls():
            base = ROOT/control["base"]; path = dest/(control["name"]+".json")
            run([art/"compiler/inspect_public_object.exe",base.with_suffix(".obj"),base.with_suffix(".disassembly.txt"),str(control["context"]),path],"inspect-"+control["name"])
            report = json.loads(path.read_text(encoding="utf-8")); check_report(report)
            assert bool(report["calls"]) == control["rejected"] and report["context_bookkeeping_bytes"] == control["context"]
            if control["rejected"]:
                test_path = art/"regression/public-object-diagnostics"/(control["name"]+".object-diagnostics.json")
                assert path.read_bytes() == test_path.read_bytes()
            else:
                metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
                assert max(f["total_bytes"] for f in report["object_unwind_frames"]) == metadata["actual_maximum_stack_bytes"]
            current = art/"regression"/control["base"].removeprefix(prefix) if control["base"].startswith(prefix) else None
            if current is not None:
                assert path.read_bytes() == current.with_suffix(".object-diagnostics.json").read_bytes()
                assert normalized_object(base.with_suffix(".obj")) == normalized_object(current.with_suffix(".obj"))
            inspected.append({**control,"report":relative(path),"sha256":digest(path)})
        check_hashes(frozen); check_hashes(historical); check_hashes(executables); check_hashes(bound_controls)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/"CODEX HANDOFF.md") == digest(handoff)
        assert all(digest(Path(name)) == value for name,value in tool_hashes.items()), "Tool bytes changed during execution"
        record = {"schema":1,"decision":"C019","date":"2026-10-07","status":STATUS,
            "base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "source_hashes":frozen,"source_archive":archive,"historical_evidence_hashes":historical,
            "incoming_handoff":{"path":relative(handoff),"sha256":digest(handoff)},"attempt":relative(attempt),
            "predecessor":{"path":relative(PREVIOUS),"sha256":PREVIOUS_SHA},"test_artifact_root":relative(art/"regression"),
            "control_hashes":bound_controls,"release_tests_total":EXPECTED_TESTS,"release_test_group_counts":counts,
            "legacy_generated_byte_bindings":inherited,"unchanged_public_emission_bindings":emitted,
            "diagnostic_bindings":reports,"inspections":inspected,"commands":commands,"executables":executables,
            "tool_hashes":tool_hashes,"tool_versions":versions,"frontend_revision":FRONTEND_REVISION,
            "diagnostic_only":True,"default_changed":False,"admission_changed":False,"fallback":False,
            "artifact_hashes":hashes(p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"),
            "audio_runtime_performance_measured":False,"compile_time_measured":False}
        write_new(OUT/"validation.json", record); write_new(attempt/"status.json", {"status":STATUS})
        print(json.dumps({"status":STATUS,"tests":EXPECTED_TESTS,"inherited_equal":len(inherited),"reports":len(reports),"inspections":len(inspected)}),flush=True)
    except Exception as error:
        write_new(attempt/"status.json", {"status":"REJECTED_RETAINED","error":str(error),"commands":commands,
            "source_hashes":frozen,"source_archive":archive,"retained_artifacts":hashes(p for p in art.rglob("*") if p.is_file())})
        raise


if __name__ == "__main__": main()
