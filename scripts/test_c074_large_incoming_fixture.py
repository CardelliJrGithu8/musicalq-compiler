"""Six retained-fixture controls; no fixture generation or native API at import.

Root builds once, then supplies C074_FIXTURE_ROOT/C074_TEST_ARTIFACT_ROOT.
Tests inspect that one retained package and retain only compact observations.
"""
from hashlib import sha256
import importlib
import importlib.util
import json
import os
from pathlib import Path
import struct
import sys
import unittest

import c074_large_incoming_fixture as fixture_builder


ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
READER_PATH = ROOT / 'scripts/c072_public_reader.py'
READER_SHA256 = '177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28'
SOURCE = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
CONTRACT = 'c142367f2043da0293469c24e30d27636f71a01a652b1676c85335c203322b95'
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
SLACK = (0xA5A50001, 0xA5A50002)
OLD_REPORT = [0x12345678, 0x87654321, 0x80000000, 0x13579BDF]
TEST_METHODS = 6
WORD_CONTROL_COUNT = 6
METADATA_REFUSAL_COUNT = 4
FIELDS = ('id', 'op', 'reset_state', 'state_mode', 'buffer_mode', 'event_mode',
          'arg0', 'arg1', 'arg2', 'event_count', 'caller_mxcsr', 'reserved0', 'reserved1', 'instance')


def _reader():
    if not sys.dont_write_bytecode or sha256(READER_PATH.read_bytes()).hexdigest() != READER_SHA256:
        raise ValueError('C074 tests require -B and physical reader pin')
    name, previous = READER_PATH.stem, list(sys.path)
    try:
        sys.path.insert(0, str(READER_PATH.parent))
        if name in sys.modules and Path(sys.modules[name].__file__).resolve() != READER_PATH.resolve():
            raise ValueError('C074 test cached reader origin')
        spec = importlib.util.find_spec(name)
        if spec is None or spec.origin is None or Path(spec.origin).resolve() != READER_PATH.resolve():
            raise ValueError('C074 test normal reader origin')
        module = importlib.import_module(name)
        if Path(module.__file__).resolve() != READER_PATH.resolve():
            raise ValueError('C074 test loaded reader origin')
        return module
    finally:
        sys.path[:] = previous


def _prefix(raw, count, stride):
    value = bytearray(raw[:24 + count * stride * 4])
    struct.pack_into('<I', value, 16, count)
    return bytes(value)


class TestC074LargeIncomingFixture(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.package = Path(os.environ['C074_FIXTURE_ROOT'])
        cls.artifacts = Path(os.environ['C074_TEST_ARTIFACT_ROOT'])
        if not cls.package.is_absolute() or not cls.artifacts.is_absolute():
            raise ValueError('C074 tests require explicit absolute retained roots')
        cases_raw = (cls.package / 'cases.json').read_bytes()
        if len(cases_raw) > 1024 * 1024:
            raise ValueError('C074 compact case metadata bound')
        cls.fixture = json.loads(cases_raw)
        cls.input = (cls.package / 'incoming-large.bin').read_bytes()
        cls.output = (cls.package / 'expected-stdout.bin').read_bytes()
        cls.check = (cls.package / 'expected-check.bin').read_bytes()
        if (len(cls.input), len(cls.output), len(cls.check)) != (2106744, 4207920, 48):
            raise ValueError('C074 retained fixture exact sizes')
        cls.reader = _reader()

    def save(self, name, value):
        self.artifacts.mkdir(parents=True, exist_ok=True)
        value = {'modeled_only': True, 'native_execution': False, 'runtime_evidence': False, **value}
        with (self.artifacts / name).open('xb') as stream:
            stream.write((json.dumps(value, indent=2, sort_keys=True) + '\n').encode('ascii'))

    def answer(self, ident):
        return struct.unpack_from('<8349I', self.output, 24 + (ident - 1) * 33396)

    def request(self, ident):
        return struct.unpack_from('<4180I', self.input, 24 + (ident - 1) * 16720)

    @staticmethod
    def state(words, bank, after=True):
        at = (4183 if after else 17) + bank * 14 + 1
        return list(words[at:at + 12])

    def test_01_fixed_inventory_and_reader_agreement(self):
        self.assertEqual(struct.unpack_from('<8s4I', self.input), (b'C072IN\0\0', 1, 1, 126, 4180))
        self.assertEqual(struct.unpack_from('<8s4I', self.output), (b'C072OUT\0', 1, 1, 126, 8349))
        self.assertEqual(struct.unpack('<8s10I', self.check),
                         (b'C072CHK\0', 1, 1, 126, 4180, 8349, 37135, 72, 1023, 3, 4096))
        self.assertEqual(self.fixture['source_sha256'], SOURCE)
        self.assertEqual(self.fixture['literal_contract_sha256'], CONTRACT)
        self.assertEqual(self.fixture['fixture_source_sha256'], sha256(Path(fixture_builder.__file__).read_bytes()).hexdigest())
        self.assertEqual(self.fixture['input_sha256'], sha256(self.input).hexdigest())
        self.assertEqual(self.fixture['expected_stdout_sha256'], sha256(self.output).hexdigest())
        self.assertEqual(self.fixture['expected_check_sha256'], sha256(self.check).hexdigest())
        self.assertIs(self.fixture['model_only'], True)
        for key in ('native_execution', 'runtime_evidence', 'execution_authority'):
            self.assertIs(self.fixture[key], False)
        requested = successful = events = operation_mask = bank_mask = largest = 0
        statuses, operations = {}, {}
        for ident in range(1, 127):
            row, answer = self.request(ident), self.answer(ident)
            self.assertEqual(tuple(self.fixture['records'][ident - 1][key] for key in FIELDS), row[:14])
            self.assertEqual((row[0], answer[0], answer[1], answer[16]), (ident, ident, row[1], row[13]))
            self.assertEqual((answer[3], answer[4]), (row[10], row[10]))
            self.assertEqual(answer[13:16], (0, 0, 0))
            if row[1] in (4, 9):
                requested += row[6]
                largest = max(largest, row[6])
                if answer[2] == 0:
                    successful += row[6]
            if row[1] == 9:
                events += row[9]
            operation_mask |= 1 << row[1]
            bank_mask |= 1 << row[13]
            statuses[str(answer[2])] = statuses.get(str(answer[2]), 0) + 1
            operations[str(row[1])] = operations.get(str(row[1]), 0) + 1
        self.assertEqual((requested, successful, events, operation_mask, bank_mask, largest),
                         (37135, 12428, 72, 1023, 3, 4096))
        self.assertEqual(statuses, {'0': 115, '1': 1, '2': 2, '4': 8})
        self.assertEqual(operations, {'0': 1, '1': 15, '2': 2, '3': 2, '4': 10, '5': 1,
                                      '6': 1, '7': 1, '8': 1, '9': 92})
        check_result = self.reader.inspect_check(self.check, self.input)
        result = self.reader.inspect_stdout(self.output, self.input, self.output)
        self.assertEqual(result['modeled_compared_record_words'], 1051974)
        self.save('01-inventory.json', {'counts': [126, requested, successful, events],
                  'statuses': statuses, 'operations': operations, 'reader': result, 'check_reader': check_result})

    def test_02_initial_peer_prefix_and_literal_chunks(self):
        # B has never been selected in record1: its entire backing is poison.
        self.assertEqual(self.state(self.answer(1), 1, False), [POISON] * 12)
        self.assertEqual(self.state(self.answer(1), 1), [POISON] * 12)
        self.assertNotEqual(list(self.request(1)[29:41]), [POISON] * 12)
        self.assertEqual(self.state(self.answer(1), 0, False), [POISON] * 11 + [SLACK[0]])
        self.assertEqual(self.state(self.answer(2), 1, False), [POISON] * 11 + [SLACK[1]])
        prepared64 = [0x41554401, 64, 0x473B8000, 0x00BDCEB3, 0, 0x3F800000, 0x40000000, 0, 0, 0, 0]
        self.assertEqual(self.state(self.answer(1), 0), prepared64 + [SLACK[0]])
        self.assertEqual(self.state(self.answer(2), 1), prepared64 + [SLACK[1]])
        self.assertEqual(self.state(self.answer(3), 1), prepared64[:4] + [1] + prepared64[5:] + [SLACK[1]])
        self.assertEqual(self.answer(3)[17:4183], self.answer(3)[4183:])
        self.assertEqual(self.state(self.answer(4), 0)[4:11],
                         [1, 0x7F812345, 0x40000000, 1, 0x7F812345, 0x40000000, 0])
        self.assertEqual(self.state(self.answer(5), 0)[4:11], [0, 0x7F812345, 0x40000000, 0, 0, 0, 0])
        self.assertEqual(self.state(self.answer(6), 0, False)[4:11], [0, 0x7F812345, 0x40000000, 0, 0, 0, 0])
        self.assertEqual(self.state(self.answer(6), 0)[7:11], [3, 0x7F812345, 0xFFC54321, 0])
        chunk_ids = [15] + list(range(17, 48)) + list(range(49, 81))
        self.assertEqual(len(chunk_ids), 64)
        self.assertEqual(self.fixture['chunk_ids'], chunk_ids)
        self.assertEqual(self.fixture['zero_chunk_ids'], [16, 48, 81])
        reports = []
        for chunk, ident in enumerate(chunk_ids):
            tokens = ([0x7F812345, 0xFFC54321] if chunk == 0 else
                      [1, 0xFFC54321] if chunk < 31 else
                      [1, 0x7FC12345] if chunk == 31 else
                      [0xFF812345, 0x7FC12345] if chunk < 63 else
                      [0xFF812345, 0xFF800000])
            value = self.state(self.answer(ident), 1)
            self.assertEqual(value[4:11], [1, *tokens, 3, *tokens, 0])
            reports.append({'chunk': chunk, 'id': ident, 'report': value[7:11]})
        self.assertEqual(self.state(self.answer(11), 0)[:11], self.state(self.answer(80), 1)[:11])
        self.assertEqual(self.state(self.answer(11), 0)[7:11], [3, 0xFF812345, 0xFF800000, 0])
        for ident in (16, 48, 81):
            self.assertEqual(self.answer(ident)[17:4183], self.answer(ident)[4183:])
        self.save('02-prefix-chunks.json', {'initial_b': self.state(self.answer(1), 1),
                  'visible_report': self.state(self.answer(4), 0)[7:11],
                  'after_reset': self.state(self.answer(5), 0), 'chunk_reports': reports})

    def test_03_raw_quiet_and_late_tail_no_store(self):
        observed = []
        for index, (raw, flag) in enumerate(zip((0, 1, 2, 0x80000000, 0xFFFFFFFF), (1, 3, 3, 3, 3))):
            bank, zero, positive = index % 2, 83 + 3 * index, 84 + 3 * index
            before = self.state(self.answer(zero), bank, False)
            self.assertEqual(before, [0x41554401, 4096, 0x473B8000, 0x00BDCEB3, raw,
                                      0x3F800000, 0x40000000, *OLD_REPORT, SLACK[bank]])
            self.assertEqual(self.answer(zero)[17:4183], self.answer(zero)[4183:])
            result = self.state(self.answer(positive), bank)
            self.assertEqual(result[4:11], [1, 0x3F800000, 0x40000000, flag, 0x3F800000, 0x40000000, 0])
            self.assertEqual(list(self.answer(positive)[4212:8308]), [0] + [POISON] * 4095)
            observed.append({'id': positive, 'bank': bank, 'raw_quiet': raw, 'first_flags': result[7]})
        for bank, ids in ((0, (98, 99, 100)), (1, (103, 104, 105))):
            for ident, last in zip(ids, ((4096, 1, 0xFF800000), (4094, 1, 0xFF800000), (4095, 2, 0xFF800000))):
                self.assertEqual(self.answer(ident)[2], 4)
                self.assertEqual(self.answer(ident)[17:4183], self.answer(ident)[4183:])
                self.assertEqual(self.state(self.answer(ident), bank, False)[4:11],
                                 [0x80000000, 0x3F800000, 0x40000000, *OLD_REPORT])
                self.assertEqual(self.request(ident)[4162:4165], last)
        for ident in (101, 106):
            self.assertEqual(self.answer(ident)[2], 4)
            self.assertEqual(self.answer(ident)[17:4183], self.answer(ident)[4183:])
        self.save('03-raw-and-refusals.json', {'raw_quiet_rows': observed,
                  'late_ids': [98, 99, 100, 103, 104, 105], 'zero_event_ids': [101, 106]})

    def test_04_lifecycle_queries_and_complete_bank_carry(self):
        banks = [[LEFT] + [POISON] * 12 + [RIGHT] for _ in range(2)]
        for ident in range(1, 127):
            source, result = self.request(ident), self.answer(ident)
            bank = source[13]
            if source[2]:
                banks[bank] = list(source[14 + bank * 14:28 + bank * 14])
            self.assertEqual(list(result[17:31]), banks[0])
            self.assertEqual(list(result[31:45]), banks[1])
            after = result[4183:]
            peer = (1 - bank) * 14
            self.assertEqual(list(after[peer:peer + 14]), banks[1 - bank])
            for start, size in ((0, 14), (14, 14), (28, 4098), (4126, 26), (4152, 14)):
                self.assertEqual((after[start], after[start + size - 1]), (LEFT, RIGHT))
            written = source[6] if source[1] in (4, 9) and result[2] == 0 else 0
            self.assertEqual(list(result[4212:8308]), [0] * written + [POISON] * (4096 - written))
            self.assertEqual(result[8309:8335], source[4140:4166])
            if source[1] not in (0, 5, 7, 8):
                self.assertEqual(list(result[8336:8348]), [POISON] * 12)
            self.assertEqual(after[12], SLACK[0])
            self.assertEqual(after[26], POISON if ident == 1 else SLACK[1])
            banks = [list(after[:14]), list(after[14:28])]
        for ident, bank, report in ((111, 0, [1, 0x7F812345, 1, 0]),
                                    (112, 1, [1, 0x3F800000, 0xFFC54321, 0]),
                                    (114, 1, [3, 0x3F800000, 0xFFC54321, 0]),
                                    (117, 0, [1, 0x7F812345, 1, 0]),
                                    (119, 0, [3, 0x7F812345, 1, 0]),
                                    (122, 1, [1, 0x3F800000, 0x40000000, 0])):
            self.assertEqual(self.state(self.answer(ident), bank)[7:11], report)
        self.assertEqual(self.state(self.answer(113), 0)[4:11], [0, 0x7F812345, 1, 0, 0, 0, 0])
        self.assertEqual(self.state(self.answer(116), 1), [0] + self.state(self.answer(116), 1, False)[1:])
        self.assertEqual(self.answer(118)[2], 1)
        self.assertEqual(self.answer(118)[17:4183], self.answer(118)[4183:])
        expected_queries = ([1, 48, 44, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000],
                            [1, 20, 12, 4, 4096], [1, 16, 1, 0, 1, 0],
                            [1, 0x3F800000, 0x40000000, 0])
        for ident, words in zip(range(123, 127), expected_queries):
            self.assertEqual(list(self.answer(ident)[8336:8348]), list(words) + [POISON] * (12 - len(words)))
            self.assertEqual(self.answer(ident)[17:45], self.answer(ident)[4183:4211])
            self.assertEqual(list(self.answer(ident)[4212:8308]), [POISON] * 4096)
        self.save('04-carry-lifecycle-queries.json', {'peer_checked_records': 126,
                  'lifecycle_ids': list(range(107, 123)), 'query_literals': list(expected_queries)})

    def test_05_discriminating_word_controls(self):
        controls = (
            ('visible-first-flag', 4, 4191, 1, 3, True, 'case 4 word 4191'),
            ('chunk31-current-off-token', 47, 4207, 0x7FC12345, 0xFF800000, True, 'case 47 word 4207'),
            ('raw-highbit-first-flag', 93, 4205, 3, 1, True, 'case 93 word 4205'),
            ('selected-call-changes-peer', 4, 4202, 1, 0, False, 'peer state changed'),
            ('short64-output-tail', 6, 4276, POISON, 0, False, 'process output extent audio'),
            ('late-rejection-quiet-store', 98, 4188, 0x80000000, 1, False, 'rejection/zero mutation'),
        )
        observations = []
        for label, ident, word, old, new, structural, fragment in controls:
            input_raw = _prefix(self.input, ident, 4180)
            expected = _prefix(self.output, ident, 8349)
            offset = 24 + (ident - 1) * 33396 + word * 4
            self.assertEqual(struct.unpack_from('<I', expected, offset)[0], old)
            changed = bytearray(expected)
            struct.pack_into('<I', changed, offset, new)
            changed = bytes(changed)
            if structural:
                self.reader.inspect_stdout(changed, input_raw)
            with self.assertRaises(ValueError) as caught:
                self.reader.inspect_stdout(changed, input_raw, expected)
            self.assertIn(fragment, str(caught.exception))
            observations.append({'label': label, 'prefix_records': ident, 'record': ident, 'word': word,
                'byte_offset': offset, 'old': old, 'new': new, 'structurally_accepted': structural,
                'input_prefix_sha256': sha256(input_raw).hexdigest(), 'expected_prefix_sha256': sha256(expected).hexdigest(),
                'changed_prefix_sha256': sha256(changed).hexdigest(), 'refused': True,
                'required_reason_fragment': fragment, 'reason': str(caught.exception)})
        self.assertEqual(len(observations), 6)
        self.save('05-word-controls.json', {'controls': observations, 'count': 6,
                  'full_stream_copies_retained': 0, 'all_controls_synthetic': True})

    def test_06_builder_metadata_and_exclusive_output_refusals(self):
        variants = (('profile', 'semantic_profile', 'C066-old-single-bank', 'schema/profile'),
                    ('successful-count', 'expected_frames', 12427, 'metadata expected_frames'),
                    ('layout', 'public_layout', {'bytes': 48}, 'metadata public_layout'),
                    ('runtime-authority', 'runtime_evidence', True, 'model-only authority'))
        observations = []
        for label, field, value, fragment in variants:
            bad = dict(self.fixture)
            bad[field] = value
            with self.assertRaises(ValueError) as caught:
                fixture_builder.expected_stdout(bad)
            self.assertIn(fragment, str(caught.exception))
            observations.append({'label': label, 'field': field, 'refused': True, 'reason': str(caught.exception)})
        before = {path.name: sha256(path.read_bytes()).hexdigest() for path in self.package.iterdir() if path.is_file()}
        with self.assertRaises(ValueError) as caught:
            fixture_builder.build(self.package)
        self.assertIn('exclusive absent destination', str(caught.exception))
        after = {path.name: sha256(path.read_bytes()).hexdigest() for path in self.package.iterdir() if path.is_file()}
        self.assertEqual(before, after)
        self.assertEqual(set(after), {'cases.json', 'incoming-large.bin', 'expected-stdout.bin', 'expected-check.bin'})
        self.save('06-builder-refusals.json', {'metadata_refusals': observations, 'metadata_count': 4,
                  'exclusive_destination_refused': True, 'exclusive_reason': str(caught.exception),
                  'existing_package_unchanged': before, 'new_package_builds': 0})


if __name__ == '__main__':
    unittest.main()
