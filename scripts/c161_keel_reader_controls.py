"""Eight finite faults copied from one actual C161 capture; no synthesis or DSP."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import struct
import types

READER_BYTES = 14804
READER_SHA = 'ce29fe7445f111382b4f474c49761c7c4f813187fdc68cc9395523ffd92d1cf8'
CONTRACT_BYTES = 2748
CONTRACT_SHA = 'f9fe84f65016a1df5b2ed09a2f569bbd1ffb92a14d25a93c797aaaea99ff129d'
CAPTURE_BYTES, RECORD_WORDS = 454432, 6308
CAPTURE_TOTAL_BYTES = 4089884
PROVENANCE_MAX_BYTES = 1024 * 1024
WORD_CASES = (
    ('false-SDK-curve-claim', 13, 200, 0, 1,
     'record 13 complete metadata/status/roles/lifecycle/counters first differing word 200'),
    ('curve-substituted-for-point-lane', 9, 256, 0x3F000000, 0x3F400000,
     'record 9 complete retained Lane first differing word 0'),
    ('zero-stale-native-marked-current', 12, 5, 0, 1,
     'record 12 complete metadata/status/roles/lifecycle/counters first differing word 5'),
    ('zero-mutates-native-gain', 12, 3342 + 6, 0x3FC00000, 0x3E800000,
     'record 12 complete Native after/guards/tails first differing word 6'),
    ('null-context-loses-cached-transport', 11, 6244 + 8, 1, 0,
     'record 11 complete copied context after first differing word 8'),
    ('invalid-tempo-used-instead-of-default', 13, 6244 + 20, 0x405E0000, 0x408F3800,
     'record 13 complete copied context after first differing word 20'),
    ('terminated-native-unavailable-becomes-zero', 17, 3342 + 1, 0xFFFFFFFF, 0,
     'record 17 complete Native after/guards/tails first differing word 1'),
)


def need(ok, reason):
    if not ok:
        raise ValueError('C161 reader controls: ' + reason)


def save(path, raw):
    with path.open('xb') as stream:
        need(stream.write(raw) == len(raw), 'complete exclusive evidence write')


def record(path, value):
    save(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode('utf-8'))


def hex_sha(value):
    return len(value) == 64 and all(ch in '0123456789abcdef' for ch in value)


def load_reader(output):
    script_dir = Path(__file__).resolve().parent
    source = script_dir / 'c161_keel_reader.py'
    with source.open('rb') as stream:
        raw = stream.read(READER_BYTES + 1)
    save(output / 'reader.source.py', raw)
    record(output / 'reader-source.json', {
        'path': str(source), 'retained_bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest(),
        'expected_bytes': READER_BYTES, 'expected_sha256': READER_SHA,
        'read_limit_bytes': READER_BYTES + 1,
    })
    need(len(raw) == READER_BYTES and hashlib.sha256(raw).hexdigest() == READER_SHA,
         'qualified independent reader identity')
    contract_path = script_dir.parent / 'docs/development/C161/READER_CONTRACT_02.md'
    with contract_path.open('rb') as stream:
        contract = stream.read(CONTRACT_BYTES + 1)
    save(output / 'reader-contract.source.md', contract)
    record(output / 'reader-contract-source.json', {
        'path': str(contract_path), 'retained_bytes': len(contract),
        'sha256': hashlib.sha256(contract).hexdigest(), 'expected_bytes': CONTRACT_BYTES,
        'expected_sha256': CONTRACT_SHA, 'read_limit_bytes': CONTRACT_BYTES + 1,
    })
    need(len(contract) == CONTRACT_BYTES and hashlib.sha256(contract).hexdigest() == CONTRACT_SHA,
         'frozen reader contract identity')
    reader = types.ModuleType('c161_actual_capture_control_reader')
    reader.__file__ = str(source)
    exec(compile(raw, str(source), 'exec'), reader.__dict__)
    return reader


def inspect(reader, raw):
    try:
        verdict = reader.read_capture(raw)
    except Exception as error:
        return {'accepted': False, 'exception_type': type(error).__name__, 'error': str(error)}
    return {'accepted': True, 'verdict': verdict}


def mutation(raw, case, folder):
    name, sequence, relative, planned, replacement, error = case
    index = 64 + (sequence - 1) * RECORD_WORDS + relative
    original = struct.unpack_from('<I', raw, index * 4)[0]
    record(folder / 'original.json', {
        'name': name, 'sequence': sequence, 'record_word': relative,
        'absolute_word': index, 'byte_offset': index * 4,
        'actual_original_u32': original, 'required_original_u32': planned,
        'replacement_u32': replacement,
    })
    need(original == planned, 'planned literal original: ' + name)
    changed = bytearray(raw)
    struct.pack_into('<I', changed, index * 4, replacement)
    return bytes(changed), [{'sequence': sequence, 'record_word': relative, 'absolute_word': index,
                             'byte_offset': index * 4, 'before_u32': original,
                             'after_u32': replacement}], error


def truncated(raw, folder):
    tail = raw[-4:]
    record(folder / 'original.json', {
        'name': 'truncated-final-word', 'required_baseline_bytes': CAPTURE_BYTES,
        'actual_baseline_bytes': len(raw), 'actual_final_word': struct.unpack('<I', tail)[0],
        'required_final_word': 0xFFFFFFFF, 'removed_hex': tail.hex(),
    })
    need(len(raw) == CAPTURE_BYTES and tail == b'\xff' * 4, 'planned final unavailable context word')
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
            'reader_bytes': READER_BYTES, 'reader_sha256': READER_SHA,
            'contract_bytes': CONTRACT_BYTES, 'contract_sha256': CONTRACT_SHA,
            'controls': 8, 'capture_bytes_total_expected': CAPTURE_TOTAL_BYTES,
            'native_execution': False, 'synthesis': False, 'fault_scope': 'copied actual capture bytes only',
            'actual_capture_origin_and_runtime_admission_require_external_review': True,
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
        save(output / 'provenance.source.json', provenance)
        record(output / 'provenance-input.json', {
            'path': str(args.provenance), 'retained_bytes': len(provenance), 'sha256': provenance_digest,
            'expected_sha256': args.provenance_sha256, 'read_limit_bytes': PROVENANCE_MAX_BYTES + 1,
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
            'read_limit_bytes': CAPTURE_BYTES + 1, 'oversized_inputs_retain_bounded_prefix_and_refuse': True,
        })
        need(len(raw) == CAPTURE_BYTES and digest == args.capture_sha256, 'external actual capture binding')
        phase = 'actual-baseline-reader'
        baseline = inspect(reader, raw)
        record(output / 'baseline-verdict.json', baseline)
        need(baseline['accepted'] and isinstance(baseline.get('verdict'), dict) and
             baseline['verdict'].get('status') == 'C161_FINITE_PINNED_STEP_CAPTURE_ACCEPTED' and
             baseline['verdict'].get('SDK_interpolation_requirement') == 'SDK_LINEAR_NOT_MET',
             'actual point-target baseline accepted with separate curve diagnostic')
        capture_bytes = len(raw)
        for case in (*WORD_CASES, None):
            name = case[0] if case is not None else 'truncated-final-word'
            phase, current = 'actual-original-precondition', name
            folder = output / name
            folder.mkdir()
            mutant, edits, error = mutation(raw, case, folder) if case is not None else truncated(raw, folder)
            expected = 'C161 capture refused: ' + error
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
            completed.append({'name': name, 'capture_bytes': len(mutant), 'expected_error': expected,
                              'verdict': name + '/verdict.json'})
            capture_bytes += len(mutant)
        phase, current = 'baseline-after-readback', None
        with args.capture.open('rb') as stream:
            after = stream.read(CAPTURE_BYTES + 1)
        record(output / 'baseline-after.json', {
            'path': str(args.capture), 'retained_bytes': len(after),
            'sha256': hashlib.sha256(after).hexdigest(), 'expected_sha256': digest,
            'equals_original_accepted_bytes': after == raw,
        })
        need(after == raw and hashlib.sha256(after).hexdigest() == args.capture_sha256,
             'external accepted baseline unchanged')
        phase = 'summary'
        need(len(completed) == 8 and capture_bytes == CAPTURE_TOTAL_BYTES, 'finite control/capture-byte census')
        record(output / 'summary.json', {
            'schema': 'C161-actual-capture-reader-controls-v1', 'status': 'PASSED',
            'capture_bytes': len(raw), 'capture_sha256': digest, 'provenance_sha256': provenance_digest,
            'capture_files': 9, 'all_capture_bytes': capture_bytes, 'baseline_accepted': True,
            'SDK_interpolation_requirement': 'SDK_LINEAR_NOT_MET', 'original_capture_unchanged': True,
            'reader_sha256': READER_SHA, 'reader_contract_sha256': CONTRACT_SHA,
            'controls': completed, 'controls_refused_as_intended': len(completed),
            'native_execution': False, 'synthesis': False, 'execution_authority': False,
            'fault_scope': 'copied capture faults, not machine-code changes or a new arithmetic proof',
            'no_compiler_qualifier_SDK_provider_subprocess_Host_or_DLL_loader_calls': True,
        })
        print(json.dumps({'status': 'PASSED', 'controls': 8, 'capture_sha256': digest,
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
