"""Post-execution raw PE/prolog/unwind audit; never loads generated code."""
import hashlib
import json
from pathlib import Path
import re
import struct

ROOT = Path(__file__).resolve().parents[4]
OUT = ROOT / "docs/development/C012/evidence"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def audit(path, process_name):
    data = path.read_bytes()
    u16 = lambda at: struct.unpack_from("<H", data, at)[0]
    u32 = lambda at: struct.unpack_from("<I", data, at)[0]
    pe = u32(0x3C)
    assert data[:2] == b"MZ" and data[pe:pe + 4] == b"PE\0\0"
    assert u16(pe + 4) == 0x8664 and u32(pe + 8) == 0
    optional = pe + 24
    assert u16(optional) == 0x20B and u32(optional + 16) == 0
    assert u16(pe + 22) & 0x2000
    section_at = optional + u16(pe + 20)
    sections = []
    for index in range(u16(pe + 6)):
        at = section_at + index * 40
        name = data[at:at + 8].split(b"\0", 1)[0].decode("ascii")
        size, rva, raw_size, raw = struct.unpack_from("<IIII", data, at + 8)
        sections.append((name, rva, size, raw, raw_size, u32(at + 36)))

    def mapped(rva, length):
        matches = [s for s in sections if s[1] <= rva and rva + length <= s[1] + s[2]]
        assert len(matches) == 1
        section = matches[0]
        offset = rva - section[1]
        assert offset + length <= section[4]
        return data[section[3] + offset:section[3] + offset + length], section

    def read(rva, length):
        return mapped(rva, length)[0]

    def word(rva):
        return struct.unpack("<I", read(rva, 4))[0]

    def cstring(rva):
        result = bytearray()
        while read(rva, 1) != b"\0":
            result += read(rva, 1)
            rva += 1
            assert len(result) < 256
        return result.decode("ascii")

    directories = optional + 112
    for index in [1, 11, 12, 13]:
        assert data[directories + index * 8:directories + index * 8 + 8] == b"\0" * 8
    export_rva, export_size = struct.unpack_from("<II", data, directories)
    export = read(export_rva, 40)
    _, _, _, _, _, _, nfunc, nnames, funcs, names, ordinals = struct.unpack("<IIHHIIIIIII", export)
    assert nfunc == nnames == 8
    exports = {}
    for index in range(nnames):
        name = cstring(word(names + index * 4))
        ordinal = struct.unpack("<H", read(ordinals + index * 2, 2))[0]
        assert ordinal < nfunc and name not in exports
        address = word(funcs + ordinal * 4)
        assert not export_rva <= address < export_rva + export_size
        _, section = mapped(address, 1)
        assert section[5] & 0x20000000 and not section[5] & 0x80000000
        exports[name] = address
    assert set(exports) == {"aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process", "aud_query_events", "aud_process_events"}
    assert len(set(exports.values())) == 8

    pdata, size = struct.unpack_from("<II", data, directories + 3 * 8)
    assert size % 12 == 0
    ranges = [struct.unpack("<III", read(pdata + index, 12)) for index in range(0, size, 12)]
    assert all(a[0] < a[1] <= b[0] for a, b in zip(ranges, ranges[1:]))
    begin, end, unwind = next(item for item in ranges if item[0] == exports[process_name])
    assert begin < end
    code, section = mapped(begin, end - begin)
    assert section[5] & 0x20000000 and not section[5] & 0x80000000
    version, prolog_size, count, frame = read(unwind, 4)
    assert version == 1 and frame == 0 and 0 < prolog_size < len(code)
    prolog = code[:prolog_size]

    # Decode the actual bounded instruction subset independently of metadata.
    offset = 0
    operations = []
    pushes = []
    saves = []
    allocation = 0
    sub_bytes = None
    while offset < len(prolog):
        start = offset
        extended = prolog[offset] == 0x41
        if extended or 0x50 <= prolog[offset] <= 0x57:
            if extended:
                offset += 1
            assert 0x50 <= prolog[offset] <= 0x57
            reg = prolog[offset] - 0x50 + (8 if extended else 0)
            assert reg in [3, 5, 6, 7, 12, 13, 14, 15]
            offset += 1
            pushes.append(reg)
            operations.append((offset, "push", reg))
        elif prolog[offset:offset + 3] in [b"\x48\x83\xec", b"\x48\x81\xec"]:
            assert allocation == 0
            if prolog[offset + 1] == 0x83:
                allocation = prolog[offset + 3]
                offset += 4
                assert allocation < 128
            else:
                allocation = struct.unpack_from("<I", prolog, offset + 3)[0]
                offset += 7
            assert allocation > 0 and allocation % 8 == 0
            sub_bytes = prolog[start:offset]
            operations.append((offset, "alloc", allocation))
        else:
            rex = prolog[offset] == 0x44
            if rex:
                offset += 1
            assert prolog[offset:offset + 2] == b"\x0f\x29"
            modrm = prolog[offset + 2]
            assert modrm & 7 == 4 and prolog[offset + 3] == 0x24
            reg = ((modrm >> 3) & 7) + (8 if rex else 0)
            assert 6 <= reg <= 15
            mode = modrm >> 6
            offset += 4
            if mode == 1:
                at = struct.unpack_from("<b", prolog, offset)[0]
                offset += 1
            else:
                assert mode == 2
                at = struct.unpack_from("<i", prolog, offset)[0]
                offset += 4
            assert at >= 0 and at % 16 == 0 and at + 16 <= allocation
            raw = prolog[start:offset]
            restore = raw.replace(b"\x0f\x29", b"\x0f\x28", 1)
            saves.append((reg, at, restore))
            operations.append((offset, "xmm", reg, at))
    stack = allocation + 8 * len(pushes)
    assert 0 < stack < 4096 and stack % 16 == 8

    unwind_codes = read(unwind + 4, count * 2)
    decoded = []
    slot = 0
    while slot < count:
        code_offset, encoded = unwind_codes[slot * 2:slot * 2 + 2]
        opcode, info = encoded & 15, encoded >> 4
        slot += 1
        if opcode == 0:
            decoded.append((code_offset, "push", info))
        elif opcode == 2:
            decoded.append((code_offset, "alloc", info * 8 + 8))
        elif opcode == 1:
            assert info == 0
            amount = struct.unpack_from("<H", unwind_codes, slot * 2)[0] * 8
            slot += 1
            decoded.append((code_offset, "alloc", amount))
        else:
            assert opcode == 8
            at = struct.unpack_from("<H", unwind_codes, slot * 2)[0] * 16
            slot += 1
            decoded.append((code_offset, "xmm", info, at))
    assert decoded == list(reversed(operations))
    assert sub_bytes is not None
    add_bytes = sub_bytes.replace(b"\xec", b"\xc4", 1)
    pops = b"".join((b"\x41" if reg >= 8 else b"") + bytes([0x58 + reg % 8]) for reg in reversed(pushes))
    epilog = add_bytes + pops + b"\xc3"
    assert code.endswith(epilog)
    # XMM restores precede the legal add/pop/ret epilog in reverse save order.
    restore_tail = b"".join(item[2] for item in reversed(saves)) + epilog
    assert code.endswith(restore_tail)
    base = path.with_suffix("")
    disassembly = base.with_suffix(".disassembly.txt").read_text(encoding="utf-8")
    assert not re.search(r"\bcallq?\b", disassembly)
    return {"dll": path.relative_to(ROOT).as_posix(), "dll_sha256": digest(data), "exports": exports,
        "imports_absent": True, "process_name": process_name, "process_begin": begin, "process_end": end,
        "actual_prolog_hex": prolog.hex(), "actual_epilog_hex": epilog.hex(),
        "actual_stack_bytes": stack, "actual_operations": operations,
        "unwind_operations": decoded, "xmm_save_restore_slots": [(reg, at) for reg, at, _ in saves],
        "unwind_matches_actual_instructions": True, "object_disassembly_has_no_calls": True}


def main():
    record_path = OUT / "validation.json"
    record = json.loads(record_path.read_text(encoding="utf-8"))
    bindings = record["compiler_event_artifact_bindings"]["compiler_builds"]
    assert len(bindings) == 13
    entries = [audit(ROOT / item["pe"]["dll"]["path"], name)
        for item in bindings for name in ["aud_process", "aud_process_events"]]
    assert len(entries) == 26
    report = {"schema": 1, "decision": "C012", "status": "RETAINED_PUBLIC_EVENT_PE_INSTRUCTION_UNWIND_CHECK_PASS",
        "execution_record_sha256": digest(record_path.read_bytes()), "audit_source_sha256": digest(Path(__file__).read_bytes()),
        "dlls": len(bindings), "processing_functions": len(entries),
        "maximum_actual_processing_frame": max(item["actual_stack_bytes"] for item in entries),
        "entries": entries,
        "scope": "Independent raw retained eight-export PE/prolog/epilog/unwind audit of both processing functions; call absence uses retained object disassembly. No compiler or generated-code execution."}
    destination = OUT / "root-pe-check.json"
    assert not destination.exists(), "Refusing to overwrite retained raw audit"
    destination.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({key: value for key, value in report.items() if key != "entries"}, indent=2))


if __name__ == "__main__":
    main()
