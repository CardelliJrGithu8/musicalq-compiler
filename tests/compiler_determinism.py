"""C027 independent retained-gate sensitivity controls; no native child execution.

Every mutation uses newly constructed in-memory bytes. Historical and campaign
artifacts are never opened or modified. Root must freeze before running this file.
"""
from __future__ import annotations

from copy import deepcopy
import json
from pathlib import Path
import struct
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import validate_c027 as reader


def object_bytes(timestamp=0):
    """Two ordinary sections, one real relocation and one auxiliary symbol."""
    data = bytes.fromhex("00000000909090c3")
    strings = b"mq_tick_v1\0.long-data\0"
    string_table = struct.pack("<I", 4 + len(strings)) + strings
    header = struct.pack("<HHIIIHH", 0x8664, 2, timestamp, 118, 3, 0, 0)
    text = struct.pack("<8sIIIIIIHHI", b".text", 0, 0, len(data), 100, 108, 0, 1, 0, 0x60500020)
    empty = struct.pack("<8sIIIIIIHHI", b"/15", 0, 0, 0, 108, 0, 0, 0, 0, 0xC0300040)
    relocation = struct.pack("<IIH", 0, 0, 4)
    external = struct.pack("<8sIhHBB", struct.pack("<II", 0, 4), 0, 1, 0x20, 2, 0)
    section = struct.pack("<8sIhHBB", b".text", 0, 1, 0, 3, 1)
    auxiliary = struct.pack("<IHHIhBBH", len(data), 1, 0, 0, 1, 0, 0, 0)
    return header + text + empty + data + relocation + external + section + auxiliary + string_table


def changed(data, offset, replacement):
    result = bytearray(data)
    result[offset:offset + len(replacement)] = replacement
    return bytes(result)


def wave(words):
    return (b"RIFF" + struct.pack("<I", 1956) + b"WAVEfmt " +
        struct.pack("<IHHIIHH", 16, 3, 1, 48000, 192000, 4, 32) + b"data" +
        struct.pack("<I", 1920) + struct.pack("<480I", *words))


class CompilerDeterminismControls(unittest.TestCase):
    def setUp(self):
        self.current = object_bytes()
        self.historical = object_bytes(0x6ABCDEF1)

    def refuses(self, current=None, historical=None):
        with self.assertRaises(reader.InvalidEvidence):
            reader.timestamp_witness(self.current if current is None else current,
                                     self.historical if historical is None else historical)

    def test_valid_timestamp_only_witness_parses_code_relocations_symbols(self):
        result = reader.timestamp_witness(self.current, self.historical)
        self.assertEqual(result["bytes"], len(self.current))
        self.assertEqual(result["current_timestamp"], 0)
        self.assertEqual(result["historical_timestamp"], 0x6ABCDEF1)
        facts = reader.coff_facts(self.current)
        self.assertEqual(facts["section_table"][0]["raw_data"], "00000000909090c3")
        self.assertEqual(facts["section_table"][0]["relocations"], [{"address": 0, "symbol_index": 0, "type": 4}])
        self.assertEqual(facts["section_table"][1]["name"], ".long-data")
        self.assertEqual(facts["symbol_table"][0]["name"], "mq_tick_v1")
        self.assertEqual(len(facts["symbol_table"][1]["auxiliary"]), 1)

    def test_changed_offsets_and_raw_byte_values_are_exact(self):
        result = reader.timestamp_witness(self.current, self.historical)
        self.assertEqual(result["changed_bytes"], [
            {"offset": 4, "historical": 0xF1, "current": 0},
            {"offset": 5, "historical": 0xDE, "current": 0},
            {"offset": 6, "historical": 0xBC, "current": 0},
            {"offset": 7, "historical": 0x6A, "current": 0}])

    def test_new_nonzero_timestamp_refuses(self):
        self.refuses(object_bytes(1))

    def test_historical_zero_timestamp_refuses_intentional_difference_claim(self):
        self.refuses(historical=self.current)

    def test_machine_bigobj_and_optional_header_refuse(self):
        for offset, value in ((0, b"\x4c\x01"), (0, b"\0\0\xff\xff"), (16, b"\x01\0")):
            with self.subTest(offset=offset, value=value.hex()):
                self.refuses(changed(self.current, offset, value))

    def test_changed_code_byte_and_missing_object_option_refuse(self):
        self.refuses(changed(self.current, 104, b"\x91"))
        stem = ROOT / "synthetic-only" / "llvm"
        common = ["--target=" + reader.HOST, "-march=x86-64", "-ffp-contract=off", "-O0", "-x", "ir"]
        rows = [["--version"], common + ["-mno-incremental-linker-compatible", "-c", str(stem.with_suffix(".ll")),
            "-o", str(stem.with_suffix(".obj"))], common + ["-S", "-emit-llvm", str(stem.with_suffix(".ll")),
            "-o", str(stem.with_suffix(".optimized.ll"))]]
        def log(values):
            return "\n".join(str(reader.LLVM_BIN / "clang.exe") + " " + json.dumps(row) +
                             "\nstatus=exit code: 0" for row in values).encode()
        self.assertEqual(reader.llvm_arguments(log(rows), stem, 0), rows)
        for where in (1, 2):
            mutated = deepcopy(rows)
            if where == 1:
                mutated[1].remove("-mno-incremental-linker-compatible")
            else:
                mutated[2].insert(6, "-mno-incremental-linker-compatible")
            with self.subTest(where=where), self.assertRaises(reader.InvalidEvidence):
                reader.llvm_arguments(log(mutated), stem, 0)

    def test_changed_valid_section_characteristics_refuses(self):
        self.refuses(changed(self.current, 56, struct.pack("<I", 0x60600020)))

    def test_changed_valid_relocation_address_refuses(self):
        self.refuses(changed(self.current, 108, struct.pack("<I", 4)))

    def test_changed_valid_relocation_primary_symbol_refuses(self):
        self.refuses(changed(self.current, 112, struct.pack("<I", 1)))

    def test_relocation_auxiliary_outside_width_and_type_refuse(self):
        for offset, value in ((112, struct.pack("<I", 2)), (112, struct.pack("<I", 99)),
                              (108, struct.pack("<I", 6)), (116, struct.pack("<H", 13))):
            with self.subTest(offset=offset, value=value.hex()):
                self.refuses(changed(self.current, offset, value))

    def test_changed_valid_defined_symbol_value_refuses(self):
        self.refuses(changed(self.current, 126, struct.pack("<I", 4)))

    def test_changed_auxiliary_symbol_byte_refuses(self):
        self.refuses(changed(self.current, 154 + 8, b"\x01"))

    def test_changed_valid_string_table_name_refuses(self):
        self.refuses(changed(self.current, 176, b"n"))

    def test_extra_extent_and_truncated_tables_refuse(self):
        for data in (self.current + b"\0", self.current[:-1], self.current[:100], self.current[:19]):
            with self.subTest(bytes=len(data)):
                self.refuses(data)

    def test_overlapping_tables_bad_string_and_auxiliary_extent_refuse(self):
        for offset, value in ((40, struct.pack("<I", 118)), (44, struct.pack("<I", 100)),
                              (122, struct.pack("<I", 999)), (153, b"\x03"),
                              (self.current.__len__() - 1, b"X"), (56, struct.pack("<I", 0x61500020))):
            with self.subTest(offset=offset, value=value.hex()):
                self.refuses(changed(self.current, offset, value))

    def test_changed_plan_complete_raw_gate_refuses(self):
        self.assertEqual(reader.exact_bytes(b"Plan\n", b"Plan\n", "Plan"), reader.sha256(b"Plan\n").hexdigest())
        with self.assertRaises(reader.InvalidEvidence):
            reader.exact_bytes(b"Plan!\n", b"Plan\n", "Plan")

    def test_changed_descriptor_complete_raw_gate_refuses(self):
        with self.assertRaises(reader.InvalidEvidence):
            reader.exact_bytes(b"\0\0\0\x01", b"\0\0\0\0", "descriptor")

    def test_changed_dll_complete_raw_gate_refuses(self):
        with self.assertRaises(reader.InvalidEvidence):
            reader.exact_bytes(b"MZ\0\1", b"MZ\0\0", "DLL")

    def test_pulse_literal_words_wrong_sample_and_nonfinite_refuse(self):
        words = [0x3E800000 if (i // 32) % 2 == 0 else 0xBE800000 for i in range(480)]
        self.assertEqual(reader.wav_words_bytes(wave(words), "pulse"), words)
        for word in (0x3E800001, 0x7FC00000):
            mutated = deepcopy(words); mutated[32] = word
            with self.subTest(word=word), self.assertRaises(reader.InvalidEvidence):
                reader.wav_words_bytes(wave(mutated), "pulse")
        for fixture in ("gain", "memory", "poly"):
            self.assertEqual(reader.wav_words_bytes(wave([0] * 480), fixture), [0] * 480)
            with self.subTest(fixture=fixture), self.assertRaises(reader.InvalidEvidence):
                reader.wav_words_bytes(wave([0x80000000] * 480), fixture)

    def test_steps_literal_words_and_wav_header_extent_refuse(self):
        words = list(reader.STEPS) * 60
        self.assertEqual(reader.wav_words_bytes(wave(words), "steps"), words)
        mutated = deepcopy(words); mutated[479] ^= 1
        for data in (wave(mutated), changed(wave(words), 24, struct.pack("<I", 44100)), wave(words) + b"\0"):
            with self.subTest(bytes=len(data)), self.assertRaises(reader.InvalidEvidence):
                reader.wav_words_bytes(data, "steps")


def main():
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(CompilerDeterminismControls)
    names = [test.id() for test in suite]
    result = unittest.TextTestRunner(stream=sys.stderr, verbosity=2).run(suite)
    passed = result.wasSuccessful() and not result.skipped
    print(json.dumps({"schema": 1, "status": "C027_DETERMINISM_CONTROLS_PASS" if passed else "C027_DETERMINISM_CONTROLS_FAIL",
        "tests_run": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
        "skips": len(result.skipped), "control_names": names}, sort_keys=True))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
