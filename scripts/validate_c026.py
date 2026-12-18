"""Independent C026 retained-data reader. No producer imports or native execution.

The optional --check-git-head mode invokes only the retained absolute Git tool.
This reader does not create or repair evidence and has no acceptance side effects.
"""
from __future__ import annotations

import argparse
import ast
import base64
from hashlib import sha1, sha256
import itertools
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import stat
import struct
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
HOME = ROOT / "docs/development/C026/evidence"
ART = ROOT / "artifacts/development-C026"
PIN = "63963bbcaf10b6cf01e1df1909239981d4a192a1"
HOST = "x86_64-pc-windows-msvc"
REFERENCE = "artifacts/development-C022/attempt-03/compiler/audioc.exe"
REFERENCE_SHA = "7a6651e52500be1359294bdc06a712cb55253e1a716a1f22e94281459d1842c4"
LINK_HELP_SHA = "c24aa2b4e62ff6e17631411a2d58e6af13306c4cf6fa0682107205188e7f6afd"
EMPTY_SHA = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
SOURCE_FILES = frozenset("src/" + name for name in (
    "artifact.rs", "compact.rs", "host.rs", "invariants.rs", "lib.rs", "llvm.rs",
    "main.rs", "module.rs", "native.rs", "native_alloc.rs", "native_public.rs",
    "public.rs", "public_events.rs", "public_image.rs", "public_object.rs",
    "output.rs", "plan.rs", "reference.rs", "voice.rs"))
FRONT_FILES = frozenset(("Cargo.toml", "Cargo.lock", "build.rs", ".cargo/config.toml",
    "rust-toolchain.toml", "src/accounting.rs", "src/backend.rs", "src/bench.rs",
    "src/frontend.rs", "src/host.rs", "src/ir.rs", "src/lib.rs", "src/main.rs",
    "src/syntax.rs", "src/math.aud", "src/bin/audiorun.rs", "tools/bench_compare.rs",
    "tools/icount.rs", "tools/json.rs", "tools/stats.rs"))
FIXTURES = (("gain", "Gain", "examples/gain.aud"),
    ("memory", "Memory", "examples/recurrence.aud"),
    ("pulse", "IntegerPulse", "examples/integer_pulse.aud"),
    ("math", "MathVoice", "examples/math_voice.aud"),
    ("steps", "RelocatedSteps", "docs/development/C026/literal-steps.aud"),
    ("poly", "Poly", "docs/development/C013/poly.aud"))
CELLS = tuple(dict(id=f"{name}-{backend}-O{opt}", fixture=name, processor=processor,
    source=source, backend=backend, opt=opt, literals="interned" if name == "poly" else "legacy")
    for name, processor, source in FIXTURES
    for backend, opt in ((("llvm", 0), ("llvm", 3)) if name == "poly"
                        else (("native", 3), ("llvm", 0), ("llvm", 3))))
STEPS = (0xBF000000, 0xBEC00000, 0xBE800000, 0xBE000000,
         0x3E000000, 0x3E800000, 0x3EC00000, 0x3F000000)
NEGATIVES = (("interned", "--llvm-literals", "interned",
    "--llvm-literals interned requires internal llvm build/render or public llvm build with SSA storage; no fallback"),
    ("first-frame", "--llvm-interval-divisions", "first-frame",
    "--llvm-interval-divisions first-frame requires internal llvm block build/render; no fallback"))
COMPILER_TARGETS = {"musicalqcompiler": ("lib", "lib", "src/lib.rs"),
                    "audioc": ("bin", "bin", "src/main.rs")}
FRONT_TARGETS = {"musicalqlang": ("lib", "lib", "src/lib.rs"),
    "audioc": ("bin", "bin", "src/main.rs"),
    "bench-compare": ("bin", "bin", "tools/bench_compare.rs"),
    "icount": ("bin", "bin", "tools/icount.rs"),
    "audiorun": ("bin", "bin", "src/bin/audiorun.rs"),
    "build-script-build": ("custom-build", "bin", "build.rs")}
RUST_ROOT = ROOT.parent / "MusicalQ/.tools/rustup/toolchains/1.90.0-x86_64-pc-windows-msvc"
LLVM_BIN = Path("C:/Program Files/LLVM/bin")
MSVC_ROOT = Path("C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/VC/Tools/MSVC/14.44.35207")
SDK_ROOT = Path("C:/Program Files (x86)/Windows Kits/10/Lib/10.0.26100.0")


class InvalidEvidence(RuntimeError):
    pass


def need(condition, message):
    if not condition:
        raise InvalidEvidence(message)


def ordinary(path, directory=False):
    path = Path(path)
    info = path.lstat()
    need(not stat.S_ISLNK(info.st_mode) and not (getattr(info, "st_file_attributes", 0) & 0x400),
         f"alias/reparse evidence: {path}")
    need((stat.S_ISDIR if directory else stat.S_ISREG)(info.st_mode), f"unexpected file type: {path}")
    return info


def canonical(path, directory=False, within=None):
    path = Path(path)
    need(path.is_absolute() and path.resolve(strict=True) == path, f"noncanonical path: {path}")
    if within is not None:
        need(path.is_relative_to(within), f"path escapes declared root: {path}")
    ordinary(path, directory)
    for parent in path.parents:
        ordinary(parent, True)
    return path


def member(root, name, exists=True):
    root = canonical(root, True)
    need(isinstance(name, str) and bool(name) and "\\" not in name, "invalid relative evidence member")
    relative = PurePosixPath(name)
    need(not relative.is_absolute() and str(relative) == name and
         all(part not in (".", "..", "") and ":" not in part for part in relative.parts),
         f"relative evidence traversal: {name}")
    path = root.joinpath(*relative.parts)
    need(path != root and path.is_relative_to(root), "member escapes root")
    if exists:
        return canonical(path, within=root)
    need(path.resolve(strict=False) == path, f"absent member alias: {path}")
    for parent in path.parents:
        if parent.exists():
            ordinary(parent, True)
    need(not os.path.lexists(path), f"declared absent member now exists: {path}")
    return path


def read(path, maximum=64 * 1024 * 1024):
    path = canonical(path)
    need(path.stat().st_size <= maximum, f"retained read exceeds bound: {path}")
    return path.read_bytes()


def digest(path):
    path = canonical(path)
    value = sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            value.update(chunk)
    return value.hexdigest()


def pairs(items):
    value = {}
    for name, item in items:
        need(name not in value, f"duplicate JSON member: {name}")
        value[name] = item
    return value


def decode(data):
    return json.loads(data, object_pairs_hook=pairs,
                      parse_constant=lambda value: (_ for _ in ()).throw(InvalidEvidence("nonfinite JSON")))


def document(path):
    return decode(read(path))


def hash_map(mapping, within=ROOT):
    need(isinstance(mapping, dict) and bool(mapping), "empty/nonmapping identity closure")
    for name, expected in mapping.items():
        need(isinstance(expected, str) and re.fullmatch("[0-9a-f]{64}", expected), "invalid SHA-256")
        path = member(ROOT, name)
        need(path.is_relative_to(within) and digest(path) == expected, f"identity changed: {name}")


def population(root, historical=False):
    result = {}
    root = canonical(root, True)
    def refuse(error):
        raise InvalidEvidence(f"retained population unreadable: {root}: {error}") from error
    for parent, folders, files in os.walk(root, followlinks=False, onerror=refuse):
        ordinary(parent, True)
        for folder in folders:
            ordinary(Path(parent) / folder, True)
        for name in files:
            path = canonical(Path(parent) / name, within=root)
            if historical and ("__pycache__" in path.parts or path.suffix == ".pyc"):
                continue
            result[path.relative_to(ROOT).as_posix()] = digest(path)
    return dict(sorted(result.items()))


def git_oid(kind, data):
    return sha1(kind.encode("ascii") + b" " + str(len(data)).encode("ascii") + b"\0" + data).hexdigest()


def git_tree(data):
    result, offset = {}, 0
    while offset < len(data):
        space, zero = data.index(b" ", offset), data.index(b"\0", offset)
        need(space < zero and zero + 21 <= len(data), "truncated Git tree")
        mode, name = data[offset:space].decode("ascii"), data[space + 1:zero].decode("utf-8")
        need(mode in ("40000", "100644") and name not in result and name not in ("", ".", "..") and
             not any(character in name for character in "/\\:"), "unsafe/duplicate Git tree member")
        result[name] = (mode, data[zero + 1:zero + 21].hex())
        offset = zero + 21
    return result


def frontend_proof(receipt):
    need((receipt["schema"], receipt["status"], receipt["pin"]) ==
         (1, "C025_PINNED_FRONTEND_SOURCE_PROVISION_PASS", PIN), "frontend terminal receipt differs")
    need(receipt["acceptance"] == {"terminal_filename": "source-receipt.json",
         "pending_filename": ".source-receipt.pending.json", "publication_candidate_filename": ".source-receipt.publish.json",
         "pending_file_is_accepted": False, "publication_candidate_is_accepted": False}, "frontend publication contract differs")
    destination = canonical(receipt["destination"], True, ROOT / "artifacts/development-C025")
    cache = canonical(receipt["source_cache"], True, ROOT / ".tools/cargo/git/checkouts")
    need(set(receipt["files"]) == FRONT_FILES, "frontend twenty-file closure differs")
    need(document(destination / "source-receipt.json") == receipt, "frontend current receipt changed")
    proof = receipt["git_proof"]
    commit = base64.b64decode(proof["commit_base64"], validate=True)
    need(git_oid("commit", commit) == PIN and commit.split(b"\n", 1)[0] ==
         b"tree " + receipt["tree"].encode("ascii"), "frontend Git commit proof differs")
    trees = {}
    for identity, encoded in proof["trees"].items():
        data = base64.b64decode(encoded, validate=True)
        need(git_oid("tree", data) == identity, "frontend Git tree identity differs")
        trees[identity] = git_tree(data)
    used, hashes = set(), {}
    for name, facts in receipt["files"].items():
        data = read(member(destination, name), 4 * 1024 * 1024)
        expected = {"mode": "100644", "git_blob": git_oid("blob", data),
                    "sha256": sha256(data).hexdigest(), "bytes": len(data)}
        need(facts == expected and read(member(cache, name), 4 * 1024 * 1024) == data,
             f"frontend cache/blob/physical identity differs: {name}")
        current = receipt["tree"]
        parts = name.split("/")
        for part in parts[:-1]:
            used.add(current)
            mode, current = trees[current][part]
            need(mode == "40000", "frontend intermediate tree mode differs")
        used.add(current)
        need(trees[current][parts[-1]] == ("100644", facts["git_blob"]), "frontend blob membership differs")
        hashes[name] = facts["sha256"]
    need(set(trees) == used, "frontend proof tree population differs")
    actual = {name.removeprefix(destination.relative_to(ROOT).as_posix() + "/") for name in population(destination)}
    allowed = FRONT_FILES | {"source-receipt.json", ".source-receipt.pending.json", ".source-receipt.publish.json"}
    need(FRONT_FILES | {"source-receipt.json"} <= actual <= allowed, "frontend snapshot has undeclared files")
    if ".source-receipt.pending.json" in actual:
        need(document(destination / ".source-receipt.pending.json") ==
             {**receipt, "status": "C025_FRONTEND_SOURCE_PROVISION_PENDING"}, "retained pending receipt differs")
    if ".source-receipt.publish.json" in actual:
        need(read(destination / ".source-receipt.publish.json") == read(destination / "source-receipt.json"),
             "retained publication candidate differs")
    return destination, hashes


def copy_closure(receipt, origin, destination, hashes, additions=frozenset()):
    need(receipt["origin"] == str(origin) and receipt["destination"] == str(destination), "copy origin/destination differs")
    canonical(origin, True, ROOT)
    canonical(destination, True, ROOT)
    need(set(receipt["files"]) == set(hashes), "copy declared source population differs")
    expected = {}
    for name, identity in hashes.items():
        data = read(member(origin, name), 4 * 1024 * 1024)
        need(sha256(data).hexdigest() == identity and read(member(destination, name), 4 * 1024 * 1024) == data,
             f"copy source/current byte closure differs: {name}")
        expected[name] = {"sha256": identity, "bytes": len(data)}
    need(receipt["files"] == expected, "copy retained extent/identity differs")
    actual = {name.removeprefix(destination.relative_to(ROOT).as_posix() + "/") for name in population(destination)}
    need(actual == set(hashes) | set(additions), "copy complete physical population differs")
    directories = {p.relative_to(destination).as_posix() for p in destination.rglob("*") if p.is_dir()}
    expected_directories = {parent.as_posix() for name in actual for parent in PurePosixPath(name).parents
                            if parent != PurePosixPath(".")}
    need(directories == expected_directories, "copy directory population differs")


def metadata(value, compiler, frontend, target):
    need(type(value.get("version")) is int and value["version"] == 1 and
         value.get("workspace_root") == str(compiler) and value.get("target_directory") == str(target),
         "Cargo metadata workspace/target differs")
    packages = value.get("packages", [])
    need(len(packages) == 2 and {p.get("name") for p in packages} == {"musicalqcompiler", "musicalqlang"},
         "Cargo metadata package closure differs")
    ids = {}
    for package in packages:
        name = package["name"]
        folder, targets = (compiler, COMPILER_TARGETS) if name == "musicalqcompiler" else (frontend, FRONT_TARGETS)
        need(package.get("source") is None and package.get("version") == "0.1.0" and
             package.get("edition") == "2021" and package.get("features") == {} and
             package.get("manifest_path") == str(folder / "Cargo.toml"), "Cargo package identity differs")
        need(isinstance(package.get("id"), str) and package["id"], "Cargo opaque package ID absent")
        ids[name] = package["id"]
        rows = package.get("targets", [])
        need(len(rows) == len(targets) and {r.get("name") for r in rows} == set(targets), "Cargo target population differs")
        for row in rows:
            kind, crate, source = targets[row["name"]]
            need(row.get("kind") == [kind] and row.get("crate_types") == [crate] and
                 row.get("src_path") == str(member(folder, source)), "Cargo target source/type differs")
        dependencies = package.get("dependencies", [])
        if name == "musicalqlang":
            need(dependencies == [], "frontend acquired Cargo dependency")
        else:
            expected = {"name": "musicalqlang", "source": None, "req": "*", "kind": None,
                "rename": None, "optional": False, "uses_default_features": True, "features": [],
                "target": None, "registry": None, "path": str(frontend)}
            need(len(dependencies) == 1 and all(dependencies[0].get(k) == v for k, v in expected.items()),
                 "compiler Cargo dependency differs")
    compiler_id, frontend_id = ids["musicalqcompiler"], ids["musicalqlang"]
    need(compiler_id != frontend_id and value.get("workspace_members") == [compiler_id] and
         value.get("workspace_default_members") == [compiler_id], "Cargo workspace members differ")
    graph = value.get("resolve", {})
    nodes = graph.get("nodes", [])
    need(graph.get("root") == compiler_id and len(nodes) == 2 and {r.get("id") for r in nodes} == set(ids.values()),
         "Cargo resolution graph differs")
    for row in nodes:
        need(row.get("features") == [], "Cargo resolution features differ")
        expected_dependencies = [frontend_id] if row["id"] == compiler_id else []
        expected_edges = [{"name": "musicalqlang", "pkg": frontend_id,
                           "dep_kinds": [{"kind": None, "target": None}]}] if row["id"] == compiler_id else []
        need(row.get("dependencies") == expected_dependencies and row.get("deps") == expected_edges,
             "Cargo resolution edge differs")
    return {"compiler_id": compiler_id, "frontend_id": frontend_id,
            "packages": sorted(ids.values()), "target_directory": str(target)}


def pe_coff(object_path, dll_path, descriptor):
    obj = read(object_path)
    need(len(obj) >= 20, "truncated COFF object")
    machine, count, timestamp, symbol_at, symbol_count, optional, flags = struct.unpack_from("<HHIIIHH", obj)
    need(machine == 0x8664 and count > 0 and timestamp == 0 and optional == 0 and
         20 + 40 * count <= len(obj), "COFF target/timestamp/header differs")
    coff_facts = {"machine": machine, "timestamp": timestamp, "sections": count, "symbols": symbol_count,
                  "optional_header_bytes": optional, "characteristics": flags}
    need(symbol_at + 18 * symbol_count + 4 <= len(obj), "COFF symbol/string table truncated")
    string_at = symbol_at + 18 * symbol_count
    string_size = struct.unpack_from("<I", obj, string_at)[0]
    need(string_size >= 4 and string_at + string_size <= len(obj), "COFF string extent differs")
    symbols, i = {}, 0
    while i < symbol_count:
        at = symbol_at + 18 * i
        raw = obj[at:at + 8]
        if raw[:4] == b"\0" * 4:
            offset = struct.unpack_from("<I", raw, 4)[0]
            need(4 <= offset < string_size, "COFF symbol name offset invalid")
            begin = string_at + offset
            end = obj.index(b"\0", begin, string_at + string_size)
            name = obj[begin:end].decode("ascii")
        else:
            name = raw.split(b"\0", 1)[0].decode("ascii")
        value, section, symbol_type, storage, auxiliary = struct.unpack_from("<IhHBB", obj, at + 8)
        need(i + auxiliary < symbol_count, "COFF auxiliary symbol extent invalid")
        if storage == 2 and section > 0:
            symbols[name] = (value, section)
        i += 1 + auxiliary
    exports = {"mq_tick_v1", "mq_process_v1", "mq_query_v1"}
    need(exports <= set(symbols), "COFF owned definitions absent")
    for index in range(count):
        row = 20 + 40 * index
        size, at = struct.unpack_from("<II", obj, row + 16)
        need(not size or at > 0 and at + size <= len(obj), "COFF section raw extent invalid")
    dll = read(dll_path)
    need(len(dll) >= 64 and dll[:2] == b"MZ", "DLL DOS header differs")
    pe = struct.unpack_from("<I", dll, 60)[0]
    need(pe + 24 <= len(dll) and dll[pe:pe + 4] == b"PE\0\0", "DLL PE header absent")
    machine, count, timestamp, _, _, optional_size, characteristics = struct.unpack_from("<HHIIIHH", dll, pe + 4)
    optional = pe + 24
    need(machine == 0x8664 and timestamp == 0 and count > 0 and characteristics & 0x2000 and
         optional_size >= 240 and optional + optional_size + 40 * count <= len(dll) and
         struct.unpack_from("<H", dll, optional)[0] == 0x20B, "DLL AMD64/timestamp/PE32+ shape differs")
    entry_rva = struct.unpack_from("<I", dll, optional + 16)[0]
    dll_characteristics = struct.unpack_from("<H", dll, optional + 70)[0]
    need(entry_rva == 0 and dll_characteristics & 0x140 == 0x140,
         "DLL no-entry/NX/dynamic-base facts differ")
    directories = struct.unpack_from("<I", dll, optional + 108)[0]
    need(directories >= 14 and 112 + directories * 8 <= optional_size, "DLL data-directory extent differs")
    need(struct.unpack_from("<II", dll, optional + 112 + 8) == (0, 0) and
         struct.unpack_from("<II", dll, optional + 112 + 13 * 8) == (0, 0), "DLL runtime/delay imports present")
    sections = []
    for index in range(count):
        row = optional + optional_size + 40 * index
        virtual_size, rva, raw_size, raw_at = struct.unpack_from("<IIII", dll, row + 8)
        section_flags = struct.unpack_from("<I", dll, row + 36)[0]
        need(not raw_size or raw_at > 0 and raw_at + raw_size <= len(dll), "DLL section raw extent invalid")
        sections.append((rva, raw_size, raw_at, virtual_size, section_flags))

    def mapped(rva, size):
        matches = [(raw_at + rva - base, raw_at + rva - base + size)
                   for base, raw_size, raw_at, _, _ in sections if base <= rva and rva + size <= base + raw_size]
        need(len(matches) == 1, "DLL RVA is not exactly one retained raw section")
        begin, end = matches[0]
        return begin, end

    def name_at(rva):
        begin, _ = mapped(rva, 1)
        limit = next(at + size for base, size, at, _, _ in sections if base <= rva < base + size)
        return dll[begin:dll.index(b"\0", begin, limit)].decode("ascii")

    export_rva, export_size = struct.unpack_from("<II", dll, optional + 112)
    need(export_size >= 40, "DLL export directory absent")
    begin, _ = mapped(export_rva, 40)
    export_timestamp = struct.unpack_from("<I", dll, begin + 4)[0]
    base, functions, names, functions_rva, names_rva, ordinals_rva = struct.unpack_from("<6I", dll, begin + 16)
    need(export_timestamp == 0 and functions == names == 3 and base == 1, "DLL export shape/timestamp differs")
    names_at, _ = mapped(names_rva, 4 * names)
    ordinals_at, _ = mapped(ordinals_rva, 2 * names)
    functions_at, _ = mapped(functions_rva, 4 * functions)
    observed, ordinals, export_facts = set(), set(), {}
    for index in range(names):
        name = name_at(struct.unpack_from("<I", dll, names_at + 4 * index)[0])
        need(name not in observed, "DLL duplicate named export")
        observed.add(name)
        ordinal = struct.unpack_from("<H", dll, ordinals_at + 2 * index)[0]
        need(ordinal < functions and ordinal not in ordinals, "DLL export ordinal differs")
        ordinals.add(ordinal)
        target = struct.unpack_from("<I", dll, functions_at + 4 * ordinal)[0]
        need(not export_rva <= target < export_rva + export_size, "DLL forwarded export present")
        mapped(target, 1)
        need(sum(1 for section_rva, size, _, _, flags in sections
                 if section_rva <= target < section_rva + size and flags & 0x20000000) == 1,
             "DLL export lacks exactly one executable owned section")
        export_facts[name] = {"ordinal": base + ordinal, "rva": target}
    need(observed == exports and dll.count(descriptor) == 1, "DLL owned exports/embedded descriptor differs")
    return {"coff": coff_facts, "pe": {"machine": machine, "timestamp": timestamp, "optional_magic": 0x20B,
        "sections": count, "characteristics": characteristics, "export_timestamp": export_timestamp,
        "entry_rva": entry_rva, "dll_characteristics": dll_characteristics,
        "exports": dict(sorted(export_facts.items())), "import_directory": [0, 0], "delay_import_directory": [0, 0],
        "descriptor_occurrences": 1}}


def wav(path, fixture):
    data = read(path, 1964)
    need(len(data) == 1964 and data[:4] == b"RIFF" and data[8:16] == b"WAVEfmt " and
         data[36:40] == b"data" and struct.unpack_from("<I", data, 4)[0] == 1956 and
         struct.unpack_from("<IHHIIHH", data, 16) == (16, 3, 1, 48000, 192000, 4, 32) and
         struct.unpack_from("<I", data, 40)[0] == 1920, "WAV format/extent differs")
    words = struct.unpack_from("<480I", data, 44)
    need(all((word >> 23) & 255 != 255 for word in words), "WAV contains nonfinite raw word")
    if fixture == "steps":
        need(words == STEPS * 60, "literal integer-word oracle differs")
    elif fixture == "pulse":
        need(words == tuple(0x3E800000 if (i // 32) % 2 == 0 else 0xBE800000 for i in range(480)),
             "pulse integer-word oracle differs")
    elif fixture in ("gain", "memory", "poly"):
        need(all(word & 0x7FFFFFFF == 0 for word in words), "inactive/zero-input waveform differs")
    elif fixture == "math":
        need(any(word & 0x7FFFFFFF for word in words), "MathVoice waveform silent")
    return sha256(data[44:]).hexdigest()


def artifact(row, cell, output, inspection):
    need(all(row.get(key) == value for key, value in cell.items()) and row["output"] == str(output),
         "CLI positive identity/output differs")
    stem = output / cell["backend"]
    descriptor = read(stem.with_suffix(".descriptor.bin"), 4 * 1024 * 1024)
    need(len(descriptor) >= 92, "descriptor truncated")
    header, identity = struct.unpack_from("<16I", descriptor), struct.unpack_from("<7I", descriptor, 64)
    need(header[:4] == (0x3143514D, len(descriptor), 1, 0) and header[7:10] == (4096, 1024, 0x9FC0) and
         header[11:13] == (1, 1) and header[13:] == (len(descriptor) - 64, 0, 0), "descriptor ABI differs")
    need(identity[0] in (1, 2, 3) and identity[1] == header[10] and identity[3:5] == header[5:7] and
         header[4] == identity[2] + identity[3] + 2, "descriptor Plan shape differs")
    version, has_input, values, states, parameters, writes, output_value = identity
    stride = 12 if version == 1 else 16
    expected_extent = 92 + values * stride + (states + parameters) * 4 + (states * 4 if version == 3 else 0) + writes * 8
    need(len(descriptor) == expected_extent and has_input in (0, 1) and output_value < values,
         "descriptor complete identity extent/output differs")
    for index in range(values):
        tag = struct.unpack_from("<I", descriptor, 92 + index * stride)[0]
        need(tag <= (9 if version == 1 else 22 if version == 2 else 34), "descriptor instruction/version differs")
    if version == 3:
        types_at = 92 + values * stride
        need(all(struct.unpack_from("<I", descriptor, types_at + index * 4)[0] in (0, 1, 2)
                 for index in range(states)), "descriptor persistent scalar type differs")
    writes_at = len(descriptor) - writes * 8
    for index in range(writes):
        slot, value = struct.unpack_from("<II", descriptor, writes_at + index * 8)
        need(slot < states and value < values, "descriptor state-write identity escapes")
    need(row["descriptor_header"] == list(header) and row["identity_header"] == list(identity), "descriptor recorded facts differ")
    facts = document(stem.with_suffix(".metadata.json"))
    fixed = {"schema": 2, "kernel_abi": "mq_process_v1", "module_abi": "mq_query_v1-exact-plan-v1",
        "tick_baseline": "mq_tick_v1", "max_frames": 4096, "max_events": 1024,
        "compiler": "musicalqcompiler-0.1.0", "language_revision": PIN, "backend": cell["backend"],
        "fallback": False, "target": HOST, "features": "SSE2", "numerical_policy": "strict-f32-ftz-daz-0x9fc0",
        "llvm_opt": cell["opt"], "context_bytes": header[4] * 4, "state_words": header[5],
        "parameter_words": header[6], "plan_values": identity[2]}
    need(all(facts.get(k) == v for k, v in fixed.items()) and facts == row["metadata"] and
         facts.get("llvm_literals", "legacy") == cell["literals"] and
         facts.get("llvm_interval_divisions", "legacy") == "legacy", "metadata fixed numerical/ABI facts differ")
    expected_metadata = {**fixed, "provenance": "LLVM/Clang and LLD 22.1.8" if cell["backend"] == "llvm"
                         else "in-project x64 encoder and COFF writer; LLD linker"}
    if cell["literals"] == "interned":
        expected_metadata.update({"llvm_literals": "interned", "literal_scope": "block-only-exact-u32-first-occurrence"})
    need(facts == expected_metadata and facts["fallback"] is False and type(facts["schema"]) is int,
         "metadata complete declared provenance/option population differs")
    if cell["fixture"] == "poly":
        need(identity[2:5] == (2049, 64, 37), "original Poly shape changed")
    need(read(stem.with_suffix(".plan")) == inspection, "read-only inspection/Plan differs")
    need(read(stem.with_suffix(".source.aud")) == read(member(ROOT, cell["source"])), "render source bytes differ")
    need(document(stem.with_suffix(".build-state.json")).get("status") == "accepted", "build-state not accepted")
    need(row["frames"] == 480 and row["words_sha256"] == wav(stem.with_suffix(".wav"), cell["fixture"]), "WAV recorded facts differ")
    suffixes = ("plan", "descriptor.bin", "source.aud", "obj", "dll", "wav") + (
        ("bin", "s") if cell["backend"] == "native" else ("ll",))
    files = {suffix: {"path": str(stem.with_suffix("." + suffix)),
                     "sha256": digest(stem.with_suffix("." + suffix))} for suffix in suffixes}
    need(row["files"] == files, "raw machine/source/waveform file closure differs")
    need(row["binary_facts"] == pe_coff(stem.with_suffix(".obj"), stem.with_suffix(".dll"), descriptor),
         "independently reconstructed PE/COFF facts differ")
    disassembly = read(stem.with_suffix(".disassembly.txt")).decode("utf-8")
    need(not any(part in ("call", "callq") for line in disassembly.splitlines() for part in line.split()),
         "retained generated-call admission differs")
    read(stem.with_suffix(".headers.txt"))
    read(stem.with_suffix(".commands.txt"))
    return files


def entry(home, final):
    marker_path = home / ".campaign-entry.json"
    marker = read(marker_path)
    identity = decode(marker)
    need(set(identity) == {"schema", "token", "home"} and type(identity["schema"]) is int and
         identity["schema"] == 1 and identity["home"] == str(home) and
         isinstance(identity["token"], str) and re.fullmatch("[0-9a-f]{32}", identity["token"]),
         "final reservation identity differs")
    outcome = document(home / ".campaign-outcome.json")
    need(type(outcome["schema"]) is int and outcome == {"schema": 1, "status": "PUBLISHED",
         "reservation_sha256": sha256(marker).hexdigest(), "receipt_sha256": digest(final)},
         "final reservation/outcome/receipt closure differs")


def config_inventory(cwd, cargo_home):
    candidates = {parent / ".cargo" / name for parent in (cwd, *cwd.parents)
                  for name in ("config", "config.toml")}
    candidates.update(cargo_home / name for name in ("config", "config.toml"))
    for path in candidates:
        need(path.resolve(strict=False) == path and not os.path.lexists(path), "Cargo ancestor/home configuration appeared")
    return {str(path): None for path in sorted(candidates, key=str)}


def environments(record, attempt, tools):
    labels = ("reference", "a", "b")
    need(set(record["environments"]) == set(record["configuration_inventories"]) == set(labels), "environment population differs")
    allowed_inherited = {"CARGO_HOME", "RUSTUP_HOME", "RUSTC", "RUSTDOC", "CARGO_TARGET_DIR", "CARGO_BUILD_JOBS",
                         "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"}
    inherited = record["inherited_environment"]
    need(isinstance(inherited, dict) and len({key.upper() for key in inherited}) == len(inherited) and
         all(key.upper() in allowed_inherited and isinstance(value, str) for key, value in inherited.items()),
         "inherited code-generation/configuration inputs differ")
    os_names = {"SYSTEMROOT", "WINDIR", "TEMP", "TMP", "COMSPEC", "PATHEXT", "USERPROFILE", "HOMEDRIVE", "HOMEPATH",
                "APPDATA", "LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432",
                "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"}
    added = {"RUSTC", "CARGO_HOME", "CARGO_TARGET_DIR", "CARGO_BUILD_JOBS", "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER",
             "MUSICALQ_LLVM_BIN", "PATH", "LIB"}
    os_reference = None
    roots = {"reference": attempt / "reference", "a": attempt / "tree-a", "b": attempt / "tree b with spaces"}
    for label in labels:
        folder = canonical(roots[label], True, attempt)
        cwd = folder if label == "reference" else folder / "compiler"
        cargo_home, target = folder / "cargo-home", folder / "target"
        canonical(cargo_home, True, attempt)
        canonical(target, True, attempt)
        env = record["environments"][label]
        need(len({key.upper() for key in env}) == len(env) and all(isinstance(v, str) for v in env.values()) and
             all(key.upper() in os_names | added for key in env), "child environment override/input differs")
        operating = {key.upper(): value for key, value in env.items() if key.upper() in os_names}
        if os_reference is None:
            os_reference = operating
        need(operating == os_reference and "SYSTEMROOT" in operating, "child operating-system environment differs")
        system = canonical(Path(operating["SYSTEMROOT"]), True)
        expected = {"RUSTC": tools["rustc"]["path"], "CARGO_HOME": str(cargo_home), "CARGO_TARGET_DIR": str(target),
            "CARGO_BUILD_JOBS": "1", "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER": tools["link"]["path"],
            "MUSICALQ_LLVM_BIN": str(LLVM_BIN),
            "PATH": os.pathsep.join(map(str, (RUST_ROOT / "bin", LLVM_BIN, Path(tools["link"]["path"]).parent,
                                             Path(tools["git"]["path"]).parent, system / "System32", system))),
            "LIB": os.pathsep.join(map(str, (MSVC_ROOT / "lib/x64", SDK_ROOT / "ucrt/x64", SDK_ROOT / "um/x64")))}
        need({key: value for key, value in env.items() if key.upper() in added} == expected,
             "child explicit tools/search paths differ")
        need(record["configuration_inventories"][label] == config_inventory(cwd, cargo_home), "configuration absence closure differs")
    return roots


class Commands:
    def __init__(self, record, attempt, key="commands", expected_count=110):
        self.rows = record[key]
        self.cursor = 0
        need(len(self.rows) == expected_count, "exact producing command population differs")
        for index, row in enumerate(self.rows):
            need(type(row["index"]) is int and row["index"] == index and isinstance(row["name"], str) and
                 re.fullmatch("[a-z0-9-]+", row["name"]), "command ordinal/name differs")
            need(isinstance(row["argv"], list) and row["argv"] and all(isinstance(x, str) for x in row["argv"]),
                 "retained command argument array differs")
            elapsed = row["elapsed_seconds"]
            need(isinstance(elapsed, (float, int)) and not isinstance(elapsed, bool) and math.isfinite(elapsed) and elapsed >= 0,
                 "command elapsed measurement invalid")
            link_help = (key == "commands" and HOME.name == "evidence-recovery02" and index == 5 and
                row["name"] == "version-link" and row["argv"] == [str(MSVC_ROOT / "bin/Hostx64/x64/link.exe"), "/?"] and
                row["cwd"] == str(attempt / "reference") and row["environment"] == "reference" and
                row["timeout_seconds"] == 30 and row["stdout_sha256"] == LINK_HELP_SHA and row["stderr_sha256"] == EMPTY_SHA)
            need(row["failure"] is None and type(row["exit_code"]) is int and
                 (row["exit_code"] in (0, 1) or row["exit_code"] == 1100 and link_help),
                 "accepted command has failed/unknown outcome")
            base = attempt / "commands" / f"{index:03}-{row['name']}" if key == "commands" else HOME / "checkpoint-commands" / f"{index:03}-{row['name']}"
            need(row["stdout"] == str(base.with_suffix(".stdout")) and row["stderr"] == str(base.with_suffix(".stderr")),
                 "command retained stream location differs")
            need(digest(base.with_suffix(".stdout")) == row["stdout_sha256"] and
                 digest(base.with_suffix(".stderr")) == row["stderr_sha256"] and
                 document(base.with_suffix(".command.json")) == row, "command stream/sidecar closure differs")

    def take(self, name, argv, cwd, label, timeout=120, exit_code=0):
        need(self.cursor < len(self.rows), "command sequence ended early")
        row = self.rows[self.cursor]
        self.cursor += 1
        need(row["name"] == name and row["argv"] == list(map(str, argv)) and row["cwd"] == str(cwd) and
             row["environment"] == label and type(row["timeout_seconds"]) is int and row["timeout_seconds"] == timeout and
             row["exit_code"] == exit_code, f"declared command differs: {name}")
        return row, read(row["stdout"]), read(row["stderr"])


def cli(record, expected_label, root, executable, commands):
    need(record["label"] == expected_label and record["root"] == str(root) and record["executable"] == str(executable) and
         record["executable_sha256"] == digest(executable), "CLI-set identity differs")
    read_only, inspections, inputs = [], {}, {}
    for name, processor, source in FIXTURES:
        input_path = root / "inputs" / (name + ".aud")
        need(read(input_path) == read(member(ROOT, source)), "independent fixture copy differs")
        inputs[name] = {"path": str(input_path), "source": source, "sha256": digest(input_path), "bytes": input_path.stat().st_size}
        for operation in ("check", "inspect"):
            row, stdout, stderr = commands.take(f"{expected_label}-{name}-{operation}",
                [executable, operation, input_path, "--processor", processor], root, expected_label)
            need(stderr == b"", "read-only CLI emitted diagnostic")
            if operation == "inspect":
                inspections[name] = stdout
            else:
                need(stdout.startswith(f"verified {processor}: ".encode()), "check response differs")
            read_only.append({"fixture": name, "operation": operation, "command_index": row["index"]})
    need(record["inputs"] == inputs and set(population(root / "inputs")) ==
         {path.relative_to(ROOT).as_posix() for path in (root / "inputs" / (name + ".aud") for name, _, _ in FIXTURES)},
         "complete CLI fixture-copy population differs")
    need(record["read_only"] == read_only and len(record["positives"]) == 17, "CLI read-only/positive population differs")
    for retained, cell in zip(record["positives"], CELLS, strict=True):
        output = root / "outputs" / cell["id"]
        row, stdout, stderr = commands.take(f"{expected_label}-{cell['id'].lower()}",
            [executable, "render", root / "inputs" / (cell["fixture"] + ".aud"), "--out", output,
             "--processor", cell["processor"], "--abi", "internal", "--backend", cell["backend"],
             "--llvm-opt", str(cell["opt"]), "--kernel", "block", "--seconds", "0.01",
             "--llvm-literals", cell["literals"], "--llvm-interval-divisions", "legacy"], root, expected_label)
        need(stderr == b"" and b"executed Windows x64 native kernel: 480 frames ->" in stdout and
             retained["command_index"] == row["index"], "CLI host-render outcome differs")
        artifact(retained, cell, output, inspections[cell["fixture"]])
        need(document(root / (cell["id"] + ".cell.json")) == retained, "cell sidecar differs")
    negatives = []
    for name, flag, value, diagnostic in NEGATIVES:
        source, output = root / ("absent-" + name + ".aud"), root / ("absent-output-" + name)
        member(root, source.name, False)
        member(root, output.name, False)
        row, stdout, stderr = commands.take(f"{expected_label}-refuse-{name}",
            [executable, "render", source, "--backend", "native", flag, value, "--out", output], root, expected_label, exit_code=1)
        need(stdout == b"" and stderr == ("error: " + diagnostic + "\n").encode(), "exact policy refusal differs")
        negatives.append({"name": name, "command_index": row["index"], "input": str(source), "output": str(output)})
    need(record["negatives"] == negatives, "policy refusal request population differs")


def manifest_lock(copy, compiler, root):
    need(copy["original_manifest"] == str(root / "original-Cargo.toml") and
         copy["original_lock"] == str(root / "original-Cargo.lock"), "original package file paths differ")
    original_bytes = read(ROOT / "Cargo.toml")
    need(read(root / "original-Cargo.toml") == original_bytes and read(root / "original-Cargo.lock") == read(ROOT / "Cargo.lock"),
         "original manifest/lock copy differs")
    original = tomllib.loads(original_bytes.decode("utf-8"))
    need("workspace" not in original and original.get("dependencies") == {"musicalqlang": {
        "git": "file:///C:/Users/profe/OneDrive/Desktop/Claude%20Projects/MusicalQLang/Repository", "rev": PIN}} and
        not any(key in original for key in ("patch", "replace", "build-dependencies", "dev-dependencies", "target")),
        "original compiler pinned dependency differs")
    actual = read(compiler / "Cargo.toml")
    expected = {**original, "dependencies": {"musicalqlang": {"path": "../frontend"}},
                "workspace": {"members": ["."], "resolver": "2"}}
    need(tomllib.loads(actual.decode("utf-8")) == expected and sha256(actual).hexdigest() == copy["generated_manifest_sha256"],
         "relocated manifest changed undeclared setting")
    lock = read(compiler / "Cargo.lock")
    need(tomllib.loads(lock.decode("utf-8")) == {"version": 4, "package": [
        {"name": "musicalqcompiler", "version": "0.1.0", "dependencies": ["musicalqlang"]},
        {"name": "musicalqlang", "version": "0.1.0"}]} and sha256(lock).hexdigest() == copy["generated_lock_sha256"],
        "relocated exact two-package lock differs")


def tools_closure(record, attempt, predecessor):
    tools = record["tools"]
    expected = {"rustc": RUST_ROOT / "bin/rustc.exe", "cargo": RUST_ROOT / "bin/cargo.exe",
        "link": MSVC_ROOT / "bin/Hostx64/x64/link.exe", "reference-cli": attempt / "reference/compiler/audioc.exe",
        **{name: LLVM_BIN / (name + ".exe") for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj")},
        "cli-a": attempt / "tree-a/target" / HOST / "release/audioc.exe",
        "cli-b": attempt / "tree b with spaces/target" / HOST / "release/audioc.exe",
        "python": Path(predecessor["tools"]["python"]["path"]), "git": Path(predecessor["tools"]["git"]["path"])}
    need(set(tools) == set(expected), "retained tool population differs")
    for name, path in expected.items():
        tool = tools[name]
        need(tool["path"] == str(canonical(path)) and tool["sha256"] == digest(path), f"retained tool identity differs: {name}")
    need(tools["reference-cli"]["sha256"] == REFERENCE_SHA, "C022 reference executable changed")
    old = document(ROOT / "docs/development/C023/evidence/validation.json")["tool_hashes"]
    for name in ("rustc", "cargo", "clang", "lld-link", "llvm-objdump", "llvm-readobj"):
        need(tools[name]["sha256"] == old[tools[name]["path"]], "inherited Rust/audio-LLVM identity changed")
    for name in ("python", "git"):
        need(tools[name]["sha256"] == predecessor["tools"][name]["sha256"], "inherited C025 Python/Git changed")
    initial = {name: {"path": value["path"], "sha256": value["sha256"]}
               for name, value in tools.items() if name not in ("cli-a", "cli-b")}
    need(document(attempt / "tool-admission.json") == {"tools": initial,
        "external_libraries": record["external_libraries"], "inherited_environment": record["inherited_environment"]},
        "pre-command tool/environment admission differs")
    need(document(attempt / "tools.json") == {name: value for name, value in tools.items() if name not in ("cli-a", "cli-b")},
         "tool version sidecar differs")
    observed = {}
    for directory in (RUST_ROOT / "lib/rustlib" / HOST / "lib", RUST_ROOT / "bin", MSVC_ROOT / "lib/x64",
                      MSVC_ROOT / "bin/Hostx64/x64", SDK_ROOT / "ucrt/x64", SDK_ROOT / "um/x64"):
        canonical(directory, True)
        selected = [path for path in directory.iterdir() if path.suffix.lower() in (".lib", ".rlib", ".dll")]
        need(bool(selected), "declared external prerequisite directory empty")
        for path in selected:
            observed[str(canonical(path))] = digest(path)
    need(record["external_libraries"] == observed, "complete installed host library identity population differs")
    return tools


def checkpoint_closure(record, attempt, tools):
    directory = HOME / "checkpoint-commands"
    hashes = record["checkpoint_command_hashes"]
    hash_map(hashes, directory)
    need(len(hashes) == 9 and hashes == population(directory), "complete checkpoint-query evidence population differs")
    env = record["checkpoint_environment"]
    names = {"SYSTEMROOT", "WINDIR", "TEMP", "TMP", "COMSPEC", "PATHEXT", "USERPROFILE", "HOMEDRIVE", "HOMEPATH",
             "APPDATA", "LOCALAPPDATA", "PATH"}
    need(len({key.upper() for key in env}) == len(env) and all(key.upper() in names and isinstance(value, str)
         for key, value in env.items()), "bounded checkpoint environment differs")
    upper = {key.upper(): value for key, value in env.items()}
    system = canonical(Path(upper["SYSTEMROOT"]), True)
    need(upper["PATH"] == os.pathsep.join((str(Path(tools["git"]["path"]).parent), str(system / "System32"))),
         "checkpoint Git search path differs")
    for key, value in env.items():
        if key.upper() != "PATH":
            corresponding = {name.upper(): item for name, item in record["environments"]["reference"].items()}
            need(corresponding.get(key.upper()) == value, "checkpoint/campaign operating-system inputs differ")
    commands = Commands(record, attempt, "checkpoint_commands", 3)
    git = tools["git"]["path"]
    _, stdout, stderr = commands.take("checkpoint-head", [git, "rev-parse", "HEAD"], ROOT, "checkpoint", 30)
    need(stdout.decode("ascii").strip() == record["base_commit"] and stderr == b"", "retained checkpoint HEAD differs")
    _, stdout, stderr = commands.take("checkpoint-delivery", [git, "show", "HEAD:docs/development/C025/evidence/delivery.json"],
                                     ROOT, "checkpoint", 30)
    need(stdout == read(ROOT / "docs/development/C025/evidence/delivery.json") and stderr == b"", "retained checkpoint delivery differs")
    _, stdout, stderr = commands.take("checkpoint-ancestor", [git, "merge-base", "--is-ancestor",
        record["predecessor"]["checkpoint"], record["base_commit"]], ROOT, "checkpoint", 30)
    need(stdout == stderr == b"" and commands.cursor == 3, "retained C025/checkpoint ancestry differs")


def recovered_failure_closure(record, attempt, home=None):
    """Bind recovery to the preserved failed bytes, rather than repaired origins."""
    home = HOME if home is None else home
    original_home = ROOT / "docs/development/C026/evidence"
    if home == original_home:
        need(record.get("recovery") is None, "original entry unexpectedly claims recovery")
        return
    if home.name == "evidence-recovery02":
        recovered_second_failure_closure(record, attempt, home)
        return
    need(home.name == "evidence-recovery01" and "recovery" in record, "only reviewed recovery01 is admitted")
    recovery = record["recovery"]
    need(set(recovery) == {"receipt", "receipt_path", "receipt_sha256", "failed_attempt_audit"},
         "recovery retained binding population differs")
    audit_binding = recovery["failed_attempt_audit"]
    audit_name = "docs/development/C026/FAILED_ATTEMPT_01.json"
    audit_sha = "55c1584cb5bb7c583cb6ccbd7b9a84c1f651258e65bf8b101a3043f6a72f5103"
    need(audit_binding == {"path": audit_name, "sha256": audit_sha} and
         record["source_hashes"].get(audit_name) == audit_sha and digest(member(ROOT, audit_name)) == audit_sha,
         "audited failed-attempt authority changed")
    audit = document(member(ROOT, audit_name))
    need((audit["schema"], audit["decision"], audit["status"], audit["failed_home"], audit["failed_attempt"]) ==
         (1, "C026", "FAILED_ATTEMPT_01_PRESERVED", "docs/development/C026/evidence", "artifacts/development-C026/attempt-01"),
         "audited failed entry identity differs")
    need(audit["controls_run"] is False and audit["rust_or_cargo_queried"] is False and
         audit["numerical_or_performance_result"] is False and audit["original_namespace_closed"] is True and
         audit["compiler_builds"] == audit["audio_modules"] == audit["rendered_frames"] == 0 and
         audit["main_commands"] == 1 and audit["main_command_names"] == ["predecessor-validation"],
         "audited failure scope differs")
    old_attempt = canonical(ROOT / "artifacts/development-C026/attempt-01", True, ART)
    need(attempt != old_attempt and not attempt.is_relative_to(old_attempt) and not old_attempt.is_relative_to(attempt),
         "recovery attempt is not a fresh separate namespace")
    need(not os.path.lexists(original_home / "validation.json"), "original failed entry acquired a final receipt")
    hash_map(audit["home_hashes"], original_home)
    hash_map(audit["attempt_hashes"], old_attempt)
    need(len(audit["home_hashes"]) == 11 and len(audit["attempt_hashes"]) == 52 and
         population(original_home) == audit["home_hashes"] and population(old_attempt) == audit["attempt_hashes"],
         "complete original failed home/attempt population changed")
    marker = read(original_home / ".campaign-entry.json")
    identity = decode(marker)
    reservation_sha = sha256(marker).hexdigest()
    need(identity["schema"] == 1 and identity["home"] == str(original_home) and
         re.fullmatch("[0-9a-f]{32}", identity["token"]) and reservation_sha == audit["reservation_sha256"] ==
         "3e355d46ce01347fc9271f15d34294fd12522df08bbb5c82ea7b514655367548", "original failed reservation changed")
    outcome = document(original_home / ".campaign-outcome.json")
    failure = document(old_attempt / "failure.json")
    need(outcome["schema"] == 1 and outcome["status"] == "FAILED" and outcome["receipt_present"] is False and
         outcome["reservation_sha256"] == reservation_sha and outcome["error_type"] == failure["error_type"] == "RelocationError" and
         outcome["error"] == failure["error"] and failure["schema"] == 1 and failure["status"] == "C026_FAILED_RETAINED" and
         failure["commands_completed"] == 1 and failure["source_protocol_repair_required"] is True,
         "original retained terminal failure differs")
    expected_link = {"schema": 1, "previous": str(original_home), "reservation_sha256": reservation_sha,
        "outcome_sha256": digest(original_home / ".campaign-outcome.json"), "previous_entry_preserved": True}
    need(recovery["receipt"] == expected_link and document(home / "recovery.json") == expected_link,
         "recovery.json does not link the preserved original terminal failure")
    need(recovery["receipt_path"] == (home / "recovery.json").relative_to(ROOT).as_posix() and
         recovery["receipt_sha256"] == digest(home / "recovery.json"), "recovery receipt path/byte identity differs")
    saved = document(old_attempt / "failed-artifact-hashes.json")
    map_name = (old_attempt / "failed-artifact-hashes.json").relative_to(ROOT).as_posix()
    need(saved == {name: value for name, value in audit["attempt_hashes"].items() if name != map_name},
         "original failure artifact inventory differs")
    frozen = document(old_attempt / "pre-execution.json")
    archive = old_attempt / "sources/frozen"
    expected_archive = {}
    for name, value in frozen["source_hashes"].items():
        path = member(archive, name)
        need(digest(path) == value, "archived original failed source bytes changed")
        expected_archive[path.relative_to(ROOT).as_posix()] = value
    need(population(archive) == expected_archive and b"C026_SOURCE_PROTOCOL_ACCEPTED" in read(old_attempt / "pre-execution-review.md"),
         "original failed source/archive membership differs")
    need(frozen["checkpoint_command_hashes"] == population(original_home / "checkpoint-commands"),
         "original checkpoint-query population changed")
    command_path = old_attempt / "commands/000-predecessor-validation.command.json"
    command = document(command_path)
    admission = document(old_attempt / "tool-admission.json")
    need(command["index"] == 0 and command["name"] == "predecessor-validation" and command["exit_code"] == 1 and
         command["failure"] is None and command["timeout_seconds"] == 120 and command["cwd"] == str(ROOT) and
         command["environment"] == "reference" and command["argv"] == [admission["tools"]["python"]["path"],
         "scripts/validate_c025.py", "--require-independent-review", "--check-git-head"], "original failure command differs")
    base = old_attempt / "commands/000-predecessor-validation"
    need(command["stdout"] == str(base.with_suffix(".stdout")) and command["stderr"] == str(base.with_suffix(".stderr")) and
         digest(command["stdout"]) == command["stdout_sha256"] and digest(command["stderr"]) == command["stderr_sha256"] and
         read(command["stdout"]) == b"" and b"FileNotFoundError: [WinError 2]" in read(command["stderr"]) and
         b"subprocess.check_output(['git','show','HEAD:'+name]" in read(command["stderr"]),
         "original predecessor Git-not-found streams differ")
    need(set(population(old_attempt / "commands")) == {path.relative_to(ROOT).as_posix() for path in
         (command_path, base.with_suffix(".stdout"), base.with_suffix(".stderr"))}, "failure advanced beyond its first command")
    need(not any(Path(name).suffix in (".wav", ".dll", ".obj") for name in audit["attempt_hashes"]),
         "original failed attempt unexpectedly contains produced audio modules")


def recovered_second_failure_closure(record, attempt, home):
    recovery = record["recovery"]
    need(set(recovery) == {"receipt", "receipt_path", "receipt_sha256", "failed_attempt_audit", "previous_recovery"},
         "recovery02 retained chain binding population differs")
    audit_name = "docs/development/C026/FAILED_ATTEMPT_02.json"
    audit_sha = "b417177306b180670d02e0455bfdf3f962568c14230a4b2b6f4e66a999947631"
    need(recovery["failed_attempt_audit"] == {"path": audit_name, "sha256": audit_sha} and
         record["source_hashes"].get(audit_name) == audit_sha and digest(member(ROOT, audit_name)) == audit_sha,
         "audited second failed-attempt authority changed")
    audit = document(member(ROOT, audit_name))
    previous_home = canonical(ROOT / "docs/development/C026/evidence-recovery01", True)
    old_attempt = canonical(ROOT / "artifacts/development-C026/attempt-02", True, ART)
    need(attempt not in (old_attempt, ROOT / "artifacts/development-C026/attempt-01") and
         (audit["schema"], audit["decision"], audit["status"], audit["failed_home"], audit["failed_attempt"]) ==
         (1, "C026", "FAILED_ATTEMPT_02_PRESERVED", "docs/development/C026/evidence-recovery01", "artifacts/development-C026/attempt-02"),
         "recovery02 is not a fresh successor to the audited failure")
    names = ["predecessor-validation", "relocation-controls", "version-git", "version-rustc", "version-cargo", "version-link"]
    need(audit["main_commands"] == 6 and audit["main_command_names"] == names and
         audit["controls"]["status"] == "C026_RELOCATION_CONTROLS_PASS" and audit["controls"]["tests_run"] == 24 and
         audit["numerical_or_performance_result"] is False and audit["original_namespace_closed"] is True and
         audit["compiler_builds"] == audit["audio_modules"] == audit["rendered_frames"] == 0,
         "second audited failure phase/scope differs")
    hash_map(audit["home_hashes"], previous_home)
    hash_map(audit["attempt_hashes"], old_attempt)
    need(len(audit["home_hashes"]) == 12 and len(audit["attempt_hashes"]) == 69 and
         population(previous_home) == audit["home_hashes"] and population(old_attempt) == audit["attempt_hashes"] and
         not os.path.lexists(previous_home / "validation.json"), "complete recovery01 failed namespace changed")
    marker = read(previous_home / ".campaign-entry.json")
    identity = decode(marker)
    reservation_sha = sha256(marker).hexdigest()
    need(identity["schema"] == 1 and identity["home"] == str(previous_home) and
         re.fullmatch("[0-9a-f]{32}", identity["token"]) and reservation_sha == audit["reservation_sha256"] ==
         "76e27f351ef8eb86d53583f4de835463013417d6e8d508456311ce6d9ea25157", "recovery01 failed reservation changed")
    outcome = document(previous_home / ".campaign-outcome.json")
    failure = document(old_attempt / "failure.json")
    need(outcome["schema"] == 1 and outcome["status"] == "FAILED" and outcome["receipt_present"] is False and
         outcome["reservation_sha256"] == reservation_sha and outcome["error_type"] == failure["error_type"] == "RelocationError" and
         outcome["error"] == failure["error"] and failure["status"] == "C026_FAILED_RETAINED" and
         failure["commands_completed"] == 6 and failure["source_protocol_repair_required"] is True,
         "recovery01 retained terminal failure differs")
    expected_link = {"schema": 1, "previous": str(previous_home), "reservation_sha256": reservation_sha,
        "outcome_sha256": digest(previous_home / ".campaign-outcome.json"), "previous_entry_preserved": True}
    need(recovery["receipt"] == expected_link and document(home / "recovery.json") == expected_link and
         recovery["receipt_path"] == (home / "recovery.json").relative_to(ROOT).as_posix() and
         recovery["receipt_sha256"] == digest(home / "recovery.json"), "recovery02 exact link to recovery01 differs")
    frozen = document(old_attempt / "pre-execution.json")
    need(recovery["previous_recovery"] == frozen["recovery"] and
         audit["previous_audit"] == recovery["previous_recovery"]["failed_attempt_audit"], "recovery02/01 audit chain differs")
    recovered_failure_closure({**record, "recovery": recovery["previous_recovery"]}, attempt, previous_home)
    map_name = (old_attempt / "failed-artifact-hashes.json").relative_to(ROOT).as_posix()
    need(document(old_attempt / "failed-artifact-hashes.json") ==
         {name: value for name, value in audit["attempt_hashes"].items() if name != map_name}, "second failure artifact inventory differs")
    archive = old_attempt / "sources/frozen"
    expected_archive = {}
    for name, value in frozen["source_hashes"].items():
        path = member(archive, name)
        need(digest(path) == value, "archived recovery01 failed source bytes changed")
        expected_archive[path.relative_to(ROOT).as_posix()] = value
    need(population(archive) == expected_archive and b"C026_RECOVERY_01_SOURCE_PROTOCOL_ACCEPTED" in
         read(old_attempt / "pre-execution-review.md") and
         frozen["checkpoint_command_hashes"] == population(previous_home / "checkpoint-commands"),
         "recovery01 preserved source/checkpoint population differs")
    tools = document(old_attempt / "tool-admission.json")["tools"]
    arguments = ([tools["python"]["path"], "scripts/validate_c025.py", "--require-independent-review", "--check-git-head"],
        [tools["python"]["path"], "tests/compiler_relocation.py"], [tools["git"]["path"], "--version"],
        [tools["rustc"]["path"], "-vV"], [tools["cargo"]["path"], "--version", "--verbose"], [tools["link"]["path"], "/?"])
    expected_commands = set()
    for index, name in enumerate(names):
        base = old_attempt / "commands" / f"{index:03}-{name}"
        row = document(base.with_suffix(".command.json"))
        expected_commands.update(path.relative_to(ROOT).as_posix() for path in
                                 (base.with_suffix(".command.json"), base.with_suffix(".stdout"), base.with_suffix(".stderr")))
        need(row["index"] == index and row["name"] == name and row["argv"] == arguments[index] and
             row["cwd"] == str(ROOT if index < 2 else old_attempt / "reference") and row["environment"] == "reference" and
             row["timeout_seconds"] == (120 if index < 2 else 30) and row["failure"] is None and
             row["exit_code"] == (1100 if index == 5 else 0) and row["stdout"] == str(base.with_suffix(".stdout")) and
             row["stderr"] == str(base.with_suffix(".stderr")) and digest(row["stdout"]) == row["stdout_sha256"] and
             digest(row["stderr"]) == row["stderr_sha256"], "recovery01 retained query command/streams differ")
        if index == 0:
            need(decode(read(row["stdout"]))["status"] == "C025_RETAINED_VALIDATION_PASS", "recovery01 predecessor validation differs")
        elif index == 1:
            controls_closure({"controls": audit["controls"]}, old_attempt, read(row["stdout"]))
        elif index == 5:
            need(row["argv"] == [str(MSVC_ROOT / "bin/Hostx64/x64/link.exe"), "/?"] and
                 row["stdout_sha256"] == LINK_HELP_SHA and read(row["stderr"]) == b"" and
                 b"14.44.35228.0" in read(row["stdout"]), "recovery01 exact link help result differs")
    need(population(old_attempt / "commands").keys() == expected_commands and audit["link_help"] == {
        "exit_code": 1100, "observed_binary_version": "14.44.35228.0", "stderr_sha256": EMPTY_SHA,
        "stdout_sha256": LINK_HELP_SHA, "toolset_directory": "14.44.35207"} and
        not any(Path(name).suffix in (".wav", ".dll", ".obj") for name in audit["attempt_hashes"]),
        "recovery01 failure scope or exact informational help binding differs")


def declared_closure(record, attempt):
    declaration = document(ROOT / "docs/development/C026/declaration.json")
    need((declaration["schema"], declaration["decision"], declaration["result_status"], declaration["source_pin"]) ==
         (1, "C026", "PRE_EXECUTION_DECLARATION_ONLY", PIN), "pre-execution declaration identity differs")
    need(declaration["base_commit"] == record["base_commit"] and re.fullmatch("[0-9a-f]{40}", record["base_commit"]),
         "declared base checkpoint differs")
    need(declaration["cells"] == list(CELLS) and declaration["compiler_sources"] == sorted(SOURCE_FILES) and
         declaration["frontend_sources"] == sorted(FRONT_FILES), "declaration exact source/cell populations differ")
    need(declaration["original_reference"] == {"path": REFERENCE, "sha256": REFERENCE_SHA} and
         declaration["tool_constraints"] == {"rust": "1.90.0", "cargo": "1.90.0", "audio_llvm": "22.1.8",
         "host": HOST, "MSVC": "14.44.35207", "SDK": "10.0.26100.0"} and
         declaration["negative_policy_names"] == ["interned", "first-frame"], "declaration tool/policy constraints differ")
    for key, value in (("positive_cells", 51), ("frames", 24480), ("read_only_requests", 36),
                       ("negative_requests", 6), ("relocated_builds", 2)):
        need(type(declaration["planned_" + key]) is int and declaration["planned_" + key] == value,
             "declaration planned population differs")
    need(declaration["controls_script"] == "tests/compiler_relocation.py" and declaration["control_count"] == 24,
         "declared controls differ")
    need(set(declaration["fixture_hashes"]) == {source for _, _, source in FIXTURES}, "declared fixture closure differs")
    hash_map(declaration["fixture_hashes"])
    snapshot = attempt / "pre-execution-review.md"
    names = SOURCE_FILES | {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/campaign_entry.py",
        "scripts/provision_frontend.py", "scripts/record_c026.py", "scripts/validate_c026.py",
        "docs/development/C026/EXPERIMENT.md", "docs/development/C026/declaration.json",
        declaration["controls_script"], snapshot.relative_to(ROOT).as_posix(),
        *(source for _, _, source in FIXTURES), *declaration["additional_sources"]}
    if record.get("recovery") is not None:
        names |= {"docs/development/C026/FAILED_ATTEMPT_01.json"}
        if "previous_recovery" in record["recovery"]:
            names |= {"docs/development/C026/FAILED_ATTEMPT_02.json"}
    need(set(record["source_hashes"]) == names, "complete frozen source/protocol population differs")
    physical_src = {p.relative_to(ROOT).as_posix() for p in (ROOT / "src").rglob("*") if p.is_file()}
    need(physical_src == SOURCE_FILES, "original compiler source population differs")
    review = read(snapshot)
    need(b"C026_SOURCE_PROTOCOL_ACCEPTED" in review and
         read(ROOT / "docs/development/C026/INDEPENDENT_REVIEW.md").startswith(review), "independent source acceptance missing/changed")
    if HOME.name == "evidence-recovery01":
        need(b"C026_RECOVERY_01_SOURCE_PROTOCOL_ACCEPTED" in review, "reviewed recovery01 source amendment missing")
    elif HOME.name == "evidence-recovery02":
        need(b"C026_RECOVERY_02_SOURCE_PROTOCOL_ACCEPTED" in review, "reviewed recovery02 source amendment missing")
    oracles = document(ROOT / "docs/development/C026/oracles.json")
    need(oracles == {"schema": 1, "frames_per_render": 480,
        "format": "mono IEEE binary32 words; 48000 Hz; exact words", "steps_period_words": [f"{word:08x}" for word in STEPS],
        "steps_repetitions": 60, "pulse": "frame//32 even =>3e800000 else be800000; precommit positive state",
        "source_sha256": declaration["fixture_hashes"]["docs/development/C026/literal-steps.aud"],
        "expected_is_independent_of_compiler_evaluator": True}, "frozen independent integer-word oracle differs")
    need(len(declaration["historical_bindings"]) == 74 and
         len({(row["cell"], row["suffix"]) for row in declaration["historical_bindings"]}) == 74,
         "historical binding population differs")
    old = document(ROOT / "docs/development/C022/evidence/validation.json")
    need(old["status"] == "SELECTED_INTERNAL_FIRST_FRAME_DIVISIONS_PASS", "C022 reference qualification status differs")
    historical = {}
    for binding in declaration["historical_bindings"]:
        need(set(binding) == {"cell", "suffix", "path", "sha256"} and
             binding["path"].startswith("artifacts/development-C022/attempt-03/") and
             old["artifact_hashes"].get(binding["path"]) == binding["sha256"], "historical binding lacks retained C022 authority")
        historical[binding["path"]] = binding["sha256"]
    need(record["historical_input_hashes"] == historical, "pre-reference historical input admission differs")
    hash_map(historical)
    return declaration


def predecessor_closure(record):
    home = ROOT / "docs/development/C025/evidence"
    final = home / "validation.json"
    predecessor = document(final)
    independent = document(home / "independent-review.json")
    delivery = document(home / "delivery.json")
    need(predecessor["status"] == "C025_SOURCE_PROVISION_QUALIFICATION_PASS" and
         independent["status"] == "C025_INDEPENDENT_RETAINED_REVIEW_PASS" and
         independent["validation_sha256"] == digest(final), "C025 predecessor acceptance differs")
    for key in ("source_hashes", "inherited_source_hashes", "artifact_hashes", "historical_evidence_hashes"):
        hash_map(predecessor[key])
    hash_map(independent["evidence_hashes"])
    previous_relative = PurePosixPath(predecessor["attempt"])
    need(str(previous_relative.parent) == "artifacts/development-C025" and re.fullmatch("attempt-[0-9]{2,}", previous_relative.name),
         "C025 attempt namespace differs")
    previous_attempt = canonical(ROOT / Path(*previous_relative.parts), True, ROOT / "artifacts/development-C025")
    need(population(previous_attempt) == predecessor["artifact_hashes"], "C025 attempt population changed")
    entry(home, final)
    destination, frontend_hashes = frontend_proof(predecessor["source_receipt"])
    receipt_path = destination / "source-receipt.json"
    expected = {"validation_sha256": digest(final), "independent_sha256": digest(home / "independent-review.json"),
        "delivery_sha256": digest(home / "delivery.json"), "source_receipt_path": receipt_path.relative_to(ROOT).as_posix(),
        "source_receipt_sha256": digest(receipt_path), "checkpoint": delivery["code_evidence_checkpoint"]}
    need(record["predecessor"] == expected and re.fullmatch("[0-9a-f]{40}", expected["checkpoint"]), "C025 predecessor bindings differ")
    need(record["inherited_source_hashes"] == {**predecessor["source_hashes"], **predecessor["inherited_source_hashes"]},
         "exact inherited source population differs")
    return predecessor, destination, frontend_hashes


def controls_closure(record, attempt, stdout):
    controls = record["controls"]
    tree = ast.parse(read(ROOT / "tests/compiler_relocation.py"))
    classes = [node for node in tree.body if isinstance(node, ast.ClassDef) and node.name == "CompilerRelocationControls"]
    need(len(classes) == 1, "control class population differs")
    names = {"__main__.CompilerRelocationControls." + node.name for node in classes[0].body
             if isinstance(node, ast.FunctionDef) and node.name.startswith("test_")}
    need(set(controls) == {"schema", "status", "tests_run", "failures", "errors", "skips", "control_names"} and
         type(controls["schema"]) is int and controls["schema"] == 1 and
         controls["status"] == "C026_RELOCATION_CONTROLS_PASS" and
         controls["failures"] == controls["errors"] == controls["skips"] == 0 and
         controls["tests_run"] == len(controls["control_names"]) == len(names) == 24 and
         set(controls["control_names"]) == names and decode(stdout) == controls and
         document(attempt / "controls.json") == controls, "retained exact control population/outcome differs")


def comparisons_closure(record, declaration):
    comparisons, historical, waveforms = [], [], []
    previous_sets = []
    for cli_set in record["cli_sets"]:
        label, previous_rows = cli_set["label"], []
        set_comparisons, set_historical, set_waveforms = [], [], []
        for row in cli_set["positives"]:
            admitted_comparisons, admitted_historical, admitted_waveforms = [], [], []
            for binding in declaration["historical_bindings"] if label == "reference" else ():
                if binding["cell"] != row["id"]:
                    continue
                actual = row["files"][binding["suffix"]]
                need(actual["sha256"] == binding["sha256"] and read(actual["path"]) == read(member(ROOT, binding["path"])),
                     "historical complete raw equality differs")
                admitted_historical.append({**binding, "reference_path": actual["path"], "command_index": row["command_index"]})
            for prior in previous_sets:
                other = next(other for other in prior["positives"] if other["id"] == row["id"])
                need(set(other["files"]) == set(row["files"]), "cross-tree artifact population differs")
                for suffix, info in other["files"].items():
                    current = row["files"][suffix]
                    need(info["sha256"] == current["sha256"] and read(info["path"]) == read(current["path"]),
                         "cross-tree complete raw equality differs")
                    admitted_comparisons.append({"cell": row["id"], "suffix": suffix, "left": prior["label"], "right": label,
                        "sha256": info["sha256"], "command_index": row["command_index"]})
            for prior in previous_rows:
                if prior["fixture"] == row["fixture"]:
                    need(read(prior["files"]["wav"]["path"]) == read(row["files"]["wav"]["path"]), "backend complete WAV equality differs")
                    admitted_waveforms.append({"set": label, "fixture": row["fixture"], "left": prior["id"], "right": row["id"],
                        "sha256": row["files"]["wav"]["sha256"], "command_index": row["command_index"]})
            need(document(Path(cli_set["root"]) / (row["id"] + ".admission.json")) == {"cell": row["id"],
                "command_index": row["command_index"], "comparisons": admitted_comparisons,
                "historical_comparisons": admitted_historical, "waveform_comparisons": admitted_waveforms},
                "per-cell before-next-command admission evidence differs")
            set_comparisons.extend(admitted_comparisons)
            set_historical.extend(admitted_historical)
            set_waveforms.extend(admitted_waveforms)
            previous_rows.append(row)
        need(cli_set["comparisons"] == set_comparisons and cli_set["historical_comparisons"] == set_historical and
             cli_set["waveform_comparisons"] == set_waveforms, "per-set immediate comparisons differ")
        comparisons.extend(set_comparisons)
        historical.extend(set_historical)
        waveforms.extend(set_waveforms)
        previous_sets.append(cli_set)
    need(record["comparisons"] == comparisons and record["historical_comparisons"] == historical and
         record["waveform_comparisons"] == waveforms and len(comparisons) == 372 and len(historical) == 74 and len(waveforms) == 48,
         "final complete comparison populations differ")


def main():
    global HOME
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--require-independent-review", action="store_true")
    parser.add_argument("--check-git-head", action="store_true")
    parser.add_argument("--home", default="docs/development/C026/evidence",
                        help="canonical C026 evidence home, workspace-relative or evidence-recoveryNN basename")
    args = parser.parse_args()
    home = Path(args.home)
    if not home.is_absolute():
        home = ROOT / "docs/development/C026" / home if len(home.parts) == 1 else ROOT / home
    need(home.parent == ROOT / "docs/development/C026" and
         re.fullmatch("evidence(?:-recovery[0-9]{2,})?", home.name), "declared evidence namespace differs")
    HOME = canonical(home, True, ROOT / "docs/development/C026")
    final = HOME / "validation.json"
    record = document(final)
    need(type(record["schema"]) is int and (record["schema"], record["decision"], record["status"]) ==
         (1, "C026", "C026_TWO_TREE_CLI_RELOCATION_PASS"), "accepted C026 receipt absent")
    for flag in ("compiler_sources_changed", "frontend_pin_changed", "original_manifests_changed", "default_options_changed",
                 "performance_measured", "full_regression_reproduced"):
        need(record[flag] is False, f"scope/default invariant differs: {flag}")
    for name, count in (("positive_cells", 51), ("rendered_frames", 24480), ("read_only_requests", 36),
                        ("negative_requests", 6), ("relocated_compiler_builds", 2)):
        need(type(record[name]) is int and record[name] == count, f"accepted population differs: {name}")
    relative = PurePosixPath(record["attempt"])
    need(str(relative.parent) == "artifacts/development-C026" and re.fullmatch("attempt-[0-9]{2,}", relative.name),
         "attempt namespace differs")
    attempt = canonical(ROOT / Path(*relative.parts), True, ART)
    for key in ("source_hashes", "inherited_source_hashes", "historical_evidence_hashes"):
        hash_map(record[key])
    hash_map(record["artifact_hashes"], attempt)
    need(population(attempt) == record["artifact_hashes"], "complete retained attempt file population differs")
    need(not os.path.lexists(attempt / "failure.json") and not os.path.lexists(attempt / "failed-artifact-hashes.json"),
         "accepted attempt contains failure receipt")
    historical = {name: identity for decision in ("C023", "C024", "C025")
                  for name, identity in population(ROOT / f"docs/development/{decision}", True).items()}
    historical["docs/development/C022/evidence/validation.json"] = digest(ROOT / "docs/development/C022/evidence/validation.json")
    need(record["historical_evidence_hashes"] == historical, "complete historical C023/C024/C025 population differs")
    predecessor, admitted, front_hashes = predecessor_closure(record)
    declaration = declared_closure(record, attempt)
    recovered_failure_closure(record, attempt)
    frozen = {key: record[key] for key in ("source_hashes", "inherited_source_hashes", "historical_evidence_hashes",
        "base_commit", "predecessor", "historical_input_hashes", "checkpoint_commands", "checkpoint_environment", "checkpoint_command_hashes", "recovery")}
    need(document(attempt / "pre-execution.json") == frozen, "pre-execution frozen admission differs")
    copy_closure(record["source_archive"], ROOT, attempt / "sources/frozen", record["source_hashes"])
    need(digest(attempt / "incoming-handoff.md") == record["incoming_handoff_sha256"], "incoming handoff snapshot differs")
    entry(HOME, final)
    tools = tools_closure(record, attempt, predecessor)
    roots = environments(record, attempt, tools)
    checkpoint_closure(record, attempt, tools)
    commands = Commands(record, attempt)
    row, stdout, _ = commands.take("predecessor-validation", [tools["python"]["path"], "scripts/validate_c025.py",
        "--require-independent-review", "--check-git-head"], ROOT, "reference")
    need(record["predecessor_command"] == row["index"] and decode(stdout)["status"] == "C025_RETAINED_VALIDATION_PASS",
         "C025 pre-use validator outcome differs")
    row, stdout, _ = commands.take("relocation-controls", [tools["python"]["path"], declaration["controls_script"]], ROOT, "reference")
    need(record["controls_command"] == row["index"], "controls command identity differs")
    controls_closure(record, attempt, stdout)
    for name, argv in (("git", ["--version"]), ("rustc", ["-vV"]), ("cargo", ["--version", "--verbose"]),
                       ("link", ["/?"]), *((name, ["--version"]) for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj"))):
        expected_code = 1100 if name == "link" and HOME.name == "evidence-recovery02" else 0
        row, stdout, stderr = commands.take("version-" + name, [tools[name]["path"], *argv], roots["reference"], "reference", 30,
                                          exit_code=expected_code)
        text = (stdout + stderr).decode("utf-8", "replace")
        need(tools[name]["version_command"] == row["index"] and tools[name]["version_text"] == text,
             "tool version command/streams differ")
        if name == "rustc":
            need("release: 1.90.0\n" in text and f"host: {HOST}\n" in text, "Rust version/host differs")
        elif name == "cargo":
            need(text.startswith("cargo 1.90.0 "), "Cargo version differs")
        elif name == "link":
            need("14.44." in text, "MSVC linker version differs")
            if HOME.name == "evidence-recovery02":
                need(sha256(stdout).hexdigest() == LINK_HELP_SHA and stderr == b"" and "14.44.35228.0" in text,
                     "only the exact audited MSVC informational help result is admitted")
        elif name != "git":
            need("22.1.8" in text, "audio LLVM version differs")
    row, stdout, _ = commands.take("rust-sysroot", [tools["rustc"]["path"], "--print", "sysroot"], roots["reference"], "reference", 30)
    need(record["sysroot_command"] == row["index"] and canonical(Path(stdout.decode().strip()), True) == canonical(RUST_ROOT, True),
         "Rust sysroot admission differs")
    need(len(record["cli_sets"]) == 3 and len(record["compiler_copies"]) == 2, "reference/two-copy population differs")
    reference = roots["reference"] / "compiler/audioc.exe"
    copy_closure(record["reference_copy"], ROOT / Path(REFERENCE).parent, reference.parent, {"audioc.exe": REFERENCE_SHA})
    cli(record["cli_sets"][0], "reference", roots["reference"], reference, commands)
    copy_checks = []
    compiler_hashes = {name: record["source_hashes"][name] for name in SOURCE_FILES | {"rust-toolchain.toml"}}
    for index, label in enumerate(("a", "b")):
        copy = record["compiler_copies"][index]
        tree, compiler, frontend, target = roots[label], roots[label] / "compiler", roots[label] / "frontend", roots[label] / "target"
        executable = target / HOST / "release/audioc.exe"
        need(copy["label"] == label and copy["root"] == str(tree) and copy["compiler"] == str(compiler) and
             copy["executable"] == str(executable) and copy["executable_sha256"] == digest(executable), "relocated compiler identity differs")
        copy_closure(copy["compiler_source"], ROOT, compiler, compiler_hashes, {"Cargo.toml", "Cargo.lock"})
        copy_closure(copy["frontend_source"], admitted, frontend, front_hashes)
        need(document(tree / "frontend-copy.json") == {**copy["frontend_source"],
            "source_receipt_sha256": record["predecessor"]["source_receipt_sha256"]}, "frontend copy receipt binding differs")
        need(document(tree / "before-cargo.json") == {"cargo_home_empty": True, "target_empty": True,
            "configuration_inventory": record["configuration_inventories"][label], "environment": record["environments"][label],
            "compiler_copy": copy["compiler_source"], "frontend_copy": copy["frontend_source"]}, "fresh pre-Cargo evidence differs")
        manifest_lock(copy, compiler, tree)
        row, _, _ = commands.take(label + "-lock", [tools["cargo"]["path"], "generate-lockfile", "--offline",
            "--manifest-path", "Cargo.toml"], compiler, label)
        need(copy["lock_command"] == row["index"], "Cargo lock command binding differs")
        row, stdout, _ = commands.take(label + "-metadata", [tools["cargo"]["path"], "metadata", "--offline", "--locked",
            "--format-version", "1", "--manifest-path", "Cargo.toml"], compiler, label)
        need(copy["metadata_command"] == row["index"] and copy["metadata_admission"] == metadata(decode(stdout), compiler, frontend, target),
             "independent Cargo metadata admission differs")
        row, _, stderr = commands.take(label + "-build", [tools["cargo"]["path"], "build", "--release", "--offline", "--locked",
            "--bin", "audioc", "--target", HOST, "--jobs", "1", "-vv"], compiler, label, 600)
        need(copy["build_command"] == row["index"] and b"Finished `release` profile" in stderr,
             "verbose relocated Cargo build completion differs")
        compiler_files = {name: {"sha256": digest(member(compiler, name)), "bytes": member(compiler, name).stat().st_size}
                          for name in compiler_hashes.keys() | {"Cargo.toml", "Cargo.lock"}}
        need(copy["generated_files"] == {name: compiler_files[name] for name in ("Cargo.toml", "Cargo.lock")},
             "generated manifest/lock final byte/extent admission differs")
        frontend_files = {name: {"sha256": front_hashes[name], "bytes": member(frontend, name).stat().st_size} for name in front_hashes}
        check = {"compiler": {"destination": str(compiler), "files": dict(sorted(compiler_files.items()))},
                 "frontend": {"destination": str(frontend), "files": dict(sorted(frontend_files.items()))}}
        copy_checks.append({"label": label, "stage": "after-build", "command_index": row["index"], **check})
        cli(record["cli_sets"][index + 1], label, tree, executable, commands)
        copy_checks.append({"label": label, "stage": "after-cli", "command_index": commands.cursor - 1, **check})
    for label in ("a", "b"):
        previous = next(row for row in copy_checks if row["label"] == label)
        copy_checks.append({**previous, "stage": "final", "command_index": commands.cursor - 1})
    need(record["copy_checks"] == copy_checks and commands.cursor == len(commands.rows), "final copied-source/command closure differs")
    comparisons_closure(record, declaration)
    if args.require_independent_review:
        independent = document(HOME / "independent-review.json")
        need(independent["status"] == "C026_INDEPENDENT_RETAINED_REVIEW_PASS" and independent["validation_sha256"] == digest(final) and
             b"C026_INDEPENDENT_RETAINED_REVIEW_PASS" in read(ROOT / "docs/development/C026/INDEPENDENT_REVIEW.md"),
             "independent retained-data acceptance differs")
        hash_map(independent["evidence_hashes"])
    if args.check_git_head:
        git = canonical(tools["git"]["path"])
        names = {name: identity for name, identity in record["source_hashes"].items() if not name.startswith("artifacts/")}
        names.update(population(ROOT / "docs/development/C026", True))
        for name, identity in names.items():
            data = subprocess.check_output([str(git), "show", "HEAD:" + name], cwd=ROOT, timeout=30)
            need(sha256(data).hexdigest() == identity, f"current Git HEAD differs: {name}")
        need(subprocess.run([str(git), "merge-base", "--is-ancestor", record["predecessor"]["checkpoint"], "HEAD"],
             cwd=ROOT, timeout=30, check=False, capture_output=True).returncode == 0, "C025 checkpoint ancestry differs")
    print(json.dumps({"status": "C026_RETAINED_VALIDATION_PASS", "controls": 24, "positive_cells": 51,
        "rendered_frames": 24480, "read_only_requests": 36, "negative_requests": 6, "relocated_compiler_builds": 2,
        "native_execution": False, "performance_measured": False, "independent_required": args.require_independent_review}, sort_keys=True))


if __name__ == "__main__":
    main()
