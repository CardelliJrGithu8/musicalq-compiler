"""Read-only C016 retained COFF/PE audit; never generates or loads code."""
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess

import audit_c015

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C016/evidence"
DECODER = Path("C:/Program Files/LLVM/bin/llvm-objdump.exe")
DECODE_ROOT = ROOT / "artifacts/development-C016/root-audit"
PUBLIC_EXPORTS = {"aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"}
EVENT_EXPORTS = PUBLIC_EXPORTS | {"aud_query_events", "aud_process_events"}
HELPER_ERROR = "public module contains a helper call or stack probe"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def relative(path):
    return path.resolve().relative_to(ROOT).as_posix()


def recorded(path, record):
    name = relative(path)
    value = digest(path)
    assert record["artifact_hashes"][name] == value, f"Changed retained artifact: {name}"
    return {"path": name, "sha256": value}


def decoded_path(path):
    return DECODE_ROOT / (relative(path).replace("/", "_") + ".txt")


def disassemble(path):
    destination = decoded_path(path)
    assert not destination.exists(), "Refusing to overwrite retained decoding"
    listing = subprocess.check_output([str(DECODER), "-d", "--x86-asm-syntax=intel", str(path)], text=True)
    with destination.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(listing)
    return listing, {"path": relative(destination), "sha256": digest(destination)}


def stack_probe_relocations(path):
    """Require actual E8 AMD64_REL32 relocations to undefined __chkstk."""
    raw = path.read_bytes()
    machine, count, timestamp, symptr, nsyms, optional, flags = struct.unpack_from("<HHIIIHH", raw)
    assert machine == 0x8664 and optional == 0 and 20 + count * 40 <= len(raw)
    string_at = symptr + nsyms * 18
    assert symptr >= 20 + count * 40 and string_at + 4 <= len(raw)
    string_size = struct.unpack_from("<I", raw, string_at)[0]
    assert string_size >= 4 and string_at + string_size <= len(raw)
    strings = raw[string_at:string_at + string_size]
    names, index = {}, 0
    while index < nsyms:
        at = symptr + index * 18
        word = raw[at:at + 8]
        if word[:4] == b"\0" * 4:
            offset = struct.unpack_from("<I", word, 4)[0]
            assert 4 <= offset < len(strings)
            name = strings[offset:strings.index(b"\0", offset)].decode("ascii")
        else:
            name = word.split(b"\0", 1)[0].decode("ascii")
        value, section, kind, storage, auxiliary = struct.unpack_from("<IhHBB", raw, at + 8)
        names[index] = (name, section, value, storage)
        index += 1 + auxiliary
        assert index <= nsyms
    helpers = []
    for section_index in range(count):
        at = 20 + section_index * 40
        size, codeptr, relocptr = struct.unpack_from("<III", raw, at + 16)
        relocs = struct.unpack_from("<H", raw, at + 32)[0]
        characteristics = struct.unpack_from("<I", raw, at + 36)[0]
        assert relocs < 0xffff and not characteristics & 0x01000000
        assert codeptr + size <= len(raw) and relocptr + relocs * 10 <= len(raw)
        for relocation in range(relocs):
            offset, symbol, kind = struct.unpack_from("<IIH", raw, relocptr + relocation * 10)
            assert symbol in names
            if names[symbol][0] == "__chkstk":
                assert names[symbol][1:] == (0, 0, 2), "Stack probe must name an undefined external symbol"
                assert characteristics & 0x20000000 and kind == 4
                assert 1 <= offset and offset + 4 <= size and raw[codeptr + offset - 1] == 0xe8
                helpers.append({"section": section_index, "offset": offset, "type": "AMD64_REL32", "symbol": "__chkstk", "call_opcode": "e8"})
    assert helpers, "Rejected Poly O0 object lacks an actual stack-probe call relocation"
    return helpers


def candidates(record):
    root = ROOT / record["test_artifact_root"] / "public-literals"
    root.resolve().relative_to(ROOT / "artifacts/development-C016")
    objects, dlls, matrices, evidence = {}, {}, [], []
    for case in ["short", "payload", "poly"]:
        outcome_path = root / case / "build-results.json"
        evidence.append(recorded(outcome_path, record))
        rows = json.loads(outcome_path.read_text(encoding="utf-8"))
        assert isinstance(rows, list) and len(rows) == 4
        seen = set()
        for row in rows:
            assert set(row) == {"storage", "literal_policy", "opt", "events", "status", "dll", "error"}
            assert row["storage"] == "ssa" and row["literal_policy"] == "interned"
            assert type(row["opt"]) is int and row["opt"] in [0, 3] and type(row["events"]) is bool
            key = row["opt"], row["events"]
            assert key not in seen
            seen.add(key)
            variant = f"interned-O{row['opt']}-{'events' if row['events'] else 'ordinary'}"
            object_path = root / case / variant / "public-llvm.obj"
            dll_path = object_path.with_suffix(".dll")
            objects[object_path] = {"case": case, "opt": row["opt"], "events": row["events"], "status": row["status"]}
            if row["status"] == "accepted":
                assert row["error"] is None and isinstance(row["dll"], str)
                assert Path(row["dll"]).samefile(dll_path)
                dlls[dll_path] = {"case": case, "opt": row["opt"], "events": row["events"]}
            else:
                assert case == "poly" and row["opt"] == 0 and row["status"] == "rejected"
                assert row["dll"] is None and isinstance(row["error"], str) and HELPER_ERROR in row["error"]
                assert not dll_path.exists(), "Rejected diagnostic must not be linked/loaded"
            matrices.append({"case": case, **row})
        assert seen == {(0, False), (0, True), (3, False), (3, True)}
    cli = root / "cli-short"
    cli_path = cli / "cli-command.json"
    evidence.append(recorded(cli_path, record))
    command_record = json.loads(cli_path.read_text(encoding="utf-8"))
    command = command_record["command"]
    assert command_record["exit_code"] == 0 and len(command) == 17 and command[1] == "build"
    assert digest(Path(command[0])) == record["attempt_compiler_executable"]["sha256"]
    assert Path(command[2]).samefile(ROOT / "docs/development/C014/held-out.aud")
    assert Path(command[-1]).resolve() == cli.resolve()
    assert command[3:-1] == ["--abi", "public", "--public-events", "on", "--public-storage", "ssa",
        "--llvm-literals", "interned", "--backend", "llvm", "--llvm-opt", "3", "--out"]
    object_path = cli / "public-llvm.obj"
    dlls[object_path.with_suffix(".dll")] = {"case": "cli-short", "opt": 3, "events": True}
    objects[object_path] = {"case": "cli-short", "opt": 3, "events": True, "status": "accepted"}
    for extension in ["dll", "ll", "descriptor.bin", "metadata.json"]:
        path = cli / f"public-llvm.{extension}"
        recorded(path, record)
        assert path.read_bytes() == (root / f"short/interned-O3-events/public-llvm.{extension}").read_bytes()
    assert len(objects) == 13 and 11 <= len(dlls) <= 13
    assert set(objects) == set(root.rglob("*.obj")) and set(dlls) == set(root.rglob("*.dll"))
    prefix = relative(root) + "/"
    for extension, paths in [(".obj", objects), (".dll", dlls)]:
        assert {name for name in record["artifact_hashes"] if name.startswith(prefix) and name.endswith(extension)} == {relative(path) for path in paths}
        for path in paths:
            recorded(path, record)
    declared = record["literal_artifact_bindings"]
    assert set(declared["candidate_objects"]) == {relative(path) for path in objects}
    assert set(declared["candidate_dlls"]) == {relative(path) for path in dlls}
    assert len(declared["matrices"]) == len(matrices) == 12
    fields = ["case", "storage", "literal_policy", "opt", "events", "status", "dll", "error"]
    assert [{key: row[key] for key in fields} for row in declared["matrices"]] == matrices
    return objects, dlls, matrices, evidence


def main():
    destination = OUT / "root-machine-check.json"
    assert not destination.exists(), "Refusing to overwrite retained audit"
    record_path = OUT / "validation.json"
    record_hash = digest(record_path)
    record = json.loads(record_path.read_text(encoding="utf-8"))
    assert record["schema"] == 1 and record["decision"] == "C016"
    assert record["status"] == "SELECTED_PUBLIC_LLVM_SSA_LITERAL_INTERNING_PASS"
    assert record["public_storage"] == "ssa" and record["llvm_literals"] == "interned" and record["fallback"] is False
    assert audit_c015.ROOT == ROOT
    sources = {}
    for path in [Path(__file__).resolve(), ROOT / "scripts/audit_c015.py"]:
        sources[relative(path)] = digest(path)
        assert record["source_hashes"][relative(path)] == sources[relative(path)], "Audit source differs from pre-use freeze"
    objects, dlls, matrices, evidence = candidates(record)
    expected_processes = sum(2 if shape["events"] else 1 for shape in dlls.values())
    assert 17 <= expected_processes <= 20
    for path in list(objects) + list(dlls):
        assert not decoded_path(path).exists(), "Refusing to overwrite any planned decoding"
    decoder_digest = digest(DECODER)
    DECODE_ROOT.mkdir(parents=True, exist_ok=True)
    entries = []
    for path, shape in sorted(dlls.items()):
        metadata_path = path.with_suffix(".metadata.json")
        recorded(metadata_path, record)
        metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
        assert metadata["backend"] == "llvm" and metadata["public_storage"] == "ssa" and metadata["llvm_literals"] == "interned"
        assert metadata["llvm_opt"] == shape["opt"] and metadata["event_extension"] is shape["events"] and metadata["fallback"] is False
        assert 0 <= metadata["actual_maximum_stack_bytes"] < 4096
        listing, binding = disassemble(path)
        assert not re.search(r"\bcallq?\b", listing), "Linked image contains an actual call"
        names = ["aud_process", "aud_process_events"] if shape["events"] else ["aud_process"]
        for name in names:
            entry = audit_c015.audit(path, name, listing, binding)
            assert set(entry["exports"]) == (EVENT_EXPORTS if shape["events"] else PUBLIC_EXPORTS)
            assert entry["actual_stack_bytes"] <= metadata["actual_maximum_stack_bytes"]
            assert entry["sha256"] == record["artifact_hashes"][relative(path)]
            entries.append(entry)
    assert len(entries) == expected_processes
    diagnostics = []
    for path, shape in sorted(objects.items()):
        listing, binding = disassemble(path)
        calls = [line.strip() for line in listing.splitlines() if re.search(r"\bcallq?\b", line)]
        linked = shape["status"] == "accepted"
        assert path.with_suffix(".dll").is_file() == linked
        if linked:
            assert not calls, "Accepted object contains an actual call"
            helpers = []
        else:
            assert shape["case"] == "poly" and shape["opt"] == 0 and calls
            helpers = stack_probe_relocations(path)
            assert len(calls) == len(helpers), "Rejected object contains a call other than the proven stack probes"
        diagnostics.append({**recorded(path, record), "disassembly": binding, "linked": linked,
            "case": shape["case"], "opt": shape["opt"], "events": shape["events"], "helper_call_lines": calls,
            "stack_probe_relocations": helpers,
            "stack_adjustment_lines": [line.strip() for line in listing.splitlines() if re.search(r"\b(sub|add)\s+rsp,", line)]})
    assert digest(record_path) == record_hash, "Producing record changed during audit"
    assert digest(DECODER) == decoder_digest, "Decoder changed during audit"
    assert all(digest(ROOT / name) == value for name, value in sources.items()), "Audit source changed during audit"
    report = {"schema": 1, "decision": "C016", "status": "C016_RETAINED_MACHINE_UNWIND_CHECK_PASS",
        "execution_record_sha256": record_hash, "audit_source_sha256": sources[relative(Path(__file__))],
        "dependency_source_sha256": sources["scripts/audit_c015.py"], "dependency_source_path": "scripts/audit_c015.py",
        "decoder_tool": {"path": str(DECODER), "sha256": decoder_digest},
        "candidate_objects": sorted(relative(path) for path in objects), "candidate_dlls": sorted(relative(path) for path in dlls),
        "candidate_matrix_records": evidence, "candidate_outcomes": matrices,
        "objects": len(objects), "dlls": len(dlls), "processing_functions": len(entries), "entries": entries,
        "object_diagnostics": diagnostics, "maximum_actual_processing_frame": max(item["actual_stack_bytes"] for item in entries),
        "scope": "Exact C016 candidate population; unchanged C015 raw PE processing-function prolog/every return/GP-XMM/unwind and contiguous branch checks. Own linked/object decoding; genuine E8 AMD64_REL32 __chkstk for rejected Poly O0. No generation, module execution or timing."}
    with destination.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps(report, indent=2) + "\n")
    print(json.dumps({key: value for key, value in report.items() if key not in ["entries", "object_diagnostics", "candidate_outcomes"]}, indent=2))


if __name__ == "__main__":
    main()
