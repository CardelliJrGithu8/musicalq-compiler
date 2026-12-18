"""C159 finite actual-capture faults. No synthesis, native compiler or DSP loader."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import struct
import types

SOURCES = (
    ('reader', 'c159_keel_reader.py', 9119, 'a82dd98fe8844084d2c453037735fae28fe37fd7f5ed480e2848a44b4862fcec'),
    ('primitives', 'c158_keel_reader.py', 11789, '72a9d6347cf4aed240f305e2a8be803647292bda1bbc26e38e82df99125d8290'),
)
CAPTURE_BYTES = 1951744
RECORD_WORDS = 7744


def need(ok, reason):
    if not ok:
        raise ValueError('C159 reader controls: ' + reason)


def save(path, raw):
    with path.open('xb') as stream:
        written = stream.write(raw)
        need(written == len(raw), 'complete exclusive evidence write')


def record(path, value):
    save(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode('utf-8'))


def load_reader(output):
    script_dir = Path(__file__).resolve().parent
    reader_raw = None
    reader_path = None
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
    need(reader_raw is not None and reader_path is not None, 'fixed reader binding')
    reader = types.ModuleType('c159_actual_capture_control_reader')
    reader.__file__ = str(reader_path)
    exec(compile(reader_raw, str(reader_path), 'exec'), reader.__dict__)
    return reader


def inspect(reader, raw):
    try:
        verdict = reader.read_capture(raw)
    except Exception as error:
        return {'accepted': False, 'exception_type': type(error).__name__, 'error': str(error)}
    return {'accepted': True, 'verdict': verdict}


def controls(raw):
    def changed(name, sequence, edits, expected):
        mutant = bytearray(raw)
        reached = []
        for offset, mask in edits:
            index = offset if sequence == 0 else 64 + (sequence - 1) * RECORD_WORDS + offset
            before = struct.unpack_from('<I', mutant, index * 4)[0]
            after = before ^ mask
            struct.pack_into('<I', mutant, index * 4, after)
            reached.append({'word_index': index, 'byte_offset': index * 4,
                            'before_u32': before, 'after_u32': after, 'xor_u32': mask})
        return name, bytes(mutant), reached, 'C159 capture refused: ' + expected

    yield changed('query-guard', 0, [(20, 1)], 'complete header first differing index 20')
    yield changed('configured-capacity', 1, [(3122 + 2, 1)], 'record 1 complete native after first differing index 2')
    yield changed('queue-acceptance-mask', 3, [(31, 1)], 'record 3 complete metadata/aliases first differing index 31')
    yield changed('host-sharing-report', 13, [(32, 1)], 'record 13 complete metadata/aliases first differing index 32')
    yield changed('positive-callback-separation', 14, [(35, 1)], 'record 14 complete metadata/aliases first differing index 35')
    yield changed('shared-zero-base-equality', 15, [(34, 1)], 'record 15 complete metadata/aliases first differing index 34')
    yield changed('empty-range-nonoverlap', 15, [(35, 1)], 'record 15 complete metadata/aliases first differing index 35')
    yield changed('zero-host-buffer-preservation', 15, [(6720, 1)], 'record 15 complete Host after first differing index 0')
    yield changed('shared-positive-preconditioning', 16, [(6208, 0xBFC0A5A5)],
                  'record 16 complete Host before first differing index 512')
    yield changed('later-block-reset-shaped-output', 5, [(3122 + 522 + 1, 0x80000000)],
                  'record 5 complete native after first differing index 523')
    yield changed('full512-last-lane-word', 56, [(36 + 511, 1)], 'record 56 complete Lane first differing index 511')
    yield changed('full512-last-event-word', 56, [(3122 + 1036 + 1 + 511 * 3 + 2, 1)],
                  'record 56 complete native after first differing index 2572')
    yield changed('native-whole-word-restore', 56, [(20, 1)], 'record 56 native full-word restore')
    extent_error = 'C159 capture refused: exact complete capture extent'
    yield 'truncated', raw[:-1], [{'operation': 'remove-final-byte', 'removed_byte': raw[-1]}], extent_error
    yield 'suffix', raw + b'\0', [{'operation': 'append-byte', 'appended_byte': 0}], extent_error


def run(args):
    output = args.output
    need(output.is_absolute(), 'absolute fresh output directory')
    output.mkdir()
    phase, current = 'request', None
    completed = []
    try:
        record(output / 'request.json', {
            'capture': str(args.capture), 'expected_capture_sha256': args.capture_sha256,
            'qualified_sources': [{'role': role, 'name': name, 'bytes': size, 'sha256': digest}
                                  for role, name, size, digest in SOURCES],
            'native_execution': False, 'synthesis': False, 'fault_scope': 'copied capture bytes only',
            'capture_execution_provenance_requires_external_records': True,
        })
        need(args.capture.is_absolute(), 'absolute actual capture path')
        need(len(args.capture_sha256) == 64 and all(ch in '0123456789abcdef' for ch in args.capture_sha256),
             'externally expected lowercase capture SHA256')
        phase = 'qualified-reader-sources'
        reader = load_reader(output)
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
             baseline['verdict'].get('status') == 'C159_FINITE_CAPTURE_ACCEPTED', 'actual baseline accepted')
        for name, mutant, edits, expected in controls(raw):
            phase, current = 'copied-mutation', name
            folder = output / name
            folder.mkdir()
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
                 verdict.get('error') == expected, 'intended reader refusal: ' + name)
            completed.append({'name': name, 'expected_error': expected, 'verdict': name + '/verdict.json'})
        phase, current = 'summary', None
        need(len(completed) == 15, 'finite control census')
        summary = {
            'schema': 'C159-actual-capture-reader-controls-v1', 'status': 'PASSED',
            'basis': 'externally bound caller-supplied capture; actual origin requires separate native Job evidence',
            'capture_bytes': len(raw), 'capture_sha256': digest, 'qualified_sources': SOURCES,
            'baseline_accepted': True, 'controls': completed, 'controls_refused_as_intended': len(completed),
            'native_execution': False, 'synthesis': False, 'execution_authority': False,
            'fault_scope': 'copied capture faults, not changed machine code or a new arithmetic proof',
            'no_native_compiler_linker_subprocess_or_DLL_loader_calls': True,
        }
        record(output / 'summary.json', summary)
        print(json.dumps({'status': 'PASSED', 'controls': len(completed), 'capture_sha256': digest,
                          'native_execution': False}, sort_keys=True), flush=True)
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
    parser.add_argument('output', type=Path)
    run(parser.parse_args())
