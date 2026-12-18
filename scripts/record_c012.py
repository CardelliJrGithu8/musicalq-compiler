"""Run one independently accepted C012 event-module gate and preserve failures.

The PE parser shares C010 byte utilities and structural rules, with the actual
compiler eight-export/timestamp-zero policy. Old C010/C011 parsers stay intact.
"""
from collections import Counter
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
from record_c011 import descriptor, compiler_public_bindings, encoder_bindings, verify_held_out_data as verify_c011_held_out
from cooperation_artifacts import Bytes, require, ascii_name, AMD64, EXECUTE, WRITE, MANDATORY, coff

OUT = ROOT / "docs/development/C012/evidence"
ARTIFACTS = ROOT / "artifacts/development-C012"
DEC = ROOT / "docs/development/C012/declaration.json"
HISTORY = ["C003", "C004", "C005", "C006", "C007", "C008", "C009", "C010", "C011"]
STATUS = "SELECTED_COMPILER_PUBLIC_EVENTS_PASS"
EXPORTS = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process", "aud_query_events", "aud_process_events"]
GROUPS = [10, 8, 13, 8, 8, 4, 1, 1, 6, 8, 9, 8]


def check_event_pe(path: Path) -> dict:
    """Parse actual compiler eight-export PE bytes without loading code."""
    count = 8
    source = Bytes(path)
    require(source.take(0, 2) == b"MZ", "missing DOS header")
    pe = source.u32(0x3c)
    require(pe >= 0x40 and source.take(pe, 4) == b"PE\0\0", "missing PE signature")
    machine, section_count, timestamp, _, _, optional_size, characteristics = source.unpack("<HHIIIHH", pe + 4)
    optional = pe + 24
    require(machine == AMD64 and characteristics & 0x2000 and section_count > 0, "expected AMD64 DLL")
    require(optional_size >= 240 and source.u16(optional) == 0x20b, "expected complete PE32+ optional header")
    source.take(optional, optional_size)
    require(source.u32(optional + 16) == 0, "DLL unexpectedly has an entry point")
    require(source.u32(optional + 108) == 16, "expected 16 PE data directories")
    image_size, header_size = source.u32(optional + 56), source.u32(optional + 60)
    table = optional + optional_size
    source.take(table, section_count * 40)
    require(table + section_count * 40 <= header_size <= len(source.data), "invalid PE header extent")
    sections = []
    raw_ranges = []
    for i in range(section_count):
        at = table + i * 40
        name = ascii_name(source.take(at, 8).split(b"\0", 1)[0], "PE section")
        virtual_size, rva, raw_size, raw_at = source.unpack("<IIII", at + 8)
        flags = source.u32(at + 36)
        extent = max(virtual_size, raw_size)
        require(extent and rva >= header_size and rva + extent <= image_size, "PE section outside mapped image")
        if raw_size:
            require(raw_at >= header_size, "PE section data overlaps headers")
            source.take(raw_at, raw_size)
            raw_ranges.append((raw_at, raw_at + raw_size))
        sections.append({"name": name, "rva": rva, "virtual_size": virtual_size,
                         "raw_size": raw_size, "raw_at": raw_at, "flags": flags, "extent": extent})
    for ranges in (sorted(raw_ranges), sorted((s["rva"], s["rva"] + s["extent"]) for s in sections)):
        require(all(a[1] <= b[0] for a, b in zip(ranges, ranges[1:])), "overlapping PE sections")

    def mapped(rva: int, size: int, executable: bool | None = None) -> tuple[int, dict]:
        require(size > 0, "zero-sized RVA read")
        found = [s for s in sections if s["rva"] <= rva and rva + size <= s["rva"] + min(s["raw_size"], s["virtual_size"] or s["raw_size"])]
        require(len(found) == 1, f"RVA {rva:#x}+{size:#x} outside backed section")
        section = found[0]
        if executable is not None:
            require(bool(section["flags"] & EXECUTE) == executable, "RVA has unexpected executable placement")
        return section["raw_at"] + rva - section["rva"], section

    def at_rva(rva: int, size: int, executable: bool | None = None) -> bytes:
        offset, _ = mapped(rva, size, executable)
        return source.take(offset, size)

    def rva_u32(rva: int) -> int:
        return struct.unpack("<I", at_rva(rva, 4, False))[0]

    def c_string(rva: int) -> str:
        offset, section = mapped(rva, 1, False)
        limit = section["raw_at"] + min(section["raw_size"], section["virtual_size"] or section["raw_size"])
        end = source.data.find(b"\0", offset, limit)
        require(end != -1, "unterminated PE export string")
        return ascii_name(source.data[offset:end], "PE export string")

    directories = [source.unpack("<II", optional + 112 + 8 * i) for i in range(16)]
    for i, (rva, size) in enumerate(directories):
        require(bool(rva) == bool(size), f"inconsistent PE directory {i}")
    import_directories = {str(i): {"rva": directories[i][0], "bytes": directories[i][1]} for i in (1, 11, 12, 13)}
    require(all(directories[i] == (0, 0) for i in (1, 11, 12, 13)), "PE imports/bound imports/IAT/delay imports present")
    # The pinned audited objects need no TLS, runtime initialization, resources,
    # relocation or load-config work. Derived fixtures retain this subset.
    require(all(not rva for i, (rva, _) in enumerate(directories) if i not in (0, 3, 6)),
            "PE data directory outside audited export/exception/debug subset")
    executable = [s for s in sections if s["flags"] & EXECUTE]
    require(executable and all(not s["flags"] & WRITE for s in executable), "missing/non-read-only executable section")

    export_rva, export_bytes = directories[0]
    require(export_bytes >= 40, "missing/truncated PE export directory")
    export = at_rva(export_rva, export_bytes, False)
    _, _, _, _, dll_name, ordinal_base, functions, names, addresses, name_table, ordinals = struct.unpack("<IIHHIIIIIII", export[:40])
    require(functions == names == count, "PE export count differs from selected contract")
    c_string(dll_name)
    at_rva(addresses, count * 4, False)
    at_rva(name_table, count * 4, False)
    at_rva(ordinals, count * 2, False)
    exports = []
    ordinal_seen = set()
    for i in range(count):
        name = c_string(rva_u32(name_table + i * 4))
        ordinal = struct.unpack("<H", at_rva(ordinals + i * 2, 2, False))[0]
        require(ordinal < count and ordinal not in ordinal_seen, "invalid/duplicate PE export ordinal")
        ordinal_seen.add(ordinal)
        address = rva_u32(addresses + ordinal * 4)
        require(not export_rva <= address < export_rva + export_bytes, "forwarded PE export")
        mapped(address, 1, True)
        exports.append({"name": name, "rva": address, "ordinal": ordinal_base + ordinal})
    expected = MANDATORY | ({"aud_query_events"} if count >= 7 else set()) | ({"aud_process_events"} if count == 8 else set())
    actual_names = [e["name"] for e in exports]
    require(actual_names == sorted(expected) and len(set(actual_names)) == count,
            "PE export names/order differ from mandatory plus selected event contract")
    require(len({e["rva"] for e in exports}) == count, "PE exports alias one function")

    exception_rva, exception_bytes = directories[3]
    require(exception_bytes > 0 and exception_bytes % 12 == 0, "missing/partial PE runtime-function records")
    exception = at_rva(exception_rva, exception_bytes, False) if exception_bytes else b""
    runtime_functions = []
    previous_end = 0
    nonvolatile = {3, 5, 6, 7, 12, 13, 14, 15}
    for i in range(exception_bytes // 12):
        begin, end, unwind = struct.unpack_from("<III", exception, i * 12)
        require(previous_end <= begin < end, "unordered/overlapping PE runtime-function ranges")
        _, begin_section = mapped(begin, end - begin, True)
        previous_end = end
        header, prologue, code_count, frame = at_rva(unwind, 4, False)
        require(unwind % 4 == 0 and header == 1 and frame == 0,
                "unwind outside C010 version1/no-handler/no-frame-register subset")
        require(prologue <= end - begin, "unwind prologue exceeds function")
        codes = at_rva(unwind + 4, ((code_count + 1) // 2) * 4, False) if code_count else b""
        slots, stack, saved_ranges = [], 0, []
        slot, previous_offset = 0, prologue
        while slot < code_count:
            offset, encoded = codes[2 * slot:2 * slot + 2]
            opcode, info = encoded & 15, encoded >> 4
            require(offset <= previous_offset, "unwind code offsets exceed prologue/are unordered")
            previous_offset = offset
            used, amount = 1, 0
            if opcode == 0:
                require(info in nonvolatile, "unwind push of volatile/invalid register")
                amount = 8
            elif opcode == 1:
                require(info in (0, 1), "invalid UWOP_ALLOC_LARGE form")
                used = 2 if info == 0 else 3
                require(slot + used <= code_count, "truncated UWOP_ALLOC_LARGE")
                amount = struct.unpack_from("<H", codes, 2 * (slot + 1))[0] * 8 if info == 0 else struct.unpack_from("<I", codes, 2 * (slot + 1))[0]
                require(amount > 0 and amount % 8 == 0, "invalid large unwind allocation")
            elif opcode == 2:
                amount = info * 8 + 8
            elif opcode in (4, 5, 8, 9):
                require(info in nonvolatile if opcode in (4, 5) else 6 <= info <= 15, "unwind save of volatile/invalid register")
                used = 2 if opcode in (4, 8) else 3
                require(slot + used <= code_count, "truncated unwind save")
                width = 8 if opcode in (4, 5) else 16
                saved_offset = struct.unpack_from("<H", codes, 2 * (slot + 1))[0] * width if opcode in (4, 8) else struct.unpack_from("<I", codes, 2 * (slot + 1))[0]
                saved_ranges.append((saved_offset, width))
            else:
                raise ValueError(f"unwind opcode {opcode} outside audited subset")
            require(slot + used <= code_count, "truncated unwind operand")
            stack += amount
            slots.append({"code_offset": offset, "opcode": opcode, "info": info, "slots": used, "stack_added": amount})
            slot += used
        require(stack < 4096, "runtime function reaches the compiler 4096-byte stack bound")
        require(all(offset + width <= stack for offset, width in saved_ranges), "unwind register save exceeds the decoded complete stack extent")
        runtime_functions.append({"begin": begin, "end": end, "unwind_rva": unwind,
                                  "executable_section": begin_section["name"], "prologue_bytes": prologue,
                                  "code_slots": code_count, "stack_bytes": stack, "codes": slots,
                                  "export_names": [e["name"] for e in exports if e["rva"] == begin]})

    described = {item["begin"] for item in runtime_functions}
    for item in exports:
        if item["name"] in ("aud_process", "aud_process_events"):
            require(item["rva"] in described, "processing export lacks its runtime-function unwind record")

    debug_rva, debug_bytes = directories[6]
    require(debug_bytes % 28 == 0, "partial PE debug-directory entry")
    debug = at_rva(debug_rva, debug_bytes, False) if debug_bytes else b""
    debug_types = []
    for i in range(debug_bytes // 28):
        _, _, _, _, kind, size, rva, raw = struct.unpack_from("<IIHHIIII", debug, i * 28)
        debug_types.append(kind)
        if size:
            require(source.take(raw, size) == at_rva(rva, size, False), "debug raw/RVA payload mismatch")
    require(timestamp == 0, "compiler PE timestamp must be zero")
    commands_binding = None
    timestamp_policy = "zero"
    return {"schema": 1, "kind": "pe", "status": "PASSED", "dll": source.binding(),
            "machine": "AMD64", "format": "PE32+", "entry_point": 0,
            "timestamp": timestamp, "timestamp_policy": timestamp_policy,
            "upstream_commands": commands_binding, "expected_export_count": count, "exports": exports,
            "import_directories": import_directories,
            "executable_ranges": [{"name": s["name"], "begin": s["rva"], "end": s["rva"] + (s["virtual_size"] or s["raw_size"])} for s in executable],
            "runtime_functions": runtime_functions, "debug_types": debug_types,
            "scope": "Independent compiler eight-export PE/no-import audit; both processing runtime-function records and strictly bounded stack decoded"}


def source_paths():
    paths = [ROOT / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
        "MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md", "docs/development/C012/EXPERIMENT.md",
        "docs/development/C012/declaration.json", "docs/development/C012/held-out.aud",
        "docs/development/C012/held-out.json", "docs/development/C012/evidence/historical-executables.json",
        "docs/development/C012/evidence/root_pe_audit.py"]]
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]), ("examples", ["*.aud", "*.rs"]), ("scripts", ["*.py", "*.ps1"])]:
        for pattern in patterns:
            paths.extend((ROOT / directory).rglob(pattern))
    paths.extend((ROOT / "docs/development").glob("C*/held-out*.aud"))
    paths.extend((ROOT / "docs/development").glob("C*/held-out*.json"))
    paths.extend(OUT.glob("attempt-*/ROOT_CAUSE.md"))
    return sorted(set(paths))


def verify_held_out_data(read=None):
    """Bind the fresh reviewer table; historical reads come from frozen Git."""
    if read is None:
        read = lambda name: (ROOT / name).read_bytes()
    manifest_name = "docs/development/C012/held-out.json"
    data_name = "tests/fixtures/public_events_held_out_data.rs"
    manifest_bytes, data_bytes = read(manifest_name), read(data_name)
    manifest = json.loads(manifest_bytes.decode("utf-8")); text = data_bytes.decode("utf-8")
    assert manifest["status"] == "FROZEN_BEFORE_COMPILER_OR_GENERATED_EXECUTION"
    assert manifest["source_file"] == "docs/development/C012/held-out.aud"
    assert sha256(read(manifest["source_file"])).hexdigest() == manifest["source_sha256"]
    assert f'pub const SOURCE_SHA256: &str = "{manifest["source_sha256"]}";' in text
    manifest_hash = sha256(manifest_bytes).hexdigest()
    assert f'pub const MANIFEST_SHA256: &str = "{manifest_hash}";' in text

    def array(name):
        match = re.search(rf"pub const {name}:.*?=\s*\[(.*?)\];", text, flags=re.S)
        assert match, name
        return [int(word, 0) for word in re.findall(r"0x[0-9a-fA-F]+|\b\d+\b", match[1])]

    for name, key in [("INPUT", "input_words"), ("INITIAL_STATE", "initial_state_words"), ("INITIAL_PARAMETERS", "initial_parameter_words")]:
        assert array(name) == [int(word, 16) for word in manifest[key]], name
    for name, key in [("STATES", "post_frame_state_words"), ("PARAMETERS", "post_frame_parameter_words")]:
        assert array(name) == [int(word, 16) for row in manifest[key] for word in row], name
    assert array("EVENTS") == [word for event in manifest["events"] for word in [event["offset"], event["index"], int(event["value_word"], 16)]]
    assert array("RATES") == [word for rate in manifest["rates"] for word in [rate["sample_rate"], *[int(value, 16) for value in rate["output_words"]]]]
    match = re.search(r"pub const PARTITIONS:.*?=\s*\[(.*?)\];", text, flags=re.S); assert match
    partitions = [[int(word) for word in re.findall(r"\b\d+\b", row)] for row in re.findall(r"&\[(.*?)\]", match[1], flags=re.S)]
    assert partitions == manifest["partitions"] and all(sum(row) == manifest["frames"] for row in partitions)
    return {"status": "FROZEN_SOURCE_MANIFEST_AND_ALL_RUST_DATA_ARRAYS_MATCH", "source_path": manifest["source_file"],
        "manifest_path": manifest_name, "manifest_sha256": manifest_hash, "rust_data_sha256": sha256(data_bytes).hexdigest(),
        "frames": manifest["frames"], "events": len(manifest["events"]), "rates": [item["sample_rate"] for item in manifest["rates"]],
        "scope": "Independent frozen transcription and source binding only; no numerical oracle or compiler execution"}


def verify_frontend_binding(require_current=True):
    declaration = json.loads(DEC.read_text(encoding="utf-8")); revision = declaration["frontend_revision"]
    if require_current:
        for name in ["Cargo.toml", "Cargo.lock", "src/lib.rs"]:
            assert revision in (ROOT / name).read_text(encoding="utf-8"), name
        check_hashes(declaration["unchanged_production_sha256"])
    upstream = declaration["upstream_repository"]; command = ["git", "-c", f"safe.directory={upstream}", "-C", upstream]
    assert subprocess.check_output(command + ["rev-parse", f"{revision}^{{tree}}"], text=True).strip() == declaration["upstream_tree"]
    for name, expected in declaration["upstream_blob_sha256"].items():
        assert sha256(subprocess.check_output(command + ["show", f"{revision}:{name}"])).hexdigest() == expected, name
    return {"revision": revision, "tree": declaration["upstream_tree"], "source_blob_hashes": declaration["upstream_blob_sha256"],
        "status": "EXACT_READ_ONLY_GIT_OBJECTS_WITH_DECLARED_PIN_AND_UNCHANGED_EXISTING_EMITTERS"}


def legacy_module_bindings(regression):
    previous = json.loads((ROOT / "docs/development/C011/evidence/validation.json").read_text(encoding="utf-8"))
    assert previous["status"] == "SELECTED_COMPILER_PUBLIC_MODULES_PASS"
    prefix = previous["test_artifact_root"] + "/"
    assert prefix == "artifacts/development-C011/attempt-03/regression/"
    expected = {name: value for name, value in previous["artifact_hashes"].items() if name.startswith(prefix) and Path(name).suffix in [".bin", ".dll"]}
    assert len(expected) == 743 and Counter(Path(name).suffix for name in expected) == {".bin": 454, ".dll": 289}
    bindings = []
    for name, value in sorted(expected.items()):
        path = regression / name.removeprefix(prefix)
        assert digest(path) == value, f"Inherited generated bytes changed: {relative(path)}"
        bindings.append({"current_path": relative(path), "previous_path": name, "sha256": value})
    return bindings


def native_event_object_binding(object_path, code_path, metadata=None):
    parsed = coff(object_path); sections = parsed["sections"]
    assert parsed["timestamp"] == 0 and [item["name"] for item in sections] == [".text", ".pdata", ".xdata"]
    text, pdata, xdata = sections; code = code_path.read_bytes()
    assert text["contents"] == code and not text["relocations"] and not xdata["relocations"]
    external = [item["semantic"] for item in parsed["symbols"] if item["semantic"][4] == 2]
    assert [item[0] for item in external] == EXPORTS
    assert all(item[2] == (".text", 0) and item[3] == 0x20 and item[5] == 0 for item in external)
    assert pdata["contents"] == b"\0" * 24 and len(pdata["relocations"]) == 6 and len(xdata["contents"]) == 16
    processes, expected_relocations = [], []
    for ordinal, index in enumerate([5, 7]):
        name, start = external[index][:2]
        end_symbol = next(item["semantic"] for item in parsed["symbols"] if item["semantic"][0] == name + "$end")
        end = end_symbol[1]; assert end_symbol[2] == (".text", 0) and start < end <= len(code)
        if index == 7: assert end == len(code)
        else: assert end == external[6][1]
        data = xdata["contents"][ordinal * 8:ordinal * 8 + 8]
        assert data[0] == 1 and data[3] == 0 and data[4] == data[1]
        if code[start:start + 3] == b"\x48\x83\xec":
            prolog, frame = 4, code[start + 3]
            epilog = b"\x48\x83\xc4" + bytes([frame]) + b"\xc3"
        else:
            assert code[start:start + 3] == b"\x48\x81\xec"
            prolog, frame = 7, struct.unpack_from("<I", code, start + 3)[0]
            epilog = b"\x48\x81\xc4" + struct.pack("<I", frame) + b"\xc3"
        assert frame < 4096 and frame % 16 == 8 and code[end - len(epilog):end] == epilog and data[1] == prolog
        if frame <= 128:
            assert data[2] == 1 and data[5] & 15 == 2 and data[6:] == b"\0\0"
            described = (data[5] >> 4) * 8 + 8
        else:
            assert data[2] == 2 and data[5] == 1; described = struct.unpack_from("<H", data, 6)[0] * 8
        assert described == frame
        at = ordinal * 12
        expected_relocations.extend([(at, 3, (".text", 0), start), (at + 4, 3, (".text", 0), end), (at + 8, 3, (".xdata", 0), ordinal * 8)])
        processes.append({"name": name, "start": start, "end": end, "prolog_bytes": prolog, "epilog_bytes": len(epilog),
            "stack_bytes": frame, "unwind_sha256": sha256(data).hexdigest()})
    assert [(at, kind, symbol[2], symbol[1]) for at, kind, symbol in pdata["relocations"]] == expected_relocations
    assert processes[1]["stack_bytes"] == processes[0]["stack_bytes"] + 32
    if metadata is not None:
        assert processes[1]["stack_bytes"] == metadata["declared_native_frame"] == metadata["actual_maximum_stack_bytes"]
    return {"object": parsed["source"].binding(), "code_sha256": digest(code_path), "processes": processes,
        "pdata_addr32nb_relocations": 6, "scope": "Original event object bytes, both actual prologues/epilogues, fixed frame and decoded unwind/relocation agreement"}


def layout_fingerprint(program_path, identity):
    text = program_path.read_text(encoding="utf-8")
    match = re.search(r"^audio-ir v\d+ (\S+) input=(true|false) ", text); assert match
    name, has_input = match[1], match[2] == "true"; assert has_input == identity["has_input"]
    states = re.findall(r'^state (\d+): Slot \{ name: "([^"]+)",.*?initial: (F32|I32|Bool)\(', text, flags=re.M)
    params = re.findall(r'^parameter (\d+): Slot \{ name: "([^"]+)",.*?initial: F32\(', text, flags=re.M)
    assert [int(row[0]) for row in states] == list(range(identity["state_words"]))
    assert [int(row[0]) for row in params] == list(range(identity["parameter_words"]))
    kinds = {"F32": 0, "I32": 1, "Bool": 2}; tags = {"F32": 1, "I32": 2, "Bool": 3}
    assert [kinds[row[2]] for row in states] == identity["state_kinds"]
    value = 0x811c9dc5
    def feed(data):
        nonlocal value
        for byte in data: value = ((value ^ byte) * 0x01000193) & 0xffffffff
    feed(name.encode("utf-8")); feed(bytes([int(has_input), 0]))
    for _, state_name, kind in states: feed(state_name.encode("utf-8")); feed(bytes([tags[kind]]))
    feed(b"\xff")
    for _, parameter_name in params: feed(parameter_name.encode("utf-8")); feed(b"\0")
    words = 4 + len(states) + len(params)
    return words << 20 | ((value ^ (value >> 20)) & 0xfffff)


def compiler_event_bindings(regression, effect_source_sha256=None):
    root = regression / "public-events"; paths = sorted(root.rglob("*.metadata.json")); assert len(paths) == 13
    declaration = json.loads(DEC.read_text(encoding="utf-8"))
    if effect_source_sha256 is None: effect_source_sha256 = digest(ROOT / "examples/cooperation_effect.aud")
    c010 = json.loads((ROOT / "docs/development/C010/held-out.json").read_text(encoding="utf-8"))
    c011 = json.loads((ROOT / "docs/development/C011/held-out-v2.json").read_text(encoding="utf-8"))
    c012 = json.loads((ROOT / "docs/development/C012/held-out.json").read_text(encoding="utf-8"))
    cases = {"effect": 0, "held-out": 0, "no-input": 0, "fresh": 0, "cli-fresh": 0}; signatures, reports = {}, []
    for path in paths:
        case = path.relative_to(root).parts[0]; assert case in cases; cases[case] += 1
        metadata = json.loads(path.read_text(encoding="utf-8"))
        assert metadata["schema"] == 1 and metadata["compiler"] == "musicalqcompiler" and metadata["abi"] == "aud-v1-eight-exports"
        assert metadata["language_revision"] == declaration["frontend_revision"]
        assert metadata["backend"] in ["native", "llvm"] and metadata["llvm_opt"] in [0, 3]
        assert metadata["event_extension"] is True and metadata["fallback"] is False
        assert metadata["numerical_policy"] == "strict-f32-ftz-daz-full-mxcsr-restore"
        base = path.with_name(path.name.removesuffix(".metadata.json")); canonical = "fresh" if case == "cli-fresh" else case
        identity_path = base.with_suffix(".descriptor.bin"); identity = descriptor(identity_path)
        signatures.setdefault(canonical, identity["sha256"]); assert signatures[canonical] == identity["sha256"]
        ordinary_descriptor = None
        if canonical != "fresh":
            ordinary = regression / "public-modules" / canonical / "native-O3/public-native.descriptor.bin"
            assert identity_path.read_bytes() == ordinary.read_bytes()
            ordinary_descriptor = {"path": relative(ordinary), "sha256": digest(ordinary), "whole_descriptor_bytes_equal": True}
        frame = ((identity["context_words"] * 4 + 15) & ~15) + 104
        state_bytes = (4 + identity["state_words"] + identity["parameter_words"]) * 4
        assert metadata["declared_native_frame"] == frame and frame < 4096 and frame % 16 == 8
        assert metadata["public_state_bytes"] == state_bytes
        program_path = base.with_suffix(".program.txt"); assert metadata["layout_fingerprint"] == layout_fingerprint(program_path, identity)
        plan_path = base.with_suffix(".plan"); assert plan_path.is_file()
        source = base.with_suffix(".source.aud") if case == "cli-fresh" else root / case / "source.aud"
        if case != "cli-fresh": assert plan_path.read_bytes() == (root / case / "plan.txt").read_bytes()
        oracle = {"held-out": c010, "no-input": c011, "fresh": c012}.get(canonical)
        if oracle is not None:
            assert digest(source) == oracle["source_sha256"]
            states_key, params_key = ("initial_state_bits", "initial_parameter_bits") if canonical == "held-out" else ("initial_state_words", "initial_parameter_words")
            assert identity["initial_state_words"] == [int(word, 16) for word in oracle[states_key]]
            assert identity["initial_parameter_words"] == [int(word, 16) for word in oracle[params_key]]
            expected_kinds = [0, 1, 2, 0, 1, 2, 0] if canonical == "held-out" else [0, 0, 1, 2]
            assert identity["state_kinds"] == expected_kinds and identity["has_input"] == (canonical != "no-input")
        else:
            assert digest(source) == effect_source_sha256 and identity["has_input"] is True
            assert identity["initial_state_words"] == [0x80000000] and identity["initial_parameter_words"] == [0x3f000000]
        pe = check_event_pe(base.with_suffix(".dll")); actual = max(item["stack_bytes"] for item in pe["runtime_functions"])
        assert actual < 4096 and actual == metadata["actual_maximum_stack_bytes"]
        log_path = base.with_suffix(".commands.txt"); log = log_path.read_text(encoding="utf-8")
        assert "/timestamp:0" in log and "/nodefaultlib" in log and "22.1.8" in log
        assert all(f"/export:{name}" in log for name in EXPORTS)
        decoded_path = base.with_suffix(".disassembly.txt"); decoded = decoded_path.read_text(encoding="utf-8")
        assert not any(word in ["call", "callq"] for line in decoded.splitlines() for word in line.split())
        native = None; ordinary_prefix = None
        if metadata["backend"] == "native":
            assert metadata["llvm_opt"] == 3 and decoded.count("stmxcsr") == 2 and decoded.count("ldmxcsr") == 4
            native = native_event_object_binding(base.with_suffix(".obj"), base.with_suffix(".bin"), metadata)
            if canonical != "fresh":
                ordinary = regression / "public-modules" / canonical / "native-O3/public-native.bin"
                ordinary_bytes = ordinary.read_bytes(); event_bytes = base.with_suffix(".bin").read_bytes()
                assert event_bytes[:native["processes"][0]["end"]] == ordinary_bytes
                ordinary_prefix = {"path": relative(ordinary), "sha256": digest(ordinary), "complete_six_export_text_prefix_equal": True}
        else:
            assert "-march=x86-64" in log and "-ffp-contract=off" in log and "-fomit-frame-pointer" in log
            assert base.with_suffix(".ll").is_file() and base.with_suffix(".optimized.ll").is_file()
        reports.append({"metadata_path": relative(path), "metadata_sha256": digest(path), "source_sha256": digest(source),
            "descriptor": identity, "ordinary_public_descriptor": ordinary_descriptor, "actual_metadata": metadata,
            "pe": pe, "native_object": native, "ordinary_native_prefix": ordinary_prefix,
            "commands_sha256": digest(log_path), "disassembly_sha256": digest(decoded_path)})
    assert cases == {"effect": 3, "held-out": 3, "no-input": 3, "fresh": 3, "cli-fresh": 1}
    cli = root / "cli-fresh/public-native.dll"; api = root / "fresh/native-O3/public-native.dll"
    assert digest(cli) == digest(api), "Event CLI/API native module bytes differ"
    cli_record = root / "cli-fresh/cli.json"; cli_log = root / "cli-fresh/cli.log"
    command = json.loads(cli_record.read_text(encoding="utf-8")); assert command["exit_code"] == 0
    assert "--public-events" in command["command"] and "on" in command["command"]
    return {"compiler_builds": reports, "cases": cases, "cli_command": command, "cli_record_sha256": digest(cli_record),
        "cli_log_sha256": digest(cli_log), "cli_api_equal_sha256": digest(cli),
        "scope": "Actual compiler event images; complete descriptor/provenance/layout bindings, independent eight-export PE/no-import/both-unwind audit and native object/prefix bytes. Runtime words are bound by the frozen test log."}


def event_encoder_bindings(regression):
    from record_c011 import native_object_binding
    reports = []
    for case in ["tiny", "effect", "typed-generator", "large"]:
        directory = regression / "native-public-event-encoding" / case
        original, trusted = coff(directory / "original.obj"), coff(directory / "trusted.obj")
        own = {section["name"]: section for section in original["sections"]}; assembled = {section["name"]: section for section in trusted["sections"]}
        assert own[".text"]["contents"] == assembled[".text"]["contents"] == (directory / "original.bin").read_bytes()
        assert own[".xdata"]["contents"] == assembled[".xdata"]["contents"]
        def pdata(sections):
            return [[at, kind, target[2][0], target[1] + struct.unpack_from("<I", sections[".pdata"]["contents"], at)[0]] for at, kind, target in sections[".pdata"]["relocations"]]
        assert pdata(own) == pdata(assembled) and len(pdata(own)) == 6
        event = native_event_object_binding(directory / "original.obj", directory / "original.bin")
        ordinary_frame = event["processes"][0]["stack_bytes"]
        default = native_object_binding(directory / "default.obj", directory / "default.bin",
            {"declared_native_frame": ordinary_frame, "actual_maximum_stack_bytes": ordinary_frame})
        assert (directory / "original.bin").read_bytes()[:event["processes"][0]["end"]] == (directory / "default.bin").read_bytes()
        default_coff = coff(directory / "default.obj"); default_sections = {section["name"]: section for section in default_coff["sections"]}
        assert own[".xdata"]["contents"][:8] == default_sections[".xdata"]["contents"]
        assert pdata(own)[:3] == pdata(default_sections)
        decoded_path = directory / "disassembly.txt"; decoded = decoded_path.read_text(encoding="utf-8")
        assert not any(word in ["call", "callq"] for line in decoded.splitlines() for word in line.split())
        assert decoded.count("stmxcsr") == 2 and decoded.count("ldmxcsr") == 4
        reports.append({"case": case, "source_sha256": digest(directory / "source.aud"), "original_sha256": digest(directory / "original.obj"),
            "trusted_sha256": digest(directory / "trusted.obj"), "text_sha256": digest(directory / "original.bin"),
            "unwind_sha256": sha256(own[".xdata"]["contents"]).hexdigest(), "commands_sha256": digest(directory / "commands.txt"),
            "disassembly_sha256": digest(decoded_path), "unwind_dump_sha256": digest(directory / "unwind.txt"),
            "pdata_resolved_relocations": pdata(own), "event_object": event, "ordinary_object": default,
            "ordinary_six_export_prefix_equal": True})
    return reports


def main():
    assert not (OUT / "validation.json").exists(), "Refusing to overwrite completed C012 evidence"
    review = ROOT / "docs/development/C012/INDEPENDENT_REVIEW.md"
    assert "SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION" in review.read_text(encoding="utf-8")
    number = max([int(path.name.removeprefix("attempt-")) for path in OUT.glob("attempt-*")] + [0]) + 1
    attempt = OUT / f"attempt-{number:02}"; attempt.mkdir(parents=True)
    artifact_root = ARTIFACTS / f"attempt-{number:02}"; artifact_root.mkdir(parents=True)
    environment = os.environ.copy(); environment["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(artifact_root / "regression")
    snapshot = attempt / "pre-execution-review.md"; shutil.copyfile(review, snapshot)
    frozen = hashes(source_paths() + [snapshot])
    # Preserve exact pre-execution bytes even if source drift is the failure.
    # A post-failure copy alone would preserve only the changed source.
    frozen_archive = {}
    for name, expected in frozen.items():
        target = artifact_root / "pre-execution-sources" / name
        target.parent.mkdir(parents=True, exist_ok=True); shutil.copyfile(ROOT / name, target)
        assert digest(target) == expected
        frozen_archive[name] = {"path": relative(target), "sha256": expected}
    historical = hashes(path for decision in HISTORY for path in (ROOT / f"docs/development/{decision}/evidence").rglob("*") if path.is_file())
    prior = hashes(path for directory in OUT.glob("attempt-*") if directory != attempt for path in directory.rglob("*") if path.is_file())
    (attempt / "pre-execution-hashes.json").write_text(json.dumps(frozen, indent=2) + "\n", encoding="utf-8")
    declaration = json.loads(DEC.read_text(encoding="utf-8")); commands = []
    def run(command, name):
        result = subprocess.run([str(item) for item in command], cwd=ROOT, env=environment, capture_output=True, text=True)
        log = attempt / f"{name}.log"; output = result.stdout + result.stderr; log.write_text(output, encoding="utf-8", newline="\n")
        record = {"command": [str(item) for item in command], "exit_code": result.returncode, "log": relative(log), "log_sha256": digest(log)}
        commands.append(record); assert result.returncode == 0, f"Rejected command; retained {relative(log)}\n{output}"
        print(f"PASS {name}", flush=True); return record, output
    try:
        assert digest(ROOT / declaration["held_out_source_path"]) == declaration["held_out_source_sha256"]
        assert digest(ROOT / declaration["held_out_oracle_path"]) == declaration["held_out_oracle_sha256"]
        archive = json.loads((OUT / "historical-executables.json").read_text(encoding="utf-8"))
        assert archive["schema"] == 1 and archive["status"] == "COPIED_AND_HASH_CHECKED_BEFORE_C012_BUILD"
        for entry in archive["files"].values(): assert digest(ROOT / entry["archived_path"]) == entry["sha256"]
        frontend, held, c011_held, c010_held = verify_frontend_binding(), verify_held_out_data(), verify_c011_held_out(), verify_c010_held_out()
        build, _ = run(["cargo", "build", "--release", "--offline", "--locked", "--bin", "audioc"], "cargo-build-release-cli")
        executable = hashes([ROOT / "target/release/audioc.exe"])
        compiler_copy = artifact_root / "compiler/audioc.exe"; compiler_copy.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / "target/release/audioc.exe", compiler_copy); assert digest(compiler_copy) == executable["target/release/audioc.exe"]
        tests, output = run(["cargo", "test", "--release", "--offline", "--locked", "--all-targets", "--", "--test-threads=1"], "cargo-test-release")
        counts = [int(n) for n in re.findall(r"test result: ok\. (\d+) passed; 0 failed", output) if int(n)]
        assert counts == declaration["release_test_group_counts"] == GROUPS and sum(counts) == 84, counts
        regression = artifact_root / "regression"; legacy = legacy_module_bindings(regression)
        assert len(legacy) == declaration["legacy_generated_byte_comparisons"]
        ordinary, ordinary_encoder, comparison = compiler_public_bindings(regression), encoder_bindings(regression), comparison_bindings(regression)
        event, event_encoder = compiler_event_bindings(regression), event_encoder_bindings(regression)
        for decision, script in [("C003", "validate_development.py"), ("C004", "validate_batch_validation.py"),
            ("C005", "validate_allocation_validation.py"), ("C006", "validate_allocation_benchmark.py"),
            ("C007", "validate_typed_validation.py"), ("C008", "validate_typed_state_validation.py"),
            ("C009", "validate_frontend_validation.py"), ("C010", "validate_cooperation_validation.py"), ("C011", "validate_c011.py")]:
            run(["python", f"scripts/{script}", "--historical"], f"historical-{decision}")
        check_hashes(frozen); check_hashes(historical); check_hashes(prior); check_hashes(executable)
        versions = {tool: subprocess.check_output([tool, "--version"], cwd=ROOT, env=environment, text=True).strip()
            for tool in ["rustc", "cargo", "clang", "lld-link", "llvm-objcopy"]}
        assert all("22.1.8" in versions[tool] for tool in ["clang", "lld-link", "llvm-objcopy"])
        assert "1.90.0" in versions["cargo"] and "1.90.0" in versions["rustc"]
        record = {"schema": 1, "decision": "C012", "date": "2026-10-03", "status": STATUS,
            "base_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
            "platform": platform.platform(), "architecture": platform.machine(), "tool_versions": versions,
            "attempt": relative(attempt), "pre_execution_freeze": relative(attempt / "pre-execution-hashes.json"),
            "pre_execution_review": relative(snapshot), "test_artifact_root": relative(regression),
            "release_test_group_counts": counts, "release_tests_total": sum(counts), "build": build, "tests": tests, "commands": commands,
            "legacy_generated_byte_bindings": legacy, "compiler_public_artifact_bindings": ordinary,
            "native_encoder_bindings": ordinary_encoder, "comparison_artifact_bindings": comparison,
            "compiler_event_artifact_bindings": event, "native_event_encoder_bindings": event_encoder,
            "held_out_data_binding": held, "c011_held_out_data_binding": c011_held, "c010_held_out_data_binding": c010_held, "frontend_binding": frontend,
            "source_hashes": frozen, "historical_evidence_hashes": historical, "prior_attempt_hashes": prior,
            "pre_execution_source_archive": frozen_archive,
            "artifact_hashes": hashes(path for path in ARTIFACTS.rglob("*") if path.is_file()), "release_executable_hashes": executable,
            "attempt_compiler_executable": {"path": relative(compiler_copy), "sha256": digest(compiler_copy)},
            "performance_measured": False, "production_changed": True, "public_exports_implemented": True, "event_extension": True,
            "scope": "Selected compiler-owned Windows x64 public event exports, strict finite output/state/parameter witnesses, direct and in-place pinned host APIs plus splitter; full caller MXCSR and atomic preflight. No performance, native DAW/KEEL, listening, exhaustive parity or cross-platform proof."}
        (OUT / "validation.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
        (attempt / "status.json").write_text(json.dumps({"status": STATUS, "commands": commands}, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({"status": STATUS, "tests": sum(counts), "legacy_equal": len(legacy), "compiler_event_images": len(event["compiler_builds"]), "performance_measured": False}, indent=2))
    except Exception as error:
        retained = ARTIFACTS / f"failure-source-{number:02}"; retained.mkdir(parents=True)
        for name, binding in frozen_archive.items():
            target = retained / name; target.parent.mkdir(parents=True, exist_ok=True); shutil.copyfile(ROOT / binding["path"], target)
            assert digest(target) == frozen[name]
        (attempt / "status.json").write_text(json.dumps({"status": "REJECTED_RETAINED", "error": str(error), "commands": commands,
            "pre_execution_source_archive": frozen_archive,
            "post_failure_source_hashes": hashes(source_paths() + [snapshot]),
            "retained_sources": hashes(path for path in retained.rglob("*") if path.is_file()),
            "retained_artifacts": hashes(path for path in artifact_root.rglob("*") if path.is_file())}, indent=2) + "\n", encoding="utf-8")
        raise


if __name__ == "__main__":
    main()
