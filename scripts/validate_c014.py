"""C014 read-only retained-data verification; never runs generated code."""
import argparse
from collections import Counter
from hashlib import sha256
import json
import re
import subprocess

from record_c014 import (ROOT, OUT, PREVIOUS, STATUS, REVIEW_MARKER, GROUPS,
    FRONTEND_REVISION, BUILD, TESTS, digest, check_hashes,
    legacy_module_bindings, literal_artifact_bindings)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--historical", action="store_true")
    parser.add_argument("--check-git-head", action="store_true")
    args = parser.parse_args()
    assert not (args.historical and args.check_git_head)
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C014" and record["status"] == STATUS
    assert record["frontend_revision"] == FRONTEND_REVISION and record["llvm_literals"] == "interned"
    assert record["literal_scope"] == "internal-LLVM-block-only" and record["fallback"] is False
    assert record["performance_measured"] is False and record["production_changed"] is True and record["public_admission_changed"] is False
    assert re.fullmatch(r"[0-9a-f]{40}", record["base_commit"])
    frozen = json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8"))
    assert frozen == record["source_hashes"]
    archives = record["pre_execution_source_archive"]
    assert set(archives) == set(frozen)
    for name, item in archives.items():
        assert digest(ROOT / item["path"]) == item["sha256"] == frozen[name]
        assert record["artifact_hashes"][item["path"]] == item["sha256"]
    assert REVIEW_MARKER.encode() in (ROOT / archives[record["pre_execution_review"]]["path"]).read_bytes()
    for name in ["Cargo.toml", "Cargo.lock", "src/lib.rs"]:
        assert FRONTEND_REVISION.encode() in (ROOT / archives[name]["path"]).read_bytes()
    if not args.historical:
        check_hashes(frozen); check_hashes(record["release_executable_hashes"])
    for key in ["artifact_hashes", "historical_evidence_hashes", "prior_attempt_hashes"]:
        check_hashes(record[key])
    assert record["predecessor_record"] == {"path": PREVIOUS.relative_to(ROOT).as_posix(), "sha256": digest(PREVIOUS)}
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    assert record["predecessor_compiler_executable"] == previous["attempt_compiler_executable"]
    for key in ["predecessor_compiler_executable", "attempt_compiler_executable"]:
        assert digest(ROOT / record[key]["path"]) == record[key]["sha256"]
    assert record["attempt_compiler_executable"]["sha256"] == record["release_executable_hashes"]["target/release/audioc.exe"]
    assert record["build"]["command"] == BUILD and record["tests"]["command"] == TESTS
    assert record["commands"] == [record["build"], record["tests"]]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    counts = [int(value) for value in re.findall(r"test result: ok\. (\d+) passed; 0 failed",
        (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")) if int(value)]
    assert counts == record["release_test_group_counts"] == GROUPS and sum(counts) == record["release_tests_total"] == 94
    for name in ["rustc", "cargo"]:
        assert "1.90.0" in record["tool_versions"][name]
    for name in ["clang", "lld-link"]:
        assert "22.1.8" in record["tool_versions"][name]
    regression = ROOT / record["test_artifact_root"]
    assert legacy_module_bindings(regression) == record["legacy_generated_byte_bindings"]
    bindings = record["legacy_generated_byte_bindings"]
    assert len(bindings) == 817 and Counter(ROOT.joinpath(item["current_path"]).suffix for item in bindings) == {".bin": 508, ".dll": 309}
    read_source = lambda name: (ROOT / archives[name]["path"]).read_bytes()
    assert literal_artifact_bindings(regression, read_source) == record["literal_artifact_bindings"]
    for name in record["prior_attempt_hashes"]:
        if name.endswith("/status.json"):
            failure = json.loads((ROOT / name).read_text(encoding="utf-8"))
            assert failure["status"] == "REJECTED_RETAINED"
            check_hashes(failure["retained_artifacts"])
            for original, item in failure["pre_execution_source_archive"].items():
                assert digest(ROOT / item["path"]) == item["sha256"] == failure["frozen_source_hashes"][original]
            for command in failure["commands"]:
                assert digest(ROOT / command["log"]) == command["log_sha256"]
    # A later root machine audit is independently bound to this record. It is
    # mandatory for delivery; no producing-parser frame values are invented.
    root_audit = OUT / "root-machine-check.json"
    if root_audit.is_file():
        audit = json.loads(root_audit.read_text(encoding="utf-8"))
        assert audit["schema"] == 1 and audit["decision"] == "C014"
        assert audit["status"] == "C014_RETAINED_MACHINE_UNWIND_CHECK_PASS"
        assert audit["execution_record_sha256"] == digest(OUT / "validation.json")
        assert audit["audit_source_sha256"] == frozen["scripts/audit_c014.py"]
        literal_root = regression / "llvm-literals"
        expected_dlls = {path.relative_to(ROOT).as_posix() for path in literal_root.rglob("*.dll")}
        assert expected_dlls == {name for name in record["artifact_hashes"]
            if name.startswith(literal_root.relative_to(ROOT).as_posix()+"/") and name.endswith(".dll")}
        expected = {(name, function) for name in expected_dlls for function in ["mq_tick_v1", "mq_process_v1"]}
        assert audit["dlls"] == len(expected_dlls) and len(audit["entries"]) == len(expected)
        seen = set()
        for entry in audit["entries"]:
            key = (entry["path"], entry["process_name"])
            assert key in expected and key not in seen; seen.add(key)
            assert entry["sha256"] == record["artifact_hashes"][entry["path"]] == digest(ROOT / entry["path"])
            assert entry["imports_absent"] is True and set(entry["exports"]) == {"mq_query_v1", "mq_tick_v1", "mq_process_v1"}
            assert 0 <= entry["actual_stack_bytes"] < 4096
            assert entry["actual_stack_bytes"] == entry["actual_allocation_bytes"]+entry["pushed_bytes"]
            if entry.get("leaf_without_pdata"):
                assert entry["actual_stack_bytes"] == 0 and entry["leaf_instruction_count"] > 0
            else:
                assert entry["unwind_matches_actual_instructions"] is True
                if entry["actual_stack_bytes"]:
                    assert entry["unwind_operations"] == list(reversed(entry["actual_operations"]))
            decoded = entry["linked_disassembly"]
            assert digest(ROOT / decoded["path"]) == decoded["sha256"]
        assert seen == expected
        objects = {path.relative_to(ROOT).as_posix() for path in literal_root.rglob("llvm.obj")}
        assert len(audit["object_diagnostics"]) == len(objects)
        seen_objects = set()
        for item in audit["object_diagnostics"]:
            assert item["path"] in objects and item["path"] not in seen_objects; seen_objects.add(item["path"])
            assert item["sha256"] == record["artifact_hashes"][item["path"]] == digest(ROOT / item["path"])
            assert item["linked"] == (ROOT / item["path"]).with_suffix(".dll").is_file()
            decoded = item["disassembly"]
            assert digest(ROOT / decoded["path"]) == decoded["sha256"]
            if item["linked"]:
                assert item["helper_call_lines"] == []
        assert seen_objects == objects
    else:
        assert not args.check_git_head, "Delivery requires root retained machine/unwind audit"
    if args.check_git_head:
        review = (ROOT / "docs/development/C014/INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
        assert "C014_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in review
        names = set(frozen) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in (ROOT / "docs/development/C014").rglob("*") if path.is_file())
        names.update(["README.md", "ARCHITECTURE.md", "ROADMAP.md", "PROJECT_STATE.md", "CODEX HANDOFF.md"])
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": 94, "legacy_equal": 817,
        "source_files": len(frozen), "artifact_files": len(record["artifact_hashes"]),
        "historical_evidence_files": len(record["historical_evidence_hashes"]),
        "ordered_ir_pairs": len(record["literal_artifact_bindings"]["ordered_ir_pairs"]),
        "root_machine_audit_present": root_audit.is_file(), "historical": args.historical,
        "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "performance_measured": False, "scope": "Read-only retained byte/log/source/CLI/IR bindings"}, indent=2))


if __name__ == "__main__":
    main()
