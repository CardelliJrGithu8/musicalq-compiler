"""Twelve finite faults copied from one real C160 capture. No synthesis or DSP calls."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import struct
import types

SOURCES = (
    ('reader', 'c160_keel_reader.py', 17247, '42ac4e830b6be43e280bc2dbdc9f288fb41714656c72026a271c7070d63a564b'),
    ('primitives', 'c158_keel_reader.py', 11789, '72a9d6347cf4aed240f305e2a8be803647292bda1bbc26e38e82df99125d8290'),
)
PLAN_BYTES = 5507
PLAN_SHA = '9ddb5679191789798b55781f568941f04800b5c018ce54d05771d052792274aa'
CAPTURE_BYTES, RECORD_WORDS = 1726912, 12696
CAPTURE_TOTAL_BYTES = 22449852
PROVENANCE_MAX_BYTES = 1024 * 1024
WORD_CASES = (
    ('recall-control-value', 10, 65, 0x3E800000, 0x3F800000,
     'record 10 complete Control after first differing index 1'),
    ('load-success-status', 10, 7, 1, 0,
     'record 10 complete operation/status/decode/current-Native validity first differing index 7'),
    ('load-publication-count', 10, 67, 1, 0,
     'record 10 complete Control after first differing index 3'),
    ('existing-memory-reset', 17, 1221, 0x3E400000, 0x80000000,
     'record 17 complete both-instance Native before first differing index 5'),
    ('duplicate-history-copy', 14, 8943, 0x80000000, 0x3E400000,
     'record 14 complete both-instance Native after first differing index 2579'),
    ('audio-target-stale', 26, 89, 0x3E800000, 0x3F000000,
     'record 26 complete Audio after first differing index 1'),
    ('lane-updates-before-tick', 26, 192, 0x3F000000, 0x3E800000,
     'record 26 complete both-instance Lane first differing index 0'),
    ('load-clears-inbox', 30, 91, 1, 0,
     'record 30 complete Audio after first differing index 3'),
    ('retained-second-point-missing', 31, 193, 0x3F800000, 0x3E800000,
     'record 31 complete both-instance Lane first differing index 1'),
    ('stale-native-marked-current', 10, 10, 0, 1,
     'record 10 complete operation/status/decode/current-Native validity first differing index 10'),
)


def need(ok, reason):
    if not ok:
        raise ValueError('C160 reader controls: ' + reason)


def save(path, raw):
    with path.open('xb') as stream:
        need(stream.write(raw) == len(raw), 'complete exclusive evidence write')


def record(path, value):
    save(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode('utf-8'))


def hex_sha(value):
    return len(value) == 64 and all(ch in '0123456789abcdef' for ch in value)


def load_reader(output):
    script_dir = Path(__file__).resolve().parent
    reader_raw = reader_path = None
    for role, name, size, expected in SOURCES:
        source = script_dir / name
        with source.open('rb') as stream:
            raw = stream.read(size + 1)
        digest = hashlib.sha256(raw).hexdigest()
        save(output / (role + '.source.py'), raw)
        record(output / (role + '-source.json'), {
            'role': role, 'path': str(source), 'retained_bytes': len(raw), 'sha256': digest,
            'expected_bytes': size, 'expected_sha256': expected, 'read_limit_bytes': size + 1,
        })
        need(len(raw) == size and digest == expected, 'qualified ' + role + ' source identity')
        if role == 'reader':
            reader_raw, reader_path = raw, source
    plan_path = script_dir.parent / 'docs/development/C160/READER_CONTROLS_PLAN_01.md'
    with plan_path.open('rb') as stream:
        plan_raw = stream.read(PLAN_BYTES + 1)
    save(output / 'plan.source.md', plan_raw)
    record(output / 'plan-source.json', {
        'path': str(plan_path), 'retained_bytes': len(plan_raw),
        'sha256': hashlib.sha256(plan_raw).hexdigest(), 'expected_bytes': PLAN_BYTES,
        'expected_sha256': PLAN_SHA, 'read_limit_bytes': PLAN_BYTES + 1,
    })
    need(len(plan_raw) == PLAN_BYTES and hashlib.sha256(plan_raw).hexdigest() == PLAN_SHA,
         'frozen twelve-case plan identity')
    need(reader_raw is not None and reader_path is not None, 'fixed reader binding')
    reader = types.ModuleType('c160_actual_capture_control_reader')
    reader.__file__ = str(reader_path)
    exec(compile(reader_raw, str(reader_path), 'exec'), reader.__dict__)
    return reader


def inspect(reader, raw):
    try:
        verdict = reader.read_capture(raw)
    except Exception as error:
        return {'accepted': False, 'exception_type': type(error).__name__, 'error': str(error)}
    return {'accepted': True, 'verdict': verdict}


def base(sequence):
    return 256 + (sequence - 1) * RECORD_WORDS * 4


def word_mutation(raw, case, folder):
    name, sequence, relative, planned, replacement, error = case
    offset = base(sequence) + relative * 4
    original = struct.unpack_from('<I', raw, offset)[0]
    record(folder / 'original.json', {
        'name': name, 'sequence': sequence, 'record_word': relative,
        'absolute_word': offset // 4, 'byte_offset': offset,
        'actual_original_u32': original, 'required_original_u32': planned,
        'replacement_u32': replacement,
    })
    need(original == planned, 'planned literal original: ' + name)
    mutant = bytearray(raw)
    struct.pack_into('<I', mutant, offset, replacement)
    return bytes(mutant), [{'record': sequence, 'record_word': relative,
                            'word_index': offset // 4, 'byte_offset': offset,
                            'before_u32': original, 'after_u32': replacement}], error


def version_mutation(raw, folder):
    saved_start, future_start = base(3), base(7)
    saved_size, saved_role = struct.unpack_from('<2I', raw, saved_start + 13 * 4)
    future_size, future_role = struct.unpack_from('<2I', raw, future_start + 13 * 4)
    record(folder / 'blob-fields.json', {
        'saved_record': 3, 'future_record': 7, 'saved_size': saved_size, 'future_size': future_size,
        'saved_role': saved_role, 'future_role': future_role, 'required_saved_role': 1,
        'required_future_role': 3, 'maximum_inline_blob_bytes': 4096,
    })
    need(saved_role == 1 and future_role == 3 and 8 <= saved_size <= 4096 and future_size == saved_size,
         'future mutation actual blob roles/extents')
    saved = raw[saved_start + 11640 * 4:saved_start + 11640 * 4 + saved_size]
    future = raw[future_start + 11640 * 4:future_start + 11640 * 4 + future_size]
    offset = future_start + 11640 * 4 + future_size - 8
    differences = [i for i, (a, b) in enumerate(zip(saved, future)) if a != b]
    original = raw[offset]
    checks = {
        'both_KLST_version1_flags0': saved[:8] == future[:8] == b'KLST\x01\x00\x00\x00',
        'saved_final_version_integer1': saved[-8:] == struct.pack('<q', 1),
        'future_final_version_integer2': future[-8:] == struct.pack('<q', 2),
        'future_equals_saved_with_only_final_version_changed': future == saved[:-8] + struct.pack('<q', 2),
        'sole_changed_byte_at_version_low_byte': differences == [future_size - 8],
        'original_version_low_byte2': original == 2,
    }
    record(folder / 'original.json', {
        'name': 'future-version-change-lost', 'saved_sha256': hashlib.sha256(saved).hexdigest(),
        'future_sha256': hashlib.sha256(future).hexdigest(), 'blob_bytes': future_size,
        'inline_byte_index': future_size - 8, 'byte_offset': offset,
        'actual_original_byte': original, 'required_original_byte': 2, 'replacement_byte': 1,
        'differences_between_real_saved_and_future': differences, 'checks': checks,
    })
    need(all(checks.values()), 'future mutation exact actual saved/version relationship')
    mutant = bytearray(raw)
    mutant[offset] = 1
    return bytes(mutant), [{'record': 7, 'blob_byte': future_size - 8, 'byte_offset': offset,
                            'before_byte': original, 'after_byte': 1}], 'record 7 exact canonical future-version change'


def truncate_mutation(raw, folder):
    tail = raw[-4:]
    record(folder / 'original.json', {
        'name': 'truncated-capture', 'required_baseline_bytes': CAPTURE_BYTES,
        'actual_baseline_bytes': len(raw), 'required_final_word': 0,
        'actual_final_word': struct.unpack('<I', tail)[0], 'removed_hex': tail.hex(),
    })
    need(len(raw) == CAPTURE_BYTES and tail == bytes(4), 'planned final summary word before truncation')
    return raw[:-4], [{'operation': 'remove-final-four-bytes', 'byte_offset': len(raw) - 4,
                       'removed_hex': tail.hex()}], 'exact complete capture extent'


def run(args):
    output = args.output
    need(output.is_absolute(), 'absolute fresh output directory')
    output.mkdir()
    phase, current, completed = 'request', None, []
    try:
        record(output / 'request.json', {
            'capture': str(args.capture), 'expected_capture_sha256': args.capture_sha256,
            'native_provenance': str(args.provenance), 'expected_provenance_sha256': args.provenance_sha256,
            'qualified_sources': SOURCES, 'plan_bytes': PLAN_BYTES, 'plan_sha256': PLAN_SHA,
            'controls': 12, 'capture_bytes_total_expected': CAPTURE_TOTAL_BYTES,
            'native_execution': False, 'synthesis': False, 'fault_scope': 'copied actual capture bytes only',
            'runtime_admission_and_actual_capture_origin_require_external_review': True,
        })
        need(args.capture.is_absolute() and args.provenance.is_absolute(), 'absolute actual input paths')
        need(hex_sha(args.capture_sha256) and hex_sha(args.provenance_sha256),
             'externally expected lowercase input SHA256 values')
        phase = 'qualified-reader-sources'
        reader = load_reader(output)
        phase = 'external-native-provenance-identity'
        with args.provenance.open('rb') as stream:
            provenance = stream.read(PROVENANCE_MAX_BYTES + 1)
        provenance_digest = hashlib.sha256(provenance).hexdigest()
        record(output / 'provenance-input.json', {
            'path': str(args.provenance), 'observed_bytes': len(provenance), 'sha256': provenance_digest,
            'expected_sha256': args.provenance_sha256, 'read_limit_bytes': PROVENANCE_MAX_BYTES + 1,
            'larger_inputs_hash_only_the_bounded_prefix_and_refuse': True,
            'opaque_identity_only_not_independent_runtime_admission': True,
        })
        need(0 < len(provenance) <= PROVENANCE_MAX_BYTES and provenance_digest == args.provenance_sha256,
             'external Native provenance identity')
        phase = 'actual-baseline-input'
        with args.capture.open('rb') as stream:
            raw = stream.read(CAPTURE_BYTES + 1)
        digest = hashlib.sha256(raw).hexdigest()
        save(output / 'baseline.bin', raw)
        record(output / 'baseline-input.json', {
            'path': str(args.capture), 'retained_bytes': len(raw), 'sha256': digest,
            'expected_bytes': CAPTURE_BYTES, 'expected_sha256': args.capture_sha256,
            'read_limit_bytes': CAPTURE_BYTES + 1, 'oversized_inputs_retain_only_bounded_prefix': True,
        })
        need(len(raw) == CAPTURE_BYTES and digest == args.capture_sha256, 'external actual capture binding')
        phase = 'actual-baseline-reader'
        baseline = inspect(reader, raw)
        record(output / 'baseline-verdict.json', baseline)
        need(baseline['accepted'] and isinstance(baseline.get('verdict'), dict) and
             baseline['verdict'].get('status') == 'C160_FINITE_RECALL_CAPTURE_ACCEPTED',
             'actual baseline accepted')
        capture_bytes = len(raw)
        cases = [(case[0], case) for case in WORD_CASES]
        cases += [('future-version-change-lost', None), ('truncated-capture', None)]
        for name, case in cases:
            phase, current = 'actual-original-precondition', name
            folder = output / name
            folder.mkdir()
            if case is not None:
                mutant, edits, error = word_mutation(raw, case, folder)
            elif name == 'future-version-change-lost':
                mutant, edits, error = version_mutation(raw, folder)
            else:
                mutant, edits, error = truncate_mutation(raw, folder)
            expected = 'C160 capture refused: ' + error
            phase = 'copied-mutation-evidence'
            save(folder / 'capture.bin', mutant)
            record(folder / 'mutation.json', {
                'name': name, 'basis_sha256': digest, 'bytes': len(mutant),
                'sha256': hashlib.sha256(mutant).hexdigest(), 'edits': edits,
                'expected_exception_type': 'ValueError', 'expected_error': expected,
                'mutant_hash_is_not_a_reader_refusal_gate': True, 'machine_code_mutation': False,
            })
            phase = 'copied-mutation-reader'
            verdict = inspect(reader, mutant)
            record(folder / 'verdict.json', verdict)
            need(mutant != raw, 'causal mutation differs: ' + name)
            need(not verdict['accepted'] and verdict.get('exception_type') == 'ValueError' and
                 verdict.get('error') == expected, 'exact intended reader refusal: ' + name)
            capture_bytes += len(mutant)
            completed.append({'name': name, 'expected_error': expected, 'capture_bytes': len(mutant),
                              'verdict': name + '/verdict.json'})
        phase, current = 'baseline-after-readback', None
        with args.capture.open('rb') as stream:
            after = stream.read(CAPTURE_BYTES + 1)
        record(output / 'baseline-after.json', {
            'path': str(args.capture), 'observed_bytes': len(after),
            'sha256': hashlib.sha256(after).hexdigest(), 'expected_sha256': digest,
            'equals_original_accepted_bytes': after == raw,
        })
        need(after == raw and hashlib.sha256(after).hexdigest() == args.capture_sha256,
             'original accepted external capture unchanged')
        phase = 'summary'
        need(len(completed) == 12 and capture_bytes == CAPTURE_TOTAL_BYTES, 'finite control/capture byte census')
        summary = {
            'schema': 'C160-actual-capture-reader-controls-v1', 'status': 'PASSED',
            'basis': 'external-SHA actual capture and opaque externally reviewed Native provenance',
            'capture_bytes': len(raw), 'capture_sha256': digest, 'capture_files': 13,
            'all_capture_bytes': capture_bytes, 'provenance_sha256': provenance_digest,
            'baseline_accepted': True, 'original_capture_unchanged': True,
            'controls': completed, 'controls_refused_as_intended': len(completed),
            'qualified_sources': SOURCES, 'plan_sha256': PLAN_SHA,
            'native_execution': False, 'synthesis': False, 'execution_authority': False,
            'fault_scope': 'copied capture faults, not machine-code changes or a new arithmetic proof',
            'no_compiler_qualifier_SDK_codec_subprocess_Host_or_DLL_loader_calls': True,
        }
        record(output / 'summary.json', summary)
        print(json.dumps({'status': 'PASSED', 'controls': len(completed), 'capture_sha256': digest,
                          'all_capture_bytes': capture_bytes, 'native_execution': False}, sort_keys=True), flush=True)
    except BaseException as error:
        record(output / 'FAILED.json', {
            'status': 'FAILED', 'phase': phase, 'current_control': current,
            'exception_type': type(error).__name__, 'error': str(error), 'completed_controls': completed,
            'native_execution': False, 'synthesis': False,
        })
        raise


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('capture_sha256')
    parser.add_argument('provenance', type=Path)
    parser.add_argument('provenance_sha256')
    parser.add_argument('output', type=Path)
    run(parser.parse_args())
