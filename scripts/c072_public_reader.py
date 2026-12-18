"""Independent C072 wire reader; no generator/project imports or native authority.

Normal-output inspection is structural. Optional expected_raw is explicitly
modeled all-word comparison, never a source-specific DSP semantic oracle.
"""
from __future__ import annotations

import hashlib
import struct

IN_MAGIC, OUT_MAGIC, CHECK_MAGIC = b"C072IN\0\0", b"C072OUT\0", b"C072CHK\0"
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
ARRAYS = (("state0", 14), ("state1", 14), ("audio", 4098), ("events", 26), ("query", 14))
STARTS = (0, 14, 28, 4126, 4152)


def need(ok, reason):
    if not ok:
        raise ValueError("C072 reader refused: " + reason)


def _input(raw):
    need(type(raw) is bytes and 24 <= len(raw) <= 2140184, "input extent")
    magic, version, profile, count, stride = struct.unpack_from("<8s4I", raw)
    need(magic == IN_MAGIC and version == profile == 1 and stride == 4180, "input identity")
    need(1 <= count <= 128 and len(raw) == 24 + count * 16720, "input count/exact EOF")
    rows, ids, bank_seen = [], set(), 0
    frames = events = operations = banks = largest = 0
    for number in range(count):
        words = struct.unpack_from("<4180I", raw, 24 + number * 16720)
        ident, op, reset, sm, bm, em, arg0, arg1, arg2, amount, mxcsr, r0, r1, bank = words[:14]
        need(1 <= ident <= 128 and ident not in ids, "unique bounded input id")
        ids.add(ident)
        need(op <= 9 and bank in (0, 1), "input op/instance")
        need(reset in (0, 1) and (bank_seen & (1 << bank) or reset == 1), "input per-bank first reset")
        bank_seen |= 1 << bank
        need(r0 == r1 == 0 and mxcsr in (0x1F80, 0x1FA5, 0x7F80, 0x9FC0), "input reserved/FP")
        need(sm <= 2 and bm <= 4 and em <= 5, "input selector")
        need(op not in (0, 7, 8) or sm == 0, "input query state mode")
        need(op not in (1, 2, 3, 6) or bm == 0, "input unused buffer")
        need(bm != 3 or op in (4, 5, 9), "input state buffer operation")
        need(bm != 4 or op == 9, "input event buffer operation")
        if op in (4, 9):
            need(arg0 <= 4096, "input process frames")
            need(bm != 3 or arg0 <= 12, "input state buffer frames")
            need(bm != 4 or arg0 <= 24, "input event buffer frames")
            frames += arg0
            largest = max(largest, arg0)
        if op == 9:
            need(amount <= 8 or amount == 4097, "input event count")
            need(amount == 4097 or em not in (3, 5) or amount <= 4, "input state/query event count")
            if amount != 4097:
                events += amount
        else:
            need(em == amount == 0, "input unused events")
        need(op not in (0, 4, 5, 7, 8, 9) or arg1 == arg2 == 0, "input unused arguments")
        need(op not in (2, 6) or arg0 == arg1 == arg2 == 0, "input lifecycle arguments")
        need(op != 3 or arg0 == 0, "input setter argument")
        arrays = words[14:]
        for start, (name, size) in zip(STARTS, ARRAYS):
            need(arrays[start] == LEFT and arrays[start + size - 1] == RIGHT, "input guards " + name)
        rows.append((words[:14], arrays))
        operations |= 1 << op
        banks |= 1 << bank
    return rows, [1, 1, count, 4180, 8349, frames, events, operations, banks, largest]


def inspect_check(raw, input_bytes):
    rows, expected = _input(input_bytes)
    need(type(raw) is bytes and len(raw) == 48, "check exact EOF")
    magic, *words = struct.unpack("<8s10I", raw)
    need(magic == CHECK_MAGIC and words == expected, "check identity/all summary words")
    return {"schema": "C072-check-inspection-v1", "status": "C072_CHECK_SUMMARY_MATCH",
            "calls": len(rows), "summary_words": words, "bytes": 48,
            "input_sha256": hashlib.sha256(input_bytes).hexdigest(), "sha256": hashlib.sha256(raw).hexdigest(),
            "native_execution": False, "runtime_evidence": False, "execution_authority": False}


def inspect_stdout(raw, input_bytes, expected_raw=None):
    rows, summary = _input(input_bytes)
    count = len(rows)
    need(type(raw) is bytes and len(raw) == 24 + count * 33396 and len(raw) <= 4274712, "stdout exact EOF/bound")
    need(struct.unpack_from("<8s4I", raw) == (OUT_MAGIC, 1, 1, count, 8349), "stdout identity")
    if expected_raw is not None:
        need(type(expected_raw) is bytes and len(expected_raw) == len(raw), "modeled expected extent")
        need(struct.unpack_from("<8s4I", expected_raw) == (OUT_MAGIC, 1, 1, count, 8349), "modeled expected identity")
    banks = [tuple([LEFT] + [POISON] * 12 + [RIGHT]) for _ in range(2)]
    statuses, operations = {}, {}
    for number, (metadata, input_arrays) in enumerate(rows):
        words = struct.unpack_from("<8349I", raw, 24 + number * 33396)
        ident, op, reset, sm, bm, em, arg0, arg1, arg2, amount, mxcsr, _, _, bank = metadata
        status = words[2]
        need(status <= 4, "stdout bounded status")
        echo = (ident, op, status, mxcsr, mxcsr, reset, sm, bm, em, arg0, arg1, arg2, amount, 0, 0, 0, bank)
        need(words[:17] == echo, "case " + str(ident) + " metadata/instance/MXCSR")
        before, after = words[17:4183], words[4183:]
        selected, peer = bank * 14, (1 - bank) * 14
        expected_banks = list(banks)
        if reset:
            expected_banks[bank] = input_arrays[selected:selected + 14]
        need(before[:14] == expected_banks[0] and before[14:28] == expected_banks[1],
             "case " + str(ident) + " selected reset/peer carry")
        need(before[28:] == input_arrays[28:], "case " + str(ident) + " request array copy")
        for arrays in (before, after):
            for start, (name, size) in zip(STARTS, ARRAYS):
                need(arrays[start] == LEFT and arrays[start + size - 1] == RIGHT, "case " + str(ident) + " guards " + name)
        need(after[peer:peer + 14] == before[peer:peer + 14], "case " + str(ident) + " peer state changed")
        # These are wire/ABI preservation obligations, not a DSP evaluator.
        if status or (op in (4, 9) and arg0 == 0):
            need(after == before, "case " + str(ident) + " rejection/zero mutation")
        if op in (0, 5, 7, 8):
            need(after[selected:selected + 14] == before[selected:selected + 14], "query/read state mutation")
        def physical_extent(start, end, write_start, write_bytes, label):
            old = struct.pack("<" + str(end - start) + "I", *before[start:end])
            new = struct.pack("<" + str(end - start) + "I", *after[start:end])
            need(0 <= write_start <= write_start + write_bytes <= len(old), "bounded output byte extent")
            need(new[:write_start] == old[:write_start]
                 and new[write_start + write_bytes:] == old[write_start + write_bytes:],
                 "case " + str(ident) + " process output extent " + label)
        process = op in (4, 9)
        audio_output = process and bm in (0, 2)
        events_output = op == 9 and bm == 4
        physical_extent(28, 4126, 4 + int(bm == 2) if audio_output else 0,
                        arg0 * 4 if audio_output else 0, "audio")
        physical_extent(4126, 4152, 4 if events_output else 0,
                        arg0 * 4 if events_output else 0, "events")
        # Read-only event data is selected by its actual pointer, not the name
        # of the physical EVENTS arena (which may instead be an output arena).
        if op == 9 and 0 < amount <= 8 and em != 1:
            source_start, source_end = {0: (4126, 4152), 2: (4126, 4152),
                                        3: (selected, selected + 14),
                                        4: (28, 4126), 5: (4152, 4166)}[em]
            old = struct.pack("<" + str(source_end - source_start) + "I", *before[source_start:source_end])
            new = struct.pack("<" + str(source_end - source_start) + "I", *after[source_start:source_end])
            source_byte = 4 + int(em == 2)
            need(new[source_byte:source_byte + amount * 12] == old[source_byte:source_byte + amount * 12],
                 "case " + str(ident) + " selected event input mutation")
        if op not in (0, 5, 7, 8):
            need(after[4152:] == before[4152:], "nonquery buffer mutation")
        if expected_raw is not None:
            target = struct.unpack_from("<8349I", expected_raw, 24 + number * 33396)
            for index, (actual, expected) in enumerate(zip(words, target)):
                if actual != expected:
                    raise ValueError(f"case {ident} word {index}: got {actual:08x}, modeled {expected:08x}")
        banks = [after[:14], after[14:28]]
        statuses[str(status)] = statuses.get(str(status), 0) + 1
        operations[str(op)] = operations.get(str(op), 0) + 1
    return {"schema": "C072-modeled-stdout-inspection-v1", "status": "C072_MODELED_RAW_WORDS_MATCH" if expected_raw is not None else "C072_STRUCTURAL_WORDS_INSPECTED",
            "modeled_calls": count, "modeled_requested_frames": summary[5], "modeled_event_records": summary[6],
            "modeled_inspected_record_words": count * 8349,
            "modeled_compared_record_words": count * 8349 if expected_raw is not None else 0,
            "modeled_statuses": statuses, "modeled_operation_counts": operations,
            "stdout_bytes": len(raw), "stdout_sha256": hashlib.sha256(raw).hexdigest(),
            "input_sha256": hashlib.sha256(input_bytes).hexdigest(),
            "modeled_only": True, "native_execution": False, "runtime_evidence": False, "execution_authority": False,
            "limits": "Structural and optional synthetic byte agreement supplies no DSP semantics or execution origin."}


if __name__ == "__main__":
    import argparse
    import json
    from pathlib import Path
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input")
    parser.add_argument("output")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--modeled-expected")
    args = parser.parse_args()
    def bounded_file(path, maximum):
        with Path(path).open("rb") as stream:
            data = stream.read(maximum + 1)
        need(len(data) <= maximum, "CLI file byte bound")
        return data
    input_bytes = bounded_file(args.input, 2140184)
    raw = bounded_file(args.output, 48 if args.check else 4274712)
    expected = bounded_file(args.modeled_expected, 4274712) if args.modeled_expected else None
    need(not args.check or expected is None, "check/normal separation")
    print(json.dumps(inspect_check(raw, input_bytes) if args.check else inspect_stdout(raw, input_bytes, expected), indent=2))
