"""Read-only C016 retained-source/data validation; never runs generated code."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess

from record_c016 import (ROOT, OUT, PREVIOUS, PREVIOUS_SHA256, STATUS,
    REVIEW_MARKER, FINAL_REVIEW_MARKER, FRONTEND_REVISION, BUILD, TESTS,
    EXPECTED_TESTS, EXPECTED_INHERITED, digest, check_hashes, predecessor,
    legacy_module_bindings, literal_artifact_bindings, test_groups)
from record_c015 import ssa_artifact_bindings, PUBLIC_EXPORTS, EVENT_EXPORTS


def machine_binding(record, previous, required, historical):
    path = OUT / "root-machine-check.json"
    if not path.is_file():
        assert not required, "Final delivery requires retained machine/unwind audit"
        return False
    audit = json.loads(path.read_text(encoding="utf-8"))
    assert audit["schema"] == 1 and audit["decision"] == "C016"
    assert audit["status"] == "C016_RETAINED_MACHINE_UNWIND_CHECK_PASS"
    assert audit["execution_record_sha256"] == digest(OUT / "validation.json")
    assert audit["audit_source_sha256"] == record["source_hashes"]["scripts/audit_c016.py"]
    assert audit["dependency_source_path"] == "scripts/audit_c015.py"
    assert audit["dependency_source_sha256"] == record["source_hashes"]["scripts/audit_c015.py"]
    assert audit["dependency_source_sha256"] == previous["source_hashes"]["scripts/audit_c015.py"]
    decoder = audit["decoder_tool"]
    assert Path(decoder["path"]).as_posix() == "C:/Program Files/LLVM/bin/llvm-objdump.exe"
    assert re.fullmatch(r"[0-9a-f]{64}", decoder["sha256"])
    if not historical:
        assert digest(Path(decoder["path"])) == decoder["sha256"]

    root = ROOT / record["test_artifact_root"] / "public-literals"
    root.resolve().relative_to(ROOT / "artifacts/development-C016")
    prefix = root.relative_to(ROOT).as_posix() + "/"
    candidate = record["literal_artifact_bindings"]
    objects = {name for name in record["artifact_hashes"] if name.startswith(prefix) and name.endswith(".obj")}
    dlls = {name for name in record["artifact_hashes"] if name.startswith(prefix) and name.endswith(".dll")}
    assert objects == set(candidate["candidate_objects"]) == set(audit["candidate_objects"])
    assert dlls == set(candidate["candidate_dlls"]) == set(audit["candidate_dlls"])
    assert objects == {item.relative_to(ROOT).as_posix() for item in root.rglob("*.obj")}
    assert dlls == {item.relative_to(ROOT).as_posix() for item in root.rglob("*.dll")}
    assert audit["objects"] == len(objects) == 13 and audit["dlls"] == len(dlls)
    assert 11 <= len(dlls) <= 13

    fields = ["case", "storage", "literal_policy", "opt", "events", "status", "dll", "error"]
    outcomes = [{key: row[key] for key in fields} for row in candidate["matrices"]]
    assert audit["candidate_outcomes"] == outcomes and len(outcomes) == 12
    assert {(row["case"], row["opt"], row["events"]) for row in outcomes} == {
        (case, opt, events) for case in ["short", "payload", "poly"] for opt in [0, 3] for events in [False, True]}
    evidence = []
    for case in ["short", "payload", "poly"]:
        name = (root / case / "build-results.json").relative_to(ROOT).as_posix()
        evidence.append({"path": name, "sha256": record["artifact_hashes"][name]})
    cli_name = (root / "cli-short/cli-command.json").relative_to(ROOT).as_posix()
    evidence.append({"path": cli_name, "sha256": record["artifact_hashes"][cli_name]})
    assert audit["candidate_matrix_records"] == evidence

    shapes = {}
    for row in outcomes:
        assert row["storage"] == "ssa" and row["literal_policy"] == "interned"
        assert type(row["opt"]) is int and row["opt"] in [0, 3] and type(row["events"]) is bool
        suffix = "events" if row["events"] else "ordinary"
        name = (root / row["case"] / f"interned-O{row['opt']}-{suffix}/public-llvm.obj").relative_to(ROOT).as_posix()
        assert name in objects and name not in shapes
        shapes[name] = {key: row[key] for key in ["case", "opt", "events", "status"]}
        if row["status"] == "rejected":
            assert row["case"] == "poly" and row["opt"] == 0
            assert row["error"] == "public module contains a helper call or stack probe; emission rejected"
            assert row["dll"] is None and not (ROOT / name).with_suffix(".dll").exists()
        else:
            assert row["status"] == "accepted" and row["error"] is None
            assert Path(row["dll"]).samefile((ROOT / name).with_suffix(".dll"))
    cli_object = (root / "cli-short/public-llvm.obj").relative_to(ROOT).as_posix()
    shapes[cli_object] = {"case": "cli-short", "opt": 3, "events": True, "status": "accepted"}
    assert set(shapes) == objects

    expected, metadata_by_name = set(), {}
    for name in dlls:
        metadata = json.loads((ROOT / name).with_suffix(".metadata.json").read_text(encoding="utf-8"))
        shape = shapes[Path(name).with_suffix(".obj").as_posix()]
        assert shape["status"] == "accepted"
        assert metadata["backend"] == "llvm" and metadata["public_storage"] == "ssa" and metadata["llvm_literals"] == "interned"
        assert metadata["llvm_opt"] == shape["opt"] and metadata["event_extension"] is shape["events"]
        assert metadata["fallback"] is False and metadata["language_revision"] == FRONTEND_REVISION
        assert type(metadata["actual_maximum_stack_bytes"]) is int and 0 <= metadata["actual_maximum_stack_bytes"] < 4096
        metadata_by_name[name] = metadata
        expected.add((name, "aud_process"))
        if metadata["event_extension"]:
            expected.add((name, "aud_process_events"))
    assert audit["processing_functions"] == len(audit["entries"]) == len(expected)
    assert 17 <= len(expected) <= 20
    seen = set()
    for entry in audit["entries"]:
        key = entry["path"], entry["process_name"]
        assert key in expected and key not in seen
        seen.add(key)
        assert entry["sha256"] == record["artifact_hashes"][entry["path"]] == digest(ROOT / entry["path"])
        metadata = metadata_by_name[entry["path"]]
        assert entry["imports_absent"] is True
        assert set(entry["exports"]) == (EVENT_EXPORTS if metadata["event_extension"] else PUBLIC_EXPORTS)
        assert all(type(value) is int and value > 0 for value in entry["exports"].values())
        assert type(entry["actual_stack_bytes"]) is int and 0 <= entry["actual_stack_bytes"] < 4096
        assert entry["actual_stack_bytes"] == entry["actual_allocation_bytes"] + entry["pushed_bytes"]
        assert entry["actual_stack_bytes"] <= metadata["actual_maximum_stack_bytes"] < 4096
        assert entry["unwind_matches_actual_instructions"] is True
        assert entry["unwind_operations"] == list(reversed(entry["actual_operations"]))
        begin = entry.get("process_begin", entry.get("leaf_start"))
        end = entry.get("process_end", entry.get("leaf_end"))
        assert type(begin) is int and type(end) is int and begin < end
        assert begin == entry["exports"][entry["process_name"]]
        returns = entry["actual_return_rvas"]
        assert returns and len(returns) == len(set(returns))
        assert all(type(value) is int and begin <= value < end for value in returns)
        if entry.get("leaf_without_pdata"):
            assert entry["actual_stack_bytes"] == 0 and entry["leaf_instruction_count"] > 0
        elif entry["actual_stack_bytes"]:
            assert entry["object_disassembly_has_no_calls"] is True
        decoded = entry["linked_disassembly"]
        assert digest(ROOT / decoded["path"]) == decoded["sha256"]
        assert not re.search(r"\bcallq?\b", (ROOT / decoded["path"]).read_text(encoding="utf-8"))
    assert seen == expected
    assert audit["maximum_actual_processing_frame"] == max(entry["actual_stack_bytes"] for entry in audit["entries"])

    assert len(audit["object_diagnostics"]) == len(objects)
    seen_objects = set()
    for item in audit["object_diagnostics"]:
        name = item["path"]
        assert name in objects and name not in seen_objects
        seen_objects.add(name)
        assert item["sha256"] == record["artifact_hashes"][name] == digest(ROOT / name)
        shape = shapes[name]
        assert [item[key] for key in ["case", "opt", "events"]] == [shape[key] for key in ["case", "opt", "events"]]
        assert item["linked"] is (shape["status"] == "accepted")
        assert item["linked"] == (ROOT / name).with_suffix(".dll").is_file()
        decoded = item["disassembly"]
        assert digest(ROOT / decoded["path"]) == decoded["sha256"]
        listing = (ROOT / decoded["path"]).read_text(encoding="utf-8")
        calls = [line.strip() for line in listing.splitlines() if re.search(r"\bcallq?\b", line)]
        assert calls == item["helper_call_lines"]
        helpers = item["stack_probe_relocations"]
        if item["linked"]:
            assert calls == [] and helpers == []
        else:
            assert shape["case"] == "poly" and shape["opt"] == 0
            assert calls and helpers and len(calls) == len(helpers)
            for helper in helpers:
                assert helper["symbol"] == "__chkstk" and helper["type"] == "AMD64_REL32" and helper["call_opcode"] == "e8"
                assert type(helper["offset"]) is int and helper["offset"] > 0
                assert type(helper["section"]) is int and helper["section"] >= 0
        assert item["stack_adjustment_lines"] == [line.strip() for line in listing.splitlines() if re.search(r"\b(sub|add)\s+rsp,", line)]
    assert seen_objects == objects
    return True


def main():
    parser = argparse.ArgumentParser()
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--historical", action="store_true")
    modes.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--require-machine-audit", action="store_true")
    args = parser.parse_args()
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C016" and record["status"] == STATUS
    assert record["frontend_revision"] == FRONTEND_REVISION and record["public_storage"] == "ssa"
    assert record["llvm_literals"] == "interned" and record["fallback"] is False
    assert record["performance_measured"] is False and record["production_changed"] is True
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
    assert b"1.90.0" in (ROOT / archives["rust-toolchain.toml"]["path"]).read_bytes()
    if not args.historical:
        check_hashes(frozen)
        check_hashes(record["release_executable_hashes"])
    for key in ["artifact_hashes", "historical_evidence_hashes", "prior_attempt_hashes"]:
        check_hashes(record[key])
    assert record["predecessor_record"] == {"path": PREVIOUS.relative_to(ROOT).as_posix(), "sha256": PREVIOUS_SHA256}
    previous = predecessor()
    assert record["predecessor_compiler_executable"] == previous["attempt_compiler_executable"]
    for key in ["predecessor_compiler_executable", "attempt_compiler_executable", "incoming_handoff"]:
        item = record[key]
        assert digest(ROOT / item["path"]) == item["sha256"]
        if key != "predecessor_compiler_executable":
            assert record["artifact_hashes"][item["path"]] == item["sha256"]
    assert record["attempt_compiler_executable"]["sha256"] == record["release_executable_hashes"]["target/release/audioc.exe"]
    for name in ["scripts/record_c015.py", "scripts/audit_c015.py", "scripts/validate_c015.py"]:
        assert frozen[name] == previous["source_hashes"][name], "C015 read-only helpers must remain immutable"
    assert record["build"]["command"] == BUILD and record["tests"]["command"] == TESTS
    old_gate = record["predecessor_validation"]
    assert old_gate["command"][1:] == ["scripts/validate_c015.py", "--historical", "--require-machine-audit"]
    assert record["commands"] == [old_gate, record["build"], record["tests"]]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    old_text = (ROOT / old_gate["log"]).read_text(encoding="utf-8")
    assert '"status": "PASS"' in old_text and '"root_machine_audit_present": true' in old_text
    counts = test_groups((ROOT / record["tests"]["log"]).read_text(encoding="utf-8"))
    assert counts == record["release_test_group_counts"] and sum(counts) == record["release_tests_total"] == EXPECTED_TESTS
    assert sorted(counts) == sorted(previous["release_test_group_counts"] + [4])
    for name in ["rustc", "cargo"]:
        assert "1.90.0" in record["tool_versions"][name]
    for name in ["clang", "lld-link"]:
        assert "22.1.8" in record["tool_versions"][name]
    regression = ROOT / record["test_artifact_root"]
    legacy = legacy_module_bindings(regression)
    assert legacy == record["legacy_generated_byte_bindings"]
    assert Counter(Path(item["current_path"]).suffix for item in legacy) == EXPECTED_INHERITED
    assert len(legacy) == 866
    read_source = lambda name: (ROOT / archives[name]["path"]).read_bytes()
    controls = ssa_artifact_bindings(regression, read_source)
    assert controls == record["ssa_control_bindings"]
    assert len(controls["ordered_ir_pairs"]) == 6 and len(controls["block_body_bindings"]) == 8
    candidate = literal_artifact_bindings(regression, read_source)
    assert candidate == record["literal_artifact_bindings"] and len(candidate["ordered_ir_pairs"]) == 6
    assert len(candidate["candidate_objects"]) == 13 and 11 <= len(candidate["candidate_dlls"]) <= 13
    for name in record["prior_attempt_hashes"]:
        if name.endswith("/status.json"):
            failure = json.loads((ROOT / name).read_text(encoding="utf-8"))
            assert failure["status"] == "REJECTED_RETAINED"
            check_hashes(failure["retained_artifacts"])
            for original, item in failure["pre_execution_source_archive"].items():
                assert digest(ROOT / item["path"]) == item["sha256"] == failure["frozen_source_hashes"][original]
            for command in failure["commands"]:
                assert digest(ROOT / command["log"]) == command["log_sha256"]
    final_gate = args.require_machine_audit or args.check_git_head
    machine = machine_binding(record, previous, final_gate, args.historical)
    if final_gate:
        assert FINAL_REVIEW_MARKER in (ROOT / "docs/development/C016/INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
    if args.check_git_head:
        names = set(frozen) | set(record["historical_evidence_hashes"]) | set(record["prior_attempt_hashes"])
        names.update(item.relative_to(ROOT).as_posix() for item in (ROOT / "docs/development/C016").rglob("*")
            if item.is_file() and "__pycache__" not in item.parts and item.suffix != ".pyc")
        names.update(["README.md", "ARCHITECTURE.md", "ROADMAP.md", "PROJECT_STATE.md", "CODEX HANDOFF.md"])
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": EXPECTED_TESTS, "legacy_equal": len(legacy),
        "source_files": len(frozen), "artifact_files": len(record["artifact_hashes"]),
        "historical_evidence_files": len(record["historical_evidence_hashes"]),
        "ordered_ir_pairs": len(candidate["ordered_ir_pairs"]), "ssa_control_ir_pairs": len(controls["ordered_ir_pairs"]),
        "ssa_control_block_proofs": len(controls["block_body_bindings"]), "root_machine_audit_present": machine,
        "historical": args.historical, "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "performance_measured": False,
        "scope": "Read-only retained source/log/whole binaries, frozen independent data, full public IR/CLI and final machine bindings"}, indent=2))


if __name__ == "__main__":
    main()
