"""Offline model/transport controls only; never launches a host or generated code."""
import copy
import hashlib
import struct
import unittest

import c058_event_cases as cases
import c058_event_reader as reader


class C058ModelControls(unittest.TestCase):
    def setUp(self):
        self.fixture = cases.construct()
        self.records = self.fixture["input_records"]
        self.expected = self.fixture["expected_records"]
        self.by_label = dict(zip(self.fixture["case_labels"], self.expected))

    def after(self, label):
        return self.by_label[label]["words"][90:]

    def modeled_stdout(self):
        return struct.pack("<8s4I", b"C058OUT\0", 1, 0, 64, 164) + b"".join(
            struct.pack("<164I", *item["words"]) for item in self.expected)

    def test_wire_shape_all_exports_and_check(self):
        raw = cases.encode_input(self.records)
        parsed = cases.parse_input(raw)
        self.assertEqual(len(raw), 22296)
        self.assertEqual(len(parsed["records"]), 64)
        self.assertEqual(parsed["summary_words"][-1], 1023)
        self.assertEqual({r["op"] for r in self.records}, set(range(10)))
        self.assertEqual(cases.FINGERPRINT, 0x00C9882A)
        self.assertEqual(len(cases.check_summary(raw)), 40)
        self.assertEqual(reader.inspect_check(cases.check_summary(raw), self.fixture)["calls"], 64)
        self.assertFalse(self.fixture["native_execution"])

    def test_literal_raw_token_lag_and_event_order(self):
        traces = self.by_label["whole-timeline"]["model_frame_traces"]
        self.assertEqual([t["report"] for t in traces],
                         [[3, 0, 0, 0], [3, 0x80000000, 0x7F812345, 0],
                          [3, 0x80000000, 0xFFC54321, 0]])
        self.assertEqual([t["acknowledgements"] for t in traces],
                         [[0x80000000, 0x7F812345], [0x80000000, 0xFFC54321], [0x40000000, 0x7FC12345]])
        self.assertEqual(self.after("whole-timeline")[5:13],
                         [0x40000000, 0x7FC12345, 0x40000000, 0x7FC12345,
                          3, 0x80000000, 0xFFC54321, 0])
        self.assertEqual(self.by_label["ordinary-following-one"]["model_frame_traces"][0]["report"],
                         [3, 0x40000000, 0x7FC12345, 0])
        self.assertEqual(self.after("eight-same-frame")[5:9],
                         [0xFF800001, 0x40000000, 0xFF800001, 0x40000000])
        self.assertEqual(self.after("query-events-valid")[5:9],
                         [0x7F812345, 0, 0x7F812345, 0])

    def test_whole_partition_and_empty_equivalence(self):
        whole = self.after("whole-timeline")
        split = self.after("partition-mid-last")
        self.assertEqual(whole[:14], split[:14])
        combined_audio = self.after("partition-first")[15:16] + split[15:17]
        self.assertEqual(whole[15:18], combined_audio)
        self.assertEqual(self.after("ordinary-empty-equivalent"), self.after("events-empty-equivalent"))
        self.assertEqual(self.after("first-last")[5:9], [0x3F800000, 0xFF800001, 0x3F800000, 0xFF800001])

    def test_lifecycle_and_no_mutation_rejections(self):
        for label, expected in zip(self.fixture["case_labels"], self.expected):
            words = expected["words"]
            if expected["status"] or label in ("events-zero-nulls", "ordinary-zero-null"):
                self.assertEqual(words[16:90], words[90:164], label)
        self.assertEqual(self.by_label["invalid-tail"]["status"], 4)
        self.assertEqual(self.by_label["null-state-read"]["status"], 3)
        self.assertEqual(self.by_label["short-read"]["status"], 1)
        self.assertEqual(self.after("reset-preserves-params")[5:13],
                         [0, 0, 0, 0xFFC54321, 0, 0, 0, 0])
        release = self.by_label["release"]["words"]
        self.assertEqual(release[91], 0)
        self.assertEqual(release[16:17] + release[18:90], release[90:91] + release[92:164])

    def test_all_schema_mutants_refused(self):
        mutants = cases.wire_mutants(cases.encode_input(self.records))
        self.assertEqual(len(mutants), 25)
        self.assertEqual(len({label for label, _ in mutants}), len(mutants))
        for label, raw in mutants:
            with self.subTest(label=label), self.assertRaises(ValueError):
                cases.parse_input(raw)

    def test_reader_compares_all_words_and_eof(self):
        raw = self.modeled_stdout()
        result = reader.inspect_stdout(raw, self.fixture)
        self.assertEqual(result["compared_record_words"], 10496)
        self.assertEqual(result["stdout_bytes"], 42008)
        self.assertFalse(result["runtime_evidence"])
        for position in (0, 8, 20, 24, 24 + 13 * 4, 24 + 16 * 4, 24 + 90 * 4, len(raw) - 4):
            changed = bytearray(raw)
            changed[position] ^= 1
            with self.subTest(position=position), self.assertRaises(ValueError):
                reader.inspect_stdout(bytes(changed), self.fixture)
        for broken in (raw[:23], raw[:-4], raw + b"\0", raw + b"\0\0\0\0"):
            with self.assertRaises(ValueError):
                reader.inspect_stdout(broken, self.fixture)

    def test_reader_check_separation_and_fixture_binding(self):
        check = cases.check_summary(cases.encode_input(self.records))
        for broken in (check[:-1], check + b"\0", self.modeled_stdout()[:40]):
            with self.assertRaises(ValueError):
                reader.inspect_check(broken, self.fixture)
        for offset in (8, 16, 28, 36):
            changed = bytearray(check)
            changed[offset] ^= 1
            with self.assertRaises(ValueError):
                reader.inspect_check(bytes(changed), self.fixture)
        altered = copy.deepcopy(self.fixture)
        altered["input_records"][0]["data"]["audio"][1] ^= 1
        with self.assertRaises(ValueError):
            reader.inspect_stdout(self.modeled_stdout(), altered)

    def test_reader_refuses_rebound_out_of_protocol_fixtures(self):
        # Repair each altered input binding and metadata echo. Refusal must be
        # the standalone schema check, not an accidentally stale input hash.
        controls = [
            (12, {"state_mode": 3}, "fixture selector bounds"),
            (12, {"buffer_mode": 5}, "fixture selector bounds"),
            (12, {"event_mode": 6}, "fixture selector bounds"),
            (0, {"state_mode": 1}, "fixture query state mode"),
            (4, {"buffer_mode": 1}, "fixture unused buffer mode"),
            (0, {"buffer_mode": 3}, "fixture state buffer alias"),
            (10, {"buffer_mode": 4}, "fixture event buffer alias"),
            (12, {"event_count": 9}, "fixture event count bound"),
            (12, {"event_mode": 3, "event_count": 5}, "fixture state/query event alias bound"),
            (12, {"event_mode": 5, "event_count": 5}, "fixture state/query event alias bound"),
            (12, {"event_mode": 4, "event_count": 7}, "fixture audio event alias bound"),
            (0, {"event_mode": 1}, "fixture unused events"),
            (0, {"event_count": 1}, "fixture unused events"),
            (12, {"arg0": 19}, "fixture frame bound"),
            (0, {"arg1": 1}, "fixture unused arguments"),
            (11, {"arg0": 1}, "fixture lifecycle arguments"),
            (6, {"arg0": 1}, "fixture setter unused argument"),
        ]
        echo_indices = {"state_mode": 6, "buffer_mode": 7, "event_mode": 8,
                        "arg0": 9, "arg1": 10, "arg2": 11, "event_count": 12}
        for index, changes, reason in controls:
            changed = copy.deepcopy(self.fixture)
            for field, value in changes.items():
                changed["input_records"][index][field] = value
                changed["expected_records"][index]["words"][echo_indices[field]] = value
            encoded = struct.pack("<8s4I", b"C058IN\0\0", 1, 0, 64, 87)
            encoded += b"".join(struct.pack("<87I", *cases.record_words(r)) for r in changed["input_records"])
            changed["input_sha256"] = hashlib.sha256(encoded).hexdigest()
            changed["input_bytes"] = len(encoded)
            self.assertNotEqual(changed["input_sha256"], self.fixture["input_sha256"])
            with self.subTest(changes=changes, index=index), self.assertRaisesRegex(ValueError, reason):
                reader.inspect_stdout(self.modeled_stdout(), changed)


if __name__ == "__main__":
    unittest.main()
