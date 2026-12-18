"""C058 independent, integer-only LatchedBody event oracle and pointer-free wire.

No compiler, Plan, assembler, auditor, native host or generated-code imports.
Producing expectations is modeling, never runtime evidence or admission.
"""
from __future__ import annotations
import hashlib
import json
from pathlib import Path
import struct

IN_MAGIC = b"C058IN\0\0"
OUT_MAGIC = b"C058OUT\0"
CHECK_MAGIC = b"C058CHK\0"
INPUT_WORDS, OUTPUT_WORDS = 87, 164
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
MAGIC, FINGERPRINT, RATE = 0x41554401, 13207594, 0x473B8000
RATE_LOW, RATE_HIGH = 0x45FA0000, 0x483B8000
MODES = (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
ARRAYS = (("state", 14), ("audio", 20), ("events", 26), ("query", 14))
FIELDS = ("id", "op", "reset_state", "state_mode", "buffer_mode", "event_mode",
          "arg0", "arg1", "arg2", "event_count", "caller_mxcsr", "reserved0", "reserved1")
EXPORTS = ("aud_query", "aud_prepare", "aud_reset", "aud_set_param", "aud_process",
           "aud_completion_read_v1", "aud_release", "aud_completion_info_v1",
           "aud_query_events", "aud_process_events")


def need(condition, message):
    if not condition:
        raise ValueError(message)


def u32(value):
    need(type(value) is int and 0 <= value <= 0xFFFFFFFF, "u32 required")
    return value


def guarded(values):
    return [LEFT, *values, RIGHT]


def flatten(data):
    return [word for name, _ in ARRAYS for word in data[name]]


def record_words(item):
    return [u32(item[name]) for name in FIELDS] + [u32(w) for w in flatten(item["data"])]


def _validate(item, ids, index):
    words = record_words(item)
    need(len(words) == INPUT_WORDS, "record word count")
    ident, op = item["id"], item["op"]
    need(1 <= ident <= 64 and ident not in ids, "unique bounded id")
    ids.add(ident)
    need(op <= 9, "operation")
    need(item["reset_state"] in (0, 1) and (index or item["reset_state"] == 1), "reset")
    sm, bm, em = item["state_mode"], item["buffer_mode"], item["event_mode"]
    need(sm <= 2 and bm <= 4 and em <= 5, "selector")
    need(not item["reserved0"] and not item["reserved1"], "reserved input")
    need(item["caller_mxcsr"] in MODES, "caller MXCSR")
    query = op in (0, 7, 8)
    need(not query or sm == 0, "query state mode")
    need(op in (0, 4, 5, 7, 8, 9) or bm == 0, "unused buffer mode")
    need(bm != 3 or op in (4, 5, 9), "state buffer alias")
    need(bm != 4 or op == 9, "event buffer alias")
    count = item["event_count"]
    if op == 9:
        need(count <= 8 or count == 4097, "bounded declared event count")
        if count != 4097:
            need(em not in (3, 5) or count <= 4, "bounded state/query event alias")
            need(em != 4 or count <= 6, "bounded audio event alias")
    else:
        need(em == 0 and count == 0, "unused events")
    need(op not in (4, 9) or item["arg0"] <= 18, "bounded frames")
    need(op not in (0, 4, 5, 7, 8, 9) or (item["arg1"] == item["arg2"] == 0), "unused arguments")
    need(op not in (2, 6) or (item["arg0"] == item["arg1"] == item["arg2"] == 0), "lifecycle arguments")
    need(op != 3 or item["arg0"] == 0, "setter unused argument")
    for name, count in ARRAYS:
        values = item["data"][name]
        need(len(values) == count and values[0] == LEFT and values[-1] == RIGHT, "array guards/extent")


def parse_input(raw):
    need(type(raw) is bytes and len(raw) >= 24, "wire header")
    magic, version, profile, count, stride = struct.unpack_from("<8s4I", raw)
    need((magic, version, profile, stride) == (IN_MAGIC, 1, 0, INPUT_WORDS), "wire identity")
    need(1 <= count <= 64 and len(raw) == 24 + count * 4 * INPUT_WORDS, "wire exact extent")
    records, ids = [], set()
    for index in range(count):
        words = struct.unpack_from("<87I", raw, 24 + index * 348)
        item = dict(zip(FIELDS, words[:13]))
        item["data"] = {}
        at = 13
        for name, size in ARRAYS:
            item["data"][name] = list(words[at:at + size])
            at += size
        _validate(item, ids, index)
        records.append(item)
    frames = sum(r["arg0"] for r in records if r["op"] in (4, 9))
    events = sum(r["event_count"] for r in records if r["op"] == 9 and r["event_count"] != 4097)
    mask = 0
    for item in records:
        mask |= 1 << item["op"]
    return {"schema": "C058-parsed-wire-v1", "profile_id": 0, "records": records,
            "summary_words": [1, 0, count, INPUT_WORDS, OUTPUT_WORDS, frames, events, mask]}


def encode_input(records):
    raw = struct.pack("<8s4I", IN_MAGIC, 1, 0, len(records), INPUT_WORDS)
    raw += b"".join(struct.pack("<87I", *record_words(r)) for r in records)
    parse_input(raw)
    return raw


def check_summary(raw):
    return struct.pack("<8s8I", CHECK_MAGIC, *parse_input(raw)["summary_words"])


# Abstract physical array interiors. Only equality, alignment and disjoint
# bounded intervals matter; these addresses are never passed to native code.
BASE = {"state": 0x200004, "audio": 0x300004, "events": 0x400004, "query": 0x500004}


def _state_pointer(item):
    return 0 if item["state_mode"] == 1 else BASE["state"] + (item["state_mode"] == 2)


def _buffer_pointer(item):
    mode = item["buffer_mode"]
    if mode == 1:
        return 0
    if mode in (3, 4):
        return BASE["state" if mode == 3 else "events"]
    return BASE["audio" if item["op"] in (4, 9) else "query"] + (mode == 2)


def _event_pointer(item):
    mode = item["event_mode"]
    if mode == 1:
        return 0
    if mode in (3, 4, 5):
        return BASE[{3: "state", 4: "audio", 5: "query"}[mode]]
    return BASE["events"] + (mode == 2)


def _placed(address):
    return address >= 65536 and address % 4 == 0


def _overlap(a, size, b, other_size):
    return a < b + other_size and b < a + size


def _slice_at(data, address, count):
    for name, size in ARRAYS:
        offset = address - BASE[name]
        if offset >= 0 and offset % 4 == 0 and offset // 4 + count <= size - 2:
            return data[name], 1 + offset // 4
    raise ValueError("model storage outside bounded interiors")


def _put(data, address, words):
    destination, at = _slice_at(data, address, len(words))
    destination[at:at + len(words)] = words


def _prepared(state):
    return (state[0] == MAGIC and state[3] == FINGERPRINT and 1 <= state[1] <= 4096
            and RATE_LOW <= state[2] <= RATE_HIGH)


def model_call(item, data):
    """Return literal status and modeled frame traces; mutate owned arrays only."""
    op, a, b, c = (item[k] for k in ("op", "arg0", "arg1", "arg2"))
    sp, bp, ep = _state_pointer(item), _buffer_pointer(item), _event_pointer(item)
    state = data["state"][1:-1]
    traces = []
    if op in (0, 7, 8):
        if op == 7:
            if a != 24:
                return 1, traces
            if not _placed(bp):
                return 3, traces
            words = [1, 16, 1, 0, 1, 0]
        else:
            size = 48 if op == 0 else 20
            if not _placed(bp) or a < size:
                return 1, traces
            words = [1, 48, 48, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000] if op == 0 else [1, 20, 12, 4, 4096]
        _put(data, bp, words)
        return 0, traces
    if op == 1:
        if not _placed(sp) or a < 48 or not (1 <= b <= 4096) or not (RATE_LOW <= c <= RATE_HIGH):
            return 1, traces
        data["state"][1:-1] = [MAGIC, b, c, FINGERPRINT, 0, 0, 0, 0, 0, 0, 0, 0]
        return 0, traces
    if op == 5:
        if a != 16:
            return 1, traces
        if not _placed(sp):
            return 3, traces
        if not _prepared(state):
            return 1, traces
        if not _placed(bp) or _overlap(bp, 16, sp, 48):
            return 3, traces
        _put(data, bp, state[8:12])
        return 0, traces
    if not _placed(sp) or not _prepared(state):
        return 1, traces
    if op == 2:
        state[4:6] = [0, 0]
        state[8:12] = [0] * 4
    elif op == 6:
        state[0] = 0
    elif op == 3:
        if b >= 2:
            return 2, traces
        state[6 + b] = c
    else:
        if a > 4096 or a > state[1]:
            return 2, traces
        events = []
        if op == 9:
            count = item["event_count"]
            if count > 4096:
                return 4, traces
            if count:
                if not a or not _placed(ep) or _overlap(ep, count * 12, sp, 48) or _overlap(ep, count * 12, bp, a * 4):
                    return 4, traces
                source, offset = _slice_at(data, ep, count * 3)
                events = [source[offset + n * 3:offset + n * 3 + 3] for n in range(count)]
                previous = 0
                for frame, index, value in events:
                    if frame >= a or frame < previous or index >= 2:
                        return 4, traces
                    previous = frame
        if a == 0:
            return 0, traces
        if not _placed(bp) or _overlap(bp, a * 4, sp, 48):
            return 3, traces
        cursor = 0
        for frame in range(a):
            while cursor < len(events) and events[cursor][0] == frame:
                _, index, value = events[cursor]
                state[6 + index] = value
                cursor += 1
            report = [3, state[4], state[5], 0]
            state[4:6] = state[6:8]
            state[8:12] = report
            _put(data, bp + frame * 4, [0])
            traces.append({"frame": frame, "report": report[:], "acknowledgements": state[4:6],
                           "parameters": state[6:8], "audio": 0})
    data["state"][1:-1] = state
    return 0, traces


def model_records(records):
    expected, carried = [], None
    for index, item in enumerate(records):
        data = {name: list(item["data"][name]) for name, _ in ARRAYS}
        if not item["reset_state"]:
            need(carried is not None, "first state reset")
            data["state"] = carried[:]
        before = flatten(data)
        status, traces = model_call(item, data)
        carried = data["state"][:]
        header = [item["id"], item["op"], status, item["caller_mxcsr"], item["caller_mxcsr"],
                  item["reset_state"], item["state_mode"], item["buffer_mode"], item["event_mode"],
                  item["arg0"], item["arg1"], item["arg2"], item["event_count"], 0, 0, 0]
        expected.append({"id": item["id"], "status": status, "words": header + before + flatten(data),
                         "model_frame_traces": traces})
    return expected


def construct():
    records, labels = [], []
    valid = [MAGIC, 18, RATE, FINGERPRINT, 0, 0, 0, 0, 0, 0, 0, 0]
    seeded = [MAGIC, 18, RATE, FINGERPRINT, 0x80000000, 0x7F812345,
              0x40000000, 0xFFC54321, 0x55, 0x12345678, 0x87654321, 0x99]

    def add(label, op, *, reset=1, state=None, sm=0, bm=0, em=0, args=(0, 0, 0), count=0, events=(), query=None):
        ident = len(records) + 1
        event_words = [v for event in events for v in event]
        need(len(event_words) <= 24, "stored event limit")
        item = dict(zip(FIELDS, [ident, op, reset, sm, bm, em, *args, count, MODES[(ident - 1) % 4], 0, 0]))
        item["data"] = {"state": guarded(list(valid if state is None else state)),
                        "audio": guarded([POISON] * 18),
                        "events": guarded(event_words + [POISON] * (24 - len(event_words))),
                        "query": guarded([POISON] * 12 if query is None else query)}
        records.append(item)
        labels.append(label)

    timeline = [(0, 0, 0x3F800000), (0, 0, 0x80000000), (0, 1, 0x7F812345),
                (1, 1, 0xFFC54321), (2, 0, 0x40000000), (2, 1, 0x7FC12345)]
    add("query-ok", 0, state=[POISON] * 12, args=(48, 0, 0))
    add("events-query-ok", 8, reset=0, args=(20, 0, 0))
    add("info-ok", 7, reset=0, args=(24, 0, 0))
    add("read-before-prepare", 5, reset=0, args=(16, 0, 0))
    add("prepare-ok", 1, reset=0, args=(48, 18, RATE))
    add("read-fresh", 5, reset=0, args=(16, 0, 0))
    add("setter-on-signzero", 3, reset=0, args=(0, 0, 0x80000000))
    add("setter-off-snan", 3, reset=0, args=(0, 1, 0x7F812345))
    add("events-timeline-three", 9, reset=0, args=(3, 0, 0), count=6, events=timeline)
    add("read-after-events", 5, reset=0, args=(16, 0, 0))
    add("ordinary-following-one", 4, reset=0, args=(1, 0, 0))
    add("release", 6, reset=0)
    add("events-after-release", 9, reset=0, args=(1, 0, 0))
    add("prepare-again", 1, reset=0, args=(48, 18, RATE))
    add("events-zero-nulls", 9, reset=0, bm=1, em=1)
    add("ordinary-zero-null", 4, reset=0, bm=1)
    add("setter-off-negative-nan", 3, reset=0, args=(0, 1, 0xFFC54321))
    add("events-empty-two", 9, reset=0, args=(2, 0, 0))
    add("reset-preserves-params", 2, reset=0)
    add("read-after-reset", 5, reset=0, args=(16, 0, 0))
    add("whole-timeline", 9, args=(3, 0, 0), count=6, events=timeline)
    add("partition-first", 9, args=(1, 0, 0), count=3, events=timeline[:3])
    add("partition-mid-last", 9, reset=0, args=(2, 0, 0), count=3,
        events=[(0, 1, 0xFFC54321), (1, 0, 0x40000000), (1, 1, 0x7FC12345)])
    empty_state = valid[:]
    empty_state[6:8] = [0x80000000, 0x7F812345]
    empty_state[8:12] = [POISON] * 4
    add("ordinary-empty-equivalent", 4, state=empty_state, args=(3, 0, 0))
    add("events-empty-equivalent", 9, state=empty_state, args=(3, 0, 0))
    add("first-last", 9, args=(18, 0, 0), count=2, events=[(0, 0, 0x3F800000), (17, 1, 0xFF800001)])
    values = [0x00000000, 0x80000000, 0x7F800001, 0xFFC54321, 0x3F800000, 0x7FC12345, 0xFF800001, 0x40000000]
    add("eight-same-frame", 9, args=(1, 0, 0), count=8, events=[(0, n % 2, v) for n, v in enumerate(values)])
    add("read-after-eight", 5, reset=0, args=(16, 0, 0))
    add("invalid-tail", 9, state=seeded, args=(3, 0, 0), count=2, events=[(0, 0, 1), (3, 1, 2)])
    add("descending", 9, state=seeded, args=(3, 0, 0), count=2, events=[(1, 0, 1), (0, 1, 2)])
    add("invalid-index", 9, state=seeded, args=(3, 0, 0), count=2, events=[(0, 0, 1), (1, 2, 2)])
    add("declared-count-4097", 9, state=seeded, args=(1, 0, 0), count=4097)
    add("null-events", 9, state=seeded, em=1, args=(1, 0, 0), count=1)
    add("unaligned-events", 9, state=seeded, em=2, args=(1, 0, 0), count=1)
    add("state-events-overlap", 9, state=seeded, em=3, args=(1, 0, 0), count=1)
    add("audio-events-overlap", 9, state=seeded, em=4, args=(1, 0, 0), count=1)
    add("events-output-overlap", 9, state=seeded, bm=4, args=(1, 0, 0), count=1)
    add("query-events-valid", 9, em=5, args=(2, 0, 0), count=1, query=[0, 0, 0x7F812345] + [POISON] * 9)
    add("null-output", 9, state=seeded, bm=1, args=(1, 0, 0))
    add("unaligned-output", 9, state=seeded, bm=2, args=(1, 0, 0))
    add("state-output-overlap", 9, state=seeded, bm=3, args=(1, 0, 0))
    small = seeded[:]
    small[1] = 2
    add("frames-exceed-block", 9, state=small, args=(3, 0, 0))
    add("nonempty-events-zero-frames", 9, state=seeded, count=1, events=[(0, 0, 1)])
    bad = seeded[:]
    bad[0] = 0
    add("bad-magic", 9, state=bad, args=(1, 0, 0))
    bad = seeded[:]
    bad[3] ^= 1
    add("bad-fingerprint", 4, state=bad, args=(1, 0, 0))
    bad = seeded[:]
    bad[2] = 0
    add("bad-rate", 9, state=bad, args=(1, 0, 0))
    bad = seeded[:]
    bad[1] = 0
    add("bad-block", 9, state=bad, args=(1, 0, 0))
    add("null-state-events", 9, state=seeded, sm=1, args=(1, 0, 0))
    add("unaligned-state-ordinary", 4, state=seeded, sm=2, args=(1, 0, 0))
    add("short-prepare", 1, state=seeded, args=(47, 18, RATE))
    add("bad-rate-prepare", 1, state=seeded, args=(48, 18, 0x7FC12345))
    add("bad-max-prepare", 1, state=seeded, args=(48, 4097, RATE))
    add("bad-setter-index", 3, state=seeded, args=(0, 2, 0x7F812345))
    add("null-state-read", 5, state=seeded, sm=1, args=(16, 0, 0))
    add("short-read", 5, state=seeded, args=(15, 0, 0))
    add("null-destination-read", 5, state=seeded, bm=1, args=(16, 0, 0))
    add("state-alias-read", 5, state=seeded, bm=3, args=(16, 0, 0))
    add("wrong-info-size", 7, args=(23, 0, 0))
    add("null-info", 7, bm=1, args=(24, 0, 0))
    add("short-query", 0, args=(47, 0, 0))
    add("unaligned-query", 0, bm=2, args=(48, 0, 0))
    add("short-event-query", 8, args=(19, 0, 0))
    add("null-event-query", 8, bm=1, args=(20, 0, 0))
    bad = seeded[:]
    bad[0] = 0
    add("bad-header-release", 6, state=bad)
    need(len(records) == 64, "fixed workload count")
    raw = encode_input(records)
    expected = model_records(records)
    return {"schema": "C058-event-fixture-v1", "wire_schema": "C058-wire-v1", "profile_id": 0,
            "oracle": "independent-literal-u32-LatchedBody", "exports": list(EXPORTS),
            "input_records": records, "expected_records": expected, "case_labels": labels,
            "expected_calls": len(records), "requested_frames": parse_input(raw)["summary_words"][5],
            "expected_frames": sum(len(e["model_frame_traces"]) for e in expected),
            "expected_check_words": parse_input(raw)["summary_words"],
            "input_sha256": hashlib.sha256(raw).hexdigest(),
            "input_bytes": len(raw), "expected_stdout_bytes": 24 + len(records) * 656,
            "native_execution": False, "runtime_evidence": False}


def wire_mutants(raw):
    """Malformed transport controls; no semantic event contents are repaired."""
    parsed = parse_input(raw)
    need(len(parsed["records"]) >= 2, "mutants need two records")
    result = [("truncated-header", raw[:23]), ("truncated-record", raw[:-1]), ("trailing-byte", raw + b"\0")]

    def word(label, offset, value):
        changed = bytearray(raw)
        struct.pack_into("<I", changed, offset, value)
        result.append((label, bytes(changed)))

    word("wrong-magic", 0, 0)
    for label, offset, value in [("version", 8, 2), ("profile", 12, 1), ("zero-count", 16, 0),
                                  ("count-65", 16, 65), ("input-stride", 20, 86)]:
        word(label, offset, value)
    for label, index, value in [("unknown-operation", 1, 10), ("first-reset-zero", 2, 0),
                                ("state-selector", 3, 3), ("reserved", 11, 1),
                                ("bad-state-guard", 13, 0), ("bad-audio-guard", 27, 0),
                                ("bad-event-guard", 47, 0), ("bad-query-guard", 73, 0),
                                ("unsafe-mxcsr", 10, 0), ("unused-query-arg", 7, 1),
                                ("unused-query-events", 5, 1), ("query-state-alias", 4, 3)]:
        word(label, 24 + index * 4, value)
    word("duplicate-id", 24 + 348, parsed["records"][0]["id"])
    # A coherent process record is changed at fields whose malformed values
    # cannot be hidden by an earlier, unrelated schema refusal.
    event_index = next(i for i, r in enumerate(parsed["records"]) if r["op"] == 9 and r["event_count"] == 0)
    event_at = 24 + event_index * 348
    word("declared-count-nine", event_at + 9 * 4, 9)
    word("frames-nineteen", event_at + 6 * 4, 19)
    changed = bytearray(raw)
    struct.pack_into("<I", changed, event_at + 5 * 4, 5)
    struct.pack_into("<I", changed, event_at + 9 * 4, 5)
    result.append(("unsafe-query-alias-count", bytes(changed)))
    return result


def write_fixture(directory):
    directory = Path(directory)
    need(directory.is_absolute() and directory.parent.is_dir(), "absolute fresh fixture directory")
    directory.mkdir(exist_ok=False)
    fixture = construct()
    raw = encode_input(fixture["input_records"])
    for name, payload in [("cases.json", (json.dumps(fixture, indent=2) + "\n").encode()),
                          ("latched-events.bin", raw), ("expected-check.bin", check_summary(raw))]:
        with (directory / name).open("xb") as stream:
            stream.write(payload)
    return {"directory": str(directory), "calls": fixture["expected_calls"],
            "input_sha256": fixture["input_sha256"], "native_execution": False, "runtime_evidence": False}


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory")
    print(json.dumps(write_fixture(parser.parse_args().directory), indent=2))
