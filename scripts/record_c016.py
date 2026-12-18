"""Root-owned C016 campaign; imported binding helpers never execute generated code."""
from collections import Counter
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys

from record_c015 import (ROOT, digest, relative, hashes, check_hashes, test_groups,
    ssa_artifact_bindings, FRONTEND_REVISION, BUILD, TESTS, write_new)
from record_c014 import descriptor_constants
from record_c013 import verify_held_out_data

OUT = ROOT / "docs/development/C016/evidence"
ARTIFACTS = ROOT / "artifacts/development-C016"
PREVIOUS = ROOT / "docs/development/C015/evidence/validation.json"
PREVIOUS_SHA256 = "2b891e7abce29dbb8ebad364181955595634d1e3de9787b966467d13f7ae4aeb"
STATUS = "SELECTED_PUBLIC_LLVM_SSA_LITERAL_INTERNING_PASS"
REVIEW_MARKER = "C016_SOURCE_PROTOCOL_ACCEPTED"
FINAL_REVIEW_MARKER = "C016_INDEPENDENT_RETAINED_DATA_REVIEW_PASS"
EXPECTED_TESTS = 103
EXPECTED_INHERITED = {".bin": 536, ".dll": 330}
KEYS = [0,0x80000000,1,0x80000001,0x007fffff,0x807fffff,0x00800000,0x80800000,
    0x3f800000,0x33800000,0x3f000000,0x7fc01234,0x7fc05678,0x7f801234,0xffc01234]
ARITHMETIC = [0x3f800000,0,0x80000000,0,0x80000000]
PAYLOAD_OUTPUT = [0x80000000,1,0x80000001,0x7fc01234,0x7fc05678,0x7f801234,0xffc01234,0]
PAYLOAD_EVENTS = [[0,0,0],[0,0,0x80000000],[1,0,1],[2,0,0x80000001],[3,0,0x3f000000],
    [3,0,0x7fc01234],[4,0,0x7fc05678],[5,0,0x7f801234],[6,0,0xffc01234],[7,0,0]]


def source_paths():
    paths = [ROOT / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
        "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md", "docs/development/C016/EXPERIMENT.md",
        "docs/development/C016/CONTRACT_AUDIT.md", "docs/development/C016/held-out.md", "docs/development/C013/poly.aud"]]
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]),
        ("examples", ["*.rs", "*.aud"]), ("scripts", ["*.py", "*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT / directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json"]:
        paths.extend((ROOT / "docs/development").glob(pattern))
    paths.extend(OUT.glob("attempt-*/ROOT_CAUSE.md"))
    return sorted(set(paths))


def historical_paths():
    return [path for number in range(3,16)
        for path in (ROOT / f"docs/development/C{number:03}/evidence").rglob("*")
        if path.is_file() and "__pycache__" not in path.parts and path.suffix != ".pyc"]


def predecessor():
    assert digest(PREVIOUS) == PREVIOUS_SHA256
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8"))
    assert previous["status"] == "SELECTED_PUBLIC_LLVM_SSA_STORAGE_PASS"
    check_hashes(previous["artifact_hashes"])
    cli = previous["attempt_compiler_executable"]
    assert digest(ROOT / cli["path"]) == cli["sha256"]
    return previous


def legacy_module_bindings(regression):
    previous = predecessor(); prefix = previous["test_artifact_root"] + "/"
    expected = {name:value for name,value in previous["artifact_hashes"].items()
        if name.startswith(prefix) and Path(name).suffix in EXPECTED_INHERITED}
    assert Counter(Path(name).suffix for name in expected) == EXPECTED_INHERITED
    bindings = []
    for name, expected_hash in sorted(expected.items()):
        path = regression / name.removeprefix(prefix)
        assert digest(path) == expected_hash, f"Inherited whole bytes changed: {relative(path)}"
        bindings.append({"current_path":relative(path), "previous_path":name, "sha256":expected_hash})
    return bindings


def literal_ir_pair(legacy, interned, constants, identity, events):
    before = legacy.read_text(encoding="utf-8"); after = interned.read_text(encoding="utf-8")
    first = {}; representative = {}; kept = []; duplicates = []
    for index, word in constants:
        if word not in first: first[word] = index; kept.append((index,word))
        else: duplicates.append((index,word))
        representative[index] = first[word]
    pattern = r'  %literal(\d+) = bitcast i32 (\d+) to float\n  %v\1 = call float asm sideeffect "", "=x,0,~\{memory\}"\(float %literal\1\) strictfp\n'
    setup, body = before.split("  br label %loop\n",1)
    actual = [(int(m[1]),int(m[2])) for m in re.finditer(pattern,setup)]
    assert actual == constants and len(first) < len(constants)
    actual_after = [(int(m[1]),int(m[2])) for m in re.finditer(pattern,after.split("  br label %loop\n",1)[0])]
    assert actual_after == kept
    def remove(match):
        return match[0] if first[int(match[2])] == int(match[1]) else ""
    setup = re.sub(pattern,remove,setup)
    body = re.sub(r"%v(\d+)\b",lambda m:f"%v{representative.get(int(m[1]),int(m[1]))}",body)
    assert setup + "  br label %loop\n" + body == after, "Non-literal change in complete public IR"
    assert after.count('"no-builtin-memset"') == 2 and "@mq_tick_v1" not in after
    assert after.count(f'  %context = alloca [{identity["state_words"]+2} x i32], align 16\n') == (2 if events else 1)
    return {"legacy_ir":relative(legacy),"legacy_ir_sha256":digest(legacy),
        "interned_ir":relative(interned),"interned_ir_sha256":digest(interned),"events":events,
        "occurrences":[list(item) for item in constants],"representatives":[list(item) for item in kept],
        "removed_duplicate_setups":len(duplicates),"complete_ir_literal_only_conservation":True}


def literal_artifact_bindings(regression, read_source=None):
    if read_source is None: read_source = lambda name:(ROOT/name).read_bytes()
    root = regression / "public-literals"
    previous = predecessor()
    old_regression = ROOT / previous["test_artifact_root"]
    held = verify_held_out_data(read_source)
    sources = {"short":read_source("docs/development/C014/held-out.aud"),
        "poly":read_source("docs/development/C013/poly.aud")}
    ordered, matrices, identities, specifications = [], [], {}, {}
    for case in ["short","payload","poly"]:
        directory = root/case
        if case in sources: assert (directory/"source.aud").read_bytes() == sources[case]
        else: assert not (directory/"source.aud").exists()
        assert (directory/"program.txt").is_file() and (directory/"plan.txt").is_file()
        constants, identity = descriptor_constants(directory/"descriptor.bin"); identities[case] = identity
        proof = json.loads((directory/"ir-proof.json").read_text(encoding="utf-8"))
        assert proof["literal_occurrences"] == [list(item) for item in constants]
        assert proof["state_words"] == identity["state_words"]
        assert proof["physical_context_words"] == identity["state_words"]+2
        assert proof["saved_mode_offset"] == identity["state_words"]*4
        assert proof["mode_offset"] == identity["state_words"]*4+4
        assert proof["llvm_literals"] == "interned"
        for events in [False,True]:
            suffix = "events" if events else "ordinary"
            if case in sources:
                control_name = f"public-ssa/{case}/ssa-O3-{suffix}/public-llvm.ll"
                control = regression/control_name; old_control = old_regression/control_name
                assert (directory/f"legacy-{suffix}.ll").read_bytes() == control.read_bytes() == old_control.read_bytes()
                assert digest(old_control) == previous["artifact_hashes"][relative(old_control)]
            pair = literal_ir_pair(directory/f"legacy-{suffix}.ll",directory/f"interned-{suffix}.ll",constants,identity,events)
            assert pair["representatives"] == proof["literal_representatives"]; ordered.append({"case":case,**pair})
        if case == "payload":
            spec = json.loads((directory/"payload-spec.json").read_text(encoding="utf-8"))
            assert spec["key_words"] == KEYS and spec["literal_words"] == KEYS+list(reversed(KEYS))
            assert spec["arithmetic_words"] == ARITHMETIC and spec["parameter_output_words"] == PAYLOAD_OUTPUT
            assert spec["events"] == PAYLOAD_EVENTS and spec["initial_state_words"] == [0]*36
            assert spec["initial_parameter_words"] == [0x80000000]
            assert [spec[key] for key in ["nodes","state_words","parameter_words","physical_context_words"]] == [36,36,1,38]
            assert [word for _,word in constants] == spec["literal_words"]
            assert [identity[key] for key in ["values","state_words","parameter_words","context_words"]] == [36,36,1,74]
            specifications[case] = {"path":relative(directory/"payload-spec.json"),"sha256":digest(directory/"payload-spec.json"),"record":spec}
        if case == "poly":
            assert [identity[key] for key in ["values","state_words","parameter_words","context_words"]] == [2049,64,37,2115]
            assert len(constants) == 361 and len(proof["literal_representatives"]) == 4
        results_path = directory/"build-results.json"; outcomes = json.loads(results_path.read_text(encoding="utf-8"))
        assert {(row["opt"],row["events"]) for row in outcomes} == {(opt,events) for opt in [0,3] for events in [False,True]} and len(outcomes)==4
        for row in outcomes:
            opt,events = row["opt"],row["events"]; suffix = "events" if events else "ordinary"
            base = directory/f"interned-O{opt}-{suffix}/public-llvm"
            assert row["storage"] == "ssa" and row["literal_policy"] == "interned"
            assert base.with_suffix(".ll").read_bytes() == (directory/f"interned-{suffix}.ll").read_bytes()
            assert base.with_suffix(".descriptor.bin").read_bytes() == (directory/"descriptor.bin").read_bytes()
            commands = base.with_suffix(".commands.txt").read_text(encoding="utf-8")
            assert "22.1.8" in commands and f"-O{opt}" in commands
            assert base.with_suffix(".obj").is_file() and base.with_suffix(".disassembly.txt").is_file()
            assert row["status"] in ["accepted","rejected"]
            if row["status"] == "rejected":
                assert case == "poly" and opt == 0
                assert row["error"] == "public module contains a helper call or stack probe; emission rejected"
                assert row["dll"] is None and not base.with_suffix(".dll").exists()
                assert not base.with_suffix(".metadata.json").exists() and not base.with_suffix(".headers.txt").exists()
            else:
                assert row["error"] is None and Path(row["dll"]).samefile(base.with_suffix(".dll"))
                metadata = json.loads(base.with_suffix(".metadata.json").read_text(encoding="utf-8"))
                assert metadata["backend"] == "llvm" and metadata["llvm_opt"] == opt and metadata["fallback"] is False
                assert metadata["language_revision"] == FRONTEND_REVISION and metadata["event_extension"] is events
                assert metadata["abi"] == ("aud-v1-eight-exports" if events else "aud-v1-six-exports")
                assert metadata["public_storage"] == "ssa" and metadata["llvm_literals"] == "interned"
                assert metadata["literal_scope"] == "public-ssa-block-only-exact-u32-first-occurrence"
                assert metadata["context_words"] == identity["state_words"]+2 and metadata["legacy_context_words"] == identity["context_words"]
                assert metadata["public_state_bytes"] == proof["public_state_bytes"] and metadata["layout_fingerprint"] == proof["fingerprint"]
                assert metadata["numerical_policy"] == "strict-f32-ftz-daz-full-mxcsr-restore"
                assert isinstance(metadata["actual_maximum_stack_bytes"],int) and 0<=metadata["actual_maximum_stack_bytes"]<4096
                assert not re.search(r"\bcallq?\b",base.with_suffix(".disassembly.txt").read_text(encoding="utf-8"))
                assert "Import {" not in base.with_suffix(".headers.txt").read_text(encoding="utf-8")
                assert "/nodefaultlib" in commands and "/timestamp:0" in commands
            matrices.append({"case":case,**row,"descriptor":identity,"results_path":relative(results_path),"results_sha256":digest(results_path)})
    provenance = root/"short/source-provenance.json"
    assert json.loads(provenance.read_text(encoding="utf-8")) == {
        "source_sha256":sha256(sources["short"]).hexdigest(),
        "original_source_sha256":sha256(read_source("docs/development/C013/held-out.aud")).hexdigest(),
        "oracle_manifest_sha256":sha256(read_source("docs/development/C013/held-out.json")).hexdigest(),
        "oracle":"unchanged independent C013 dyadic table","transform":"exact C014 eight half/double-pair reduction"}
    reference = root/"poly/reference.json"; data = json.loads(reference.read_text(encoding="utf-8"))
    assert data["oracle"] == "Plan reference differential, not an independent numerical oracle"
    assert [row["sample_rate"] for row in data["rates"]] == [8000,48000,192000]
    for row in data["rates"]:
        assert len(row["output_words"]) == len(row["state_words"]) == len(row["parameter_words"]) == 16
        assert all(len(words)==64 for words in row["state_words"]) and all(len(words)==37 for words in row["parameter_words"])
    cli = root/"cli-short"; command_path=cli/"cli-command.json"
    item=json.loads(command_path.read_text(encoding="utf-8")); command=item["command"]
    assert item["exit_code"]==0 and len(command)==17 and command[1]=="build"
    assert Path(command[0]).samefile(ROOT/"target/release/audioc.exe")
    assert Path(command[2]).samefile(ROOT/"docs/development/C014/held-out.aud") and Path(command[-1]).samefile(cli)
    assert command[3:-1]==["--abi","public","--public-events","on","--public-storage","ssa","--llvm-literals","interned","--backend","llvm","--llvm-opt","3","--out"]
    equality={}
    for extension in ["dll","ll","descriptor.bin","metadata.json"]:
        path=cli/f"public-llvm.{extension}"
        assert path.read_bytes()==(root/f"short/interned-O3-events/public-llvm.{extension}").read_bytes(); equality[extension]=digest(path)
    rejections=[]
    for name in ["legacy","compact","native","allocated","internal-ssa","check","inspect","render","invalid-policy","invalid-opt","missing-policy"]:
        path=cli/f"cli-rejected-{name}.json"; rejected=json.loads(path.read_text(encoding="utf-8"))
        assert rejected["exit_code"]!=0 and Path(rejected["command"][0]).samefile(ROOT/"target/release/audioc.exe")
        destination=root/f"cli-rejected-{name}"
        assert Path(rejected["command"][rejected["command"].index("--out")+1]).resolve()==destination.resolve() and not destination.exists()
        rejections.append({"case":name,"path":relative(path),"sha256":digest(path),"log_sha256":digest(path.with_suffix(".log")),"record":rejected})
    objects={relative(root/f"{case}/interned-O{opt}-{suffix}/public-llvm.obj") for case in ["short","payload","poly"] for opt in [0,3] for suffix in ["ordinary","events"]}
    objects.add(relative(cli/"public-llvm.obj"))
    dlls={relative(root/f"{row['case']}/interned-O{row['opt']}-{'events' if row['events'] else 'ordinary'}/public-llvm.dll") for row in matrices if row["status"]=="accepted"}
    dlls.add(relative(cli/"public-llvm.dll"))
    assert len(objects)==13 and 11<=len(dlls)<=13
    assert objects=={relative(path) for path in root.rglob("*.obj")} and dlls=={relative(path) for path in root.rglob("*.dll")}
    return {"ordered_ir_pairs":ordered,"matrices":matrices,"identities":identities,"payload_specification":specifications["payload"],
        "candidate_objects":sorted(objects),"candidate_dlls":sorted(dlls),"independent_oracle_transcription":held,
        "fresh_provenance_sha256":digest(provenance),"poly_reference_path":relative(reference),"poly_reference_sha256":digest(reference),
        "cli":{"path":relative(command_path),"sha256":digest(command_path),"log_sha256":digest(cli/"cli-command.log"),"record":item},
        "cli_api_equal_sha256":equality,"cli_rejections":rejections}


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C016"
    review=ROOT/"docs/development/C016/INDEPENDENT_REVIEW.md"
    assert REVIEW_MARKER in review.read_text(encoding="utf-8")
    numbers=[int(path.name[8:]) for base in [OUT,ARTIFACTS] for path in base.glob("attempt-*") if re.fullmatch(r"attempt-\d+",path.name)]
    number=max(numbers+[0])+1; attempt=OUT/f"attempt-{number:02}"; artifact_root=ARTIFACTS/f"attempt-{number:02}"
    attempt.mkdir(parents=True); artifact_root.mkdir(parents=True)
    snapshot=attempt/"pre-execution-review.md"; shutil.copyfile(review,snapshot)
    frozen=hashes(source_paths()+[snapshot]); archives={}
    for name,expected in frozen.items():
        target=artifact_root/"pre-execution-sources"/name; target.parent.mkdir(parents=True,exist_ok=True); shutil.copyfile(ROOT/name,target)
        assert digest(target)==expected; archives[name]={"path":relative(target),"sha256":expected}
    freeze_path=attempt/"pre-execution-hashes.json"; write_new(freeze_path,frozen)
    historical=hashes(historical_paths())
    prior=hashes(path for directory in OUT.glob("attempt-*") if directory!=attempt for path in directory.rglob("*") if path.is_file())
    handoff=ROOT/"CODEX HANDOFF.md"; handoff_copy=artifact_root/"incoming-handoff.md"; shutil.copyfile(handoff,handoff_copy)
    handoff_binding={"path":relative(handoff_copy),"sha256":digest(handoff_copy)}
    environment=os.environ.copy(); environment["MUSICALQ_TEST_ARTIFACT_ROOT"]=str(artifact_root/"regression")
    commands=[]; compiler_copy=None
    def run(command,name):
        result=subprocess.run(command,cwd=ROOT,env=environment,capture_output=True,text=True); output=result.stdout+result.stderr
        log=attempt/f"{name}.log"
        with log.open("x",encoding="utf-8",newline="\n") as stream: stream.write(output)
        item={"command":command,"exit_code":result.returncode,"log":relative(log),"log_sha256":digest(log)}; commands.append(item)
        assert result.returncode==0, f"Rejected command; retained {relative(log)}\n{output}"
        print(f"PASS {name}",flush=True); return item,output
    try:
        previous=predecessor()
        old_gate,_=run([sys.executable,"scripts/validate_c015.py","--historical","--require-machine-audit"],"predecessor-retained-validation")
        build,_=run(BUILD,"cargo-build-release-cli")
        compiler_copy=artifact_root/"compiler/audioc.exe"; compiler_copy.parent.mkdir(parents=True); shutil.copyfile(ROOT/"target/release/audioc.exe",compiler_copy)
        executable={"target/release/audioc.exe":digest(compiler_copy)}; check_hashes(executable)
        tests,output=run(TESTS,"cargo-test-release"); counts=test_groups(output)
        assert sum(counts)==EXPECTED_TESTS and sorted(counts)==sorted(previous["release_test_group_counts"]+[4]),counts
        regression=artifact_root/"regression"
        legacy=legacy_module_bindings(regression); controls=ssa_artifact_bindings(regression); candidate=literal_artifact_bindings(regression)
        check_hashes(frozen); check_hashes(historical); check_hashes(prior); check_hashes(executable)
        assert hashes(source_paths()+[snapshot])==frozen and hashes(historical_paths())==historical
        assert digest(handoff)==handoff_binding["sha256"]
        versions={name:subprocess.check_output([name,"--version"],cwd=ROOT,env=environment,text=True).strip() for name in ["rustc","cargo","clang","lld-link"]}
        assert all("22.1.8" in versions[name] for name in ["clang","lld-link"]) and all("1.90.0" in versions[name] for name in ["rustc","cargo"])
        record={"schema":1,"decision":"C016","date":"2026-10-06","status":STATUS,
            "base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "platform":platform.platform(),"architecture":platform.machine(),"tool_versions":versions,
            "attempt":relative(attempt),"pre_execution_freeze":relative(freeze_path),"pre_execution_review":relative(snapshot),
            "pre_execution_source_archive":archives,"source_hashes":frozen,"historical_evidence_hashes":historical,"prior_attempt_hashes":prior,
            "predecessor_record":{"path":relative(PREVIOUS),"sha256":digest(PREVIOUS)},"predecessor_compiler_executable":previous["attempt_compiler_executable"],
            "predecessor_validation":old_gate,"incoming_handoff":handoff_binding,"test_artifact_root":relative(regression),
            "release_test_group_counts":counts,"release_tests_total":EXPECTED_TESTS,"commands":commands,"build":build,"tests":tests,
            "legacy_generated_byte_bindings":legacy,"ssa_control_bindings":controls,"literal_artifact_bindings":candidate,
            "artifact_hashes":hashes(path for path in ARTIFACTS.rglob("*") if path.is_file()),"release_executable_hashes":executable,
            "attempt_compiler_executable":{"path":relative(compiler_copy),"sha256":digest(compiler_copy)},
            "frontend_revision":FRONTEND_REVISION,"public_storage":"ssa","llvm_literals":"interned",
            "performance_measured":False,"production_changed":True,"fallback":False,
            "scope":"103 release tests, 866 inherited complete binaries and selected public SSA literal witnesses. Final machine/independent gates remain separate; no timing/DAW/exhaustive/cross-platform claim."}
        write_new(OUT/"validation.json",record); write_new(attempt/"status.json",{"status":STATUS,"commands":commands})
        print(json.dumps({"status":STATUS,"tests":EXPECTED_TESTS,"legacy_equal":len(legacy),"ordered_ir_pairs":len(candidate["ordered_ir_pairs"]),"performance_measured":False},indent=2))
    except Exception as error:
        failure={"status":"REJECTED_RETAINED","error":str(error),"commands":commands,"pre_execution_source_archive":archives,
            "frozen_source_hashes":frozen,"post_failure_source_hashes":hashes(path for path in source_paths()+[snapshot] if path.is_file()),
            "retained_artifacts":hashes(path for path in artifact_root.rglob("*") if path.is_file())}
        if compiler_copy is not None and compiler_copy.is_file(): failure["attempt_compiler_executable"]={"path":relative(compiler_copy),"sha256":digest(compiler_copy)}
        write_new(attempt/"status.json",failure); raise


if __name__=="__main__": main()
