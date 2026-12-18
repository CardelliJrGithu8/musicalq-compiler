"""Strict C058 stdout/check reader; byte agreement alone is not runtime proof.

Standalone standard-library parser. It neither imports the oracle generator nor
loads native code. Its fixture must be bound independently by the caller.
"""
from __future__ import annotations
import hashlib
import json
from pathlib import Path
import struct

OUT_MAGIC, CHECK_MAGIC = b"C058OUT\0", b"C058CHK\0"
FIELDS = ("id", "op", "reset_state", "state_mode", "buffer_mode", "event_mode",
          "arg0", "arg1", "arg2", "event_count", "caller_mxcsr", "reserved0", "reserved1")
ARRAYS = (("state", 14), ("audio", 20), ("events", 26), ("query", 14))
LEFT, RIGHT = 0x13579BDF, 0x2468ACE0


def need(condition, message):
    if not condition:
        raise ValueError(message)


def _u32(value):
    need(type(value) is int and 0 <= value <= 0xFFFFFFFF, "fixture u32")
    return value


def _fixture(fixture):
    need(type(fixture) is dict and fixture.get("schema") == "C058-event-fixture-v1"
         and fixture.get("wire_schema") == "C058-wire-v1" and fixture.get("profile_id") == 0, "fixture identity")
    records, expected = fixture.get("input_records"), fixture.get("expected_records")
    need(type(records) is list and type(expected) is list and 1 <= len(records) <= 64
         and len(expected) == len(records) and fixture.get("expected_calls") == len(records), "fixture count")
    need(type(fixture.get("case_labels")) is list and len(fixture["case_labels"]) == len(records)
         and all(type(label) is str and label for label in fixture["case_labels"]), "fixture labels")
    ids, input_raw, requested, event_count, mask = set(), [], 0, 0, 0
    for index, (record, want) in enumerate(zip(records, expected)):
        need(type(record) is dict and type(want) is dict, "fixture record type")
        metadata = [_u32(record[name]) for name in FIELDS]
        ident, op = metadata[:2]
        need(1 <= ident <= 64 and ident not in ids and op <= 9, "fixture id/op")
        ids.add(ident)
        need(record["reset_state"] in (0, 1) and (index or record["reset_state"] == 1), "fixture reset")
        need(record["caller_mxcsr"] in (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
             and record["reserved0"] == record["reserved1"] == 0, "fixture FP/reserved")
        sm, bm, em = (record[name] for name in ("state_mode", "buffer_mode", "event_mode"))
        need(sm <= 2 and bm <= 4 and em <= 5, "fixture selector bounds")
        query = op in (0, 7, 8)
        need(not query or sm == 0, "fixture query state mode")
        need(op in (0, 4, 5, 7, 8, 9) or bm == 0, "fixture unused buffer mode")
        need(bm != 3 or op in (4, 5, 9), "fixture state buffer alias")
        need(bm != 4 or op == 9, "fixture event buffer alias")
        if op == 9:
            events = record["event_count"]
            need(events <= 8 or events == 4097, "fixture event count bound")
            if events != 4097:
                need(em not in (3, 5) or events <= 4, "fixture state/query event alias bound")
                need(em != 4 or events <= 6, "fixture audio event alias bound")
        else:
            need(em == 0 and record["event_count"] == 0, "fixture unused events")
        need(op not in (4, 9) or record["arg0"] <= 18, "fixture frame bound")
        need(op not in (0, 4, 5, 7, 8, 9) or record["arg1"] == record["arg2"] == 0,
             "fixture unused arguments")
        need(op not in (2, 6) or record["arg0"] == record["arg1"] == record["arg2"] == 0,
             "fixture lifecycle arguments")
        need(op != 3 or record["arg0"] == 0, "fixture setter unused argument")
        arrays = []
        for name, count in ARRAYS:
            values = record["data"][name]
            need(type(values) is list and len(values) == count and values[0] == LEFT and values[-1] == RIGHT, "fixture input array")
            arrays.extend(_u32(value) for value in values)
        input_raw.extend(metadata + arrays)
        words = want.get("words")
        need(type(words) is list and len(words) == 164, "fixture expected extent")
        for value in words:
            _u32(value)
        need(want.get("id") == ident and want.get("status") == words[2] and words[2] <= 4, "fixture expected status")
        echo = [ident, op, words[2], record["caller_mxcsr"], record["caller_mxcsr"],
                record["reset_state"], record["state_mode"], record["buffer_mode"], record["event_mode"],
                record["arg0"], record["arg1"], record["arg2"], record["event_count"], 0, 0, 0]
        need(words[:16] == echo, "fixture expected metadata")
        # Before arrays other than carried state must exactly echo the request.
        need(words[16 + 14:90] == arrays[14:], "fixture before immutable request copy")
        if record["reset_state"]:
            need(words[16:30] == arrays[:14], "fixture reset state copy")
        else:
            need(words[16:30] == expected[index - 1]["words"][90:104], "fixture state carry")
        for start in (16, 90):
            at = start
            for _, size in ARRAYS:
                need(words[at] == LEFT and words[at + size - 1] == RIGHT, "fixture expected guard")
                at += size
        traces = want.get("model_frame_traces")
        need(type(traces) is list, "fixture frame trace")
        if op in (4, 9):
            requested += record["arg0"]
            need(len(traces) == (record["arg0"] if words[2] == 0 else 0), "fixture successful frame count")
        else:
            need(not traces, "fixture nonprocess trace")
        if op == 9 and record["event_count"] != 4097:
            event_count += record["event_count"]
        mask |= 1 << op
    encoded = struct.pack("<8s4I", b"C058IN\0\0", 1, 0, len(records), 87)
    encoded += struct.pack("<" + "I" * len(input_raw), *input_raw)
    need(fixture.get("input_sha256") == hashlib.sha256(encoded).hexdigest()
         and fixture.get("input_bytes") == len(encoded), "fixture input binding")
    summary = [1, 0, len(records), 87, 164, requested, event_count, mask]
    need(fixture.get("expected_check_words") == summary and fixture.get("requested_frames") == requested,
         "fixture check summary")
    frames = sum(len(record["model_frame_traces"]) for record in expected)
    need(fixture.get("expected_frames") == frames
         and fixture.get("expected_stdout_bytes") == 24 + len(records) * 656, "fixture output counts")
    need(fixture.get("native_execution") is False and fixture.get("runtime_evidence") is False, "fixture authority")
    return records, expected, summary


def inspect_stdout(raw, fixture):
    records, expected, summary = _fixture(fixture)
    need(type(raw) is bytes and len(raw) >= 24, "stdout header")
    magic, version, profile, count, stride = struct.unpack_from("<8s4I", raw)
    need((magic, version, profile, count, stride) == (OUT_MAGIC, 1, 0, len(records), 164), "stdout identity/count")
    need(len(raw) == 24 + count * 656 and len(raw) <= 65536, "stdout exact EOF/bound")
    statuses, op_counts = {}, {}
    for index, (item, want) in enumerate(zip(records, expected)):
        words = list(struct.unpack_from("<164I", raw, 24 + index * 656))
        target = want["words"]
        if words != target:
            differing = next(i for i, pair in enumerate(zip(words, target)) if pair[0] != pair[1])
            raise ValueError(f"case {item['id']} word {differing}: got {words[differing]:08x}, expected {target[differing]:08x}")
        status, op = words[2], words[1]
        statuses[str(status)] = statuses.get(str(status), 0) + 1
        op_counts[str(op)] = op_counts.get(str(op), 0) + 1
    return {"schema": "C058-stdout-inspection-v1", "status": "C058_ALL_RAW_WORDS_MATCH",
            "calls": count, "requested_frames": summary[5], "successful_frames": fixture["expected_frames"],
            "compared_record_words": count * 164, "stdout_bytes": len(raw),
            "stdout_sha256": hashlib.sha256(raw).hexdigest(), "input_sha256": fixture["input_sha256"],
            "statuses": statuses, "operation_counts": op_counts,
            "native_execution": False, "runtime_evidence": False,
            "limits": "Retained bytes match a finite literal fixture; this reader cannot establish their execution origin."}


def inspect_check(raw, fixture):
    records, _, summary = _fixture(fixture)
    need(type(raw) is bytes and len(raw) == 40, "check exact EOF")
    magic, *words = struct.unpack("<8s8I", raw)
    need(magic == CHECK_MAGIC and words == summary, "check identity/all words")
    return {"schema": "C058-check-inspection-v1", "status": "C058_CHECK_SUMMARY_MATCH",
            "calls": len(records), "summary_words": words, "bytes": len(raw),
            "sha256": hashlib.sha256(raw).hexdigest(), "input_sha256": fixture["input_sha256"],
            "native_execution": False, "runtime_evidence": False}


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture")
    parser.add_argument("stdout")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    fixture = json.loads(Path(args.fixture).read_text(encoding="utf-8"))
    raw = Path(args.stdout).read_bytes()
    print(json.dumps((inspect_check if args.check else inspect_stdout)(raw, fixture), indent=2))
