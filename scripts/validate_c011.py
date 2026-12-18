"""Check retained C011 evidence and optional current source/Git bindings."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess

from record_c011 import ROOT, OUT, DEC, STATUS, digest, check_hashes, legacy_module_bindings, compiler_public_bindings, encoder_bindings, comparison_bindings, verify_held_out_data, verify_c010_held_out, verify_frontend_binding
from evidence_integrity import drift, verify_archived_executables


def archived_source_reader(record):
    """Read a delivered source checkpoint without executing its code."""
    delivery_path = OUT / "delivery.json"
    assert delivery_path.is_file(), "Historical source drift requires the delivered Git checkpoint"
    delivery = json.loads(delivery_path.read_text(encoding="utf-8"))
    assert delivery["decision"] == "C011" and delivery["schema"] == 1
    assert delivery["execution_record_sha256"] == digest(OUT / "validation.json")
    commit = delivery["code_commit"]
    assert re.fullmatch(r"[0-9a-f]{40}", commit), "Invalid delivered source commit"
    cache = {}

    def read(name):
        if name not in cache:
            cache[name] = subprocess.check_output(["git", "show", f"{commit}:{name}"], cwd=ROOT)
        return cache[name]

    for name, expected in record["source_hashes"].items():
        assert sha256(read(name)).hexdigest() == expected, f"Frozen Git source differs: {name}"
    return read, commit


def verify_retained_oracle(record, key, manifest_name, data_name, read, expected_frames, expected_events, rates=None):
    """Bind an already accepted oracle when its current transcription has drifted.

    Every frozen source is first recovered and hash checked at the delivered Git
    checkpoint. This preserves the old accepted transcription proof; it does not
    reinterpret the newer test file as the old compiler's execution evidence.
    """
    binding = record[key]
    manifest = json.loads(read(manifest_name).decode("utf-8"))
    assert binding["status"] == "FROZEN_SOURCE_MANIFEST_AND_ALL_RUST_DATA_ARRAYS_MATCH"
    assert binding["manifest_sha256"] == sha256(read(manifest_name)).hexdigest()
    assert binding["rust_data_sha256"] == sha256(read(data_name)).hexdigest()
    assert binding["frames"] == expected_frames and binding["events"] == expected_events
    source_name = manifest.get("source_file", manifest.get("source_path"))
    assert sha256(read(source_name)).hexdigest() == manifest["source_sha256"]
    if rates is not None:
        assert binding["rates"] == rates == [item["sample_rate"] for item in manifest["rates"]]
        assert binding["source_path"] == source_name and binding["manifest_path"] == manifest_name


def verify_cli_binding(record, declaration, regression):
    binding = record["compiler_public_artifact_bindings"]
    cli = binding["cli_command"]
    path = regression / "public-modules/cli-no-input"
    source = ROOT / declaration["held_out_source_path"]
    dll = path / "public-native.dll"
    expected = ["build", str(source), "--abi", "public", "--backend", "native", "--llvm-opt", "3", "--out", str(path)]
    actual = cli["command"]
    assert len(actual) == len(expected) + 1 and cli["exit_code"] == 0
    assert Path(actual[0]).resolve() == (ROOT / "target/release/audioc.exe").resolve()
    for index in [2, 10]:
        assert Path(actual[index]).resolve() == Path(expected[index - 1]).resolve()
    assert [word for i, word in enumerate(actual[1:], 1) if i not in [2, 10]] == [word for i, word in enumerate(expected, 1) if i not in [2, 10]]
    assert Path(cli["source"]).resolve() == source.resolve() and Path(cli["dll"]).resolve() == dll.resolve()
    assert cli["oracle_source_sha256"] == declaration["held_out_source_sha256"]
    assert cli["oracle_manifest_sha256"] == declaration["held_out_oracle_sha256"]
    assert "target/release/audioc.exe" in record["release_executable_hashes"]
    assert digest(path / "cli.json") == binding["cli_record_sha256"]
    assert digest(path / "cli.log") == binding["cli_log_sha256"]
    assert digest(dll) == binding["cli_api_equal_sha256"]
    assert digest(regression / "public-modules/no-input/native-O3/public-native.dll") == binding["cli_api_equal_sha256"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--historical", action="store_true")
    args = parser.parse_args(); assert not (args.historical and args.check_git_head), "Historical evidence cannot claim current Git binding"
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C011" and record["status"] == STATUS
    assert declaration["schema"] == 1 and declaration["decision"] == "C011"
    assert record["performance_measured"] is False and record["production_changed"] is True and record["public_exports_implemented"] is True
    assert declaration["performance_measured"] is False and declaration["production_changed"] is True and declaration["public_exports_implemented"] is True
    assert declaration["event_extension"] is False and declaration["fallback"] is False
    assert declaration["public_stack_limit_exclusive"] == 4096 and declaration["public_native_maximum_frame"] == 4088
    assert declaration["compiler_public_builds"] == 9 and declaration["cli_public_builds"] == 1
    assert declaration["public_llvm_opts"] == [0, 3]
    assert declaration["witness_revision"] == 2
    assert declaration["public_exports"] == ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"]
    assert record["base_commit"] == declaration["base_commit"]
    assert json.loads((ROOT / record["pre_execution_freeze"]).read_text(encoding="utf-8")) == record["source_hashes"]
    # The published frozen witnesses remain immutable in historical mode;
    # ordinary compiler/test implementation drift is reported separately.
    for name in ["docs/development/C011/EXPERIMENT.md", "docs/development/C011/declaration.json",
                 "docs/development/C011/held-out.aud", "docs/development/C011/held-out.json",
                 declaration["held_out_source_path"], declaration["held_out_oracle_path"],
                 "docs/development/C010/held-out.aud", "docs/development/C010/held-out.json"]:
        assert digest(ROOT / name) == record["source_hashes"][name], name
    original_source = ROOT / "docs/development/C011/held-out.aud"
    original_manifest = ROOT / "docs/development/C011/held-out.json"
    assert digest(original_source) == declaration["initial_held_out_source_sha256"]
    assert digest(original_manifest) == declaration["initial_held_out_oracle_sha256"]
    assert digest(ROOT / declaration["held_out_source_path"]) == declaration["held_out_source_sha256"]
    assert digest(ROOT / declaration["held_out_oracle_path"]) == declaration["held_out_oracle_sha256"]
    assert (ROOT / declaration["held_out_source_path"]).read_bytes() == original_source.read_bytes().replace(b"        shifted = ", b"        let shifted = ", 1)
    initial_oracle = json.loads(original_manifest.read_text(encoding="utf-8"))
    active_oracle = json.loads((ROOT / declaration["held_out_oracle_path"]).read_text(encoding="utf-8"))
    assert active_oracle["version"] == 2 and initial_oracle.get("version", 1) == 1
    exempt = {"source_file", "source_sha256", "version", "version_note"}
    assert {key: value for key, value in active_oracle.items() if key not in exempt} == {key: value for key, value in initial_oracle.items() if key not in exempt}
    source_drift, executable_drift = drift(record["source_hashes"]), drift(record["release_executable_hashes"])
    compiler_copy = record["attempt_compiler_executable"]
    assert compiler_copy["sha256"] == record["release_executable_hashes"]["target/release/audioc.exe"]
    assert digest(ROOT / compiler_copy["path"]) == compiler_copy["sha256"]
    assert record["artifact_hashes"][compiler_copy["path"]] == compiler_copy["sha256"]
    archived = []
    if args.historical:
        for item in executable_drift:
            if item["path"] == "target/release/audioc.exe" and item["recorded_sha256"] == compiler_copy["sha256"]:
                archived.append(compiler_copy["path"])
            else:
                archived.extend(verify_archived_executables([item]))
    archived_read, archived_commit = None, None
    if args.historical and source_drift:
        archived_read, archived_commit = archived_source_reader(record)
    if not args.historical:
        check_hashes(record["source_hashes"]); check_hashes(record["release_executable_hashes"])
    for key in ["historical_evidence_hashes", "prior_attempt_hashes", "artifact_hashes"]:
        check_hashes(record[key])
    for name in record["prior_attempt_hashes"]:
        if name.endswith("/status.json"):
            rejected = json.loads((ROOT / name).read_text(encoding="utf-8"))
            assert rejected["status"] == "REJECTED_RETAINED"
            check_hashes(rejected["retained_sources"]); check_hashes(rejected["retained_artifacts"])
            for command in rejected["commands"]:
                assert digest(ROOT / command["log"]) == command["log_sha256"]
    archive = json.loads((OUT / "historical-executables.json").read_text(encoding="utf-8"))
    assert archive["schema"] == 1 and archive["status"] == "COPIED_AND_HASH_CHECKED_BEFORE_C011_BUILD"
    for entry in archive["files"].values():
        assert digest(ROOT / entry["archived_path"]) == entry["sha256"]
    for command in record["commands"]:
        assert command["exit_code"] == 0 and digest(ROOT / command["log"]) == command["log_sha256"]
    assert record["build"] in record["commands"] and record["tests"] in record["commands"]
    assert record["build"]["command"] == ["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc"]
    assert record["tests"]["command"] == ["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"]
    for tool in ["clang", "lld-link", "llvm-objcopy"]:
        assert "22.1.8" in record["tool_versions"][tool]
    assert "1.90.0" in record["tool_versions"]["rustc"] and "1.90.0" in record["tool_versions"]["cargo"]
    log = (ROOT / record["tests"]["log"]).read_text(encoding="utf-8")
    counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", log) if int(n)]
    assert counts == record["release_test_group_counts"] == declaration["release_test_group_counts"]
    assert sum(counts) == record["release_tests_total"] == 77
    regression = ROOT / record["test_artifact_root"]
    assert legacy_module_bindings(regression) == record["legacy_generated_byte_bindings"]
    assert len(record["legacy_generated_byte_bindings"]) == declaration["legacy_generated_byte_comparisons"] == 715
    suffixes = Counter(Path(item["current_path"]).suffix for item in record["legacy_generated_byte_bindings"])
    assert suffixes == {".bin": declaration["legacy_bin_count"], ".dll": declaration["legacy_dll_count"]} == {".bin": 436, ".dll": 279}
    assert compiler_public_bindings(regression, effect_source_sha256=record["source_hashes"]["examples/cooperation_effect.aud"]) == record["compiler_public_artifact_bindings"]
    builds = record["compiler_public_artifact_bindings"]["compiler_builds"]
    assert len(builds) == 10 and record["compiler_public_artifact_bindings"]["cases"] == {"effect": 3, "held-out": 3, "no-input": 3, "cli-no-input": 1}
    profiles = Counter((item["actual_metadata"]["backend"], item["actual_metadata"]["llvm_opt"]) for item in builds)
    assert profiles == {("native", 3): 4, ("llvm", 0): 3, ("llvm", 3): 3}
    for item in builds:
        assert item["actual_metadata"]["event_extension"] is False and item["actual_metadata"]["fallback"] is False
        assert item["actual_metadata"]["actual_maximum_stack_bytes"] < declaration["public_stack_limit_exclusive"]
    verify_cli_binding(record, declaration, regression)
    assert encoder_bindings(regression) == record["native_encoder_bindings"]
    assert [item["case"] for item in record["native_encoder_bindings"]] == ["tiny", "effect", "no-input", "large"]
    assert comparison_bindings(regression) == record["comparison_artifact_bindings"]
    drift_names = {item["path"] for item in source_drift}
    for key, function, manifest, source, data, frames, events, rates in [
        ("held_out_data_binding", verify_held_out_data, declaration["held_out_oracle_path"], declaration["held_out_source_path"], "tests/fixtures/public_held_out_data.rs", 8, 4, [8000, 48000, 192000]),
        ("c010_held_out_data_binding", verify_c010_held_out, "docs/development/C010/held-out.json", "docs/development/C010/held-out.aud", "tests/fixtures/cooperation_held_out_data.rs", 16, 33, None),
    ]:
        relevant = {manifest, source, data}
        if args.historical and relevant & drift_names:
            assert archived_read is not None
            verify_retained_oracle(record, key, manifest, data, archived_read, frames, events, rates)
        else:
            assert function() == record[key]
    assert verify_frontend_binding(require_current=not args.historical) == record["frontend_binding"]
    snapshot = (ROOT / record["pre_execution_review"]).read_bytes()
    assert b"SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION" in snapshot
    assert (ROOT / "docs/development/C011/INDEPENDENT_REVIEW.md").read_bytes().startswith(snapshot)
    if args.check_git_head:
        names = set(record["source_hashes"]) | set(record["historical_evidence_hashes"])
        names.update(path.relative_to(ROOT).as_posix() for path in OUT.rglob("*") if path.is_file())
        names.update(path.relative_to(ROOT).as_posix() for path in (ROOT / "docs/development/C011").rglob("*") if path.is_file())
        names.update(["README.md", "ARCHITECTURE.md", "ROADMAP.md", "PROJECT_STATE.md", "CODEX HANDOFF.md"])
        for name in sorted(names):
            if name.endswith("benchmark-results.json"):
                continue
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    print(json.dumps({"status": "PASS", "tests": sum(counts), "source_files": len(record["source_hashes"]),
        "generated_and_preserved_files": len(record["artifact_hashes"]), "prior_evidence_files": len(record["historical_evidence_hashes"]),
        "legacy_equal": 715, "compiler_public_images": len(record["compiler_public_artifact_bindings"]["compiler_builds"]),
        "native_encoder_cases": len(record["native_encoder_bindings"]), "external_public_builds": 12,
        "performance_measured": False, "public_exports_implemented": True,
        "current_sources_and_evidence_match_git_head": True if args.check_git_head else None,
        "historical": args.historical, "current_source_drift": source_drift, "current_executable_drift": executable_drift,
        "verified_archived_executables": archived,
        "verified_historical_source_commit": archived_commit,
        "scope": "Retained byte/log, independent PE/COFF and optional current Git bindings; no new compiler execution or timing"}, indent=2))


if __name__ == "__main__":
    main()
