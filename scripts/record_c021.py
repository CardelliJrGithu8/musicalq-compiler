"""Root-owned C021 offline dependency campaign; preserve every frozen attempt."""
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION
from record_c020 import diagnostic_bindings, lifecycle_bindings

OUT = ROOT / "docs/development/C021/evidence"
ART = ROOT / "artifacts/development-C021"
PREVIOUS = ROOT / "docs/development/C020/evidence/validation.json"
PREVIOUS_SHA = "305773156c7b971d7cece96dae44042a4b92f4cde1bf639994118222b40d6418"
STATUS = "SELECTED_OFFLINE_DEPENDENCY_ANALYSIS_PASS"
EXPECTED_TESTS = 126


def source_paths():
    paths = [ROOT/name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md",
        "docs/development/C021/EXPERIMENT.md", "docs/development/C021/CONTRACT_AUDIT.md", "docs/development/C021/ANALYSIS_DESIGN.md", "docs/development/C021/evidence/independent_reader.py"]]
    for directory, patterns in [("src",["*.rs"]),("tests",["*.rs"]),("examples",["*.rs","*.aud"]),("scripts",["*.py","*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT/directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json", "C013/poly.aud"]: paths.extend((ROOT/"docs/development").glob(pattern))
    return sorted(set(paths))


def historical_paths():
    return [p for n in range(3,21) for p in (ROOT/f"docs/development/C{n:03}/evidence").rglob("*")
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def binary_controls(previous):
    expected = {row["path"]:row["sha256"] for row in previous["legacy_generated_byte_bindings"]}
    for row in previous["diagnostic_bindings"]:
        if row["accepted"]:
            for suffix in [".dll", ".bin"]:
                path = (ROOT/row["object"]).with_suffix(suffix)
                if path.is_file(): expected[relative(path)] = previous["artifact_hashes"][relative(path)]
    assert len(expected) == 955 and Counter(Path(n).suffix for n in expected) == {".bin":587,".dll":368}
    return expected


def emission_controls(previous):
    prefix = previous["test_artifact_root"]+"/"
    result = {n:v for n,v in previous["artifact_hashes"].items() if n.startswith(prefix) and Path(n).name.startswith("public-")
        and n.endswith((".ll",".descriptor.bin",".metadata.json")) and not n.endswith(".optimized.ll")}
    assert len(result) == 187
    return result


def check_analysis(report):
    assert report["schema"] == 1 and report["analysis"] == "scalar-dependencies" and report["language_revision"] == FRONTEND_REVISION
    assert report["scheduling_permission"] == "none" and report["plan_modified"] is False
    assert report["written_states"] == sorted(set(report["written_states"]))
    rows = report["values"]; assert rows and len(rows) <= 16384
    counts = Counter()
    for i,row in enumerate(rows):
        assert row["value"] == i and row["type"] in ["f32","bool","i32"]
        assert all(type(row[k]) is bool for k in ["input","sample_rate","local_strict_fp","local_storage_read","strict_fp_dependency"])
        for key in ["parameters","states"]:
            assert row[key] == sorted(set(row[key])) and all(type(x) is int and 0 <= x < 1024 for x in row[key])
        scope = "sample" if row["input"] or row["states"] else "event-interval" if row["sample_rate"] or row["parameters"] else "static"
        assert row["scope"] == scope and (not row["local_strict_fp"] or row["strict_fp_dependency"])
        counts[scope.replace('-','_')] += 1
    assert report["scope_counts"] == {name:counts[name] for name in ["static","event_interval","sample"]}


def analysis_bindings(regression):
    rows = []
    for name in ["handwritten","slot-boundaries","conservative-states","source","raw-words"]:
        directory = regression/"invariants"/name; path = directory/"analysis.json"
        report = json.loads(path.read_text(encoding="utf-8")); check_analysis(report)
        rows.append({"path":relative(path),"sha256":digest(path),"plan":relative(directory/"plan.txt"),
            "descriptor":relative(directory/"descriptor.bin"),"values":len(report["values"]),"scope_counts":report["scope_counts"]})
        assert all((directory/n).is_file() for n in ["plan.txt","descriptor.bin"])
    assert rows[0]["values"] == 27 and rows[1]["values"] == 16384 and rows[2]["values"] == 6 and rows[4]["values"] == 4
    return rows


def artifact_paths():
    return [p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"]


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C021"
    review = OUT.parent/"INDEPENDENT_REVIEW.md"
    assert "C021_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    assert digest(PREVIOUS) == PREVIOUS_SHA
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    expected_binaries = binary_controls(previous); expected_emissions = emission_controls(previous)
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
    commands = []; executables = {}; requests = []
    def run(argv, name, expected=0, environment=None):
        result = subprocess.run([str(x) for x in argv],cwd=ROOT,env=environment or env,capture_output=True,text=True)
        log = attempt/f"{name}.log"; log.write_text(result.stdout+result.stderr,encoding="utf-8")
        commands.append({"argv":[str(x) for x in argv],"exit_code":result.returncode,"expected_exit_code":expected,"log":relative(log),"sha256":digest(log)})
        assert result.returncode == expected, f"Retained unexpected outcome: {relative(log)}"
        print(f"PASS {name}",flush=True); return result
    try:
        llvm = Path(os.environ.get("MUSICALQ_LLVM_BIN","C:/Program Files/LLVM/bin"))
        tool_hashes = {str(llvm/f"{name}.exe"):digest(llvm/f"{name}.exe") for name in ["clang","lld-link","llvm-objdump","llvm-readobj"]}
        assert tool_hashes == previous["tool_hashes"]
        assert all(Path(shutil.which(name)).resolve() == (llvm/f"{name}.exe").resolve() for name in ["clang","lld-link","llvm-objdump","llvm-readobj"])
        versions = {name:run([llvm/f"{name}.exe","--version"], "version-"+name).stdout.strip() for name in ["clang","lld-link"]}
        assert all("22.1.8" in value for value in versions.values())
        write_new(attempt/"pre-execution-tools.json", {"hashes":tool_hashes,"versions":versions})
        run([sys.executable,"scripts/validate_c020.py","--historical","--require-independent-review"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc"],"cargo-build")
        source = ROOT/"target/release/audioc.exe"; target = art/"compiler/audioc.exe"
        target.parent.mkdir(); shutil.copyfile(source,target); executables[relative(target)] = digest(target)
        result = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(result.stdout+result.stderr); assert sum(counts) == EXPECTED_TESTS, counts
        assert digest(source) == digest(target)
        prefix = previous["test_artifact_root"]+"/"; inherited = []; emitted = []
        for expected,mapping in [(expected_binaries,inherited),(expected_emissions,emitted)]:
            for name,value in expected.items():
                assert name.startswith(prefix); path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value, name
                mapping.append({"path":relative(path),"previous_path":name,"sha256":value})
        reports = diagnostic_bindings(art/"regression"); assert len(reports) == 70
        lifecycle = lifecycle_bindings(art/"regression"); assert len(lifecycle) == 371
        analyses = analysis_bindings(art/"regression")
        cli_env = env.copy(); missing_tools = art/"llvm-tools-must-not-exist"; assert not missing_tools.exists()
        cli_env["MUSICALQ_LLVM_BIN"] = str(missing_tools)
        cases = [("analyze-gain","analyze",ROOT/"examples/gain.aud",0,["--processor","Gain"],None),
            ("inspect-gain","inspect",ROOT/"examples/gain.aud",0,["--processor","Gain"],None),
            ("analyze-poly","analyze",ROOT/"docs/development/C013/poly.aud",0,[],None),
            ("inspect-poly","inspect",ROOT/"docs/development/C013/poly.aud",0,[],None),
            ("invalid-source","analyze",None,1,[],"processor malformed"),
            ("invalid-policy","analyze",None,1,["--llvm-literals","interned"],None),
            ("invalid-public","analyze",ROOT/"examples/gain.aud",1,["--abi","public"],None)]
        for name,command,input_path,status,flags,literal in cases:
            dest = art/"cli"/name; dest.mkdir(parents=True)
            saved_input = dest/"input.aud"
            if input_path is not None: shutil.copyfile(input_path,saved_input)
            elif literal is not None: saved_input.write_text(literal,encoding="utf-8")
            else: (dest/"source-absent.txt").write_text("input path absent before request\n",encoding="utf-8")
            forbidden = art/"cli-output-must-not-exist"/name; assert not forbidden.exists()
            argv = [target,command,saved_input,"--out",forbidden,*flags]
            index = len(commands); result = run(argv,"cli-"+name,status,cli_env)
            stdout = dest/"stdout.txt"; stderr = dest/"stderr.txt"
            stdout.write_text(result.stdout,encoding="utf-8"); stderr.write_text(result.stderr,encoding="utf-8")
            assert not forbidden.exists() and not missing_tools.exists()
            if status == 0:
                assert not result.stderr
                if command == "analyze": check_analysis(json.loads(result.stdout))
            else:
                assert not result.stdout and result.stderr.startswith("error:")
                if name == "invalid-policy": assert "requires internal llvm build/render" in result.stderr and "input.aud" not in result.stderr
                if name == "invalid-public": assert "--abi public currently requires build" in result.stderr
            requests.append({"name":name,"command_index":index,"stdout":{"path":relative(stdout),"sha256":digest(stdout)},
                "stderr":{"path":relative(stderr),"sha256":digest(stderr)},"input":{"path":relative(saved_input),"sha256":digest(saved_input)} if saved_input.exists() else None,
                "out_directory":relative(forbidden),"tool_directory":relative(missing_tools),"expected_exit_code":status})
        check_hashes(frozen); check_hashes(historical); check_hashes(executables)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/"CODEX HANDOFF.md") == digest(handoff)
        assert digest(source) == digest(target) and all(digest(Path(n)) == v for n,v in tool_hashes.items())
        record = {"schema":1,"decision":"C021","date":"2026-10-07","status":STATUS,
            "base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "source_hashes":frozen,"source_archive":archive,"historical_evidence_hashes":historical,
            "incoming_handoff":{"path":relative(handoff),"sha256":digest(handoff)},"attempt":relative(attempt),
            "predecessor":{"path":relative(PREVIOUS),"sha256":PREVIOUS_SHA},"test_artifact_root":relative(art/"regression"),
            "release_tests_total":EXPECTED_TESTS,"release_test_group_counts":counts,"legacy_generated_byte_bindings":inherited,
            "unchanged_public_emission_bindings":emitted,"diagnostic_bindings":reports,"lifecycle_bindings":lifecycle,
            "analysis_bindings":analyses,"analysis_requests":requests,"commands":commands,"executables":executables,
            "tool_hashes":tool_hashes,"tool_versions":versions,"frontend_revision":FRONTEND_REVISION,
            "analysis_only":True,"plan_modified":False,"default_changed":False,"admission_changed":False,"fallback":False,
            "artifact_hashes":hashes(artifact_paths()),"audio_runtime_performance_measured":False,"compile_time_measured":False}
        write_new(OUT/"validation.json", record); write_new(attempt/"status.json", {"status":STATUS})
        print(json.dumps({"status":STATUS,"tests":EXPECTED_TESTS,"inherited_equal":len(inherited),"emissions":len(emitted),"analyses":len(analyses),"cli_requests":len(requests)}),flush=True)
    except Exception as error:
        write_new(attempt/"status.json", {"status":"REJECTED_RETAINED","error":str(error),"commands":commands,
            "source_hashes":frozen,"source_archive":archive,"retained_artifacts":hashes(p for p in art.rglob("*") if p.is_file())})
        raise


if __name__ == "__main__": main()
