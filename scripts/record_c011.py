"""Run one independently accepted C011 public-module campaign, preserving failures."""
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess

from record_frontend_validation import ROOT, digest, relative, hashes, check_hashes
from record_cooperation_validation import comparison_bindings, verify_held_out_data as verify_c010_held_out

OUT = ROOT / "docs/development/C011/evidence"
ARTIFACTS = ROOT / "artifacts/development-C011"
DEC = ROOT / "docs/development/C011/declaration.json"
HISTORY = ["C003", "C004", "C005", "C006", "C007", "C008", "C009", "C010"]
STATUS = "SELECTED_COMPILER_PUBLIC_MODULES_PASS"


def active_held_out_paths(declaration=None):
    if declaration is None:
        declaration = json.loads(DEC.read_text(encoding="utf-8"))
    return (ROOT / declaration.get("held_out_source_path", "docs/development/C011/held-out.aud"),
        ROOT / declaration.get("held_out_oracle_path", "docs/development/C011/held-out.json"))


def source_paths():
    paths = [ROOT / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
        "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md", "docs/development/C011/EXPERIMENT.md",
        "docs/development/C011/declaration.json", "docs/development/C011/held-out.aud",
        "docs/development/C011/held-out.json", "docs/development/C011/evidence/historical-executables.json"]]
    paths.extend(active_held_out_paths())
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]), ("examples", ["*.aud", "*.rs"]), ("scripts", ["*.py", "*.ps1"])]:
        for pattern in patterns:
            paths.extend((ROOT / directory).rglob(pattern))
    # These source/oracle documents are embedded directly by retained tests.
    paths.extend((ROOT / "docs/development").glob("C*/held-out*.aud"))
    paths.extend((ROOT / "docs/development").glob("C*/held-out*.json"))
    paths.extend(OUT.glob("attempt-*/ROOT_CAUSE.md"))
    return sorted(set(paths))


def verify_held_out_data():
    source_path, manifest_path = active_held_out_paths()
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    data_path = ROOT / "tests/fixtures/public_held_out_data.rs"
    text = data_path.read_text(encoding="utf-8")
    assert manifest["status"] == "FROZEN_BEFORE_COMPILER_OR_GENERATED_EXECUTION"
    assert ROOT / manifest["source_file"] == source_path
    assert digest(source_path) == manifest["source_sha256"]
    if source_path.name == "held-out-v2.aud":
        original_source = ROOT / "docs/development/C011/held-out.aud"
        original_oracle = ROOT / "docs/development/C011/held-out.json"
        original = json.loads(original_oracle.read_text(encoding="utf-8"))
        assert digest(original_source) == original["source_sha256"]
        assert source_path.read_bytes() == original_source.read_bytes().replace(b"        shifted = ", b"        let shifted = ", 1)
        for key in ["language_revision", "processor", "frames", "has_input", "state_names", "state_kinds",
            "initial_state_words", "initial_parameter_words", "events", "post_frame_state_words",
            "post_frame_parameter_words", "partitions", "rates"]:
            assert manifest[key] == original[key], f"Syntax repair changed frozen oracle {key}"
    assert f'pub const SOURCE_SHA256: &str = "{manifest["source_sha256"]}";' in text
    assert f'pub const MANIFEST_SHA256: &str = "{digest(manifest_path)}";' in text

    def array(name):
        match = re.search(rf"pub const {name}:.*?=\s*\[(.*?)\];", text, flags=re.S)
        assert match, name
        return [int(word, 0) for word in re.findall(r"0x[0-9a-fA-F]+|\b\d+\b", match[1])]

    for name, key in [("INITIAL_STATE", "initial_state_words"), ("INITIAL_PARAMETERS", "initial_parameter_words")]:
        assert array(name) == [int(word, 16) for word in manifest[key]], name
    for name, key in [("STATES", "post_frame_state_words"), ("PARAMETERS", "post_frame_parameter_words")]:
        assert array(name) == [int(word, 16) for row in manifest[key] for word in row], name
    assert array("EVENTS") == [word for event in manifest["events"]
        for word in [event["offset"], event["index"], int(event["value_word"], 16)]]
    assert array("RATES") == [word for rate in manifest["rates"]
        for word in [rate["sample_rate"], *[int(value, 16) for value in rate["output_words"]]]]
    match = re.search(r"pub const PARTITIONS:.*?=\s*\[(.*?)\];", text, flags=re.S)
    assert match
    partitions = [[int(word) for word in re.findall(r"\b\d+\b", row)]
        for row in re.findall(r"&\[(.*?)\]", match[1], flags=re.S)]
    assert partitions == manifest["partitions"] and all(sum(row) == manifest["frames"] for row in partitions)
    return {"status": "FROZEN_SOURCE_MANIFEST_AND_ALL_RUST_DATA_ARRAYS_MATCH",
        "source_path": relative(source_path), "manifest_path": relative(manifest_path),
        "manifest_sha256": digest(manifest_path), "rust_data_sha256": digest(data_path),
        "frames": manifest["frames"], "events": len(manifest["events"]), "rates": [item["sample_rate"] for item in manifest["rates"]],
        "scope": "Independent transcription/binding check, not oracle derivation or compiler execution"}


def verify_frontend_binding(require_current=True):
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    revision = declaration["frontend_revision"]
    if require_current:
        for name in ["Cargo.toml", "Cargo.lock", "src/lib.rs"]:
            assert revision in (ROOT / name).read_text(encoding="utf-8"), name
        check_hashes(declaration["unchanged_production_sha256"])
    upstream = declaration["upstream_repository"]
    command = ["git", "-c", f"safe.directory={upstream}", "-C", upstream]
    assert subprocess.check_output(command + ["rev-parse", f"{revision}^{{tree}}"], text=True).strip() == declaration["upstream_tree"]
    for name, expected in declaration["upstream_blob_sha256"].items():
        assert sha256(subprocess.check_output(command + ["show", f"{revision}:{name}"])).hexdigest() == expected, name
    return {"revision": revision, "tree": declaration["upstream_tree"], "source_blob_hashes": declaration["upstream_blob_sha256"],
        "status": "EXACT_READ_ONLY_GIT_OBJECTS_WITH_DECLARED_PRE_EXECUTION_PIN_AND_UNCHANGED_EXISTING_EMITTERS"}


def legacy_module_bindings(regression):
    old = json.loads((ROOT / "docs/development/C010/evidence/validation.json").read_text(encoding="utf-8"))
    assert old["status"] == "SELECTED_PUBLIC_HOST_COOPERATION_PASS"
    prefix = old["test_artifact_root"] + "/"
    expected = {name: value for name, value in old["artifact_hashes"].items()
        if name.startswith(prefix) and Path(name).suffix in [".bin", ".dll"]}
    assert len(expected) == 715
    bindings = []
    for name, value in sorted(expected.items()):
        path = regression / name.removeprefix(prefix)
        assert digest(path) == value, f"Legacy generated bytes changed: {relative(path)}"
        bindings.append({"current_path": relative(path), "previous_path": name, "sha256": value})
    return bindings


def descriptor(path):
    data = path.read_bytes()
    assert len(data) >= 92 and len(data) % 4 == 0, path
    words = list(struct.unpack(f"<{len(data) // 4}I", data))
    h, identity = words[:16], words[16:]
    assert h[:4] == [0x3143514d, len(data), 1, 0]
    assert h[7:10] == [4096, 1024, 0x9fc0] and h[11:13] == [1, 1] and h[14:] == [0, 0]
    assert h[13] == len(identity) * 4 and identity[0] in [1, 2, 3]
    version, has_input, values, states, parameters, writes, output = identity[:7]
    assert has_input in [0, 1] and 0 < values <= 16384 and output < values
    assert states <= 1024 and parameters <= 1024 and writes <= states
    assert [h[4], h[5], h[6], h[10]] == [states + values + 2, states, parameters, has_input]
    at = 7 + values * (3 if version == 1 else 4)
    kinds = identity[at:at + states] if version == 3 else [0] * states
    if version == 3:
        assert len(kinds) == states and all(value in [0, 1, 2] for value in kinds)
        at += states
    assert len(identity) == at + states + parameters + writes * 2
    initial_states = identity[at:at + states]
    initial_parameters = identity[at + states:at + states + parameters]
    assert all(word <= 1 for kind, word in zip(kinds, initial_states) if kind == 2)
    return {"sha256": digest(path), "schema": version, "has_input": bool(has_input), "values": values,
        "state_words": states, "parameter_words": parameters, "state_kinds": kinds,
        "initial_state_words": initial_states, "initial_parameter_words": initial_parameters,
        "context_words": h[4], "commits": writes,
        "scope": "Complete internal descriptor bytes retained offline, separate from public layout fingerprint"}


def native_object_binding(object_path, code_path, metadata):
    from cooperation_artifacts import coff
    parsed = coff(object_path)
    assert parsed["timestamp"] == 0
    sections = parsed["sections"]
    assert [item["name"] for item in sections] == [".text", ".pdata", ".xdata"]
    text, pdata, xdata = sections
    code = code_path.read_bytes()
    assert text["contents"] == code and not text["relocations"]
    external = [item["semantic"] for item in parsed["symbols"] if item["semantic"][4] == 2]
    expected = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"]
    assert [item[0] for item in external] == expected
    assert all(item[2] == (".text", 0) and item[3] == 0x20 and item[5] == 0 for item in external)
    start = external[-1][1]
    end_symbol = next(item["semantic"] for item in parsed["symbols"] if item["semantic"][0] == "aud_process$end")
    end = end_symbol[1]
    assert end_symbol[2] == (".text", 0) and end == len(code) and start < end
    assert pdata["contents"] == b"\0" * 12 and len(pdata["relocations"]) == 3
    assert [(at, kind, symbol[2], symbol[1]) for at, kind, symbol in pdata["relocations"]] == [
        (0, 3, (".text", 0), start), (4, 3, (".text", 0), end), (8, 3, (".xdata", 0), 0)]
    assert not xdata["relocations"]
    data = xdata["contents"]
    assert len(data) == 8 and data[0] == 1 and data[3] == 0 and data[4] == data[1]
    if code[start:start + 3] == b"\x48\x83\xec":
        prolog, frame = 4, code[start + 3]
        epilog = b"\x48\x83\xc4" + bytes([frame]) + b"\xc3"
    else:
        assert code[start:start + 3] == b"\x48\x81\xec"
        prolog, frame = 7, struct.unpack_from("<I", code, start + 3)[0]
        epilog = b"\x48\x81\xc4" + struct.pack("<I", frame) + b"\xc3"
    assert frame == metadata["declared_native_frame"] == metadata["actual_maximum_stack_bytes"]
    assert frame < 4096 and frame % 16 == 8 and code[end - len(epilog):end] == epilog and data[1] == prolog
    if frame <= 128:
        assert data[2] == 1 and data[5] & 15 == 2 and data[6:] == b"\0\0"
        described = (data[5] >> 4) * 8 + 8
    else:
        assert data[2] == 2 and data[5] == 1
        described = struct.unpack_from("<H", data, 6)[0] * 8
    assert described == frame
    return {"object": parsed["source"].binding(), "code_sha256": digest(code_path),
        "process_start": start, "process_end": end, "prolog_bytes": prolog, "epilog_bytes": len(epilog),
        "stack_bytes": frame, "unwind_sha256": sha256(data).hexdigest(), "pdata_addr32nb_relocations": 3,
        "scope": "Original object text, actual framed prologue/epilogue and independently decoded relocation/unwind agreement"}


def compiler_public_bindings(regression, effect_source_sha256=None):
    from cooperation_artifacts import check_pe
    root = regression / "public-modules"
    paths = sorted(root.rglob("*.metadata.json"))
    assert len(paths) == 10, [relative(path) for path in paths]
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    if effect_source_sha256 is None:
        effect_source_sha256 = digest(ROOT / "examples/cooperation_effect.aud")
    c010 = json.loads((ROOT / "docs/development/C010/held-out.json").read_text(encoding="utf-8"))
    _, active_oracle = active_held_out_paths(declaration)
    c011 = json.loads(active_oracle.read_text(encoding="utf-8"))
    cases = {"effect": 0, "held-out": 0, "no-input": 0, "cli-no-input": 0}
    signatures, reports = {}, []
    for path in paths:
        case = path.relative_to(root).parts[0]
        assert case in cases, case
        cases[case] += 1
        metadata = json.loads(path.read_text(encoding="utf-8"))
        assert metadata["schema"] == 1 and metadata["compiler"] == "musicalqcompiler" and metadata["abi"] == "aud-v1-six-exports"
        assert metadata["language_revision"] == declaration["frontend_revision"]
        assert metadata["backend"] in ["native", "llvm"] and metadata["llvm_opt"] in [0, 3]
        assert metadata["event_extension"] is False and metadata["fallback"] is False
        assert metadata["numerical_policy"] == "strict-f32-ftz-daz-full-mxcsr-restore"
        base = path.with_name(path.name.removesuffix(".metadata.json"))
        dll, obj = base.with_suffix(".dll"), base.with_suffix(".obj")
        descriptor_path = base.with_suffix(".descriptor.bin")
        identity = descriptor(descriptor_path)
        canonical_case = "no-input" if case == "cli-no-input" else case
        signatures.setdefault(canonical_case, identity["sha256"])
        assert signatures[canonical_case] == identity["sha256"], case
        mq_descriptor = None
        if case in ["effect", "held-out"]:
            previous = regression / "host-cooperation" / case / "mq/native-O3/native.descriptor.bin"
            assert descriptor_path.read_bytes() == previous.read_bytes(), "Public wrapper changed complete internal Plan identity"
            mq_descriptor = {"path": relative(previous), "sha256": digest(previous), "whole_descriptor_bytes_equal": True}
        frame = ((identity["context_words"] * 4 + 15) & ~15) + 72
        state_bytes = (4 + identity["state_words"] + identity["parameter_words"]) * 4
        assert metadata["declared_native_frame"] == frame and frame < 4096 and frame % 16 == 8
        assert metadata["public_state_bytes"] == state_bytes and metadata["layout_fingerprint"] >> 20 == state_bytes // 4
        plan = base.with_suffix(".plan")
        source = base.with_suffix(".source.aud") if case == "cli-no-input" else root / case / "source.aud"
        assert plan.is_file() and base.with_suffix(".program.txt").is_file()
        if case != "cli-no-input":
            assert plan.read_bytes() == (root / case / "plan.txt").read_bytes()
        if canonical_case == "no-input":
            assert digest(source) == c011["source_sha256"] and identity["has_input"] is False
            assert identity["state_kinds"] == [0, 0, 1, 2]
            assert identity["initial_state_words"] == [int(word, 16) for word in c011["initial_state_words"]]
            assert identity["initial_parameter_words"] == [int(word, 16) for word in c011["initial_parameter_words"]]
        elif case == "held-out":
            assert digest(source) == c010["source_sha256"]
            assert identity["initial_state_words"] == [int(word, 16) for word in c010["initial_state_bits"]]
            assert identity["initial_parameter_words"] == [int(word, 16) for word in c010["initial_parameter_bits"]]
        else:
            assert digest(source) == effect_source_sha256
            assert identity["initial_state_words"] == [0x80000000] and identity["initial_parameter_words"] == [0x3f000000]
        pe = check_pe(dll, 6)
        actual_maximum = max(item["stack_bytes"] for item in pe["runtime_functions"])
        assert actual_maximum < 4096 and actual_maximum == metadata["actual_maximum_stack_bytes"]
        log = base.with_suffix(".commands.txt").read_text(encoding="utf-8")
        assert "/timestamp:0" in log and "/nodefaultlib" in log and "22.1.8" in log
        assert all(f"/export:{name}" in log for name in ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"])
        decoded = base.with_suffix(".disassembly.txt").read_text(encoding="utf-8")
        assert not any(word in ["call", "callq"] for line in decoded.splitlines() for word in line.split())
        native = native_object_binding(obj, base.with_suffix(".bin"), metadata) if metadata["backend"] == "native" else None
        if metadata["backend"] == "native":
            assert metadata["llvm_opt"] == 3 and "-x ir" not in log
            assert decoded.count("stmxcsr") == 1 and decoded.count("ldmxcsr") == 2
        else:
            assert "-march=x86-64" in log and "-ffp-contract=off" in log and "-fomit-frame-pointer" in log
            assert base.with_suffix(".ll").is_file() and base.with_suffix(".optimized.ll").is_file()
        reports.append({"metadata_path": relative(path), "metadata_sha256": digest(path), "source_sha256": digest(source),
            "descriptor": identity, "internal_comparison_descriptor": mq_descriptor,
            "actual_metadata": metadata, "pe": pe, "native_object": native,
            "commands_sha256": digest(base.with_suffix(".commands.txt")), "disassembly_sha256": digest(base.with_suffix(".disassembly.txt"))})
    assert cases == {"effect": 3, "held-out": 3, "no-input": 3, "cli-no-input": 1}
    cli = root / "cli-no-input" / "public-native.dll"
    api = root / "no-input" / "native-O3" / "public-native.dll"
    assert digest(cli) == digest(api), "CLI/API native artifact mismatch"
    cli_record = root / "cli-no-input" / "cli.json"
    cli_log = root / "cli-no-input" / "cli.log"
    assert cli_record.is_file() and cli_log.is_file()
    command = json.loads(cli_record.read_text(encoding="utf-8"))
    assert command["exit_code"] == 0
    assert "--abi" in command["command"] and "public" in command["command"] and "native" in command["command"]
    return {"compiler_builds": reports, "cases": cases, "cli_command": command, "cli_record_sha256": digest(cli_record),
        "cli_log_sha256": digest(cli_log), "cli_api_equal_sha256": digest(cli),
        "scope": "Compiler-owned public images: exact descriptors/provenance, independently parsed six-export PE/no-import/unwind, actual helper-free native object; CLI output execution is covered by the frozen test log"}


def encoder_bindings(regression):
    from cooperation_artifacts import coff
    reports = []
    for case in ["tiny", "effect", "no-input", "large"]:
        directory = regression / "native-public-encoding" / case
        original, trusted = coff(directory / "original.obj"), coff(directory / "trusted.obj")
        own = {section["name"]: section for section in original["sections"]}
        baseline = {section["name"]: section for section in trusted["sections"]}
        assert own[".text"]["contents"] == baseline[".text"]["contents"] == (directory / "original.bin").read_bytes()
        assert own[".xdata"]["contents"] == baseline[".xdata"]["contents"]

        def pdata(parsed, sections):
            return [(at, kind, target[2][0], target[1] + struct.unpack_from("<I", sections[".pdata"]["contents"], at)[0])
                for at, kind, target in sections[".pdata"]["relocations"]]

        assert pdata(original, own) == pdata(trusted, baseline)
        assert len(pdata(original, own)) == 3
        decoded = (directory / "disassembly.txt").read_text(encoding="utf-8")
        assert not any(word in ["call", "callq"] for line in decoded.splitlines() for word in line.split())
        assert decoded.count("stmxcsr") == 1 and decoded.count("ldmxcsr") == 2
        reports.append({"case": case, "original_sha256": digest(directory / "original.obj"),
            "trusted_sha256": digest(directory / "trusted.obj"), "text_sha256": digest(directory / "original.bin"),
            "unwind_sha256": sha256(own[".xdata"]["contents"]).hexdigest(),
            "commands_sha256": digest(directory / "commands.txt"), "disassembly_sha256": digest(directory / "disassembly.txt"),
            "pdata_resolved_relocations": [list(row) for row in pdata(original, own)]})
    return reports


def main():
    assert not (OUT / "validation.json").exists(), "Refusing to overwrite completed C011 evidence"
    review = ROOT / "docs/development/C011/INDEPENDENT_REVIEW.md"
    assert "SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION" in review.read_text(encoding="utf-8")
    number = max([int(path.name.removeprefix("attempt-")) for path in OUT.glob("attempt-*")] + [0]) + 1
    attempt = OUT / f"attempt-{number:02}"; attempt.mkdir(parents=True)
    artifact_root = ARTIFACTS / f"attempt-{number:02}"; artifact_root.mkdir(parents=True)
    environment = os.environ.copy(); environment["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(artifact_root / "regression")
    snapshot = attempt / "pre-execution-review.md"; shutil.copyfile(review, snapshot)
    frozen = hashes(source_paths() + [snapshot])
    historical = hashes(path for decision in HISTORY for path in (ROOT / f"docs/development/{decision}/evidence").rglob("*") if path.is_file())
    prior = hashes(path for directory in OUT.glob("attempt-*") if directory != attempt for path in directory.rglob("*") if path.is_file())
    (attempt / "pre-execution-hashes.json").write_text(json.dumps(frozen, indent=2) + "\n", encoding="utf-8")
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    commands = []

    def run(command, name):
        result = subprocess.run([str(item) for item in command], cwd=ROOT, env=environment, capture_output=True, text=True)
        log = attempt / f"{name}.log"; output = result.stdout + result.stderr
        log.write_text(output, encoding="utf-8", newline="\n")
        record = {"command": [str(item) for item in command], "exit_code": result.returncode, "log": relative(log), "log_sha256": digest(log)}
        commands.append(record)
        assert result.returncode == 0, f"Rejected command; retained {relative(log)}\n{output}"
        print(f"PASS {name}", flush=True); return record, output

    try:
        active_source, active_oracle = active_held_out_paths(declaration)
        assert digest(active_source) == declaration["held_out_source_sha256"]
        assert digest(active_oracle) == declaration["held_out_oracle_sha256"]
        archive = json.loads((OUT / "historical-executables.json").read_text(encoding="utf-8"))
        assert archive["status"] == "COPIED_AND_HASH_CHECKED_BEFORE_C011_BUILD"
        for entry in archive["files"].values():
            assert digest(ROOT / entry["archived_path"]) == entry["sha256"]
        frontend, held, c010_held = verify_frontend_binding(), verify_held_out_data(), verify_c010_held_out()
        build, _ = run(["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc"], "cargo-build-release-cli")
        executable = hashes([ROOT / "target/release/audioc.exe"])
        # Preserve the compiler that produced this attempt before another
        # repair/build can replace its release path, including failed attempts.
        compiler_copy = artifact_root / "compiler/audioc.exe"
        compiler_copy.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / "target/release/audioc.exe", compiler_copy)
        assert digest(compiler_copy) == executable["target/release/audioc.exe"]
        tests, output = run(["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"], "cargo-test-release")
        counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", output) if int(n)]
        assert counts == declaration["release_test_group_counts"] and sum(counts) == 77, counts
        regression = artifact_root / "regression"
        legacy = legacy_module_bindings(regression)
        assert len(legacy) == declaration["legacy_generated_byte_comparisons"]
        public, encoder, comparison = compiler_public_bindings(regression), encoder_bindings(regression), comparison_bindings(regression)
        for decision, script in [("C003", "validate_development.py"), ("C004", "validate_batch_validation.py"),
            ("C005", "validate_allocation_validation.py"), ("C006", "validate_allocation_benchmark.py"),
            ("C007", "validate_typed_validation.py"), ("C008", "validate_typed_state_validation.py"),
            ("C009", "validate_frontend_validation.py"), ("C010", "validate_cooperation_validation.py")]:
            run(["python", f"scripts/{script}", "--historical"], f"historical-{decision}")
        check_hashes(frozen); check_hashes(historical); check_hashes(prior); check_hashes(executable)
        versions = {tool: subprocess.check_output([tool, "--version"], cwd=ROOT, env=environment, text=True).strip()
            for tool in ["rustc", "cargo", "clang", "lld-link", "llvm-objcopy"]}
        assert all("22.1.8" in versions[tool] for tool in ["clang", "lld-link", "llvm-objcopy"])
        record = {"schema": 1, "decision": "C011", "date": "2026-10-02", "status": STATUS,
            "base_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
            "platform": platform.platform(), "architecture": platform.machine(), "tool_versions": versions,
            "attempt": relative(attempt), "pre_execution_freeze": relative(attempt / "pre-execution-hashes.json"),
            "pre_execution_review": relative(snapshot), "test_artifact_root": relative(regression),
            "release_test_group_counts": counts, "release_tests_total": sum(counts), "build": build, "tests": tests, "commands": commands,
            "legacy_generated_byte_bindings": legacy, "compiler_public_artifact_bindings": public,
            "native_encoder_bindings": encoder, "comparison_artifact_bindings": comparison,
            "held_out_data_binding": held, "c010_held_out_data_binding": c010_held, "frontend_binding": frontend,
            "source_hashes": frozen, "historical_evidence_hashes": historical, "prior_attempt_hashes": prior,
            "artifact_hashes": hashes(path for path in ARTIFACTS.rglob("*") if path.is_file()),
            "release_executable_hashes": executable,
            "attempt_compiler_executable": {"path": relative(compiler_copy), "sha256": digest(compiler_copy)},
            "performance_measured": False,
            "production_changed": True, "public_exports_implemented": True,
            "scope": "Selected Windows x64 compiler-owned six-export native/LLVM public modules, strict numerical contract, frozen output/state/event timelines and lifecycle/raw rejection witnesses; explicit pinned public host splitter. No event extension, DAW/KEEL, listening, performance, exhaustive compatibility or cross-platform proof."}
        (OUT / "validation.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
        (attempt / "status.json").write_text(json.dumps({"status": STATUS, "commands": commands}, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({"status": STATUS, "tests": sum(counts), "legacy_equal": len(legacy), "compiler_public_images": len(public["compiler_builds"]), "performance_measured": False}, indent=2))
    except Exception as error:
        retained = ARTIFACTS / f"failure-source-{number:02}"; retained.mkdir(parents=True)
        for path in source_paths():
            target = retained / relative(path); target.parent.mkdir(parents=True, exist_ok=True); shutil.copyfile(path, target)
        (attempt / "status.json").write_text(json.dumps({"status": "REJECTED_RETAINED", "error": str(error), "commands": commands,
            "retained_sources": hashes(path for path in retained.rglob("*") if path.is_file()),
            "retained_artifacts": hashes(path for path in artifact_root.rglob("*") if path.is_file())}, indent=2) + "\n", encoding="utf-8")
        raise


if __name__ == "__main__":
    main()
