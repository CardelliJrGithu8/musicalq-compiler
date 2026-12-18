"""One root-owned frozen C018 campaign; imports only read-only helpers."""
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION
from record_c014 import descriptor_constants

OUT = ROOT / "docs/development/C018/evidence"
ART = ROOT / "artifacts/development-C018"
PREVIOUS = ROOT / "docs/development/C017/evidence/validation.json"
PREVIOUS_SHA = "b2d39ac7836887816b5995e848a027e7d026dbfeea8421e3e187e01a43b06c48"
STATUS = "SELECTED_PUBLIC_LLVM_POINTER_LIFETIMES_PASS"
CONTROL = ROOT / "docs/development/C016/evidence/validation.json"
CONTROL_SHA = "56718b885d274bb3fdf5824234b263ba456562a5cc647c3da8bfc12403fb505c"


def control_bindings():
    assert digest(CONTROL) == CONTROL_SHA
    record = json.loads(CONTROL.read_text(encoding="utf-8"))
    root = ROOT/record["test_artifact_root"]/"public-literals"
    paths = [root/case/f"interned-{suffix}.ll" for case in ["short","payload","poly"] for suffix in ["ordinary","events"]]
    paths.extend(root/case/"descriptor.bin" for case in ["short","payload","poly"])
    paths.append(root/"poly/reference.json")
    paths.extend(root/case/f"interned-O3-{suffix}/public-llvm.{ext}" for case in ["short","payload","poly"] for suffix in ["ordinary","events"] for ext in ["obj","dll"])
    paths.extend(root/"poly"/f"interned-O0-{suffix}/public-llvm.{ext}" for suffix in ["ordinary","events"] for ext in ["obj","disassembly.txt"])
    bound = {relative(p):record["artifact_hashes"][relative(p)] for p in paths}
    check_hashes(bound)
    bound[relative(CONTROL)] = CONTROL_SHA
    return bound


def source_paths():
    paths = [ROOT/name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
        "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md", "docs/development/C018/EXPERIMENT.md",
        "docs/development/C018/CONTRACT_AUDIT.md", "docs/development/C018/held-out.md", "docs/development/C013/poly.aud"]]
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]), ("examples", ["*.rs", "*.aud"]), ("scripts", ["*.py", "*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT/directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json"]: paths.extend((ROOT/"docs/development").glob(pattern))
    control = json.loads((ROOT/"docs/development/C016/evidence/validation.json").read_text(encoding="utf-8"))
    directory = ROOT/control["test_artifact_root"]/"public-literals"
    paths.extend(directory/case/f"interned-{suffix}.ll" for case in ["short","payload","poly"] for suffix in ["ordinary","events"])
    paths.append(directory/"poly/reference.json")
    return sorted(set(paths))


def historical_paths():
    return [p for n in range(3,18) for p in (ROOT/f"docs/development/C{n:03}/evidence").rglob("*")
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def expected_ir(before, states):
    for slot in range(states):
        old = f"  %next{slot} = load i32, ptr %ctx{slot}, align 4\n  store i32 %next{slot}, ptr %pub{slot}, align 4\n"
        new = f"  %copy_ctx{slot} = getelementptr i32, ptr %context, i64 {slot}\n  %copy_pub{slot} = getelementptr i32, ptr %state, i64 {4+slot}\n  %next{slot} = load i32, ptr %copy_ctx{slot}, align 4\n  store i32 %next{slot}, ptr %copy_pub{slot}, align 4\n"
        assert old in before
        before = before.replace(old, new)
    return before


def pointer_bindings(regression, read_source=None):
    control_bindings()
    if read_source is None: read_source = lambda name:(ROOT/name).read_bytes()
    root = regression/"public-pointer-lifetimes"
    objects = []; dlls = []; shapes = {}; pairs = []
    c016 = json.loads((ROOT/"docs/development/C016/evidence/validation.json").read_text(encoding="utf-8"))
    for case in ["short", "payload", "poly"]:
        directory = root/case
        _, identity = descriptor_constants(directory/"descriptor.bin")
        shapes[case] = identity
        control_root = ROOT/c016["test_artifact_root"]/"public-literals"/case
        assert (directory/"descriptor.bin").read_bytes() == (control_root/"descriptor.bin").read_bytes()
        for events in [False, True]:
            suffix = "events" if events else "ordinary"
            before = directory/f"baseline-{suffix}.ll"
            after = directory/f"recompute-{suffix}.ll"
            assert before.read_bytes() == (control_root/f"interned-{suffix}.ll").read_bytes()
            assert expected_ir(before.read_text(encoding="utf-8"), identity["state_words"]) == after.read_text(encoding="utf-8")
            assert after.read_text(encoding="utf-8").count(f'  %context = alloca [{identity["state_words"]+2} x i32], align 16\n') == (2 if events else 1)
            pairs.append({"case":case,"events":events,"baseline":relative(before),"baseline_sha256":digest(before),
                "candidate":relative(after),"candidate_sha256":digest(after),"whole_ir_copy_out_only":True})
            for opt in [0,3]:
                base = directory/f"recompute-O{opt}-{suffix}"/"public-llvm"
                obj = base.with_suffix(".obj"); dll = base.with_suffix(".dll")
                assert base.with_suffix(".ll").read_bytes() == after.read_bytes()
                assert base.with_suffix(".descriptor.bin").read_bytes() == (directory/"descriptor.bin").read_bytes()
                metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
                assert metadata["public_storage"] == "ssa" and metadata["llvm_literals"] == "interned"
                assert metadata["public_llvm_recompute_pointers"] is True and metadata["fallback"] is False
                assert metadata["context_words"] == identity["state_words"]+2 and metadata["llvm_opt"] == opt
                assert metadata["event_extension"] == events and metadata["actual_maximum_stack_bytes"] < 4096
                objects.append(relative(obj)); dlls.append(relative(dll))
        if case in ["short", "poly"]:
            fixture = "docs/development/C014/held-out.aud" if case == "short" else "docs/development/C013/poly.aud"
            assert (directory/"source.aud").read_bytes() == read_source(fixture)
    assert shapes["poly"]["values"] == 2049 and shapes["poly"]["state_words"] == 64 and shapes["poly"]["parameter_words"] == 37
    cli = root/"cli-short"/"public-llvm"
    for suffix in [".dll", ".ll", ".descriptor.bin", ".metadata.json"]:
        assert cli.with_suffix(suffix).read_bytes() == (root/"short/recompute-O3-events/public-llvm").with_suffix(suffix).read_bytes()
    objects.append(relative(cli.with_suffix(".obj"))); dlls.append(relative(cli.with_suffix(".dll")))
    assert len(objects) == len(dlls) == 13
    assert set(objects) == {relative(p) for p in root.rglob("*.obj")}
    assert set(dlls) == {relative(p) for p in root.rglob("*.dll")}
    return {"candidate_objects":objects,"candidate_dlls":dlls,"identities":shapes,"ir_pairs":pairs}


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C018"
    review = ROOT/"docs/development/C018/INDEPENDENT_REVIEW.md"
    assert "C018_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    assert digest(PREVIOUS) == PREVIOUS_SHA
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    controls = control_bindings()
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
    commands = []; executable = {}
    def run(argv, name):
        result = subprocess.run([str(x) for x in argv],cwd=ROOT,env=env,capture_output=True,text=True)
        log = attempt/f"{name}.log"; log.write_text(result.stdout+result.stderr,encoding="utf-8")
        commands.append({"argv":[str(x) for x in argv],"exit_code":result.returncode,"log":relative(log),"sha256":digest(log)})
        assert result.returncode == 0, f"Retained failure: {relative(log)}"
        print(f"PASS {name}",flush=True); return result.stdout+result.stderr
    try:
        run([sys.executable,"scripts/validate_c017.py","--historical","--require-independent-review"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc"],"cargo-build")
        target = art/"compiler/audioc.exe"; target.parent.mkdir(); shutil.copyfile(ROOT/"target/release/audioc.exe",target)
        executable = {relative(target):digest(target)}
        output = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(output); assert sum(counts) == 109, counts
        prefix = previous["test_artifact_root"]+"/"
        expected = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and Path(n).suffix in [".bin",".dll"]}
        assert Counter(Path(n).suffix for n in expected) == {".bin":567,".dll":351}
        inherited = []
        for name,value in expected.items():
            path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value, name
            inherited.append({"path":relative(path),"previous_path":name,"sha256":value})
        bindings = pointer_bindings(art/"regression")
        check_hashes(frozen); check_hashes(historical); check_hashes(executable); check_hashes(controls)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/"CODEX HANDOFF.md") == digest(handoff)
        llvm = Path(os.environ.get("MUSICALQ_LLVM_BIN","C:/Program Files/LLVM/bin"))
        tools = {str(llvm/f"{name}.exe"):digest(llvm/f"{name}.exe") for name in ["clang","lld-link","llvm-objdump","llvm-readobj"]}
        versions = {name:subprocess.check_output([str(llvm/f"{name}.exe"),"--version"],text=True).strip() for name in ["clang","lld-link"]}
        assert all("22.1.8" in value for value in versions.values())
        record = {"schema":1,"decision":"C018","date":"2026-10-07","status":STATUS,
            "base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "source_hashes":frozen,"source_archive":archive,"historical_evidence_hashes":historical,
            "incoming_handoff":{"path":relative(handoff),"sha256":digest(handoff)},"attempt":relative(attempt),
            "predecessor":{"path":relative(PREVIOUS),"sha256":PREVIOUS_SHA},"test_artifact_root":relative(art/"regression"),
            "control_hashes":controls,
            "release_tests_total":109,"release_test_group_counts":counts,"legacy_generated_byte_bindings":inherited,
            "pointer_artifact_bindings":bindings,"commands":commands,"executables":executable,
            "tool_hashes":tools,"tool_versions":versions,"frontend_revision":FRONTEND_REVISION,
            "default_changed":False,"fallback":False,"public_storage":"ssa","llvm_literals":"interned","recompute_copy_pointers":True,
            "artifact_hashes":hashes(p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"),
            "audio_runtime_performance_measured":False,"compile_time_measured":False}
        write_new(OUT/"validation.json", record); write_new(attempt/"status.json", {"status":STATUS})
        print(json.dumps({"status":STATUS,"tests":109,"inherited_equal":len(inherited),"candidate_dlls":13}),flush=True)
    except Exception as error:
        write_new(attempt/"status.json", {"status":"REJECTED_RETAINED","error":str(error),"commands":commands,
            "source_hashes":frozen,"source_archive":archive,"retained_artifacts":hashes(p for p in art.rglob("*") if p.is_file())})
        raise


if __name__ == "__main__": main()
