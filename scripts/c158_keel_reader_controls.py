"""C158 finite actual-capture reader controls. No synthesis, native compiler or DSP loader."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import struct
import types

READER_SHA256 = '72a9d6347cf4aed240f305e2a8be803647292bda1bbc26e38e82df99125d8290'
READER_BYTES = 11789
CAPTURE_BYTES = 1450912
RECORD_WORDS = 6716


def need(ok, reason):
    if not ok:
        raise ValueError('C158 reader controls: ' + reason)


def save(path, raw):
    with path.open('xb') as stream:
        written = stream.write(raw)
        need(written == len(raw), 'complete exclusive evidence write')


def record(path, value):
    save(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode('utf-8'))


def load_reader(output):
    source = Path(__file__).resolve().with_name('c158_keel_reader.py')
    with source.open('rb') as stream:
        raw = stream.read(READER_BYTES + 1)
    digest = hashlib.sha256(raw).hexdigest()
    save(output / 'reader.source.py', raw)
    record(output / 'reader-source.json', {
        'path': str(source), 'retained_bytes': len(raw), 'sha256': digest,
        'expected_bytes': READER_BYTES, 'expected_sha256': READER_SHA256,
        'read_limit_bytes': READER_BYTES + 1,
    })
    need(len(raw) == READER_BYTES and digest == READER_SHA256, 'reviewed reader source identity')
    reader = types.ModuleType('c158_actual_capture_control_reader')
    reader.__file__ = str(source)
    exec(compile(raw, str(source), 'exec'), reader.__dict__)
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
        return name, bytes(mutant), reached, 'C158 capture refused: ' + expected

    yield changed('query-guard', 0, [(20, 1)], 'complete header first differing index 20')
    yield changed('partition-position', 24, [(5, 1)], 'record 24 complete metadata first differing index 5')
    yield changed('queue-acceptance-mask', 2, [(31, 1)], 'record 2 complete metadata first differing index 31')
    yield changed('lane-value', 2, [(32 + 2, 1)], 'record 2 complete Lane first differing index 2')
    yield changed('native-event-value', 2, [(3118 + 1036 + 1 + 2 * 3 + 2, 1)],
                  'record 2 complete poststate/buffers/guards first differing index 1045')
    yield changed('state-memory', 2, [(3118 + 5, 1)],
                  'record 2 complete poststate/buffers/guards first differing index 5')
    yield changed('host-output', 2, [(6204 + 2, 1)], 'record 2 complete Host output first differing index 2')
    yield changed('zero-preserved-output', 30, [(3118 + 522 + 1, 1)],
                  'record 30 complete poststate/buffers/guards first differing index 523')
    yield changed('reset-negative-zero', 37, [(3118 + 5, 0x80000000)],
                  'record 37 complete poststate/buffers/guards first differing index 5')
    yield changed('native-mxcsr-restore', 2, [(20, 1)], 'record 2 full native MXCSR')
    yield changed('paired-wrong-nrt-controls', 1, [(17, 0x4000), (18, 0x4000)], 'record 1 NRT outer controls')
    extent_error = 'C158 capture refused: exact complete capture extent'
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
            'expected_reader_sha256': READER_SHA256, 'native_execution': False,
            'synthesis': False, 'capture_execution_provenance_requires_external_records': True,
        })
        need(args.capture.is_absolute(), 'absolute actual capture path')
        need(len(args.capture_sha256) == 64 and all(ch in '0123456789abcdef' for ch in args.capture_sha256),
             'externally expected lowercase capture SHA256')
        phase = 'verified-reader-source'
        reader = load_reader(output)
        phase = 'actual-baseline-input'
        with args.capture.open('rb') as stream:
            raw = stream.read(CAPTURE_BYTES + 1)
        digest = hashlib.sha256(raw).hexdigest()
        save(output / 'baseline.bin', raw)
        record(output / 'baseline-input.json', {
            'path': str(args.capture), 'retained_bytes': len(raw), 'sha256': digest,
            'expected_bytes': CAPTURE_BYTES, 'expected_sha256': args.capture_sha256,
            'read_limit_bytes': CAPTURE_BYTES + 1,
            'oversized_inputs_retain_only_bounded_prefix': True,
        })
        need(len(raw) == CAPTURE_BYTES and digest == args.capture_sha256, 'external actual capture binding')
        phase = 'actual-baseline-reader'
        baseline = inspect(reader, raw)
        record(output / 'baseline-verdict.json', baseline)
        need(baseline['accepted'] and isinstance(baseline.get('verdict'), dict) and
             baseline['verdict'].get('status') == 'C158_FINITE_CAPTURE_ACCEPTED', 'actual baseline accepted')
        for name, mutant, edits, expected in controls(raw):
            phase, current = 'copied-mutation', name
            folder = output / name
            folder.mkdir()
            save(folder / 'capture.bin', mutant)
            record(folder / 'mutation.json', {
                'name': name, 'basis_sha256': digest, 'bytes': len(mutant),
                'sha256': hashlib.sha256(mutant).hexdigest(), 'edits': edits,
                'expected_exception_type': 'ValueError', 'expected_error': expected,
                'mutant_hash_is_not_a_reader_refusal_gate': True,
            })
            phase = 'copied-mutation-reader'
            verdict = inspect(reader, mutant)
            record(folder / 'verdict.json', verdict)
            need(mutant != raw, 'causal mutation differs: ' + name)
            need(not verdict['accepted'] and verdict.get('exception_type') == 'ValueError' and
                 verdict.get('error') == expected, 'intended reader refusal: ' + name)
            completed.append({'name': name, 'expected_error': expected, 'verdict': name + '/verdict.json'})
        phase, current = 'summary', None
        need(len(completed) == 13, 'finite control census')
        summary = {
            'schema': 'C158-actual-capture-reader-controls-v1', 'status': 'PASSED',
            'basis': 'externally bound caller-supplied capture; actual origin requires separate native Job evidence',
            'capture_bytes': len(raw), 'capture_sha256': digest, 'reader_sha256': READER_SHA256,
            'baseline_accepted': True, 'controls': completed, 'controls_refused_as_intended': len(completed),
            'native_execution': False, 'synthesis': False, 'execution_authority': False,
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
