"""C015 read-only retained-source/data validation; no generated code runs."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess

from record_c015 import (ROOT, OUT, PREVIOUS, PREVIOUS_SHA256, STATUS, REVIEW_MARKER,
    FINAL_REVIEW_MARKER, FRONTEND_REVISION, BUILD, TESTS, EXPECTED_TESTS, EXPECTED_INHERITED,
    PUBLIC_EXPORTS, EVENT_EXPORTS, digest, check_hashes, predecessor,
    legacy_module_bindings, baseline_binding, ssa_artifact_bindings, test_groups)


def machine_binding(record, required):
    path = OUT / "root-machine-check.json"
    if not path.is_file():
        assert not required, "Final delivery requires retained machine/unwind audit"
        return False
    audit = json.loads(path.read_text(encoding="utf-8"))
    assert audit["schema"] == 1 and audit["decision"] == "C015"
    assert audit["status"] == "C015_RETAINED_MACHINE_UNWIND_CHECK_PASS"
    assert audit["execution_record_sha256"] == digest(OUT / "validation.json")
    assert audit["audit_source_sha256"] == record["source_hashes"]["scripts/audit_c015.py"]
    root = ROOT / record["test_artifact_root"] / "public-ssa"
    prefix = root.relative_to(ROOT).as_posix()+"/"
    dlls = {name for name in record["artifact_hashes"] if name.startswith(prefix) and name.endswith(".dll")}
    assert dlls == set(record["ssa_artifact_bindings"]["candidate_dlls"])
    assert 7 <= len(dlls) <= 9
    assert dlls == {path.relative_to(ROOT).as_posix() for path in root.rglob("*.dll")}
    expected, metadata_by_name = set(), {}
    for name in dlls:
        metadata = json.loads((ROOT / name).with_suffix(".metadata.json").read_text(encoding="utf-8"))
        metadata_by_name[name] = metadata
        expected.add((name,"aud_process"))
        if metadata["event_extension"]:
            expected.add((name,"aud_process_events"))
    assert audit["dlls"] == len(dlls)
    assert audit["processing_functions"] == len(audit["entries"]) == len(expected)
    assert 11 <= len(expected) <= 14
    seen = set()
    for entry in audit["entries"]:
        key = entry["path"], entry["process_name"]
        assert key in expected and key not in seen; seen.add(key)
        assert entry["sha256"] == record["artifact_hashes"][entry["path"]] == digest(ROOT / entry["path"])
        metadata = metadata_by_name[entry["path"]]
        assert entry["imports_absent"] is True
        assert set(entry["exports"]) == (EVENT_EXPORTS if metadata["event_extension"] else PUBLIC_EXPORTS)
        assert 0 <= entry["actual_stack_bytes"] < 4096
        assert entry["actual_stack_bytes"] == entry["actual_allocation_bytes"]+entry["pushed_bytes"]
        assert entry["actual_stack_bytes"] <= metadata["actual_maximum_stack_bytes"] < 4096
        assert entry["unwind_matches_actual_instructions"] is True
        assert entry["actual_return_rvas"] and all(isinstance(value,int) for value in entry["actual_return_rvas"])
        if entry.get("leaf_without_pdata"):
            assert entry["actual_stack_bytes"] == 0 and entry["leaf_instruction_count"] > 0
        else:
            assert entry["unwind_operations"] == list(reversed(entry["actual_operations"]))
        decoded = entry["linked_disassembly"]
        assert digest(ROOT / decoded["path"]) == decoded["sha256"]
    assert seen == expected
    assert audit["maximum_actual_processing_frame"] == max(entry["actual_stack_bytes"] for entry in audit["entries"])
    objects = {name for name in record["artifact_hashes"] if name.startswith(prefix) and name.endswith(".obj")}
    assert objects == set(record["ssa_artifact_bindings"]["candidate_objects"]) and len(objects) == 9
    assert objects == {path.relative_to(ROOT).as_posix() for path in root.rglob("*.obj")}
    assert len(audit["object_diagnostics"]) == len(objects)
    seen_objects = set()
    for item in audit["object_diagnostics"]:
        assert item["path"] in objects and item["path"] not in seen_objects; seen_objects.add(item["path"])
        assert item["sha256"] == record["artifact_hashes"][item["path"]] == digest(ROOT / item["path"])
        assert item["linked"] == (ROOT / item["path"]).with_suffix(".dll").is_file()
        assert digest(ROOT / item["disassembly"]["path"]) == item["disassembly"]["sha256"]
        if item["linked"]:
            assert item["helper_call_lines"] == [] and item["stack_probe_relocations"] == []
        else:
            assert item["helper_call_lines"] and item["stack_probe_relocations"]
            for helper in item["stack_probe_relocations"]:
                assert helper["symbol"] == "__chkstk" and helper["type"] == "AMD64_REL32" and helper["call_opcode"] == "e8"
                assert helper["offset"] > 0 and helper["section"] >= 0
    assert seen_objects == objects
    return True


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--historical",action="store_true")
    parser.add_argument("--require-machine-audit",action="store_true")
    parser.add_argument("--check-git-head",action="store_true")
    args = parser.parse_args()
    assert not (args.historical and args.check_git_head)
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C015" and record["status"] == STATUS
    assert record["frontend_revision"] == FRONTEND_REVISION and record["public_storage"] == "ssa"
    assert record["llvm_literals"] == "legacy" and record["fallback"] is False
    assert record["performance_measured"] is False and record["production_changed"] is True
    assert record["public_admission_changed"] is True and re.fullmatch(r"[0-9a-f]{40}",record["base_commit"])
    frozen = json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8"))
    assert frozen == record["source_hashes"]
    archives = record["pre_execution_source_archive"]
    assert set(archives) == set(frozen)
    for name,item in archives.items():
        assert digest(ROOT / item["path"]) == item["sha256"] == frozen[name]
        assert record["artifact_hashes"][item["path"]] == item["sha256"]
    assert REVIEW_MARKER.encode() in (ROOT / archives[record["pre_execution_review"]]["path"]).read_bytes()
    for name in ["Cargo.toml","Cargo.lock","src/lib.rs"]:
        assert FRONTEND_REVISION.encode() in (ROOT / archives[name]["path"]).read_bytes()
    if not args.historical:
        check_hashes(frozen); check_hashes(record["release_executable_hashes"])
    for key in ["artifact_hashes","historical_evidence_hashes","prior_attempt_hashes"]:
        check_hashes(record[key])
    assert record["predecessor_record"] == {"path":PREVIOUS.relative_to(ROOT).as_posix(),"sha256":PREVIOUS_SHA256}
    previous = predecessor()
    assert record["predecessor_compiler_executable"] == previous["attempt_compiler_executable"]
    for key in ["predecessor_compiler_executable","attempt_compiler_executable"]:
        assert digest(ROOT / record[key]["path"]) == record[key]["sha256"]
    assert record["attempt_compiler_executable"]["sha256"] == record["release_executable_hashes"]["target/release/audioc.exe"]
    assert baseline_binding() == record["baseline_binding"]
    assert record["build"]["command"] == BUILD and record["tests"]["command"] == TESTS
    old_gate = record["predecessor_validation"]
    assert old_gate["command"][1:] == ["scripts/validate_c014_delivery.py","--historical"]
    assert record["commands"] == [old_gate,record["build"],record["tests"]]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    old_text = (ROOT / old_gate["log"]).read_text(encoding="utf-8")
    assert '"status": "PASS"' in old_text and '"additional_reader_bindings": "PASS"' in old_text
    counts = test_groups((ROOT / record["tests"]["log"]).read_text(encoding="utf-8"))
    assert counts == record["release_test_group_counts"] and sum(counts) == record["release_tests_total"] == EXPECTED_TESTS
    assert sorted(counts) == sorted(previous["release_test_group_counts"]+[5])
    for name in ["rustc","cargo"]:
        assert "1.90.0" in record["tool_versions"][name]
    for name in ["clang","lld-link"]:
        assert "22.1.8" in record["tool_versions"][name]
    regression = ROOT / record["test_artifact_root"]
    legacy = legacy_module_bindings(regression)
    assert legacy == record["legacy_generated_byte_bindings"]
    assert Counter(Path(item["current_path"]).suffix for item in legacy) == EXPECTED_INHERITED
    read_source = lambda name:(ROOT / archives[name]["path"]).read_bytes()
    candidate = ssa_artifact_bindings(regression,read_source)
    assert candidate == record["ssa_artifact_bindings"]
    assert len(candidate["ordered_ir_pairs"]) == 6 and len(candidate["block_body_bindings"]) == 8
    for name in record["prior_attempt_hashes"]:
        if name.endswith("/status.json"):
            failure = json.loads((ROOT / name).read_text(encoding="utf-8"))
            assert failure["status"] == "REJECTED_RETAINED"
            check_hashes(failure["retained_artifacts"])
            for original,item in failure["pre_execution_source_archive"].items():
                assert digest(ROOT / item["path"]) == item["sha256"] == failure["frozen_source_hashes"][original]
            for command in failure["commands"]:
                assert digest(ROOT / command["log"]) == command["log_sha256"]
    machine = machine_binding(record,args.require_machine_audit or args.check_git_head)
    if args.require_machine_audit or args.check_git_head:
        assert FINAL_REVIEW_MARKER in (ROOT / "docs/development/C015/INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
    if args.check_git_head:
        names = set(frozen) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in (ROOT / "docs/development/C015").rglob("*")
            if path.is_file() and "__pycache__" not in path.parts and path.suffix != ".pyc")
        names.update(["README.md","ARCHITECTURE.md","ROADMAP.md","PROJECT_STATE.md","CODEX HANDOFF.md"])
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git","show",f"HEAD:{name}"],cwd=ROOT) == (ROOT / name).read_bytes(),name
    print(json.dumps({"status":"PASS","tests":EXPECTED_TESTS,"legacy_equal":len(legacy),
        "source_files":len(frozen),"artifact_files":len(record["artifact_hashes"]),
        "historical_evidence_files":len(record["historical_evidence_hashes"]),
        "ordered_ir_pairs":len(candidate["ordered_ir_pairs"]),"block_body_proofs":len(candidate["block_body_bindings"]),
        "root_machine_audit_present":machine,"historical":args.historical,
        "current_sources_and_evidence_match_git_head":True if args.check_git_head else None,
        "performance_measured":False,"scope":"Read-only retained source/log/complete binary/descriptor/IR/CLI and final machine bindings"},indent=2))


if __name__ == "__main__":
    main()
