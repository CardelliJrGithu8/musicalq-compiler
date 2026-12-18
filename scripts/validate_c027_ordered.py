"""Independent C027 retained-data reader. No producer imports or native execution.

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
HOME = ROOT / "docs/development/C027/evidence"
ART = ROOT / "artifacts/development-C027"
FIXED_SOURCE = Path("C:/Users/profe/.codex/worktrees/c027-deterministic-coff/MusicalQCompiler")
FIXED_COMMIT = "500860040cb5b024bf8b398c2f60394eb16703b5"
PARENT_COMMIT = "5d7edb733910afb9040ef1147220a3e3b8150ec8"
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
PUBLIC_SOURCE = "examples/cooperation_effect.aud"
PUBLIC_CELLS = tuple({"id": f"public-effect-{mode}-llvm-O{opt}", "processor": "CooperationEffect",
    "source": PUBLIC_SOURCE, "backend": "llvm", "opt": opt, "events": mode == "events",
    "storage": "legacy", "literals": "legacy"} for mode in ("ordinary", "events") for opt in (0, 3))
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
    need(origin == FIXED_SOURCE or origin.is_relative_to(ROOT), "undeclared copy source root")
    canonical(origin, True, None if origin == FIXED_SOURCE else ROOT)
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


def coff_facts(data, require_zero=True):
    """Parse ordinary AMD64 COFF from bytes, including every admitted table.

    This implementation is independent of the recorder and rejects BigObj,
    line-number tables and relocation-overflow encoding outside this protocol.
    All offsets are checked before unpacking; no normalized artifact is written.
    """
    need(isinstance(data, bytes) and 20 <= len(data) <= 4 * 1024 * 1024, "COFF extent invalid")
    machine, count, timestamp, symbol_at, symbol_count, optional, flags = struct.unpack_from("<HHIIIHH", data)
    header_end = 20 + 40 * count
    need(machine == 0x8664 and 0 < count <= 256 and optional == 0 and header_end <= len(data),
         "ordinary AMD64 COFF header invalid")
    need(not require_zero or timestamp == 0, "new COFF timestamp is nonzero")
    need(symbol_count > 0 and symbol_at >= header_end and symbol_count <= (len(data) - symbol_at - 4) // 18,
         "COFF symbol table extent invalid")
    string_at = symbol_at + symbol_count * 18
    string_size = struct.unpack_from("<I", data, string_at)[0]
    need(string_size >= 4 and string_at + string_size == len(data), "COFF string table/whole extent invalid")
    regions = [(0, header_end, "headers"), (symbol_at, string_at, "symbols"),
               (string_at, len(data), "strings")]

    def region(at, size, label):
        need(size >= 0 and (size == 0 or header_end <= at <= len(data) - size),
             "COFF " + label + " extent invalid")
        if size:
            need(all(at + size <= begin or end <= at for begin, end, _ in regions),
                 "COFF overlapping " + label)
            regions.append((at, at + size, label))
        return data[at:at + size]

    def string(offset):
        need(4 <= offset < string_size, "COFF string offset invalid")
        start = string_at + offset
        end = data.find(b"\0", start, len(data))
        need(end >= start, "COFF unterminated string")
        raw = data[start:end]
        need(bool(raw) and all(0x20 <= char < 0x7f for char in raw), "COFF string name invalid")
        return raw.decode("ascii")

    def name(raw, section=False):
        if section and raw.startswith(b"/"):
            offset = raw[1:].rstrip(b"\0")
            need(offset.isdigit(), "COFF section string offset invalid")
            return string(int(offset))
        if not section and raw[:4] == b"\0" * 4:
            return string(struct.unpack_from("<I", raw, 4)[0])
        value = raw.rstrip(b"\0")
        need(bool(value) and b"\0" not in value and all(0x20 <= char < 0x7f for char in value),
             "COFF inline name invalid")
        return value.decode("ascii")

    symbols, primary, slot = [], set(), 0
    while slot < symbol_count:
        at = symbol_at + 18 * slot
        raw_name = data[at:at + 8]
        value, section, kind, storage, aux_count = struct.unpack_from("<IhHBB", data, at + 8)
        need(slot + aux_count < symbol_count and -2 <= section <= count, "COFF symbol/aux section invalid")
        primary.add(slot)
        symbols.append({"index": slot, "name": name(raw_name), "raw_name": raw_name.hex(), "value": value,
            "section": section, "type": kind, "storage": storage,
            "auxiliary": [data[at + 18 * (i + 1):at + 18 * (i + 2)].hex() for i in range(aux_count)]})
        slot += 1 + aux_count
    sections = []
    for index in range(count):
        at = 20 + 40 * index
        raw_name = data[at:at + 8]
        virtual_size, virtual_at, raw_size, raw_at, reloc_at, line_at, reloc_count, line_count, characteristics = \
            struct.unpack_from("<IIIIIIHHI", data, at + 8)
        need(line_count == line_at == 0 and not characteristics & 0x01000000 and reloc_count != 0xffff,
             "COFF undeclared line/overflow encoding")
        need(raw_size > 0 or raw_at == 0 or header_end <= raw_at <= len(data), "COFF empty raw pointer invalid")
        uninitialized = bool(characteristics & 0x80) and raw_at == 0
        need(not uninitialized or reloc_count == 0, "COFF uninitialized section has relocations")
        raw = b"" if uninitialized else region(raw_at, raw_size, "section data")
        need((reloc_count == 0 and reloc_at == 0) or reloc_count > 0, "COFF empty relocation pointer invalid")
        relocs = region(reloc_at, reloc_count * 10, "relocations")
        relocation_rows = []
        for j in range(reloc_count):
            address, symbol, kind = struct.unpack_from("<IIH", relocs, 10 * j)
            need(symbol in primary and address < raw_size and kind in range(1, 13),
                 "COFF relocation target/type/address invalid")
            width = 8 if kind == 1 else 2 if kind == 10 else 1 if kind == 12 else 4
            need(address + width <= raw_size, "COFF relocation write escapes section")
            relocation_rows.append({"address": address, "symbol_index": symbol, "type": kind})
        sections.append({"index": index + 1, "name": name(raw_name, True), "raw_name": raw_name.hex(),
            "virtual_size": virtual_size, "virtual_address": virtual_at, "raw_size": raw_size, "raw_pointer": raw_at,
            "relocation_pointer": reloc_at, "line_pointer": line_at, "relocation_count": reloc_count,
            "line_count": line_count, "characteristics": characteristics, "raw_data": raw.hex(),
            "relocations": relocation_rows})
    for symbol in symbols:
        if symbol["section"] > 0:
            section = sections[symbol["section"] - 1]
            need(symbol["value"] <= max(section["raw_size"], section["virtual_size"]),
                 "COFF defined symbol value escapes section")
    ordered = sorted(regions)
    gaps = [{"offset": end, "data": data[end:begin].hex()} for (_, end, _), (begin, _, _) in zip(ordered, ordered[1:]) if end < begin]
    return {"machine": machine, "timestamp": timestamp, "sections": count, "symbols": symbol_count,
        "symbol_pointer": symbol_at, "optional_header_bytes": optional, "characteristics": flags,
        "section_table": sections, "symbol_table": symbols, "string_table": data[string_at:].hex(), "gaps": gaps}


def timestamp_witness(current, historical):
    new, old = coff_facts(current), coff_facts(historical, require_zero=False)
    need(old["timestamp"] != 0 and len(current) == len(historical), "historical timestamp/extent differs")
    changed = [{"offset": i, "historical": old_byte, "current": new_byte}
               for i, (old_byte, new_byte) in enumerate(zip(historical, current)) if old_byte != new_byte]
    need(bool(changed) and all(4 <= row["offset"] < 8 for row in changed), "change outside COFF timestamp field")
    need({k: v for k, v in old.items() if k != "timestamp"} == {k: v for k, v in new.items() if k != "timestamp"},
         "parsed COFF code/relocation/symbol structure differs")
    return {"current_sha256": sha256(current).hexdigest(), "historical_sha256": sha256(historical).hexdigest(),
        "bytes": len(current), "current_timestamp": 0, "historical_timestamp": old["timestamp"],
        "changed_bytes": changed, "coff": recorded_coff(current)}


def recorded_coff(data):
    """Reconstruct the producer's receipt schema after independent full parsing."""
    facts = coff_facts(data)
    sections, symbols = [], []
    for row in facts["section_table"]:
        at = 20 + 40 * (row["index"] - 1)
        sections.append({"header_hex": data[at:at + 40].hex(), "name_hex": row["name"].encode("ascii").hex(),
            "raw_sha256": sha256(bytes.fromhex(row["raw_data"])).hexdigest(),
            "relocations": [{"address": r["address"], "symbol": r["symbol_index"], "type": r["type"]} for r in row["relocations"]],
            "line_sha256": EMPTY_SHA})
    for row in facts["symbol_table"]:
        at = facts["symbol_pointer"] + row["index"] * 18
        symbols.append({"index": row["index"], "raw_hex": data[at:at + 18].hex(),
            "name_hex": row["name"].encode("ascii").hex(), "value": row["value"], "section": row["section"],
            "type": row["type"], "storage": row["storage"], "auxiliary_hex": row["auxiliary"]})
    return {"header": {"machine": facts["machine"], "sections": facts["sections"], "timestamp": facts["timestamp"],
        "symbols_at": facts["symbol_pointer"], "symbols": facts["symbols"], "optional_header_bytes": 0,
        "characteristics": facts["characteristics"]}, "sections": sections, "symbols": symbols,
        "strings_hex": facts["string_table"], "trailing_sha256": EMPTY_SHA}


def exact_bytes(current, historical, label):
    need(isinstance(current, bytes) and isinstance(historical, bytes) and current == historical,
         "complete raw " + label + " equality differs")
    return sha256(current).hexdigest()


def pe_coff(object_path, dll_path, descriptor, public_events=None):
    obj = read(object_path)
    object_facts = coff_facts(obj)
    exports = ({"mq_tick_v1", "mq_process_v1", "mq_query_v1"} if public_events is None else
        {"aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"} |
        ({"aud_query_events", "aud_process_events"} if public_events else set()))
    defined = {row["name"] for row in object_facts["symbol_table"] if row["storage"] == 2 and row["section"] > 0}
    need(exports <= defined, "COFF owned definitions absent")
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
    need(export_timestamp == 0 and functions == names == len(exports) and base == 1, "DLL export shape/timestamp differs")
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
    occurrences = dll.count(descriptor)
    need(observed == exports and (public_events is not None or occurrences == 1), "DLL owned exports/embedded descriptor differs")
    return {"coff": {key: object_facts[key] for key in ("machine", "timestamp", "sections", "symbols",
        "optional_header_bytes", "characteristics")} | {"full": recorded_coff(obj)},
        "pe": {"machine": machine, "timestamp": timestamp, "optional_magic": 0x20B,
        "sections": count, "characteristics": characteristics, "export_timestamp": export_timestamp,
        "entry_rva": entry_rva, "dll_characteristics": dll_characteristics,
        "exports": dict(sorted(export_facts.items())), "import_directory": [0, 0], "delay_import_directory": [0, 0],
        "descriptor_occurrences": occurrences}}


def wav_words_bytes(data, fixture):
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
        need(all(word == 0 for word in words), "inactive/zero-input positive-zero waveform differs")
    elif fixture == "math":
        need(any(word & 0x7FFFFFFF for word in words), "MathVoice waveform silent")
    return list(words)


def wav(path, fixture):
    data = read(path, 1964)
    wav_words_bytes(data, fixture)
    return sha256(data[44:]).hexdigest()


def llvm_arguments(data, stem, opt, public=False):
    """Actual retained argument arrays must show the flag only on object compile."""
    lines = data.decode("utf-8").splitlines()
    rows = []
    clang = str(LLVM_BIN / "clang.exe")
    for i, line in enumerate(lines):
        if line.startswith(clang + " ["):
            need(i + 1 < len(lines) and lines[i + 1] == "status=exit code: 0", "retained Clang command did not succeed")
            args = decode(line[len(clang) + 1:].encode())
            need(isinstance(args, list) and all(isinstance(arg, str) for arg in args), "retained Clang arguments malformed")
            rows.append([arg.removeprefix("\\\\?\\") for arg in args])
    common = ["--target=" + HOST, "-march=x86-64", "-ffp-contract=off"]
    if public:
        common.append("-fomit-frame-pointer")
    common += [f"-O{opt}", "-x", "ir"]
    expected = [["--version"], common + ["-mno-incremental-linker-compatible", "-c", str(stem.with_suffix(".ll")),
        "-o", str(stem.with_suffix(".obj"))], common + ["-S", "-emit-llvm", str(stem.with_suffix(".ll")),
        "-o", str(stem.with_suffix(".optimized.ll"))]]
    need(rows == expected, "object-only deterministic Clang option/argument population differs")
    return rows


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
    argument_log = read(stem.with_suffix(".commands.txt"))
    if cell["backend"] == "llvm":
        need(row["llvm_arguments"] == llvm_arguments(argument_log, stem, cell["opt"]),
             "internal actual Clang argument receipt differs")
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
    roots = {"reference": attempt / "reference-fixed", "a": attempt / "tree-a", "b": attempt / "tree b with spaces"}
    for label in labels:
        folder = canonical(roots[label], True, attempt)
        cwd = folder / "compiler"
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
    def __init__(self, record, attempt, key="commands", expected_count=138):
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
            link_help = (key == "commands" and index == 5 and
                row["name"] == "version-link" and row["argv"] == [str(MSVC_ROOT / "bin/Hostx64/x64/link.exe"), "/?"] and
                row["cwd"] == str(attempt / "reference-fixed") and row["environment"] == "reference" and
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


def cli(record, expected_label, root, executable, commands, declaration, attempt):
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
    public_cli(record["public"], expected_label, root, executable, commands, declaration, attempt)
    effect = root / "inputs/effect.aud"
    need(read(effect) == read(member(ROOT, PUBLIC_SOURCE)), "public fixture copy differs")
    inputs["effect"] = {"path": str(effect), "source": PUBLIC_SOURCE, "sha256": digest(effect), "bytes": effect.stat().st_size}
    need(record["inputs"] == inputs and set(population(root / "inputs")) ==
         {Path(row["path"]).relative_to(ROOT).as_posix() for row in inputs.values()}, "complete CLI fixture-copy population differs")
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
        "link": MSVC_ROOT / "bin/Hostx64/x64/link.exe", "cli-reference": attempt / "reference-fixed/target" / HOST / "release/audioc.exe",
        **{name: LLVM_BIN / (name + ".exe") for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj")},
        "cli-a": attempt / "tree-a/target" / HOST / "release/audioc.exe",
        "cli-b": attempt / "tree b with spaces/target" / HOST / "release/audioc.exe",
        "python": Path(predecessor["tools"]["python"]["path"]), "git": Path(predecessor["tools"]["git"]["path"])}
    need(set(tools) == set(expected), "retained tool population differs")
    for name, path in expected.items():
        tool = tools[name]
        need(tool["path"] == str(canonical(path)) and tool["sha256"] == digest(path), f"retained tool identity differs: {name}")
    old = document(ROOT / "docs/development/C023/evidence/validation.json")["tool_hashes"]
    for name in ("rustc", "cargo", "clang", "lld-link", "llvm-objdump", "llvm-readobj"):
        need(tools[name]["sha256"] == old[tools[name]["path"]], "inherited Rust/audio-LLVM identity changed")
    for name in ("python", "git"):
        need(tools[name]["sha256"] == predecessor["tools"][name]["sha256"], "inherited C025 Python/Git changed")
    initial = {name: {"path": value["path"], "sha256": value["sha256"]}
               for name, value in tools.items() if name not in ("cli-reference", "cli-a", "cli-b")}
    need(document(attempt / "tool-admission.json") == {"tools": initial,
        "external_libraries": record["external_libraries"], "inherited_environment": record["inherited_environment"]},
        "pre-command tool/environment admission differs")
    need(document(attempt / "tools.json") == {name: value for name, value in tools.items() if name not in ("cli-reference", "cli-a", "cli-b")},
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
    need(len(hashes) == 12 and hashes == population(directory), "complete checkpoint-query evidence population differs")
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
    commands = Commands(record, attempt, "checkpoint_commands", 4)
    git = tools["git"]["path"]
    _, stdout, stderr = commands.take("checkpoint-head", [git, "rev-parse", "HEAD"], ROOT, "checkpoint", 30)
    need(stdout.decode("ascii").strip() == record["base_commit"] and stderr == b"", "retained checkpoint HEAD differs")
    _, stdout, stderr = commands.take("checkpoint-delivery", [git, "show", "HEAD:docs/development/C025/evidence/delivery.json"],
                                     ROOT, "checkpoint", 30)
    need(stdout == read(ROOT / "docs/development/C025/evidence/delivery.json") and stderr == b"", "retained checkpoint delivery differs")
    _, stdout, stderr = commands.take("checkpoint-ancestor", [git, "merge-base", "--is-ancestor",
        record["predecessor"]["checkpoint"], record["base_commit"]], ROOT, "checkpoint", 30)
    need(stdout == stderr == b"", "retained C025/checkpoint ancestry differs")
    _, stdout, stderr = commands.take("checkpoint-fixed-head", [git, "rev-parse", "HEAD"], FIXED_SOURCE, "checkpoint", 30)
    need(stdout.decode("ascii").strip() == FIXED_COMMIT and stderr == b"" and commands.cursor == 4,
         "fixed-source retained commit query differs")


def main_command_names():
    names = ["predecessor-validation", "relocation-controls"] + ["version-" + name for name in
        ("git", "rustc", "cargo", "link", "clang", "lld-link", "llvm-objdump", "llvm-readobj")]
    names += ["rust-sysroot", "determinism-controls"]
    for label in ("reference", "a", "b"):
        names += [f"{label}-{operation}" for operation in ("lock", "metadata", "build")]
        names += [f"{label}-{fixture}-{operation}" for fixture, _, _ in FIXTURES for operation in ("check", "inspect")]
        names += [f"{label}-{cell['id'].lower()}" for cell in CELLS]
        names += [f"{label}-{cell['id'].lower()}-{operation}" for cell in PUBLIC_CELLS for operation in ("build", "witness")]
        names += [f"{label}-refuse-{name}" for name, _, _, _ in NEGATIVES]
    return names


def fixed_closure(record, attempt):
    need(record["fixed_source"] == str(FIXED_SOURCE) and record["fixed_commit"] == FIXED_COMMIT and
         record["base_commit"] == PARENT_COMMIT, "fixed source commit/root identity differs")
    canonical(FIXED_SOURCE, True)
    names = SOURCE_FILES | {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
    need(set(record["fixed_source_hashes"]) == names, "fixed source exact population differs")
    physical = set()
    for parent, directories, files in os.walk(FIXED_SOURCE / "src", followlinks=False,
            onerror=lambda error: (_ for _ in ()).throw(InvalidEvidence(str(error)))):
        ordinary(parent, True)
        for directory in directories:
            ordinary(Path(parent) / directory, True)
        for name in files:
            physical.add(canonical(Path(parent) / name).relative_to(FIXED_SOURCE).as_posix())
    need(physical == SOURCE_FILES, "fixed source nineteen-file physical population differs")
    token = b'"-mno-incremental-linker-compatible".into(), '
    for name in sorted(names):
        fixed = read(member(FIXED_SOURCE, name), 4 * 1024 * 1024)
        old = read(member(ROOT, name), 4 * 1024 * 1024)
        need(sha256(fixed).hexdigest() == record["fixed_source_hashes"][name], "fixed source current identity differs")
        if name in ("src/artifact.rs", "src/public.rs"):
            need(fixed.count(token) == 1 and fixed.replace(token, b"", 1) == old and
                 fixed.count(token + b'"-c".into()') == 1, "fixed source differs beyond exact object-only token insertion")
        else:
            exact_bytes(fixed, old, "unchanged fixed source " + name)
    copy_closure(record["fixed_source_archive"], FIXED_SOURCE, attempt / "sources/fixed", record["fixed_source_hashes"])


def closed_c026(record):
    specs = (("01", "55c1584cb5bb7c583cb6ccbd7b9a84c1f651258e65bf8b101a3043f6a72f5103", 11, 52),
        ("02", "b417177306b180670d02e0455bfdf3f962568c14230a4b2b6f4e66a999947631", 12, 69),
        ("03", "6004226dbe7c5188cdce7c517881ea78ae4a9abb830788c26ef941e0814d558b", 12, 168))
    audits = []
    for number, identity, home_count, attempt_count in specs:
        name = f"docs/development/C026/FAILED_ATTEMPT_{number}.json"
        need(digest(member(ROOT, name)) == identity, "closed C026 audit identity differs")
        audit = document(member(ROOT, name))
        old_home = "docs/development/C026/" + ("evidence" if number == "01" else f"evidence-recovery{int(number) - 1:02}")
        old_attempt = "artifacts/development-C026/attempt-" + number
        need(audit["schema"] == 1 and audit["decision"] == "C026" and audit["status"] == f"FAILED_ATTEMPT_{number}_PRESERVED" and
             audit["failed_home"] == old_home and audit["failed_attempt"] == old_attempt and
             len(audit["home_hashes"]) == home_count and len(audit["attempt_hashes"]) == attempt_count and
             population(ROOT / old_home) == audit["home_hashes"] and population(ROOT / old_attempt) == audit["attempt_hashes"],
             "closed C026 complete failure population differs")
        home = ROOT / old_home
        need(not os.path.lexists(home / "validation.json") and digest(home / ".campaign-entry.json") == audit["reservation_sha256"],
             "closed C026 receipt/reservation differs")
        outcome = document(home / ".campaign-outcome.json")
        need(outcome["status"] == "FAILED" and outcome["receipt_present"] is False and
             outcome["reservation_sha256"] == audit["reservation_sha256"], "closed C026 terminal failure differs")
        audits.append({"path": name, "sha256": identity, "home_files": home_count, "attempt_files": attempt_count,
            "reservation_sha256": audit["reservation_sha256"]})
    name = "docs/development/C026/negative-review.json"
    identity = "c0ad666aac0d39edd76a73a857a6030a53d0b767b46aa25d15498802cf53d99d"
    need(digest(member(ROOT, name)) == identity, "independent C026 negative review identity differs")
    negative = document(member(ROOT, name))
    need(negative["status"] == "C026_INDEPENDENT_NEGATIVE_REVIEW_COMPLETE" and negative["qualification_pass"] is False and
         negative["relocated_compiler_builds"] == 0, "C026 negative status differs")
    hash_map(negative["evidence_hashes"])
    closure = "artifacts/development-C026/delivery/negative-git-closure.json"
    closure_sha = "3adb8fea5c65e40d115ff25aecb4d286cae7b49ebfc7395b96aa190c3f178bc1"
    need(digest(member(ROOT, closure)) == closure_sha, "C026 negative Git closure changed")
    need(record["closed_c026"] == {"audits": audits, "negative_review": {"path": name, "sha256": identity},
        "negative_git_closure": {"path": closure, "sha256": closure_sha}}, "C027 predecessor failure binding differs")


def public_oracle(value):
    need(value["schema"] == 1 and value["status"] == "C027_PUBLIC_ORACLE_PREDECLARED" and
         value["processor"] == "CooperationEffect" and value["language_revision"] == PIN,
         "public independent oracle identity differs")
    inputs = [-8, 4, 16, -16, 2, 0, -4, 8, 20, -12, 1, -1, 0, 2, 4, -8]
    events = [(4, 0, 0x3e800000), (4, 0, 0x3f800000), (9, 0, 0x3f000000),
              (15, 0, 0x3e800000), (15, 0, 0xbe800000)]
    def word(numerator, exponent):
        if numerator == 0:
            return "00000000"
        sign, magnitude = (0x80000000 if numerator < 0 else 0), abs(numerator)
        bit = magnitude.bit_length() - 1
        power = bit + exponent + 127
        need(0 < power < 255, "dyadic oracle exponent escapes exact normal binary32")
        if bit > 23:
            need(magnitude % (1 << (bit - 23)) == 0, "dyadic oracle would require rounding")
            significand = magnitude >> (bit - 23)
        else:
            significand = magnitude << (23 - bit)
        return f"{sign | (power << 23) | (significand & 0x7fffff):08x}"
    memory, gain = 0, 2
    input_words, output_words, state_words, parameter_words = [], [], [], []
    for frame, input_word in enumerate(inputs):
        for offset, index, raw in events:
            if offset == frame:
                need(index == 0, "public oracle unknown parameter")
                gain = {0x3e800000: 1, 0x3f800000: 4, 0x3f000000: 2, 0xbe800000: -1}[raw]
        driven = input_word * gain * (1 << 18)
        input_words.append(word(input_word, -4))
        output_words.append(word(driven + memory, -24))
        need(memory % 2 == 0, "public memory division is not exact")
        memory = memory // 2 + driven
        state_words.append(word(memory, -24))
        parameter_words.append(word(gain, -2))
    need([value[key] for key in ("input_sixteenths", "input_words", "output_words", "state_words", "parameter_words")] ==
         [inputs, input_words, output_words, state_words, parameter_words], "public literal independent integer words differ")
    need(value["requirements"] == [1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000] and
         value["event_requirements"] == [1, 20, 12, 4, 4096] and value["initial_state_words"] ==
         ["41554401", "00000010", "473b8000", "00651064", "80000000", "3f000000"] and
         value["events"] == [{"offset": offset, "index": index, "value_word": f"{raw:08x}"} for offset, index, raw in events] and
         value["routes"] == [{"name": "disjoint", "partition": [16]}, {"name": "in-place", "partition": [0, 3, 0, 5, 0, 8, 0]}] and
         (value["frames_per_dll"], value["dll_count"], value["total_frames"], value["export_calls_per_ordinary_dll"],
          value["export_calls_per_event_dll"], value["total_export_calls"]) == (32, 12, 384, 33, 18, 306),
         "public literal ABI/event/operation population differs")
    hash_map(value["source_support"])
    need(value["source"] == {"path": PUBLIC_SOURCE, "sha256": digest(member(ROOT, PUBLIC_SOURCE))}, "public source oracle differs")
    return value


def witness_expected(oracle, events, dll, oracle_info):
    """Reconstruct all successful raw call/route facts without executing exports."""
    header = oracle["initial_state_words"][:4]
    canaries = ["a5a5a5a5", "a5a5a5a5"]
    calls, routes = [], []
    def emit(export, arguments, memory=None, gain=None, released=False):
        words = None if memory is None else (["00000000"] + header[1:] if released else header) + [memory, gain]
        calls.append({"index": len(calls), "export": export, "status": 0, "arguments": arguments,
            "state_words": words, "state_canaries": None if words is None else canaries})
        return words
    emit("aud_query", {"bytes": 48})
    if events:
        emit("aud_query_events", {"bytes": 20})
    for spec in oracle["routes"]:
        route_name, partition = spec["name"], spec["partition"]
        memory, gain, start = "80000000", "3f000000", 0
        state = emit("aud_prepare", {"route": route_name, "bytes": 24, "sample_rate_word": "473b8000", "max_frames": 16}, memory, gain)
        route = {"name": route_name, "partition": partition, "initial_state_words": state, "callbacks": [],
                 "output_words": oracle["output_words"], "final_state_words": None, "lifecycle": []}
        for frames in partition:
            end, first = start + frames, len(calls)
            local = [event for event in oracle["events"] if start <= event["offset"] < end]
            def process(begin, finish, admitted):
                nonlocal memory, gain, state
                arguments = {"route": route_name, "start": begin, "frames": finish - begin, "in_place": route_name == "in-place"}
                if events:
                    arguments["events"] = [{**row, "offset": row["offset"] - begin} for row in admitted]
                    if admitted:
                        gain = admitted[-1]["value_word"]
                if finish > begin:
                    memory = oracle["state_words"][finish - 1]
                state = emit("aud_process_events" if events else "aud_process", arguments, memory, gain)
            if events:
                process(start, end, local)
            else:
                cursor = start
                for event in local:
                    offset = event["offset"]
                    if offset > cursor:
                        process(cursor, offset, [])
                    gain = event["value_word"]
                    state = emit("aud_set_param", {"route": route_name, **event}, memory, gain)
                    cursor = offset
                process(cursor, end, [])
            route["callbacks"].append({"start": start, "frames": frames, "first_call": first, "last_call": len(calls) - 1,
                "state_words": state, "output_prefix_words": oracle["output_words"][:end]})
            start = end
        need(start == 16, "public route frame extent differs")
        route["final_state_words"] = state
        for operation, export, arguments, released in (
            ("reset", "aud_reset", {"route": route_name}, False),
            ("reprepare", "aud_prepare", {"route": route_name, "bytes": 24, "sample_rate_word": "473b8000", "max_frames": 16}, False),
            ("release", "aud_release", {"route": route_name}, True)):
            memory = "80000000"
            if operation != "reset":
                gain = "3f000000"
            state = emit(export, arguments, memory, gain, released)
            route["lifecycle"].append({"operation": operation, "state_words": state})
        routes.append(route)
    need(len(calls) == (18 if events else 33), "independent public call count differs")
    return {"schema": 1, "status": "C027_PUBLIC_WITNESS_PASS", "dll": dll, "oracle": oracle_info,
        "processor": "CooperationEffect", "event_extension": events, "routes": routes, "call_log": calls,
        "frames_processed": 32, "load_library_succeeded": True, "free_library_status": 1,
        "requirements": oracle["requirements"], "event_requirements": oracle["event_requirements"] if events else None,
        "exported_names": ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"] +
            (["aud_query_events", "aud_process_events"] if events else []),
        "dll_sha256_after": dll["sha256"], "oracle_sha256_after": oracle_info["sha256"], "export_calls": len(calls)}


def public_artifact(row, cell, output):
    need(all(row.get(key) == value for key, value in cell.items()) and row["output"] == str(output), "public cell identity differs")
    stem = output / "public-llvm"
    descriptor = read(stem.with_suffix(".descriptor.bin"), 4 * 1024 * 1024)
    need(len(descriptor) >= 92, "public descriptor truncated")
    header, identity = struct.unpack_from("<16I", descriptor), struct.unpack_from("<7I", descriptor, 64)
    version, has_input, values, states, parameters, writes, output_value = identity
    need(version in (1, 2, 3), "public descriptor identity version differs")
    stride = 12 if version == 1 else 16
    need(header[:4] == (0x3143514d, len(descriptor), 1, 0) and header[7:10] == (4096, 1024, 0x9fc0) and
         header[11:13] == (1, 1) and header[13:] == (len(descriptor) - 64, 0, 0) and
         header[10] == has_input == 1 and header[5:7] == (states, parameters) == (1, 1) and
         header[4] == values + states + 2 and output_value < values and
         len(descriptor) == 92 + values * stride + (states + parameters) * 4 + (states * 4 if version == 3 else 0) + writes * 8,
         "public descriptor complete ABI/identity extent differs")
    need(row["descriptor_header"] == list(header) and row["identity_header"] == list(identity), "public descriptor receipt differs")
    facts = document(stem.with_suffix(".metadata.json"))
    fixed = {"schema": 1, "compiler": "musicalqcompiler", "abi": "aud-v1-eight-exports" if cell["events"] else "aud-v1-six-exports",
        "backend": "llvm", "llvm_opt": cell["opt"], "language_revision": PIN, "public_state_bytes": 24,
        "layout_fingerprint": 6623332, "event_extension": cell["events"], "fallback": False,
        "numerical_policy": "strict-f32-ftz-daz-full-mxcsr-restore"}
    need(set(facts) == set(fixed) | {"declared_native_frame", "actual_maximum_stack_bytes"} and
         all(facts.get(key) == value for key, value in fixed.items()) and facts == row["metadata"] and
         all(type(facts[key]) is int and 0 <= facts[key] < 4096 for key in ("declared_native_frame", "actual_maximum_stack_bytes")),
         "public complete metadata numerical/stack contract differs")
    need(document(stem.with_suffix(".build-state.json")).get("status") == "accepted", "public build-state absent")
    diagnostics = document(stem.with_suffix(".object-diagnostics.json"))
    need(diagnostics == row["object_diagnostics"] and diagnostics.get("schema") == 1 and
         diagnostics.get("status") == "complete" and diagnostics.get("diagnostic_error") is None and
         diagnostics.get("prelink_call_gate") == "passed" and diagnostics.get("disassembly_call_count") == 0 and
         diagnostics.get("calls") == [] and diagnostics.get("stack_bound_exclusive") == 4096 and
         diagnostics.get("machine_instructions_verified") is False and diagnostics.get("linked_image_admission") == "not-checked",
         "public retained object/import/helper-call diagnostics differ")
    disassembly = read(stem.with_suffix(".disassembly.txt")).decode("utf-8")
    need(not any(word in ("call", "callq") for line in disassembly.splitlines() for word in line.split()),
         "public generated helper call present")
    need(row["llvm_arguments"] == llvm_arguments(read(stem.with_suffix(".commands.txt")), stem, cell["opt"], True),
         "public actual Clang argument receipt differs")
    suffixes = ("plan", "program.txt", "descriptor.bin", "obj", "dll", "ll")
    files = {suffix: {"path": str(stem.with_suffix("." + suffix)), "sha256": digest(stem.with_suffix("." + suffix))} for suffix in suffixes}
    need(row["files"] == files and row["binary_facts"] == pe_coff(stem.with_suffix(".obj"), stem.with_suffix(".dll"), descriptor, cell["events"]),
         "public actual raw file/PE/COFF facts differ")
    return files


def public_cli(record, label, root, executable, commands, declaration, attempt):
    need(len(record["positives"]) == 4, "public cell population differs")
    witness = declaration["public_witness"]
    frozen = attempt / "sources/frozen"
    script, oracle_path = member(frozen, witness["script"]), member(frozen, witness["oracle"])
    need(witness["script"] == "scripts/c027_public_witness.py" and witness["oracle"] == "docs/development/C027/public-oracle.json" and
         digest(script) == witness["script_sha256"] and digest(oracle_path) == witness["oracle_sha256"], "frozen public witness identity differs")
    oracle = public_oracle(document(oracle_path))
    for row, cell in zip(record["positives"], PUBLIC_CELLS, strict=True):
        output = root / "outputs" / cell["id"]
        command, stdout, stderr = commands.take(f"{label}-{cell['id'].lower()}-build", [executable, "build", root / "inputs/effect.aud",
            "--out", output, "--processor", cell["processor"], "--abi", "public", "--backend", "llvm", "--llvm-opt", str(cell["opt"]),
            "--public-events", "on" if cell["events"] else "off", "--public-storage", "legacy", "--llvm-literals", "legacy",
            "--llvm-interval-divisions", "legacy", "--public-llvm-recompute-pointers", "off"], root, label)
        need(stderr == b"" and f"public aud v1 ({'eight' if cell['events'] else 'six'} exports; no fallback)".encode() in stdout and
             row["command_index"] == command["index"], "public actual CLI build outcome differs")
        files = public_artifact(row, cell, output)
        dll = files["dll"]
        call, stdout, stderr = commands.take(f"{label}-{cell['id'].lower()}-witness", [commands.tools["python"]["path"], "-B", script,
            "--dll", dll["path"], "--expected-dll-sha256", dll["sha256"], "--events", "events" if cell["events"] else "ordinary",
            "--oracle", oracle_path, "--expected-oracle-sha256", witness["oracle_sha256"]], root, label)
        expected = witness_expected(oracle, cell["events"], dll, {"path": str(oracle_path), "sha256": witness["oracle_sha256"]})
        receipt = root / (cell["id"] + ".witness.json")
        need(stderr == b"" and decode(stdout) == expected and document(receipt) == expected and
             row["witness_command_index"] == call["index"] and row["witness_receipt"] == {"path": str(receipt), "sha256": digest(receipt)} and
             row["frames_processed"] == 32 and row["export_calls"] == (18 if cell["events"] else 33),
             "public independent raw operation/state/load/query/word witness differs")
        need(document(root / (cell["id"] + ".cell.json")) == row, "public final cell sidecar differs")


def declared_closure(record, attempt):
    declaration = document(ROOT / "docs/development/C027/declaration.json")
    need((declaration["schema"], declaration["decision"], declaration["result_status"], declaration["source_pin"]) ==
         (1, "C027", "PRE_EXECUTION_DECLARATION_ONLY", PIN), "pre-execution declaration identity differs")
    need(declaration["base_commit"] == record["base_commit"] and re.fullmatch("[0-9a-f]{40}", record["base_commit"]),
         "declared base checkpoint differs")
    need(declaration["cells"] == list(CELLS) and declaration["compiler_sources"] == sorted(SOURCE_FILES) and
         declaration["frontend_sources"] == sorted(FRONT_FILES), "declaration exact source/cell populations differ")
    need(declaration["base_commit"] == PARENT_COMMIT and declaration["fixed_commit"] == FIXED_COMMIT and
         declaration["fixed_source"] == str(FIXED_SOURCE) and declaration["public_cells"] == list(PUBLIC_CELLS) and
         declaration["tool_constraints"] == {"rust": "1.90.0", "cargo": "1.90.0", "audio_llvm": "22.1.8",
         "host": HOST, "MSVC": "14.44.35207", "SDK": "10.0.26100.0"} and
         declaration["negative_policy_names"] == ["interned", "first-frame"], "declaration tool/policy constraints differ")
    for key, value in (("positive_cells", 51), ("frames", 24480), ("read_only_requests", 36),
                       ("negative_requests", 6), ("relocated_builds", 2), ("fresh_compiler_builds", 3),
                       ("public_cells", 12), ("public_frames", 384), ("main_commands", 138), ("checkpoint_commands", 4)):
        need(type(declaration["planned_" + key]) is int and declaration["planned_" + key] == value,
             "declaration planned population differs")
    need(declaration["controls_script"] == "tests/compiler_relocation.py" and declaration["control_count"] == 24 and
         declaration["determinism_controls_script"] == "tests/compiler_determinism.py" and
         declaration["determinism_control_count"] == 20 and declaration["main_command_names"] == main_command_names(),
         "declared controls differ")
    need(set(declaration["fixture_hashes"]) == {source for _, _, source in FIXTURES} | {PUBLIC_SOURCE}, "declared fixture closure differs")
    hash_map(declaration["fixture_hashes"])
    snapshot = attempt / "pre-execution-review.md"
    names = SOURCE_FILES | {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/campaign_entry.py",
        "scripts/provision_frontend.py", "scripts/record_c026.py", "scripts/validate_c026.py",
        "scripts/record_c027.py", "scripts/validate_c027.py", "scripts/c027_public_witness.py",
        "docs/development/C027/EXPERIMENT.md", "docs/development/C027/declaration.json",
        declaration["controls_script"], declaration["determinism_controls_script"], snapshot.relative_to(ROOT).as_posix(),
        *(source for _, _, source in FIXTURES), PUBLIC_SOURCE, *declaration["additional_sources"],
        "artifacts/development-C026/delivery/negative-git-closure.json", "docs/development/C026/FAILED_ATTEMPT_01.json",
        "docs/development/C026/FAILED_ATTEMPT_02.json", "docs/development/C026/FAILED_ATTEMPT_03.json",
        "docs/development/C026/negative-review.json", "docs/development/C026/INDEPENDENT_REVIEW.md",
        "docs/development/C026/declaration.json", "docs/development/C026/independent_negative_reader.py",
        "docs/development/C026/negative-reader.stdout", "docs/development/C026/negative-reader.stderr",
        "artifacts/development-C026/recovery-preflight/original-entry-refusal.json"}
    need(set(record["source_hashes"]) == names, "complete frozen source/protocol population differs")
    early_names = names - {"docs/development/C027/declaration.json", snapshot.relative_to(ROOT).as_posix()}
    need(set(declaration["source_bindings"]) == set(record["early_source_hashes"]) == early_names and
         declaration["source_binding_names"] == sorted(early_names) and
         declaration["source_bindings"] == record["early_source_hashes"] and
         all(record["source_hashes"][name] == identity for name, identity in record["early_source_hashes"].items()),
         "pre-query exact source admission differs")
    hash_map(record["early_source_hashes"])
    parents = SOURCE_FILES | {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
    need(declaration["parent_source_hashes"] == {name: record["source_hashes"][name] for name in parents} and
         declaration["fixed_source_hashes"] == record["fixed_source_hashes"], "predeclared parent/fixed source closure differs")
    physical_src = {p.relative_to(ROOT).as_posix() for p in (ROOT / "src").rglob("*") if p.is_file()}
    need(physical_src == SOURCE_FILES, "original compiler source population differs")
    review = read(snapshot)
    need(b"C027_SOURCE_PROTOCOL_ACCEPTED" in review and
         read(ROOT / "docs/development/C027/INDEPENDENT_REVIEW.md").startswith(review), "independent source acceptance missing/changed")
    need(record["source_review_sha256"] == sha256(review).hexdigest() and
         record["declaration_sha256"] == digest(ROOT / "docs/development/C027/declaration.json") and
         b"docs/development/C027/declaration.json" in review and record["declaration_sha256"].encode() in review and
         all(name.encode() in review and identity.encode() in review for mapping in
             (record["early_source_hashes"], record["fixed_source_hashes"]) for name, identity in mapping.items()),
         "accepted review/declaration/source full-hash bindings differ")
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
    public = document(ROOT / "docs/development/C027/public-baselines.json")
    need(declaration["public_baseline_manifest"] == {"path": "docs/development/C027/public-baselines.json",
         "sha256": digest(ROOT / "docs/development/C027/public-baselines.json")}, "declared public baseline manifest differs")
    need(public["schema"] == 1 and public["status"] == "C027_PUBLIC_BASELINES_PREDECLARED" and
         public["processor"] == "CooperationEffect" and public["source"] == {"path": PUBLIC_SOURCE,
         "sha256": declaration["fixture_hashes"][PUBLIC_SOURCE]}, "public baseline source/identity differs")
    for key in ("anchor", "context_anchor"):
        need(digest(member(ROOT, public[key]["path"])) == public[key]["sha256"], "public baseline checkpoint differs")
    anchor = document(member(ROOT, public["anchor"]["path"]))
    need(anchor["status"] == "SELECTED_PUBLIC_LLVM_SSA_LITERAL_INTERNING_PASS", "public historical checkpoint not accepted")
    public_bindings = []
    for variant, cell in zip(public["variants"], PUBLIC_CELLS, strict=True):
        need(variant["cell"] == cell["id"] and variant["event_extension"] is cell["events"] and
             variant["optimization"] == cell["opt"] and variant["processor"] == cell["processor"] and
             set(variant["artifacts"]) == {"plan", "program.txt", "descriptor.bin", "obj", "dll", "ll"},
             "public historical exact variant population differs")
        for suffix, info in variant["artifacts"].items():
            need(anchor["artifact_hashes"].get(info["path"]) == info["sha256"], "public historical artifact lacks checkpoint authority")
            public_bindings.append({"cell": cell["id"], "suffix": suffix, **info})
            need(info["path"] not in historical, "duplicate historical artifact binding")
            historical[info["path"]] = info["sha256"]
        old_obj = read(member(ROOT, variant["artifacts"]["obj"]["path"]))
        obj = coff_facts(old_obj, require_zero=False)
        need(variant["object_header"] == {"machine": obj["machine"], "timestamp": obj["timestamp"], "bytes": len(old_obj)} and
             obj["timestamp"] != 0, "public historical COFF header differs")
    need(declaration["public_historical_bindings"] == public_bindings and len(public_bindings) == 24,
         "public historical binding declaration differs")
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
    need(controls["control_names"] == document(ROOT / "docs/development/C027/declaration.json")["control_names"],
         "predeclared relocation control order differs")


def determinism_controls_closure(record, attempt, stdout):
    controls = record["determinism_controls"]
    tree = ast.parse(read(ROOT / "tests/compiler_determinism.py"))
    classes = [node for node in tree.body if isinstance(node, ast.ClassDef) and node.name == "CompilerDeterminismControls"]
    need(len(classes) == 1, "determinism control class population differs")
    names = {"__main__.CompilerDeterminismControls." + node.name for node in classes[0].body
             if isinstance(node, ast.FunctionDef) and node.name.startswith("test_")}
    need(set(controls) == {"schema", "status", "tests_run", "failures", "errors", "skips", "control_names"} and
         type(controls["schema"]) is int and controls["schema"] == 1 and controls["status"] == "C027_DETERMINISM_CONTROLS_PASS" and
         controls["failures"] == controls["errors"] == controls["skips"] == 0 and
         controls["tests_run"] == len(controls["control_names"]) == len(names) == 20 and set(controls["control_names"]) == names and
         decode(stdout) == controls and document(attempt / "determinism-controls.json") == controls,
         "retained independent exact determinism controls differ")
    need(controls["control_names"] == document(ROOT / "docs/development/C027/declaration.json")["determinism_control_names"],
         "predeclared determinism control order differs")


def comparisons_closure(record, declaration):
    comparisons, historical, waveforms, witnesses = [], [], [], []
    previous_sets = []
    for cli_set in record["cli_sets"]:
        label, previous_rows = cli_set["label"], []
        set_comparisons, set_historical, set_waveforms, set_witnesses = [], [], [], []
        for row in cli_set["positives"]:
            admitted_comparisons, admitted_historical, admitted_waveforms, admitted_witnesses = [], [], [], []
            for binding in declaration["historical_bindings"] if label == "reference" else ():
                if binding["cell"] != row["id"]:
                    continue
                actual = row["files"][binding["suffix"]]
                facts = {**binding, "reference_path": actual["path"], "command_index": row["command_index"]}
                old_bytes, new_bytes = read(member(ROOT, binding["path"])), read(actual["path"])
                if binding["suffix"] == "obj" and row["backend"] == "llvm":
                    admitted_witnesses.append({**facts, **timestamp_witness(new_bytes, old_bytes)})
                else:
                    need(actual["sha256"] == binding["sha256"], "historical raw identity differs")
                    exact_bytes(new_bytes, old_bytes, binding["suffix"])
                    admitted_historical.append(facts)
            for prior in previous_sets:
                other = next(other for other in prior["positives"] if other["id"] == row["id"])
                need(set(other["files"]) == set(row["files"]), "cross-tree artifact population differs")
                suffixes = ("plan", "descriptor.bin", "source.aud", "obj", "dll", "wav") + (
                    ("bin", "s") if row["backend"] == "native" else ("ll",))
                for suffix in suffixes:
                    info = other["files"][suffix]
                    current = row["files"][suffix]
                    need(info["sha256"] == current["sha256"], "cross-tree raw identity differs")
                    exact_bytes(read(current["path"]), read(info["path"]), suffix)
                    admitted_comparisons.append({"cell": row["id"], "suffix": suffix, "left": prior["label"], "right": label,
                        "sha256": info["sha256"], "command_index": row["command_index"]})
            for prior in previous_rows:
                if prior["fixture"] == row["fixture"]:
                    need(read(prior["files"]["wav"]["path"]) == read(row["files"]["wav"]["path"]), "backend complete WAV equality differs")
                    admitted_waveforms.append({"set": label, "fixture": row["fixture"], "left": prior["id"], "right": row["id"],
                        "sha256": row["files"]["wav"]["sha256"], "command_index": row["command_index"]})
            need(document(Path(cli_set["root"]) / (row["id"] + ".admission.json")) == {"cell": row["id"],
                "command_index": row["command_index"], "comparisons": admitted_comparisons,
                "historical_comparisons": admitted_historical, "waveform_comparisons": admitted_waveforms,
                "timestamp_witnesses": admitted_witnesses},
                "per-cell before-next-command admission evidence differs")
            set_comparisons.extend(admitted_comparisons)
            set_historical.extend(admitted_historical)
            set_waveforms.extend(admitted_waveforms)
            set_witnesses.extend(admitted_witnesses)
            previous_rows.append(row)
        need(cli_set["comparisons"] == set_comparisons and cli_set["historical_comparisons"] == set_historical and
             cli_set["waveform_comparisons"] == set_waveforms and cli_set["timestamp_witnesses"] == set_witnesses,
             "per-set immediate comparisons differ")
        comparisons.extend(set_comparisons)
        historical.extend(set_historical)
        waveforms.extend(set_waveforms)
        witnesses.extend(set_witnesses)
        previous_sets.append(cli_set)
    previous_sets = []
    for cli_set in record["cli_sets"]:
        label, public = cli_set["label"], cli_set["public"]
        set_comparisons, set_historical, set_witnesses = [], [], []
        for row in public["positives"]:
            admitted_comparisons, admitted_historical, admitted_witnesses = [], [], []
            for binding in declaration["public_historical_bindings"] if label == "reference" else ():
                if binding["cell"] != row["id"]:
                    continue
                actual = row["files"][binding["suffix"]]
                facts = {**binding, "reference_path": actual["path"], "command_index": row["command_index"]}
                current, old = read(actual["path"]), read(member(ROOT, binding["path"]))
                if binding["suffix"] == "obj":
                    admitted_witnesses.append({**facts, **timestamp_witness(current, old)})
                else:
                    need(actual["sha256"] == binding["sha256"], "historical public raw identity differs")
                    exact_bytes(current, old, binding["suffix"])
                    admitted_historical.append(facts)
            for prior in previous_sets:
                other = next(other for other in prior["public"]["positives"] if other["id"] == row["id"])
                need(set(other["files"]) == set(row["files"]), "public cross-tree artifact population differs")
                for suffix in ("plan", "program.txt", "descriptor.bin", "obj", "dll", "ll"):
                    info = other["files"][suffix]
                    current = row["files"][suffix]
                    need(info["sha256"] == current["sha256"], "public cross-tree raw identity differs")
                    exact_bytes(read(current["path"]), read(info["path"]), suffix)
                    admitted_comparisons.append({"cell": row["id"], "suffix": suffix, "left": prior["label"], "right": label,
                        "sha256": info["sha256"], "command_index": row["command_index"]})
            need(document(Path(cli_set["root"]) / (row["id"] + ".admission.json")) == {"cell": row["id"],
                "command_index": row["command_index"], "comparisons": admitted_comparisons,
                "historical_comparisons": admitted_historical, "timestamp_witnesses": admitted_witnesses,
                "witness_command_index": row["witness_command_index"], "witness_receipt": row["witness_receipt"]},
                "public per-cell before-next-command admission differs")
            set_comparisons.extend(admitted_comparisons)
            set_historical.extend(admitted_historical)
            set_witnesses.extend(admitted_witnesses)
        need(public["comparisons"] == set_comparisons and public["historical_comparisons"] == set_historical and
             public["timestamp_witnesses"] == set_witnesses, "public per-set immediate comparisons differ")
        comparisons.extend(set_comparisons)
        historical.extend(set_historical)
        witnesses.extend(set_witnesses)
        previous_sets.append(cli_set)
    need(record["comparisons"] == comparisons and record["historical_comparisons"] == historical and
         record["timestamp_witnesses"] == witnesses and record["waveform_comparisons"] == waveforms and
         len(comparisons) == 444 and len(historical) == 84 and len(witnesses) == 14 and len(waveforms) == 48,
         "final complete comparison populations differ")


def main():
    original_reader_sha = "6a84f2e1b526abf651d66baf5dde54654b2cee7f0b981166b1162c8407305ea4"
    need(digest(ROOT / "scripts/validate_c027.py") == original_reader_sha, "original frozen reader changed")
    repair = read(ROOT / "docs/development/C027/READER_REPAIR_01.md")
    need(b"C027_READ_ONLY_ORDER_REPAIR_ACCEPTED" in repair and
         b"scripts/validate_c027_ordered.py" in repair and digest(Path(__file__)).encode() in repair and
         b"scripts/validate_c027.py" in repair and original_reader_sha.encode() in repair,
         "independently accepted read-only ordering repair absent or changed")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--require-independent-review", action="store_true")
    parser.add_argument("--check-git-head", action="store_true")
    args = parser.parse_args()
    canonical(HOME, True, ROOT / "docs/development/C027")
    final = HOME / "validation.json"
    record = document(final)
    need(type(record["schema"]) is int and (record["schema"], record["decision"], record["status"]) ==
         (1, "C027", "C027_DETERMINISTIC_OBJECT_RELOCATION_PASS"), "accepted C027 receipt absent")
    for flag in ("parent_compiler_sources_changed", "frontend_pin_changed", "original_manifests_changed", "default_options_changed",
                 "performance_measured", "full_regression_reproduced", "primary_promotion"):
        need(record[flag] is False, f"scope/default invariant differs: {flag}")
    for name, count in (("positive_cells", 51), ("rendered_frames", 24480), ("read_only_requests", 36),
                        ("negative_requests", 6), ("relocated_compiler_builds", 2), ("fresh_compiler_builds", 3),
                        ("public_cells", 12), ("public_processed_frames", 384)):
        need(type(record[name]) is int and record[name] == count, f"accepted population differs: {name}")
    relative = PurePosixPath(record["attempt"])
    need(str(relative.parent) == "artifacts/development-C027" and re.fullmatch("attempt-[0-9]{2,}", relative.name),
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
    historical["docs/development/C016/evidence/validation.json"] = digest(ROOT / "docs/development/C016/evidence/validation.json")
    need(record["historical_evidence_hashes"] == historical, "complete historical C023/C024/C025 population differs")
    predecessor, admitted, front_hashes = predecessor_closure(record)
    declaration = declared_closure(record, attempt)
    closed_c026(record)
    fixed_closure(record, attempt)
    need(record["fixed_source_changes"] == ["src/artifact.rs", "src/public.rs"], "fixed source change scope differs")
    frozen = {key: record[key] for key in ("source_hashes", "inherited_source_hashes", "historical_evidence_hashes",
        "base_commit", "predecessor", "historical_input_hashes", "checkpoint_commands", "checkpoint_environment", "checkpoint_command_hashes",
        "closed_c026", "fixed_source", "fixed_commit", "fixed_source_hashes", "fixed_source_archive",
        "early_source_hashes", "source_review_sha256", "declaration_sha256")}
    need(document(attempt / "pre-execution.json") == frozen, "pre-execution frozen admission differs")
    copy_closure(record["source_archive"], ROOT, attempt / "sources/frozen", record["source_hashes"])
    need(digest(attempt / "incoming-handoff.md") == record["incoming_handoff_sha256"], "incoming handoff snapshot differs")
    entry(HOME, final)
    tools = tools_closure(record, attempt, predecessor)
    roots = environments(record, attempt, tools)
    checkpoint_closure(record, attempt, tools)
    commands = Commands(record, attempt)
    commands.tools = tools
    need(record["main_command_names"] == main_command_names() == [row["name"] for row in commands.rows], "complete main command ordering differs")
    need(record["preflight_configuration_inventory"] == config_inventory(roots["reference"], roots["reference"] / "cargo-home"),
         "preflight root/ancestor absence differs")
    row, stdout, _ = commands.take("predecessor-validation", [tools["python"]["path"], "-B", "scripts/validate_c025.py",
        "--require-independent-review", "--check-git-head"], ROOT, "reference")
    need(record["predecessor_command"] == row["index"] and decode(stdout)["status"] == "C025_RETAINED_VALIDATION_PASS",
         "C025 pre-use validator outcome differs")
    row, stdout, _ = commands.take("relocation-controls", [tools["python"]["path"], "-B", declaration["controls_script"]], ROOT, "reference")
    need(record["controls_command"] == row["index"], "controls command identity differs")
    controls_closure(record, attempt, stdout)
    for name, argv in (("git", ["--version"]), ("rustc", ["-vV"]), ("cargo", ["--version", "--verbose"]),
                       ("link", ["/?"]), *((name, ["--version"]) for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj"))):
        expected_code = 1100 if name == "link" else 0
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
            need(sha256(stdout).hexdigest() == LINK_HELP_SHA and stderr == b"" and
                 stdout.startswith(b"Microsoft (R) Incremental Linker Version 14.44.35228.0\r\n"),
                 "only the exact audited MSVC informational help result is admitted")
        elif name != "git":
            need("22.1.8" in text, "audio LLVM version differs")
    row, stdout, _ = commands.take("rust-sysroot", [tools["rustc"]["path"], "--print", "sysroot"], roots["reference"], "reference", 30)
    need(record["sysroot_command"] == row["index"] and canonical(Path(stdout.decode().strip()), True) == canonical(RUST_ROOT, True),
         "Rust sysroot admission differs")
    row, stdout, _ = commands.take("determinism-controls", [tools["python"]["path"], "-B", declaration["determinism_controls_script"]], ROOT, "reference")
    need(record["determinism_controls_command"] == row["index"] == 11, "new determinism control command identity differs")
    determinism_controls_closure(record, attempt, stdout)
    need(len(record["cli_sets"]) == 3 and len(record["compiler_copies"]) == 3, "fresh three-build/copy population differs")
    copy_checks = []
    compiler_hashes = {name: record["fixed_source_hashes"][name] for name in SOURCE_FILES | {"rust-toolchain.toml"}}
    for index, label in enumerate(("reference", "a", "b")):
        copy = record["compiler_copies"][index]
        tree, compiler, frontend, target = roots[label], roots[label] / "compiler", roots[label] / "frontend", roots[label] / "target"
        executable = target / HOST / "release/audioc.exe"
        need(copy["label"] == label and copy["root"] == str(tree) and copy["compiler"] == str(compiler) and
             copy["executable"] == str(executable) and copy["executable_sha256"] == digest(executable), "relocated compiler identity differs")
        copy_closure(copy["compiler_source"], FIXED_SOURCE, compiler, compiler_hashes, {"Cargo.toml", "Cargo.lock"})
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
        cli(record["cli_sets"][index], label, tree, executable, commands, declaration, attempt)
        copy_checks.append({"label": label, "stage": "after-cli", "command_index": commands.cursor - 1, **check})
    for label in ("reference", "a", "b"):
        previous = next(row for row in copy_checks if row["label"] == label)
        copy_checks.append({**previous, "stage": "final", "command_index": commands.cursor - 1})
    need(record["copy_checks"] == copy_checks and commands.cursor == len(commands.rows), "final copied-source/command closure differs")
    comparisons_closure(record, declaration)
    if args.require_independent_review:
        independent = document(HOME / "independent-review.json")
        need(independent["status"] == "C027_INDEPENDENT_RETAINED_REVIEW_PASS" and independent["validation_sha256"] == digest(final) and
             b"C027_INDEPENDENT_RETAINED_REVIEW_PASS" in read(ROOT / "docs/development/C027/INDEPENDENT_REVIEW.md"),
             "independent retained-data acceptance differs")
        hash_map(independent["evidence_hashes"])
    if args.check_git_head:
        git = canonical(tools["git"]["path"])
        names = {name: identity for name, identity in record["source_hashes"].items() if not name.startswith("artifacts/")}
        names["scripts/validate_c027_ordered.py"] = digest(Path(__file__))
        names.update(population(ROOT / "docs/development/C027", True))
        for name, identity in names.items():
            data = subprocess.check_output([str(git), "show", "HEAD:" + name], cwd=ROOT, timeout=30)
            need(sha256(data).hexdigest() == identity, f"current Git HEAD differs: {name}")
        need(subprocess.run([str(git), "merge-base", "--is-ancestor", record["predecessor"]["checkpoint"], "HEAD"],
             cwd=ROOT, timeout=30, check=False, capture_output=True).returncode == 0, "C025 checkpoint ancestry differs")
        for name, identity in record["fixed_source_hashes"].items():
            data = subprocess.check_output([str(git), "show", FIXED_COMMIT + ":" + name], cwd=FIXED_SOURCE, timeout=30)
            need(sha256(data).hexdigest() == identity, "fixed-source commit byte identity differs")
            old = subprocess.check_output([str(git), "show", PARENT_COMMIT + ":" + name], cwd=FIXED_SOURCE, timeout=30)
            need(old == read(member(ROOT, name)), "fixed-source parent/current primary byte identity differs")
    print(json.dumps({"status": "C027_RETAINED_VALIDATION_PASS", "controls": 24, "determinism_controls": 20, "positive_cells": 51,
        "rendered_frames": 24480, "read_only_requests": 36, "negative_requests": 6, "relocated_compiler_builds": 2,
        "fresh_compiler_builds": 3, "public_cells": 12, "public_processed_frames": 384, "main_commands": 138,
        "checkpoint_commands": 4, "native_execution": False, "performance_measured": False,
        "independent_required": args.require_independent_review}, sort_keys=True))


if __name__ == "__main__":
    main()
