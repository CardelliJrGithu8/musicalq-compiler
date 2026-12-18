"""Validate retained C013 compact storage bytes and optional current source/Git bindings."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess

from record_c013 import (ROOT, OUT, DEC, STATUS, GROUPS, digest, check_hashes,
    legacy_module_bindings, compiler_compact_bindings, compact_encoder_bindings,
    verify_held_out_data, verify_frontend_binding, verify_baseline_binding)
from record_c012 import (EXPORTS, compiler_event_bindings, event_encoder_bindings,
    verify_held_out_data as verify_c012_held_out)
from validate_c012 import verify_cli_binding as verify_event_cli_binding
from record_c011 import compiler_public_bindings, encoder_bindings, verify_held_out_data as verify_c011_held_out
from record_cooperation_validation import comparison_bindings, verify_held_out_data as verify_c010_held_out
from validate_c011 import verify_retained_oracle, verify_cli_binding as verify_ordinary_cli_binding
from evidence_integrity import drift, verify_archived_executables


def archived_source_reader(record):
    delivery_path = OUT / "delivery.json"
    assert delivery_path.is_file(), "Historical source drift requires a delivered Git checkpoint"
    delivery = json.loads(delivery_path.read_text(encoding="utf-8"))
    assert delivery["decision"] == "C013" and delivery["schema"] == 1
    assert delivery["execution_record_sha256"] == digest(OUT / "validation.json")
    commit = delivery["code_commit"]; assert re.fullmatch(r"[0-9a-f]{40}", commit)
    cache = {}
    def read(name):
        if name not in cache: cache[name] = subprocess.check_output(["git", "show", f"{commit}:{name}"], cwd=ROOT)
        return cache[name]
    for name, expected in record["source_hashes"].items():
        assert sha256(read(name)).hexdigest() == expected, f"Frozen historical Git source differs: {name}"
    return read, commit


def verify_cli_binding(record, declaration, regression):
    binding = record["compiler_compact_artifact_bindings"]; cli = binding["cli_command"]
    directory = regression / "public-compact/cli-fresh"; source = ROOT / declaration["held_out_source_path"]
    dll = directory / "public-native.dll"
    expected = [str(ROOT / "target/release/audioc.exe"), "build", str(source), "--abi", "public", "--public-events", "on",
        "--public-storage", "compact", "--backend", "native", "--llvm-opt", "3", "--out", str(directory)]
    actual = cli["command"]; assert len(actual) == len(expected) and cli["exit_code"] == 0
    for index, (before, after) in enumerate(zip(actual, expected)):
        if index in [0, 2, 14]: assert Path(before).resolve() == Path(after).resolve()
        else: assert before == after
    assert Path(cli["source"]).resolve() == source.resolve() and Path(cli["dll"]).resolve() == dll.resolve()
    assert cli["oracle_source_sha256"] == declaration["held_out_source_sha256"]
    assert cli["oracle_manifest_sha256"] == declaration["held_out_oracle_sha256"]
    assert digest(directory / "cli.json") == binding["cli_record_sha256"]
    assert digest(directory / "cli.log") == binding["cli_log_sha256"]
    assert digest(dll) == binding["cli_api_equal_sha256"] == digest(regression / "public-compact/fresh/native-events-O3/public-native.dll")
    for name in ["internal", "check", "inspect", "render", "llvm", "allocated", "invalid-flag"]:
        assert (directory / f"cli-rejected-{name}.txt").is_file()
        assert not (regression / f"public-compact/cli-rejected-{name}").exists(), f"Rejected CLI request emitted {name} files"
    for name in ["rejected-llvm-false", "rejected-llvm-true", "rejected-native-allocated-false",
                 "rejected-native-allocated-true", "rejected-compact-overbound"]:
        assert not (regression / "public-compact" / name).exists(), f"Rejected API request emitted {name} files"


def verify_root_pe_binding(record, require=False):
    path = OUT / "root-pe-check.json"
    if not path.is_file():
        assert not require, "Git-delivered C013 requires the retained root PE/unwind audit"
        return None
    audit = json.loads(path.read_text(encoding="utf-8"))
    assert audit["schema"] == 1 and audit["decision"] == "C013"
    assert audit["status"] == "RETAINED_COMPACT_PUBLIC_PE_INSTRUCTION_UNWIND_CHECK_PASS"
    assert audit["execution_record_sha256"] == digest(OUT / "validation.json")
    source_name = "docs/development/C013/evidence/root_pe_audit.py"
    assert audit["audit_source_sha256"] == record["source_hashes"][source_name]
    assert audit["dlls"] == 7 and audit["processing_functions"] == len(audit["entries"]) == 11
    expected = {}
    for item in record["compiler_compact_artifact_bindings"]["compiler_builds"]:
        for function in item["pe"]["runtime_functions"]:
            for name in function["export_names"]:
                if name in ["aud_process", "aud_process_events"]:
                    expected[(item["pe"]["dll"]["path"], name)] = function["stack_bytes"]
    assert len(expected) == 11
    seen = set()
    for item in audit["entries"]:
        key = (item["dll"], item["process_name"]); assert key in expected and key not in seen; seen.add(key)
        assert item["dll_sha256"] == record["artifact_hashes"][item["dll"]]
        assert item["actual_stack_bytes"] == expected[key] and 0 < item["actual_stack_bytes"] < 4096
        assert item["actual_stack_bytes"] % 16 == 8
        assert item["imports_absent"] is True and item["unwind_matches_actual_instructions"] is True
        assert item["object_disassembly_has_no_calls"] is True
        assert item["unwind_operations"] == list(reversed(item["actual_operations"]))
        assert item["actual_prolog_hex"] and item["actual_epilog_hex"]
    assert seen == set(expected)
    assert audit["maximum_actual_processing_frame"] == max(expected.values()) == 712
    return {"path": "docs/development/C013/evidence/root-pe-check.json", "sha256": digest(path),
            "dlls": 7, "processing_functions": 11, "maximum_actual_processing_frame": 712}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true"); parser.add_argument("--historical", action="store_true")
    args = parser.parse_args(); assert not (args.historical and args.check_git_head), "Historical evidence cannot claim current Git binding"
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    assert record["schema"] == declaration["schema"] == 1 and record["decision"] == declaration["decision"] == "C013"
    assert record["status"] == STATUS and record["base_commit"] == declaration["base_commit"]
    for data in [record, declaration]:
        assert data["performance_measured"] is False and data["production_changed"] is True
        assert data["public_exports_implemented"] is True and data["event_extension"] is True
    assert declaration["fallback"] is False and declaration["public_exports"] == EXPORTS
    assert declaration["public_stack_limit_exclusive"] == 4096 and declaration["public_native_maximum_frame"] == 4088
    assert declaration["compiler_compact_builds"] == declaration["compiler_public_builds"] == 6
    assert declaration["cli_compact_builds"] == declaration["cli_public_builds"] == 1
    assert declaration["compact_images"] == 7 and declaration["compact_encoder_cases"] == 4
    assert declaration["compact_backend"] == "native" and declaration["public_llvm_opts"] == [0, 3]
    for data in [record, declaration]:
        assert data["public_storage"] == "compact" and data["compact_storage_opt_in"] is True
    assert json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8")) == record["source_hashes"]
    assert set(record["pre_execution_source_archive"]) == set(record["source_hashes"])
    for name, binding in record["pre_execution_source_archive"].items():
        assert digest(ROOT / binding["path"]) == binding["sha256"] == record["source_hashes"][name]
        assert record["artifact_hashes"][binding["path"]] == binding["sha256"]
    for name, expected in record["source_hashes"].items():
        # Published protocol and witnesses remain immutable; ordinary code/test
        # drift is separately resolved through the delivered Git source reader.
        if name in ["docs/development/C013/EXPERIMENT.md", "docs/development/C013/declaration.json"] or re.fullmatch(r"docs/development/C\d+/held-out[^/]*\.(aud|json)", name):
            assert digest(ROOT / name) == expected, name
    assert digest(ROOT / declaration["held_out_source_path"]) == declaration["held_out_source_sha256"]
    assert digest(ROOT / declaration["held_out_oracle_path"]) == declaration["held_out_oracle_sha256"]
    source_drift, executable_drift = drift(record["source_hashes"]), drift(record["release_executable_hashes"])
    compiler_copy = record["attempt_compiler_executable"]
    assert compiler_copy["sha256"] == record["release_executable_hashes"]["target/release/audioc.exe"]
    assert digest(ROOT / compiler_copy["path"]) == compiler_copy["sha256"] == record["artifact_hashes"][compiler_copy["path"]]
    archived = []
    if args.historical:
        for item in executable_drift:
            if item["path"] == "target/release/audioc.exe" and item["recorded_sha256"] == compiler_copy["sha256"]:
                archived.append(compiler_copy["path"])
            else: archived.extend(verify_archived_executables([item]))
    archived_read, archived_commit = None, None
    if args.historical and source_drift: archived_read, archived_commit = archived_source_reader(record)
    if not args.historical:
        check_hashes(record["source_hashes"]); check_hashes(record["release_executable_hashes"])
    for key in ["historical_evidence_hashes", "prior_attempt_hashes", "artifact_hashes"]: check_hashes(record[key])
    for name in record["prior_attempt_hashes"]:
        if name.endswith("/status.json"):
            rejected = json.loads((ROOT / name).read_text(encoding="utf-8")); assert rejected["status"] == "REJECTED_RETAINED"
            check_hashes(rejected["retained_sources"]); check_hashes(rejected["retained_artifacts"])
            frozen_prior = json.loads((ROOT / name).with_name("pre-execution-hashes.json").read_text(encoding="utf-8"))
            assert set(rejected["pre_execution_source_archive"]) == set(frozen_prior)
            for original, binding in rejected["pre_execution_source_archive"].items():
                assert digest(ROOT / binding["path"]) == binding["sha256"] == frozen_prior[original]
            for command in rejected["commands"]: assert digest(ROOT / command["log"]) == command["log_sha256"]
    archive = json.loads((OUT / "historical-executables.json").read_text(encoding="utf-8"))
    assert archive["schema"] == 1 and archive["status"] == "COPIED_AND_HASH_CHECKED_BEFORE_C013_BUILD"
    for entry in archive["files"].values(): assert digest(ROOT / entry["archived_path"]) == entry["sha256"]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    assert record["build"] in record["commands"] and record["tests"] in record["commands"]
    assert record["build"]["command"] == ["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc"]
    assert record["tests"]["command"] == ["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"]
    for tool in ["clang", "lld-link", "llvm-objcopy"]: assert "22.1.8" in record["tool_versions"][tool]
    assert "1.90.0" in record["tool_versions"]["cargo"] and "1.90.0" in record["tool_versions"]["rustc"]
    log = (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")
    counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", log) if int(n)]
    assert counts == record["release_test_group_counts"] == declaration["release_test_group_counts"] == GROUPS
    assert sum(counts) == record["release_tests_total"] == 90
    regression = ROOT / record["test_artifact_root"]
    assert legacy_module_bindings(regression) == record["legacy_generated_byte_bindings"]
    assert len(record["legacy_generated_byte_bindings"]) == declaration["legacy_generated_byte_comparisons"] == 782
    suffixes = Counter(Path(item["current_path"]).suffix for item in record["legacy_generated_byte_bindings"])
    assert suffixes == {".bin": declaration["legacy_bin_count"], ".dll": declaration["legacy_dll_count"]} == {".bin": 480, ".dll": 302}
    effect_hash = record["source_hashes"]["examples/cooperation_effect.aud"]
    assert compiler_public_bindings(regression, effect_source_sha256=effect_hash) == record["compiler_public_artifact_bindings"]
    assert len(record["compiler_public_artifact_bindings"]["compiler_builds"]) == 10
    assert encoder_bindings(regression) == record["native_encoder_bindings"]
    assert comparison_bindings(regression) == record["comparison_artifact_bindings"]
    comparison = record["comparison_artifact_bindings"]
    assert len(comparison["external_builds"]) == 12 and len(comparison["pe_reports"]) == 18
    assert len(comparison["object_derivations"]) == 3
    assert compiler_event_bindings(regression, effect_source_sha256=effect_hash) == record["compiler_event_artifact_bindings"]
    binding = record["compiler_event_artifact_bindings"]; builds = binding["compiler_builds"]
    assert len(builds) == 13 and binding["cases"] == {"effect": 3, "held-out": 3, "no-input": 3, "fresh": 3, "cli-fresh": 1}
    assert Counter((item["actual_metadata"]["backend"], item["actual_metadata"]["llvm_opt"]) for item in builds) == {("native", 3): 5, ("llvm", 0): 4, ("llvm", 3): 4}
    for item in builds:
        assert item["actual_metadata"]["event_extension"] is True and item["actual_metadata"]["fallback"] is False
        assert item["actual_metadata"]["actual_maximum_stack_bytes"] < 4096
        process_names = {name for function in item["pe"]["runtime_functions"] for name in function["export_names"]}
        assert {"aud_process", "aud_process_events"} <= process_names
    event_declaration = json.loads((ROOT / "docs/development/C012/declaration.json").read_text(encoding="utf-8"))
    verify_event_cli_binding(record, event_declaration, regression)
    ordinary_declaration = json.loads((ROOT / "docs/development/C011/declaration.json").read_text(encoding="utf-8"))
    verify_ordinary_cli_binding(record, ordinary_declaration, regression)
    assert event_encoder_bindings(regression) == record["native_event_encoder_bindings"]
    assert [item["case"] for item in record["native_event_encoder_bindings"]] == ["tiny", "effect", "typed-generator", "large"]
    assert compiler_compact_bindings(regression, effect_source_sha256=effect_hash) == record["compiler_compact_artifact_bindings"]
    compact = record["compiler_compact_artifact_bindings"]; compact_builds = compact["compiler_builds"]
    assert len(compact_builds) == 7 and compact["cases"] == {"effect": 2, "fresh": 2, "poly": 2, "cli-fresh": 1}
    assert Counter(item["events"] for item in compact_builds) == {False: 3, True: 4}
    assert Counter((item["actual_metadata"]["backend"], item["actual_metadata"]["llvm_opt"]) for item in compact_builds) == {("native", 3): 7}
    processing = []
    for item in compact_builds:
        metadata = item["actual_metadata"]; context = item["compact_context"]
        assert metadata["public_storage"] == "compact" and metadata["fallback"] is False
        assert context["closed_interval_peak"] == context["scratch_words"]
        assert context["context_words"] == context["state_words"] + context["scratch_words"] + 2
        for function in item["pe"]["runtime_functions"]:
            for name in function["export_names"]:
                if name in ["aud_process", "aud_process_events"]:
                    expected_frame = context["event_native_frame"] if name == "aud_process_events" else context["ordinary_native_frame"]
                    assert function["stack_bytes"] == expected_frame < 4096 and expected_frame % 16 == 8
                    processing.append((item["case"], name, expected_frame))
        required = {"aud_process", "aud_process_events"} if item["events"] else {"aud_process"}
        assert {name for function in item["pe"]["runtime_functions"] for name in function["export_names"]} >= required
    assert len(processing) == 11 and max(row[2] for row in processing) == 712
    verify_cli_binding(record, declaration, regression)
    assert compact_encoder_bindings(regression) == record["native_compact_encoder_bindings"]
    assert [item["case"] for item in record["native_compact_encoder_bindings"]] == ["tiny", "effect", "fresh", "poly"]
    encoded_frames = [process["stack_bytes"] for item in record["native_compact_encoder_bindings"] for process in item["event_object"]["processes"]]
    assert any(frame <= 128 for frame in encoded_frames) and any(frame > 128 for frame in encoded_frames)
    assert verify_baseline_binding() == record["baseline_binding"]
    assert digest(ROOT / declaration["poly_source_path"]) == declaration["poly_source_sha256"]
    root_pe_binding = verify_root_pe_binding(record, require=args.check_git_head)
    drift_names = {item["path"] for item in source_drift}
    if args.historical and {"tests/fixtures/public_compact_held_out_data.rs", "docs/development/C013/held-out.aud", "docs/development/C013/held-out.json"} & drift_names:
        assert archived_read is not None
        assert verify_held_out_data(archived_read) == record["held_out_data_binding"]
    else: assert verify_held_out_data() == record["held_out_data_binding"]
    previous = json.loads((ROOT / "docs/development/C012/evidence/validation.json").read_text(encoding="utf-8"))
    c012_names = {"docs/development/C012/held-out.aud", "docs/development/C012/held-out.json", "tests/fixtures/public_events_held_out_data.rs"}
    inherited_reader = archived_read if args.historical and c012_names & drift_names else None
    assert verify_c012_held_out(inherited_reader) == previous["held_out_data_binding"]
    for key, function, manifest, source, data, frames, events, rates in [
        ("c011_held_out_data_binding", verify_c011_held_out, "docs/development/C011/held-out-v2.json", "docs/development/C011/held-out-v2.aud", "tests/fixtures/public_held_out_data.rs", 8, 4, [8000, 48000, 192000]),
        ("c010_held_out_data_binding", verify_c010_held_out, "docs/development/C010/held-out.json", "docs/development/C010/held-out.aud", "tests/fixtures/cooperation_held_out_data.rs", 16, 33, None),
    ]:
        if args.historical and {manifest, source, data} & drift_names:
            assert archived_read is not None; verify_retained_oracle(previous, key, manifest, data, archived_read, frames, events, rates)
        else: assert function() == previous[key]
    assert verify_frontend_binding(require_current=not args.historical) == record["frontend_binding"]
    snapshot = (ROOT / record["pre_execution_review"]).read_bytes(); assert b"C013_SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION" in snapshot
    assert (ROOT / "docs/development/C013/INDEPENDENT_REVIEW.md").read_bytes().startswith(snapshot)
    if args.check_git_head:
        names = set(record["source_hashes"]) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in (ROOT / "docs/development/C013").rglob("*") if path.is_file())
        names.update(["README.md", "ARCHITECTURE.md", "ROADMAP.md", "PROJECT_STATE.md", "CODEX HANDOFF.md"])
        for name in sorted(names):
            if name.endswith("benchmark-results.json"): continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": 90, "source_files": len(record["source_hashes"]),
        "generated_and_preserved_files": len(record["artifact_hashes"]), "prior_evidence_files": len(record["historical_evidence_hashes"]),
        "legacy_equal": 782, "compiler_event_images": 13, "compiler_ordinary_public_images": 10,
        "native_event_encoder_cases": 4, "native_ordinary_encoder_cases": 4, "external_public_builds": 12,
        "compiler_compact_images": 7, "compact_processing_functions": 11, "native_compact_encoder_cases": 4,
        "maximum_actual_compact_frame": 712, "root_pe_binding": root_pe_binding, "public_storage": "compact",
        "performance_measured": False, "event_extension": True, "historical": args.historical,
        "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "current_source_drift": source_drift, "current_executable_drift": executable_drift,
        "verified_archived_executables": archived, "verified_historical_source_commit": archived_commit,
        "scope": "Retained byte/log and independent PE/COFF/hash/Git bindings; no new compiler execution or timing"}, indent=2))


if __name__ == "__main__":
    main()
