"""Independent C020 retained-data reader; never generates or loads code."""
import hashlib
import json
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[4]
OUT = ROOT / "docs/development/C020/evidence"
PREVIOUS_PATH = "docs/development/C019/evidence/validation.json"
PREVIOUS_SHA = "211e3b0f586b1e71cedab33f773c3347b962916da6c3a9987e2c7f462863b64d"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            assert key not in result, f"Duplicate JSON field: {key}"
            result[key] = value
        return result
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def relative(path):
    return path.resolve().relative_to(ROOT.resolve()).as_posix()


def retained_path(name):
    # Rust's canonical Windows paths may use the absolute drive-letter prefix.
    # Do not rewrite UNC, device, or relative paths into apparent local evidence.
    value = str(name)
    if value.startswith("\\\\?\\"):
        assert len(value) > 6 and value[4].isalpha() and value[5:7] == ":\\"
        value = value[4:]
    path = Path(value)
    if not path.is_absolute():
        path = ROOT / path
    path.resolve().relative_to(ROOT.resolve())
    return path


class Evidence:
    def __init__(self):
        self.identities = {}

    def bind(self, name, expected=None):
        path = retained_path(name)
        actual = digest(path)
        if expected is not None:
            assert actual == expected, f"Changed retained identity: {relative(path)}"
        key = relative(path)
        if key in self.identities:
            assert self.identities[key] == actual
        self.identities[key] = actual
        return path

    def mapping(self, identities):
        for name, expected in identities.items():
            self.bind(name, expected)


def review_common(record, evidence):
    assert record["schema"] == 1 and record["decision"] == "C020"
    assert record["release_tests_total"] == sum(record["release_test_group_counts"])
    for key in ["artifact_hashes", "historical_evidence_hashes", "executables"]:
        evidence.mapping(record[key])
    art = ROOT / "artifacts/development-C020"
    actual = {relative(path): digest(path) for path in art.rglob("*")
              if path.is_file() and path.relative_to(art).parts[0] != "delivery"}
    assert actual == record["artifact_hashes"], "Artifact inventory is incomplete or changed"
    assert set(record["source_archive"]) == set(record["source_hashes"])
    for name, archived in record["source_archive"].items():
        expected = record["source_hashes"][name]
        assert archived["sha256"] == expected
        evidence.bind(archived["path"], expected)
        # Current-source correspondence is a review-time observation, not a
        # durable identity in the receipt for future historical validation.
        assert digest(retained_path(name)) == expected
    for command in record["commands"]:
        assert command["exit_code"] == 0
        evidence.bind(command["log"], command["sha256"])
    snapshot = ROOT / record["attempt"] / "pre-execution-review.md"
    assert "C020_SOURCE_PROTOCOL_ACCEPTED" in snapshot.read_text(encoding="utf-8")
    assert read(snapshot.parent / "pre-execution-hashes.json") == record["source_hashes"]
    evidence.bind(snapshot)
    evidence.bind(snapshot.parent / "pre-execution-hashes.json")
    for path in OUT.glob("attempt-*/*"):
        if path.is_file() and path.suffix != ".pyc":
            evidence.bind(path)
    predecessor = record["predecessor"]
    assert predecessor["path"] == PREVIOUS_PATH and predecessor["sha256"] == PREVIOUS_SHA
    previous_path = evidence.bind(predecessor["path"], predecessor["sha256"])
    previous = read(previous_path)
    assert previous["decision"] == "C019" and previous["release_tests_total"] == 116
    assert record["tool_hashes"] == previous["tool_hashes"]
    assert record["frontend_revision"] == previous["frontend_revision"] == "63963bbcaf10b6cf01e1df1909239981d4a192a1"
    prefix = previous["test_artifact_root"] + "/"
    expected = {name: value for name, value in previous["artifact_hashes"].items()
                if name.startswith(prefix) and name.endswith((".bin", ".dll"))}
    bindings = record["legacy_generated_byte_bindings"]
    assert {row["previous_path"]: row["sha256"] for row in bindings} == expected
    assert len(bindings) == len(expected) == 949
    for row in bindings:
        assert row["path"] == record["test_artifact_root"] + "/" + row["previous_path"].removeprefix(prefix)
        evidence.bind(row["path"], row["sha256"])
        evidence.bind(row["previous_path"], row["sha256"])
    emissions = {name: value for name, value in previous["artifact_hashes"].items()
                 if name.startswith(prefix) and Path(name).name.startswith("public-")
                 and name.endswith((".ll", ".descriptor.bin", ".metadata.json"))
                 and not name.endswith(".optimized.ll")}
    emitted = record["unchanged_public_emission_bindings"]
    assert {row["previous_path"]: row["sha256"] for row in emitted} == emissions
    assert len(emitted) == 175
    for row in emitted:
        assert row["path"] == record["test_artifact_root"] + "/" + row["previous_path"].removeprefix(prefix)
        evidence.bind(row["path"], row["sha256"])
        evidence.bind(row["previous_path"], row["sha256"])
    return previous


OWNED = ["dll", "plan", "program.txt", "descriptor.bin", "ll", "optimized.ll", "obj", "bin", "s",
         "disassembly.txt", "object-diagnostics.json", "headers.txt", "metadata.json", "commands.txt",
         "compact.txt", "allocation.txt", "allocation.json", "source.aud", "wav", "lib", "exp", "build-state.json"]


def family(directory, stem):
    result = {}
    for suffix in OWNED:
        name = stem + "." + suffix
        path = directory / name
        if path.exists():
            assert path.is_file() and not path.is_symlink()
            result[name] = digest(path)
    return result


def attempt(directory, stem, number):
    return directory / ".musicalq-history" / stem / f"attempt-{number:06}"


def status(path, directory, stem, number, expected, evidence, phase=None, cleanup=True, current=False, root_started=True):
    evidence.bind(path)
    row = read(path)
    assert row["schema"] == 1 and row["scope"] == "compiler-artifact"
    assert row["stem"] == stem and row["attempt"] == number and row["status"] == expected
    assert row["phase"] == (phase or ("finalize" if expected == "accepted" else "emission"))
    assert row["root_started"] is root_started and row["cleanup_complete"] is cleanup
    history = Path(row["history"])
    assert retained_path(history if history.is_absolute() else directory / history).resolve() == attempt(directory, stem, number).resolve()
    if expected == "accepted":
        assert row["error"] is None
    else:
        assert isinstance(row["error"], str) and row["error"]
    if current:
        assert (directory / f"{stem}.build-state.json").read_bytes() == path.read_bytes()
    assert not (directory / f".{stem}.build-lock").exists()
    return row


def previous_inventory(directory, stem, number, evidence):
    archived = attempt(directory, stem, number)
    manifest = evidence.bind(archived / "previous-files.txt")
    listed = manifest.read_text(encoding="utf-8").splitlines()
    assert len(listed) == len(set(listed))
    actual = family(archived / "previous", stem)
    assert set(listed) == set(actual)
    assert set(path.name for path in (archived / "previous").iterdir()) == set(actual)
    evidence.mapping({relative(archived / "previous" / name): value for name, value in actual.items()})
    return actual


def normalized_standard_object(path):
    raw = path.read_bytes()
    assert len(raw) >= 20
    machine, count, _, symptr, nsyms, optional, _ = struct.unpack_from("<HHIIIHH", raw)
    assert machine == 0x8664 and 0 < count <= 96 and optional == 0
    assert 20 + count * 40 <= symptr <= len(raw)
    strings_at = symptr + nsyms * 18
    assert strings_at + 4 <= len(raw)
    strings_size, = struct.unpack_from("<I", raw, strings_at)
    assert strings_size >= 4 and strings_at + strings_size <= len(raw)
    # Complete byte correspondence with the retained standard object validates
    # this exact timestamp-only operation; no padding or section data is removed.
    return raw[:4] + b"\0" * 4 + raw[8:]


def compare_object(current, old, evidence):
    evidence.bind(current)
    evidence.bind(old)
    assert normalized_standard_object(current) == normalized_standard_object(old)


def review_integration(record, previous, evidence):
    root = ROOT / record["test_artifact_root"] / "artifact-reuse"
    directory = root / "public-api"
    stem = "public-llvm"
    prior = attempt(directory, stem, 2) / "previous"
    failed = attempt(directory, stem, 3) / "previous"
    for number, expected in [(1, "accepted"), (2, "rejected"), (3, "accepted")]:
        status(attempt(directory, stem, number) / "result.json", directory, stem, number, expected, evidence)
        previous_inventory(directory, stem, number, evidence)
    assert not list((attempt(directory, stem, 1) / "previous").iterdir())
    status(prior / f"{stem}.build-state.json", directory, stem, 1, "accepted", evidence)
    status(failed / f"{stem}.build-state.json", directory, stem, 2, "rejected", evidence)
    status(directory / f"{stem}.build-state.json", directory, stem, 3, "accepted", evidence)
    assert (prior / f"{stem}.build-state.json").read_bytes() == (attempt(directory, stem, 1) / "result.json").read_bytes()
    assert (failed / f"{stem}.build-state.json").read_bytes() == (attempt(directory, stem, 2) / "result.json").read_bytes()
    assert (directory / f"{stem}.build-state.json").read_bytes() == (attempt(directory, stem, 3) / "result.json").read_bytes()
    oldroot = ROOT / previous["test_artifact_root"] / "public-literals/poly"
    accepted_old = oldroot / "interned-O3-ordinary"
    rejected_old = oldroot / "interned-O0-ordinary"
    for suffix in ["dll", "ll", "descriptor.bin", "metadata.json", "object-diagnostics.json"]:
        old = accepted_old / f"{stem}.{suffix}"
        evidence.bind(old, previous["artifact_hashes"][relative(old)])
        for current in [prior / f"{stem}.{suffix}", directory / f"{stem}.{suffix}"]:
            evidence.bind(current, digest(old))
    for suffix in ["ll", "descriptor.bin", "object-diagnostics.json"]:
        old = rejected_old / f"{stem}.{suffix}"
        evidence.bind(old, previous["artifact_hashes"][relative(old)])
        evidence.bind(failed / f"{stem}.{suffix}", digest(old))
    compare_object(prior / f"{stem}.obj", accepted_old / f"{stem}.obj", evidence)
    compare_object(directory / f"{stem}.obj", accepted_old / f"{stem}.obj", evidence)
    compare_object(failed / f"{stem}.obj", rejected_old / f"{stem}.obj", evidence)
    for suffix in ["dll", "metadata.json", "headers.txt", "lib", "exp", "source.aud", "wav"]:
        assert not (failed / f"{stem}.{suffix}").exists()
    listing = (failed / f"{stem}.commands.txt").read_text(encoding="utf-8")
    assert not any("lld-link" in line and '"/dll"' in line for line in listing.splitlines())
    diagnostic = read(failed / f"{stem}.object-diagnostics.json")
    assert diagnostic["status"] == "complete" and diagnostic["disassembly_call_count"] == 1
    assert diagnostic["calls"][0]["classification"] == "stack_probe"
    assert diagnostic["calls"][0]["symbol"] == "__chkstk"
    assert max(row["total_bytes"] for row in diagnostic["object_unwind_frames"]) == 4904
    cli = root / "cli/output"
    native = "public-native"
    first = attempt(cli, native, 2) / "previous"
    for number in [1, 2]:
        status(attempt(cli, native, number) / "result.json", cli, native, number, "accepted", evidence)
        previous_inventory(cli, native, number, evidence)
    status(first / f"{native}.build-state.json", cli, native, 1, "accepted", evidence)
    status(cli / f"{native}.build-state.json", cli, native, 2, "accepted", evidence)
    assert (first / f"{native}.build-state.json").read_bytes() == (attempt(cli, native, 1) / "result.json").read_bytes()
    assert (cli / f"{native}.build-state.json").read_bytes() == (attempt(cli, native, 2) / "result.json").read_bytes()
    assert (first / f"{native}.source.aud").read_bytes() == b"processor Reused { output y:f32; process { y=0.25; } }\n"
    assert (cli / f"{native}.source.aud").read_bytes() == b"processor Reused { output y:f32; process { y=-0.5; } }\n"
    assert (first / f"{native}.compact.txt").is_file()
    assert not (cli / f"{native}.compact.txt").exists()
    for suffix in ["descriptor.bin", "dll"]:
        assert digest(first / f"{native}.{suffix}") != digest(cli / f"{native}.{suffix}")
    requests = root / "cli/requests"
    for label, success in [("first-compact", True), ("invalid-source", False), ("invalid-policy", False), ("second-legacy", True)]:
        saved = requests / label
        for name in ["command.txt", "stdout.log", "stderr.log", "status.txt"]:
            evidence.bind(saved / name)
        result = (saved / "status.txt").read_text(encoding="utf-8").strip()
        assert result == ("exit code: 0" if success else "exit code: 1")
        command = (saved / "command.txt").read_text(encoding="utf-8")
        assert "build" in command and "--abi public" in command and "--backend native" in command
        if success:
            assert (saved / "stderr.log").read_bytes() == b""
            assert "built" in (saved / "stdout.log").read_text(encoding="utf-8")
    assert (requests / "first-compact/input.aud").read_bytes() == (first / f"{native}.source.aud").read_bytes()
    assert (requests / "second-legacy/input.aud").read_bytes() == (cli / f"{native}.source.aud").read_bytes()
    assert (requests / "invalid-source/input.aud").read_bytes() == b"processor malformed"
    assert (requests / "invalid-policy/source-absent.txt").read_bytes() == b"input path absent before request\n"
    assert not (requests / "invalid-policy/input.aud").exists()
    policy_error = (requests / "invalid-policy/stderr.log").read_text(encoding="utf-8")
    assert "SSA public storage requires llvm" in policy_error and "does-not-exist.aud" not in policy_error
    for current, current_stem in [(directory, stem), (cli, native)]:
        assert not (current / f".{current_stem}.build-lock").exists()
        assert (current / "other-backend.dll").read_bytes() == b"unrelated backend sentinel\n"
        assert (current / "user-notes/keep.bin").read_bytes() == bytes([0, 255, 12, 34])
        assert (current / f"{current_stem}.notes.txt").read_bytes() == b"this prefix does not grant ownership\n"
        assert (current / "user-notes/empty").is_dir()
    return {"public_requests": 3, "cli_requests": 2, "genuine_rejection": "__chkstk",
            "rejected_processing_unwind_bytes": 4904, "accepted_and_rejected_archives_correspond": True,
            "selected_complete_coff_timestamp_only_pairs": 3, "old_success_outputs_equal_c019": True,
            "cli_source_and_optional_provenance": True, "unrelated_sentinels_intact": True}


def labelled(path, label, stem="demo", suffix=None):
    suffix = suffix or path.name.removeprefix(stem + ".")
    assert path.read_bytes() == f"DATA ONLY: {label} {stem}.{suffix}\n".encode()


def review_guard(record, evidence):
    root = ROOT / record["test_artifact_root"] / "output-lifecycle-unit"
    for name in ["archive", "conflicts", "locked-dll", "late-errors"]:
        assert (root / name / "FIXTURE.txt").read_bytes() == b"DATA-ONLY filesystem lifecycle control. Fake DLL/bin/object bytes are never loaded or executed.\n"
    archive = root / "archive"
    prior = attempt(archive, "demo", 2) / "previous"
    failed = attempt(archive, "demo", 3) / "previous"
    for number, expected in [(1, "accepted"), (2, "rejected"), (3, "accepted")]:
        status(attempt(archive, "demo", number) / "result.json", archive, "demo", number, expected, evidence,
               current=number == 3)
        previous_inventory(archive, "demo", number, evidence)
    assert len(family(prior, "demo")) == len(OWNED)
    for suffix in OWNED:
        if suffix != "build-state.json":
            labelled(prior / f"demo.{suffix}", "accepted one")
            labelled(archive / f"other.{suffix}", "other family", "other", suffix)
    assert (prior / "demo.build-state.json").read_bytes() == (attempt(archive, "demo", 1) / "result.json").read_bytes()
    assert family(failed, "demo").keys() == {"demo.obj", "demo.commands.txt", "demo.build-state.json"}
    assert (failed / "demo.obj").read_bytes() == b"DATA ONLY: rejected object two\n"
    assert (failed / "demo.commands.txt").read_bytes() == b"DATA ONLY: rejected commands two\n"
    assert (failed / "demo.build-state.json").read_bytes() == (attempt(archive, "demo", 2) / "result.json").read_bytes()
    required = ["dll", "obj", "plan", "descriptor.bin", "metadata.json", "commands.txt", "headers.txt", "disassembly.txt"]
    assert set(family(archive, "demo")) == {f"demo.{suffix}" for suffix in required + ["build-state.json"]}
    for suffix in required:
        labelled(archive / f"demo.{suffix}", "accepted three")
    assert (archive / "unrelated/keep.dat").read_bytes() == bytes([0, 255, 17])
    assert (archive / "unrelated/empty").is_dir()
    assert (archive / "demo.notes.txt").read_bytes() == b"prefix matching does not imply ownership\n"
    conflicts = root / "conflicts"
    for name in ["owned-slot", "history-root", "history-family", "existing-lock"]:
        current = conflicts / name
        for suffix in required:
            if name == "owned-slot" and suffix == "obj":
                assert (current / "demo.obj").is_dir()
                assert (current / "demo.obj/user.txt").read_bytes() == b"keep this conflicting directory\n"
            else:
                labelled(current / f"demo.{suffix}", "prior files")
        assert not (current / "demo.build-state.json").exists()
        assert not list(current.glob(".musicalq-history/**/result.json"))
    assert (conflicts / "history-root/.musicalq-history").read_bytes() == b"conflicting history file\n"
    assert (conflicts / "history-family/.musicalq-history/demo").read_bytes() == b"conflicting family file\n"
    assert (conflicts / "existing-lock/.demo.build-lock").read_bytes() == b"external existing lock must remain\n"
    held = conflicts / "held-lock"
    status(attempt(held, "demo", 1) / "result.json", held, "demo", 1, "rejected", evidence, current=True)
    status(attempt(held, "other", 1) / "result.json", held, "other", 1, "accepted", evidence, current=True)
    assert (held / "demo.obj").read_bytes() == b"DATA ONLY: active object\n"
    for suffix in required:
        labelled(held / f"other.{suffix}", "independent other family", "other", suffix)
    locked = root / "locked-dll"
    for number, expected, phase, cleanup in [(1, "accepted", "finalize", True), (2, "rejected", "preparation", False), (3, "accepted", "finalize", True)]:
        status(attempt(locked, "demo", number) / "result.json", locked, "demo", number, expected, evidence,
               phase=phase, cleanup=cleanup, current=number == 3)
        previous_inventory(locked, "demo", number, evidence)
    accepted = attempt(locked, "demo", 2) / "previous"
    preparation = attempt(locked, "demo", 3) / "previous"
    assert len(family(accepted, "demo")) == len(OWNED)
    assert set(family(preparation, "demo")) == set(family(accepted, "demo"))
    for suffix in OWNED:
        if suffix != "build-state.json":
            labelled(accepted / f"demo.{suffix}", "accepted before lock")
            assert digest(accepted / f"demo.{suffix}") == digest(preparation / f"demo.{suffix}")
    assert (accepted / "demo.build-state.json").read_bytes() == (attempt(locked, "demo", 1) / "result.json").read_bytes()
    assert (preparation / "demo.build-state.json").read_bytes() == (attempt(locked, "demo", 2) / "result.json").read_bytes()
    assert "cannot clear owned output" in read(attempt(locked, "demo", 2) / "result.json")["error"]
    assert not (attempt(locked, "demo", 2) / "rejected").exists()
    for suffix in required:
        labelled(locked / f"demo.{suffix}", "accepted after lock")
    assert set(family(locked, "demo")) == {f"demo.{suffix}" for suffix in required + ["build-state.json"]}
    assert not (locked / "demo.source.aud").exists() and not (locked / "demo.wav").exists()
    blocked = locked / "copy-blocked"
    status(attempt(blocked, "demo", 1) / "result.json", blocked, "demo", 1, "accepted", evidence, current=True)
    row = status(attempt(blocked, "demo", 2) / "result.json", blocked, "demo", 2, "rejected", evidence,
                 phase="preparation", cleanup=True, root_started=False)
    assert "cannot snapshot" in row["error"]
    assert len(family(blocked, "demo")) == len(OWNED)
    for suffix in OWNED:
        if suffix != "build-state.json":
            labelled(blocked / f"demo.{suffix}", "accepted before copy failure")
    assert not (attempt(blocked, "demo", 2) / "previous-files.txt").exists()
    assert not (attempt(blocked, "demo", 2) / "rejected").exists()
    partial = attempt(blocked, "demo", 2) / "previous"
    assert set(path.name for path in partial.iterdir()) == {"demo.dll"}
    assert (partial / "demo.dll").read_bytes() == b"", "Partial destination is not a verified prior snapshot"
    late = root / "late-errors"
    cases = [("quarantine", "emission", True, "late rejection", "controlled late rejection"),
             ("missing-required", "finalize", True, "missing final header", "accepted output missing headers.txt"),
             ("receipt-directory", "finalize", False, "receipt failure", "cannot record current output state"),
             ("commands-directory", "emission", True, "commands log failure", "cannot retain commands log")]
    for name, phase, cleanup, label, error in cases:
        current = late / name
        row = status(attempt(current, "demo", 1) / "result.json", current, "demo", 1, "rejected", evidence,
                     phase=phase, cleanup=cleanup, current=name != "receipt-directory")
        assert error in row["error"]
        assert not (current / "demo.dll").exists() and not (current / "demo.metadata.json").exists()
        for suffix in ["dll", "metadata.json"]:
            labelled(attempt(current, "demo", 1) / f"rejected/demo.{suffix}", label)
        labelled(current / "demo.obj", label)
    assert (late / "receipt-directory/demo.build-state.json").is_dir()
    assert not (late / "missing-required/demo.headers.txt").exists()
    assert (late / "commands-directory/demo.commands.txt").is_dir()
    assert "first emission failure" in read(attempt(late / "commands-directory", "demo", 1) / "result.json")["error"]
    abandoned = late / "abandoned"
    row = status(attempt(abandoned, "demo", 1) / "result.json", abandoned, "demo", 1, "rejected", evidence, current=True)
    assert "output attempt abandoned before completion" in row["error"]
    assert (abandoned / "demo.obj").read_bytes() == b"DATA ONLY: abandoned partial object\n"
    assert not (abandoned / "demo.dll").exists()
    return {"data_only_unit_groups": 4, "managed_conflicts_and_exclusive_locks": True,
            "snapshot_read_failure_precedes_root_change": True,
            "prior_delete_locked_plain_file_preserved": True, "late_image_and_metadata_quarantined": True,
            "receipt_and_logging_failures_explicit": True, "abandoned_attempt_rejected": True,
            "generated_code_loaded": False, "crash_or_loaded_dll_proof": False}


def review_all_receipts(record, evidence):
    regression = ROOT / record["test_artifact_root"]
    rows = []
    for path in sorted(regression.rglob("result.json")):
        if path.parent.parent.parent.name != ".musicalq-history":
            continue
        row = read(path)
        directory = path.parent.parent.parent.parent
        assert row["schema"] == 1 and row["scope"] == "compiler-artifact"
        assert row["status"] in ["accepted", "rejected"] and row["phase"] in ["preparation", "emission", "finalize"]
        assert type(row["attempt"]) is int and row["attempt"] > 0
        assert type(row["cleanup_complete"]) is bool and type(row["root_started"]) is bool
        assert path.parent.name == f'attempt-{row["attempt"]:06}' and path.parent.parent.name == row["stem"]
        assert (directory / row["history"]).resolve() == path.parent.resolve()
        if row["status"] == "accepted":
            assert row["error"] is None and row["phase"] == "finalize" and row["cleanup_complete"] and row["root_started"]
        else:
            assert isinstance(row["error"], str) and row["error"]
        evidence.bind(path)
        rows.append({"path": relative(path), "sha256": digest(path), "status": row["status"], "phase": row["phase"],
                     "stem": row["stem"], "attempt": row["attempt"], "cleanup_complete": row["cleanup_complete"]})
    assert rows == record["lifecycle_bindings"]
    return {"all_lifecycle_receipts": len(rows), "rejected_receipts": sum(row["status"] == "rejected" for row in rows),
            "incomplete_cleanup_receipts": sum(not row["cleanup_complete"] for row in rows)}


def main():
    target = OUT / "independent-review.json"
    assert not target.exists(), "Refusing to overwrite independent review receipt"
    evidence = Evidence()
    validation = evidence.bind(OUT / "validation.json")
    record = read(validation)
    assert record["status"] == "SELECTED_EXACT_OUTPUT_REUSE_PASS" and record["release_tests_total"] == 122
    assert record["lifecycle_only"] is True and record["admission_changed"] is False
    assert record["default_changed"] is False and record["fallback"] is False
    assert record["audio_runtime_performance_measured"] is False and record["compile_time_measured"] is False
    previous = review_common(record, evidence)
    integration = review_integration(record, previous, evidence)
    guards = review_guard(record, evidence)
    receipts = review_all_receipts(record, evidence)
    assert digest(Path(__file__)) == record["source_hashes"][relative(Path(__file__))]
    # The deliberate pre-use source freeze binds this reader through its
    # immutable archived copy. Live source names stay out of durable evidence.
    durable = {name: value for name, value in evidence.identities.items() if name not in record["source_hashes"]}
    result = {"schema": 1, "status": "C020_INDEPENDENT_REVIEW_PASS", "validation_sha256": digest(validation),
              "integration": integration, "data_only_guards": guards, "receipts": receipts,
              "inherited_complete_binaries": 949, "public_emission_files": 175,
              "source_archive_files": len(record["source_archive"]), "evidence_hashes": durable}
    with target.open("x", encoding="utf-8", newline="\n") as output:
        output.write(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"status": result["status"], "evidence_identities": len(durable),
                      **integration, **guards, **receipts}, sort_keys=True))


if __name__ == "__main__":
    main()
