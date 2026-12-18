"""Ten bounded C072 wire controls; models only, never host/DSP execution."""
import copy
import hashlib
import struct
import unittest

import c072_public_cases as cases
import c072_public_reader as reader


class C072WireControls(unittest.TestCase):
    def setUp(self):
        self.hand = cases.construct("hand")
        self.input = cases.encode_input(self.hand["records"])

    @staticmethod
    def change(raw, offset, value):
        changed = bytearray(raw)
        struct.pack_into("<I", changed, offset, value)
        return bytes(changed)

    @staticmethod
    def input_offset(record, field):
        return 24 + record * 16720 + cases.FIELDS.index(field) * 4

    @staticmethod
    def output_offset(record, word):
        return 24 + record * 33396 + word * 4

    def test_hand_literal_sizes_and_all_ten_check_words(self):
        self.assertEqual(len(self.input), 66904)
        literal = [1, 1, 4, 4180, 8349, 4160, 8, 531, 3, 4096]
        self.assertEqual(cases.parse_input(self.input)["summary_words"], literal)
        check = struct.pack("<8s10I", b"C072CHK\0", *literal)
        self.assertEqual(cases.check_summary(self.input), check)
        inspected = reader.inspect_check(check, self.input)
        self.assertEqual(inspected["summary_words"], literal)
        self.assertFalse(inspected["execution_authority"])
        self.assertEqual(self.hand["records"][1]["arg2"], 0x473B8000)
        self.assertEqual(cases.parse_input(self.input)["records"][2]["data"]["events"][1:4], (0xA5A5A5A5,) * 3)

    def test_alias_boundaries_all_operations_and_sentinel_are_parser_data(self):
        fixture = cases.construct("aliases")
        raw = cases.encode_input(fixture["records"])
        parsed = cases.parse_input(raw)
        self.assertEqual({row["op"] for row in parsed["records"]}, set(range(10)))
        self.assertEqual(parsed["summary_words"][7:9], [1023, 3])
        self.assertEqual(reader.inspect_check(cases.check_summary(raw), raw)["calls"], len(fixture["records"]))
        state_alias = [r for r in parsed["records"] if r["buffer_mode"] == 3 and r["op"] == 4]
        event_alias = [r for r in parsed["records"] if r["buffer_mode"] == 4]
        self.assertEqual([r["arg0"] for r in state_alias], [12])
        self.assertTrue(all(r["arg0"] == 24 for r in event_alias))
        self.assertEqual(len([r for r in parsed["records"] if r["event_count"] == 4097]), 2)
        self.assertTrue(any(r["event_mode"] == 4 and r["event_count"] == 8 and r["arg0"] == 4096 for r in parsed["records"]))
        # Physical EVENTS is output here; immutable event input is in AUDIO.
        modeled = cases.modeled_fixture()
        modeled["records"][2].update(arg0=12, buffer_mode=4, event_mode=4)
        modeled["expected_results"][2]["patches"] = {
            "state0": [[1, 1, 0x30000003]], "events": [[1, 12, 0]]}
        input_bytes = cases.encode_input(modeled["records"])
        output = cases.modeled_stdout(modeled)
        self.assertEqual(reader.inspect_stdout(output, input_bytes, output)["modeled_compared_record_words"], 33396)
        # Rebind expected bytes: these are physical-extent obligations.
        tail = self.change(output, self.output_offset(2, 4183 + 4126 + 13), 0)
        with self.assertRaisesRegex(ValueError, "process output extent events"):
            reader.inspect_stdout(tail, input_bytes, tail)
        audio = self.change(output, self.output_offset(2, 4183 + 28 + 1), 0)
        with self.assertRaisesRegex(ValueError, "process output extent audio"):
            reader.inspect_stdout(audio, input_bytes, audio)
        overlap = copy.deepcopy(modeled)
        overlap["records"][2]["event_mode"] = 0
        overlap_input = cases.encode_input(overlap["records"])
        overlap_output = cases.modeled_stdout(overlap)
        with self.assertRaisesRegex(ValueError, "selected event input mutation"):
            reader.inspect_stdout(overlap_output, overlap_input, overlap_output)

    def test_one_maximum_input_exact_upper_totals(self):
        raw = cases.encode_input(cases.construct("maximum")["records"])
        self.assertEqual(len(raw), 2140184)
        literal = [1, 1, 128, 4180, 8349, 524288, 1024, 512, 3, 4096]
        self.assertEqual(cases.parse_input(raw)["summary_words"], literal)
        self.assertEqual(reader.inspect_check(struct.pack("<8s10I", b"C072CHK\0", *literal), raw)["summary_words"], literal)
        self.assertEqual(24 + 128 * 8349 * 4, 4274712)
        # Deliberately do not construct maximum-size normal output mutants.

    def test_twenty_nine_small_input_controls_both_independent_parsers_refuse(self):
        mutants = cases.wire_mutants(self.input)
        self.assertEqual(len(mutants), 29)
        self.assertEqual(len({label for label, _ in mutants}), 29)
        self.assertEqual(len({hashlib.sha256(raw).hexdigest() for _, raw in mutants}), 29)
        check = cases.check_summary(self.input)
        for label, raw in mutants:
            with self.subTest(label=label):
                self.assertLessEqual(len(raw), 66905)
                with self.assertRaises(ValueError):
                    cases.parse_input(raw)
                with self.assertRaises(ValueError):
                    reader.inspect_check(check, raw)

    def test_unused_metadata_and_all_five_guard_pairs(self):
        controls = [(0, "arg1", 1), (0, "arg2", 1), (0, "reserved1", 1),
                    (3, "event_mode", 1), (3, "event_count", 1),
                    (0, "op", 2), (0, "op", 3), (0, "buffer_mode", 3)]
        check = cases.check_summary(self.input)
        for index, field, value in controls:
            raw = self.change(self.input, self.input_offset(index, field), value)
            with self.subTest(field=field, index=index):
                with self.assertRaises(ValueError):
                    cases.parse_input(raw)
                with self.assertRaises(ValueError):
                    reader.inspect_check(check, raw)
        at = 14
        for name, size in cases.ARRAYS:
            for word in (at, at + size - 1):
                broken = self.change(self.input, 24 + word * 4, 0)
                with self.subTest(array=name, word=word), self.assertRaises(ValueError):
                    reader.inspect_check(check, broken)
            at += size

    def test_synthetic_normal_full_words_and_false_authority(self):
        fixture = cases.modeled_fixture()
        raw = cases.modeled_stdout(fixture)
        self.assertEqual(len(raw), 133608)
        result = reader.inspect_stdout(raw, self.input, raw)
        self.assertEqual(result["modeled_calls"], 4)
        self.assertEqual(result["modeled_compared_record_words"], 33396)
        self.assertEqual(result["modeled_event_records"], 8)
        self.assertTrue(result["modeled_only"])
        self.assertFalse(result["runtime_evidence"])
        self.assertFalse(result["native_execution"])
        self.assertFalse(result["execution_authority"])
        structural = reader.inspect_stdout(raw, self.input)
        self.assertEqual(structural["modeled_compared_record_words"], 0)
        self.assertEqual(structural["modeled_inspected_record_words"], 33396)
        self.assertEqual(fixture["semantic_profile"], "synthetic-transport-only-no-DSP-oracle")

    def test_reader_changed_words_and_exact_eof(self):
        raw = cases.modeled_stdout()
        # Metadata, both banks, array boundaries and final guard.
        words = (0, 2, 3, 13, 16, 17, 31, 45, 4142, 4143, 4169, 4183, 4197, 4211, 8308, 8309, 8335, 8348)
        for word in words:
            offset = self.output_offset(2, word)
            value = struct.unpack_from("<I", raw, offset)[0] ^ 1
            changed = self.change(raw, offset, value)
            with self.subTest(word=word), self.assertRaises(ValueError):
                reader.inspect_stdout(changed, self.input, raw)
        # An arbitrary audio value is structurally legal. Exact comparison,
        # not a metadata/guard rule, must catch both ends of the active arena.
        for word in (4212, 8307):
            changed = self.change(raw, self.output_offset(2, word), 1)
            self.assertEqual(reader.inspect_stdout(changed, self.input)["modeled_compared_record_words"], 0)
            with self.subTest(audio_word=word), self.assertRaisesRegex(ValueError, "case 3 word " + str(word) + ":"):
                reader.inspect_stdout(changed, self.input, raw)
        tail = self.change(raw, self.output_offset(3, 4183 + 28 + 65), 0)
        with self.assertRaisesRegex(ValueError, "process output extent audio"):
            reader.inspect_stdout(tail, self.input, tail)
        for changed in (raw[:23], raw[:-1], raw + b"\0"):
            with self.assertRaises(ValueError):
                reader.inspect_stdout(changed, self.input, raw)

    def test_peer_input_is_ignored_and_carry_is_physically_checked(self):
        raw = cases.modeled_stdout()
        # Rebind the modeled target too: these must fail structural ownership,
        # not merely comparison against an unchanged expected byte string.
        controls = [(0, 17 + 14 + 1, 0x20000001, "selected reset/peer carry"),
                    (0, 4183 + 14 + 1, 0xDEADBEEF, "peer state changed"),
                    (1, 17 + 1, 0x10000002, "selected reset/peer carry"),
                    (2, 17 + 14 + 1, 0x20000003, "selected reset/peer carry")]
        for index, word, value, reason in controls:
            changed = self.change(raw, self.output_offset(index, word), value)
            with self.subTest(record=index, word=word), self.assertRaisesRegex(ValueError, reason):
                reader.inspect_stdout(changed, self.input, changed)

    def test_rejection_and_zero_mutation_are_refused_without_stale_target(self):
        rejected = cases.modeled_fixture()
        rejected["expected_results"][0] = {"status": 1, "patches": {}}
        raw = cases.modeled_stdout(rejected)
        reader.inspect_stdout(raw, self.input, raw)
        changed = self.change(raw, self.output_offset(0, 4183 + 4152 + 1), 0)
        with self.assertRaisesRegex(ValueError, "rejection/zero mutation"):
            reader.inspect_stdout(changed, self.input, changed)
        zero = copy.deepcopy(cases.modeled_fixture())
        zero["records"][2].update(arg0=0, event_count=0)
        zero["expected_results"][2] = {"status": 0, "patches": {}}
        input_bytes = cases.encode_input(zero["records"])
        raw = cases.modeled_stdout(zero)
        reader.inspect_stdout(raw, input_bytes, raw)
        changed = self.change(raw, self.output_offset(2, 4183 + 28 + 1), 0)
        with self.assertRaisesRegex(ValueError, "rejection/zero mutation"):
            reader.inspect_stdout(changed, input_bytes, changed)

    def test_check_mode_separation_and_every_summary_word(self):
        check = cases.check_summary(self.input)
        for index in range(10):
            offset = 8 + index * 4
            changed = self.change(check, offset, struct.unpack_from("<I", check, offset)[0] ^ 1)
            with self.subTest(index=index), self.assertRaises(ValueError):
                reader.inspect_check(changed, self.input)
        for bad in (check[:-1], check + b"\0", b"C058CHK\0" + check[8:], cases.modeled_stdout()[:48]):
            with self.assertRaises(ValueError):
                reader.inspect_check(bad, self.input)
        with self.assertRaises(ValueError):
            reader.inspect_stdout(check, self.input)


if __name__ == "__main__":
    unittest.main()
