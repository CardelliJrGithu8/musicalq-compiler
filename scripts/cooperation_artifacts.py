"""C010 independent, strict COFF derivation and PE loader-fixture inspection.

This parser does not load native code or invoke LLVM. It accepts the standard
AMD64 COFF objects and the restricted Windows x64 PE32+ images used by C010.
It is intentionally separate from the pinned backend's export-only unwind audit.
"""

from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct
import sys


MANDATORY = {
    "aud_query", "aud_prepare", "aud_reset", "aud_release",
    "aud_set_param", "aud_process",
}
AMD64 = 0x8664
EXECUTE = 0x20000000
WRITE = 0x80000000


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


class Bytes:
    def __init__(self, path: Path):
        self.path = path.resolve()
        self.data = path.read_bytes()

    def take(self, offset: int, size: int) -> bytes:
        require(offset >= 0 and size >= 0 and offset + size <= len(self.data),
                f"{self.path.name}: range {offset:#x}+{size:#x} is outside file")
        return self.data[offset:offset + size]

    def unpack(self, pattern: str, offset: int):
        return struct.unpack(pattern, self.take(offset, struct.calcsize(pattern)))

    def u16(self, offset: int) -> int:
        return self.unpack("<H", offset)[0]

    def u32(self, offset: int) -> int:
        return self.unpack("<I", offset)[0]

    def binding(self) -> dict:
        return {"path": self.path.as_posix(), "bytes": len(self.data),
                "sha256": hashlib.sha256(self.data).hexdigest()}


def ascii_name(data: bytes, description: str) -> str:
    try:
        return data.decode("ascii")
    except UnicodeDecodeError as error:
        raise ValueError(f"non-ASCII {description}") from error


def coff(path: Path) -> dict:
    source = Bytes(path)
    machine, count, timestamp, symbol_at, symbol_count, optional, characteristics = source.unpack("<HHIIIHH", 0)
    require(machine == AMD64 and optional == 0 and count > 0,
            "expected a standard AMD64 COFF object with no optional header")
    source.take(20, count * 40)
    require(bool(symbol_at) == bool(symbol_count), "inconsistent COFF symbol table")
    strings = b""
    symbols = []
    primary = {}
    if symbol_count:
        source.take(symbol_at, symbol_count * 18)
        string_at = symbol_at + symbol_count * 18
        string_size = source.u32(string_at)
        require(string_size >= 4, "invalid COFF string-table length")
        strings = source.take(string_at, string_size)

    def string(index: int) -> str:
        require(4 <= index < len(strings), "COFF name offset outside string table")
        end = strings.find(b"\0", index)
        require(end != -1, "unterminated COFF name")
        return ascii_name(strings[index:end], "COFF name")

    sections = []
    occurrences = Counter()
    for i in range(count):
        at = 20 + 40 * i
        raw_name = source.take(at, 8).split(b"\0", 1)[0]
        if raw_name.startswith(b"/"):
            require(raw_name[1:].isdigit(), "unsupported COFF long section name")
            name = string(int(raw_name[1:]))
        else:
            name = ascii_name(raw_name, "COFF section name")
        require(bool(name), "empty COFF section name")
        virtual_size, virtual_address, size, raw, reloc, line, nreloc, nline, flags = source.unpack("<IIIIIIHHI", at + 8)
        require(not (flags & 0x01000000), "COFF extended relocation count is outside C010 object subset")
        require(not nline and not line, "COFF line-number records are outside C010 object subset")
        uninitialized = bool(flags & 0x80)
        if uninitialized:
            require(not flags & 0x60 and not flags & EXECUTE and not nreloc and not reloc,
                    "uninitialized COFF section has initialized/code flags or relocations")
            # COFF .bss records its logical zero-filled extent in SizeOfRawData,
            # even when PointerToRawData is zero. llvm-objcopy can materialize
            # zero bytes for that same uninitialized extent. Require explicit
            # stored bytes to be zero, and compare logical size/flags separately.
            physical = source.take(raw, size) if raw and size else b""
            require(not any(physical), "uninitialized COFF section contains nonzero stored bytes")
            contents = b""
        else:
            physical = source.take(raw, size) if size else b""
            contents = physical
        require(not physical or raw >= 20 + count * 40, "COFF section data overlaps headers")
        source.take(reloc, nreloc * 10) if nreloc else None
        key = (name, occurrences[name])
        occurrences[name] += 1
        sections.append({"key": key, "name": name, "virtual_size": virtual_size,
                         "virtual_address": virtual_address, "flags": flags,
                         "logical_size": size, "uninitialized": uninitialized,
                         "physical_contents": physical, "contents": contents,
                         "reloc_at": reloc, "reloc_count": nreloc})

    def section_key(number: int):
        require(-2 <= number <= count, "COFF symbol section number out of range")
        return sections[number - 1]["key"] if number > 0 else ("SPECIAL", number)

    index = 0
    while index < symbol_count:
        at = symbol_at + index * 18
        raw_name = source.take(at, 8)
        name = string(source.u32(at + 4)) if raw_name[:4] == b"\0" * 4 else ascii_name(raw_name.split(b"\0", 1)[0], "COFF symbol")
        value, number, kind, storage, auxiliary_count = source.unpack("<IhHBB", at + 8)
        require(index + auxiliary_count < symbol_count, "COFF auxiliary symbol count exceeds table")
        semantic = (name, value, section_key(number), kind, storage, auxiliary_count)
        auxiliary = []
        # Section-definition auxiliary records contain a section number that
        # objcopy legitimately renumbers. Normalize it instead of byte comparing.
        if storage == 3 and number > 0 and name == sections[number - 1]["name"] and auxiliary_count:
            require(auxiliary_count == 1, "unexpected multiple COFF section-definition auxiliaries")
            record = source.take(at + 18, 18)
            length, nr, nl, checksum, associated, selection, reserved, high = struct.unpack("<IHHIhBBh", record)
            require(high == 0 and reserved == 0, "unsupported large COFF section auxiliary")
            associated_key = section_key(associated) if associated else ("SPECIAL", 0)
            auxiliary.append(("section-definition", length, nr, nl, checksum, associated_key, selection))
        else:
            # File/debug auxiliaries have no section/symbol index references in
            # this emitted subset. Unknown function/tag aux forms are rejected.
            require(not auxiliary_count or storage == 103, "unsupported COFF auxiliary symbol form")
            auxiliary = [source.take(at + 18 * (j + 1), 18).hex() for j in range(auxiliary_count)]
        item = {"index": index, "semantic": semantic, "auxiliary": tuple(auxiliary)}
        primary[index] = item
        symbols.append(item)
        index += 1 + auxiliary_count

    for section in sections:
        normalized = []
        for i in range(section["reloc_count"]):
            address, target, kind = source.unpack("<IIH", section["reloc_at"] + 10 * i)
            require(target in primary, "COFF relocation targets absent/auxiliary symbol")
            require(address < len(section["contents"]), "COFF relocation offset outside section data")
            normalized.append((address, kind, primary[target]["semantic"]))
        section["relocations"] = tuple(normalized)
    return {"source": source, "sections": sections, "symbols": symbols,
            "machine": machine, "characteristics": characteristics, "timestamp": timestamp}


def check_coff(original: Path, derived: Path) -> dict:
    before, after = coff(original), coff(derived)
    removed = [s for s in before["sections"] if s["name"] == ".drectve"]
    require(len(removed) == 1, "original must contain exactly one .drectve section")
    require(not any(s["name"] == ".drectve" for s in after["sections"]), "derived still contains .drectve")
    require(before["machine"] == after["machine"] and before["characteristics"] == after["characteristics"]
            and before["timestamp"] == after["timestamp"], "COFF machine/characteristics/timestamp changed")
    retained = [s for s in before["sections"] if s["name"] != ".drectve"]
    require(len(retained) == len(after["sections"]), "a section other than .drectve was added/removed")
    reports = []
    for old, new in zip(retained, after["sections"]):
        for field in ("key", "virtual_size", "virtual_address", "flags", "logical_size",
                      "uninitialized", "contents", "relocations"):
            require(old[field] == new[field], f"COFF preserved section {old['key']} changed {field}")
        reports.append({"name": old["name"], "occurrence": old["key"][1],
                        "bytes": len(old["contents"]), "sha256": hashlib.sha256(old["contents"]).hexdigest(),
                        "logical_bytes": old["logical_size"], "uninitialized": old["uninitialized"],
                        "physical_bytes_before": len(old["physical_contents"]),
                        "physical_bytes_after": len(new["physical_contents"]),
                        "physical_sha256_before": hashlib.sha256(old["physical_contents"]).hexdigest(),
                        "physical_sha256_after": hashlib.sha256(new["physical_contents"]).hexdigest(),
                        "relocations": len(old["relocations"]), "characteristics": old["flags"]})
    old_symbols = [(s["semantic"], s["auxiliary"]) for s in before["symbols"] if s["semantic"][2][0] != ".drectve"]
    new_symbols = [(s["semantic"], s["auxiliary"]) for s in after["symbols"]]
    require(Counter(old_symbols) == Counter(new_symbols), "retained primary symbol/auxiliary semantics changed")
    return {"schema": 1, "kind": "coff", "status": "PASSED", "original": before["source"].binding(),
            "derived": after["source"].binding(), "removed_section": ".drectve", "preserved_sections": reports,
            "preserved_primary_symbols": len(old_symbols),
            "preserved_relocations": sum(s["reloc_count"] for s in retained),
            "timestamp_before": before["timestamp"], "timestamp_after": after["timestamp"],
            "scope": "Only directive removal; initialized bytes and normalized symbol/relocation semantics exact; BSS logical size/flags/no relocations exact, explicit BSS storage must be zero"}


def check_pe(path: Path, count: int) -> dict:
    require(count in (6, 7, 8), "expected export count must be 6, 7 or 8")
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
        slots, stack = [], 0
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
            else:
                raise ValueError(f"unwind opcode {opcode} outside audited subset")
            require(slot + used <= code_count, "truncated unwind operand")
            stack += amount
            slots.append({"code_offset": offset, "opcode": opcode, "info": info, "slots": used, "stack_added": amount})
            slot += used
        require(stack <= 4096, "runtime function exceeds pinned 4096-byte stack bound")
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
    commands_binding = None
    if count == 8:
        commands = Bytes(path.with_suffix(".commands.txt"))
        text = commands.data.decode("utf8")
        link_lines = [line for line in text.splitlines() if line.startswith("lld-link ")]
        require(len(link_lines) == 1 and "/Brepro" in link_lines[0].split() and "/timestamp:" not in link_lines[0].lower(),
                "original public PE needs bound upstream /Brepro link command")
        require(16 in debug_types, "original public /Brepro image lacks reproducible-build debug marker")
        commands_binding = commands.binding()
        timestamp_policy = "upstream-Brepro"
    else:
        require(timestamp == 0, "derived PE timestamp must be zero")
        timestamp_policy = "zero"
    return {"schema": 1, "kind": "pe", "status": "PASSED", "dll": source.binding(),
            "machine": "AMD64", "format": "PE32+", "entry_point": 0,
            "timestamp": timestamp, "timestamp_policy": timestamp_policy,
            "upstream_commands": commands_binding, "expected_export_count": count, "exports": exports,
            "import_directories": import_directories,
            "executable_ranges": [{"name": s["name"], "begin": s["rva"], "end": s["rva"] + (s["virtual_size"] or s["raw_size"])} for s in executable],
            "runtime_functions": runtime_functions, "debug_types": debug_types,
            "scope": "Independent structural PE audit; retained hidden event-function unwind entries are allowed"}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    obj = commands.add_parser("coff")
    obj.add_argument("original", type=Path)
    obj.add_argument("derived", type=Path)
    obj.add_argument("report", type=Path)
    image = commands.add_parser("pe")
    image.add_argument("dll", type=Path)
    image.add_argument("expected_export_count", type=int)
    image.add_argument("report", type=Path)
    args = parser.parse_args()
    try:
        report = check_coff(args.original, args.derived) if args.command == "coff" else check_pe(args.dll, args.expected_export_count)
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf8", newline="\n")
    except (ValueError, OSError, struct.error, UnicodeError) as error:
        print(f"C010 {args.command} inspection rejected: {error}", file=sys.stderr)
        return 1
    print(f"C010 {args.command} inspection PASSED: {args.report}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
