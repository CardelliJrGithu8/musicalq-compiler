"""C072 compact parser inputs and synthetic reader data; no DSP oracle.

Definitions only at import. This module never loads project/native code.
Array patches are compact [start, count, u32] interior runs, not wire offsets.
"""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import struct

IN_MAGIC, OUT_MAGIC, CHECK_MAGIC = b"C072IN\0\0", b"C072OUT\0", b"C072CHK\0"
VERSION, PROFILE, MAX_CASES, MAX_FRAMES = 1, 1, 128, 4096
INPUT_WORDS, OUTPUT_WORDS, ARRAY_WORDS = 4180, 8349, 4166
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
FIELDS = ("id", "op", "reset_state", "state_mode", "buffer_mode", "event_mode",
          "arg0", "arg1", "arg2", "event_count", "caller_mxcsr", "reserved0", "reserved1", "instance")
ARRAYS = (("state0", 14), ("state1", 14), ("audio", 4098), ("events", 26), ("query", 14))
HAND_CHECK = [1, 1, 4, 4180, 8349, 4160, 8, 531, 3, 4096]
MAX_CHECK = [1, 1, 128, 4180, 8349, 524288, 1024, 512, 3, 4096]


def need(ok, reason):
    if not ok:
        raise ValueError("C072 fixture refused: " + reason)


def _u32(value):
    need(type(value) is int and 0 <= value <= 0xFFFFFFFF, "u32")
    return value


def _arrays(patches=None):
    patches = {} if patches is None else patches
    need(type(patches) is dict and set(patches) <= {name for name, _ in ARRAYS}, "patch arrays")
    out = {}
    for name, size in ARRAYS:
        values = [LEFT] + [POISON] * (size - 2) + [RIGHT]
        runs = patches.get(name, [])
        need(type(runs) is list, "patch run list")
        end = 1
        for run in runs:
            need(type(run) is list and len(run) == 3, "patch run shape")
            start, count, value = map(_u32, run)
            need(count > 0 and end <= start and start + count <= size - 1, "sorted disjoint interior patch")
            values[start:start + count] = [value] * count
            end = start + count
        out[name] = values
    return out


def _record(ident, op, instance=0, reset=0, **changes):
    row = dict.fromkeys(FIELDS, 0)
    row.update(id=ident, op=op, instance=instance, reset_state=reset, caller_mxcsr=0x1F80, patches={})
    row.update(changes)
    return row


def record_words(record):
    need(type(record) is dict and set(record) == set(FIELDS) | {"patches"}, "compact record keys")
    data = _arrays(record["patches"])
    return [_u32(record[name]) for name in FIELDS] + [word for name, _ in ARRAYS for word in data[name]]


def encode_input(records):
    need(type(records) is list and 1 <= len(records) <= MAX_CASES, "record count")
    raw = struct.pack("<8s4I", IN_MAGIC, VERSION, PROFILE, len(records), INPUT_WORDS)
    raw += b"".join(struct.pack("<4180I", *record_words(row)) for row in records)
    parse_input(raw)
    return raw


def parse_input(raw):
    """Bounded standalone input validation; triples deliberately uninterpreted."""
    need(type(raw) is bytes and 24 <= len(raw) <= 2140184, "input byte bound")
    magic, version, profile, count, stride = struct.unpack_from("<8s4I", raw)
    need((magic, version, profile, stride) == (IN_MAGIC, 1, 1, 4180), "input identity/stride")
    need(1 <= count <= 128, "input count")
    need(len(raw) == 24 + count * 4180 * 4, "input exact EOF")
    records, ids, seen = [], set(), set()
    requested = events_total = op_mask = instance_mask = max_frames = 0
    for index in range(count):
        words = struct.unpack_from("<4180I", raw, 24 + index * 4180 * 4)
        row = dict(zip(FIELDS, words[:14]))
        ident, op, instance = row["id"], row["op"], row["instance"]
        need(1 <= ident <= 128 and ident not in ids, "unique bounded id")
        ids.add(ident)
        need(op <= 9 and instance <= 1, "op/instance")
        need(row["reset_state"] <= 1, "reset flag")
        need(instance in seen or row["reset_state"] == 1, "per-bank first reset")
        seen.add(instance)
        need(row["reserved0"] == row["reserved1"] == 0, "reserved words")
        need(row["caller_mxcsr"] in (0x1F80, 0x1FA5, 0x7F80, 0x9FC0), "caller MXCSR")
        sm, bm, em = row["state_mode"], row["buffer_mode"], row["event_mode"]
        need(sm <= 2 and bm <= 4 and em <= 5, "selector bounds")
        need(op not in (0, 7, 8) or sm == 0, "query state mode")
        need(op in (0, 4, 5, 7, 8, 9) or bm == 0, "unused buffer mode")
        need(bm != 3 or op in (4, 5, 9), "state buffer alias operation")
        need(bm != 4 or op == 9, "event buffer alias operation")
        need(op not in (4, 9) or row["arg0"] <= 4096, "frame bound")
        need(op not in (4, 9) or bm != 3 or row["arg0"] <= 12, "state buffer alias frames")
        need(op != 9 or bm != 4 or row["arg0"] <= 24, "event buffer alias frames")
        if op == 9:
            amount = row["event_count"]
            need(amount <= 8 or amount == 4097, "event count bound")
            need(amount == 4097 or em not in (3, 5) or amount <= 4, "state/query event alias count")
        else:
            need(em == 0 and row["event_count"] == 0, "unused event fields")
        need(op not in (0, 4, 5, 7, 8, 9) or row["arg1"] == row["arg2"] == 0, "unused arguments")
        need(op not in (2, 6) or row["arg0"] == row["arg1"] == row["arg2"] == 0, "lifecycle arguments")
        need(op != 3 or row["arg0"] == 0, "setter unused argument")
        at, data = 14, {}
        for name, size in ARRAYS:
            values = words[at:at + size]
            need(values[0] == LEFT and values[-1] == RIGHT, "input guards " + name)
            data[name] = values
            at += size
        row["data"] = data
        records.append(row)
        if op in (4, 9):
            requested += row["arg0"]
            max_frames = max(max_frames, row["arg0"])
        if op == 9 and row["event_count"] != 4097:
            events_total += row["event_count"]
        op_mask |= 1 << op
        instance_mask |= 1 << instance
    return {"records": records, "summary_words": [1, 1, count, 4180, 8349, requested, events_total,
                                                  op_mask, instance_mask, max_frames],
            "input_sha256": hashlib.sha256(raw).hexdigest(), "input_bytes": len(raw),
            "native_execution": False, "runtime_evidence": False}


def check_summary(raw):
    return struct.pack("<8s10I", CHECK_MAGIC, *parse_input(raw)["summary_words"])


def construct(kind="hand"):
    if kind == "hand":
        rows = [_record(1, 0, 0, 1, arg0=48),
                _record(2, 1, 1, 1, arg0=44, arg1=4096, arg2=0x473B8000),
                _record(3, 9, 0, 0, arg0=4096, event_count=8),
                _record(4, 4, 1, 0, arg0=64)]
        # Distinct ignored peer payloads make selected-only reset observable.
        for index, row in enumerate(rows, 1):
            row["patches"] = {"state0": [[1, 12, 0x10000000 + index]],
                              "state1": [[1, 12, 0x20000000 + index]]}
    elif kind == "maximum":
        rows = [_record(index + 1, 9, index % 2, int(index < 2), arg0=4096, event_count=8,
                        caller_mxcsr=(0x1F80, 0x1FA5, 0x7F80, 0x9FC0)[index % 4]) for index in range(128)]
    elif kind == "aliases":
        rows = [_record(1, 0, 0, 1, arg0=48), _record(2, 1, 1, 1, arg0=44, arg1=4096, arg2=0x473B8000)]
        specs = [(2, {}), (3, {"arg1": 0xFFFFFFFF, "arg2": 0xFFC12345}),
                 (4, {"arg0": 12, "buffer_mode": 3}), (9, {"arg0": 24, "buffer_mode": 4}),
                 (9, {"arg0": 1, "event_mode": 3, "event_count": 4}),
                 (9, {"arg0": 1, "event_mode": 5, "event_count": 4}),
                 (9, {"arg0": 4096, "event_mode": 4, "event_count": 8}),
                 (9, {"event_mode": 3, "event_count": 4097}), (9, {"event_mode": 5, "event_count": 4097}),
                 (9, {"arg0": 4096, "event_mode": 1, "event_count": 8}),
                 (9, {"arg0": 4096, "event_mode": 2, "event_count": 8}),
                 (4, {"arg0": 4096, "state_mode": 2, "buffer_mode": 2}),
                 (5, {"arg0": 16, "buffer_mode": 3}), (6, {}), (7, {"arg0": 24}), (8, {"arg0": 20}),
                 (9, {"arg0": 24, "buffer_mode": 4, "event_mode": 4, "event_count": 8}),
                 (9, {"state_mode": 1, "buffer_mode": 1, "event_mode": 1})]
        rows += [_record(index + 3, op, index % 2, **values) for index, (op, values) in enumerate(specs)]
    else:
        raise ValueError("unknown C072 parser fixture")
    return {"schema": "C072-compact-parser-fixture-v1", "kind": kind, "records": rows,
            "model_only": True, "native_execution": False, "runtime_evidence": False,
            "semantic_event_contents_uninterpreted": True}


def wire_mutants(raw):
    need(parse_input(raw)["summary_words"] == HAND_CHECK, "mutants require literal hand input")
    def change(*patches):
        value = bytearray(raw)
        for offset, word in patches:
            struct.pack_into("<I", value, offset, word)
        return bytes(value)
    def word(record, field):
        return 24 + record * 4180 * 4 + FIELDS.index(field) * 4
    controls = [
        ("old-magic", b"C058IN\0\0" + raw[8:]), ("wrong-version", change((8, 2))),
        ("wrong-profile", change((12, 0))), ("zero-count", change((16, 0))),
        ("count-129", change((16, 129))), ("wrong-stride", change((20, 4179))),
        ("duplicate-id", change((word(1, "id"), 1))), ("instance-two", change((word(1, "instance"), 2))),
        ("bank-zero-first-reset", change((word(0, "reset_state"), 0))),
        ("bank-one-first-reset", change((word(1, "reset_state"), 0))),
        ("reset-two", change((word(0, "reset_state"), 2))), ("caller-mode", change((word(0, "caller_mxcsr"), 0))),
        ("reserved", change((word(0, "reserved0"), 1))), ("operation-ten", change((word(0, "op"), 10))),
        ("state-mode", change((word(0, "state_mode"), 3))), ("buffer-mode", change((word(0, "buffer_mode"), 5))),
        ("event-mode", change((word(2, "event_mode"), 6))), ("query-state-mode", change((word(0, "state_mode"), 1))),
        ("unused-prepare-buffer", change((word(1, "buffer_mode"), 1))),
        ("frames-4097", change((word(2, "arg0"), 4097))),
        ("state-alias-thirteen", change((word(2, "buffer_mode"), 3), (word(2, "arg0"), 13))),
        ("event-buffer-twenty-five", change((word(2, "buffer_mode"), 4), (word(2, "arg0"), 25))),
        ("event-count-nine", change((word(2, "event_count"), 9))),
        ("state-event-five", change((word(2, "event_mode"), 3), (word(2, "event_count"), 5))),
        ("query-event-five", change((word(2, "event_mode"), 5), (word(2, "event_count"), 5))),
        ("ignored-peer-guard", change((24 + (14 + 14) * 4, 0))),
        ("audio-right-guard", change((24 + (14 + 28 + 4097) * 4, 0))),
        ("truncated-byte", raw[:-1]), ("extra-byte", raw + b"\0")]
    return controls


def modeled_fixture():
    fixture = construct("hand")
    fixture.update(schema="C072-synthetic-normal-fixture-v1", semantic_profile="synthetic-transport-only-no-DSP-oracle",
                   expected_results=[{"status": 0, "patches": {"query": [[1, 1, 0x50000001]]}},
                                     {"status": 0, "patches": {"state1": [[1, 1, 0x30000002]]}},
                                     {"status": 0, "patches": {"state0": [[1, 1, 0x30000003]], "audio": [[1, 4096, 0]]}},
                                     {"status": 0, "patches": {"state1": [[1, 1, 0x30000004]], "audio": [[1, 64, 0]]}}])
    return fixture


def modeled_stdout(fixture=None):
    fixture = modeled_fixture() if fixture is None else fixture
    need(fixture.get("schema") == "C072-synthetic-normal-fixture-v1" and fixture.get("model_only") is True,
         "synthetic modeled output only")
    parsed = parse_input(encode_input(fixture["records"]))
    need(len(fixture["expected_results"]) == len(parsed["records"]), "synthetic result count")
    workspace = _arrays()
    output = bytearray(struct.pack("<8s4I", OUT_MAGIC, 1, 1, len(parsed["records"]), 8349))
    for row, effect in zip(parsed["records"], fixture["expected_results"]):
        selected = "state" + str(row["instance"])
        if row["reset_state"]:
            workspace[selected] = list(row["data"][selected])
        for name in ("audio", "events", "query"):
            workspace[name] = list(row["data"][name])
        before = [word for name, _ in ARRAYS for word in workspace[name]]
        # Use the compact-run validator, then apply only declared literal runs.
        _arrays(effect["patches"])
        for name, runs in effect["patches"].items():
            for start, count, value in runs:
                workspace[name][start:start + count] = [value] * count
        after = [word for name, _ in ARRAYS for word in workspace[name]]
        status = _u32(effect["status"])
        need(status <= 4, "synthetic status")
        prefix = [row["id"], row["op"], status, row["caller_mxcsr"], row["caller_mxcsr"],
                  row["reset_state"], row["state_mode"], row["buffer_mode"], row["event_mode"],
                  row["arg0"], row["arg1"], row["arg2"], row["event_count"], 0, 0, 0, row["instance"]]
        output.extend(struct.pack("<8349I", *(prefix + before + after)))
    return bytes(output)


def build(destination):
    destination = Path(destination).absolute()
    destination.mkdir(parents=True, exist_ok=False)
    positives, refusals, artifacts, fixtures = [], [], {}, {}
    def emit(name, raw):
        path = destination / name
        with path.open("xb") as stream:
            stream.write(raw)
        digest = hashlib.sha256(raw).hexdigest()
        artifacts[name] = digest
        return str(path), digest
    hand_raw = None
    for name in ("hand", "aliases", "maximum"):
        fixture = construct(name)
        raw = encode_input(fixture["records"])
        check = check_summary(raw)
        path, digest = emit(name + ".bin", raw)
        check_path, check_digest = emit(name + "-expected-check.bin", check)
        positives.append({"name": name, "path": path, "sha256": digest, "bytes": len(raw),
                          "expected_check_path": check_path, "expected_check_sha256": check_digest,
                          "expected_check_words": parse_input(raw)["summary_words"]})
        fixtures[name] = fixture
        if name == "hand":
            hand_raw = raw
    for name, raw in wire_mutants(hand_raw):
        path, digest = emit("refuse-" + name + ".bin", raw)
        refusals.append({"name": name, "path": path, "sha256": digest, "bytes": len(raw),
                         "expected_exit_code": 2, "expected_stdout_bytes": 0})
    need(len(positives) + len(refusals) == 32, "bounded parser job inventory")
    manifest = {"schema": "C072-parser-case-package-v1", "wire_schema": "C072-wire-v1", "profile_id": 1,
                "positives": positives, "refusals": refusals, "total_jobs": 32, "compact_fixtures": fixtures,
                "artifacts": artifacts, "artifact_count_excluding_manifest": len(artifacts),
                "model_only": True, "native_execution": False, "runtime_evidence": False,
                "no_DSP_semantic_oracle": True}
    path = destination / "manifest.json"
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    return manifest


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination")
    print(json.dumps(build(parser.parse_args().destination), indent=2))
