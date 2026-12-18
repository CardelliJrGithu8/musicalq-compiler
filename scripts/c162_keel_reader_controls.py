"""Four copied-data faults over two actual externally selected C162 captures."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import struct
import types

READER_BYTES = 16851
READER_SHA = 'f4a5753ad6b946382523d12a9072708ef680bf26bf509a0316bbbecf5da6bcc3'
CONTRACT_BYTES = 4983
CONTRACT_SHA = '684a179448f0a1ae27d618dfb36b30b43fcdedbbeadac1933fac932eac261717'
CAPTURE_BYTES, RECORD_WORDS = 454432, 6308
CAPTURE_FILES, CAPTURE_TOTAL_BYTES, SUCCESS_FILES = 6, 2726592, 36
PROVENANCE_MAX_BYTES = 1024 * 1024
CASES = (
    ('point-header-claims-curves', 'point', 0, 60, 0, 1,
     'complete guarded header and external policy first differing word 60'),
    ('curves-positive-loses-precision-sticky', 'curves', 9, 80, 0x1FA0, 0x1F80,
     'record 9 complete metadata/status/roles/lifecycle/counters first differing word 80'),
    ('curves-canonical-samples-claims-runs', 'curves', 9, 227, 2, 1,
     'record 9 complete metadata/status/roles/lifecycle/counters first differing word 227'),
    ('point-rate-admission-loses-original-double', 'point', 5, 153, 0x00020000, 0,
     'record 5 complete metadata/status/roles/lifecycle/counters first differing word 153'),
)
BASELINE_STATUS = {
    'point': ('C162_FINITE_POINT_TARGET_CAPTURE_ACCEPTED', 'SDK_LINEAR_NOT_MET'),
    'curves': ('C162_FINITE_NORMALIZED_CURVE_CAPTURE_ACCEPTED', 'FINITE_SDK_LINEAR_PROFILE_ACCEPTED'),
}


def need(ok, reason):
    if not ok:
        raise ValueError('C162 reader controls: ' + reason)


def save(path, raw):
    with path.open('xb') as stream:
        need(stream.write(raw) == len(raw), 'complete exclusive evidence write')


def record(path, value):
    save(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode('utf-8'))


def hex_sha(value):
    return len(value) == 64 and all(ch in '0123456789abcdef' for ch in value)


def read_bounded(path, limit):
    with path.open('rb') as stream:
        return stream.read(limit + 1)


def load_reader(output):
    script_dir = Path(__file__).resolve().parent
    source = script_dir / 'c162_keel_reader.py'
    raw = read_bounded(source, READER_BYTES)
    save(output / 'reader.source.py', raw)
    record(output / 'reader-source.json', {
        'path': str(source), 'retained_bytes': len(raw), 'sha256': hashlib.sha256(raw).hexdigest(),
        'expected_bytes': READER_BYTES, 'expected_sha256': READER_SHA,
        'read_limit_bytes': READER_BYTES + 1,
    })
    need(len(raw) == READER_BYTES and hashlib.sha256(raw).hexdigest() == READER_SHA,
         'qualified independent reader identity')
    contract_path = script_dir.parent / 'docs/development/C162/READER_CONTRACT_01.md'
    contract = read_bounded(contract_path, CONTRACT_BYTES)
    save(output / 'reader-contract.source.md', contract)
    record(output / 'reader-contract-source.json', {
        'path': str(contract_path), 'retained_bytes': len(contract),
        'sha256': hashlib.sha256(contract).hexdigest(), 'expected_bytes': CONTRACT_BYTES,
        'expected_sha256': CONTRACT_SHA, 'read_limit_bytes': CONTRACT_BYTES + 1,
    })
    need(len(contract) == CONTRACT_BYTES and hashlib.sha256(contract).hexdigest() == CONTRACT_SHA,
         'frozen reader contract identity')
    reader = types.ModuleType('c162_actual_capture_control_reader')
    reader.__file__ = str(source)
    exec(compile(raw, str(source), 'exec'), reader.__dict__)
    return reader


def inspect(reader, raw, expected_policy):
    try:
        verdict = reader.read_capture(raw, expected_policy)
    except Exception as error:
        return {'accepted': False, 'external_expected_policy': expected_policy,
                'exception_type': type(error).__name__, 'error': str(error)}
    return {'accepted': True, 'external_expected_policy': expected_policy, 'verdict': verdict}


def retain_baseline(reader, output, policy, capture, capture_sha, provenance, provenance_sha):
    folder = output / policy
    folder.mkdir()
    proof = read_bounded(provenance, PROVENANCE_MAX_BYTES)
    proof_digest = hashlib.sha256(proof).hexdigest()
    save(folder / 'provenance.source.json', proof)
    record(folder / 'provenance-input.json', {
        'path': str(provenance), 'retained_bytes': len(proof), 'sha256': proof_digest,
        'expected_sha256': provenance_sha, 'read_limit_bytes': PROVENANCE_MAX_BYTES + 1,
        'opaque_identity_only_not_independent_runtime_admission': True,
    })
    need(0 < len(proof) <= PROVENANCE_MAX_BYTES and proof_digest == provenance_sha,
         'external raw Native result identity: ' + policy)
    raw = read_bounded(capture, CAPTURE_BYTES)
    digest = hashlib.sha256(raw).hexdigest()
    save(folder / 'baseline.bin', raw)
    record(folder / 'baseline-input.json', {
        'path': str(capture), 'retained_bytes': len(raw), 'sha256': digest,
        'expected_bytes': CAPTURE_BYTES, 'expected_sha256': capture_sha,
        'external_expected_policy': policy, 'read_limit_bytes': CAPTURE_BYTES + 1,
        'oversized_inputs_retain_bounded_prefix_and_refuse': True,
    })
    need(len(raw) == CAPTURE_BYTES and digest == capture_sha,
         'external actual capture identity: ' + policy)
    baseline = inspect(reader, raw, policy)
    record(folder / 'baseline-verdict.json', baseline)
    status, diagnostic = BASELINE_STATUS[policy]
    need(baseline['accepted'] and type(baseline.get('verdict')) is dict and
         baseline['verdict'].get('status') == status and
         baseline['verdict'].get('external_expected_policy') == policy and
         baseline['verdict'].get('SDK_interpolation_requirement') == diagnostic and
         baseline['verdict'].get('capture_sha256') == capture_sha,
         'full actual baseline accepted under external policy: ' + policy)
    return {'raw': raw, 'capture_path': capture, 'capture_sha256': digest,
            'provenance': proof, 'provenance_path': provenance, 'provenance_sha256': proof_digest,
            'reader_status': status, 'SDK_interpolation_requirement': diagnostic}


def mutation(raw, case, folder):
    name, policy, sequence, relative, planned, replacement, error = case
    index = relative if sequence == 0 else 64 + (sequence - 1) * RECORD_WORDS + relative
    original = struct.unpack_from('<I', raw, index * 4)[0]
    record(folder / 'original.json', {
        'name': name, 'external_expected_policy': policy,
        'scope': 'header' if sequence == 0 else 'record-metadata',
        'sequence': sequence, 'relative_word': relative, 'absolute_word': index,
        'byte_offset': index * 4, 'actual_original_u32': original,
        'required_original_u32': planned, 'replacement_u32': replacement,
    })
    need(original == planned and original != replacement, 'planned literal original: ' + name)
    changed = bytearray(raw)
    struct.pack_into('<I', changed, index * 4, replacement)
    return bytes(changed), [{'sequence': sequence, 'relative_word': relative,
                             'absolute_word': index, 'byte_offset': index * 4,
                             'before_u32': original, 'after_u32': replacement}], error


def reread_baseline(output, policy, baseline):
    after = read_bounded(baseline['capture_path'], CAPTURE_BYTES)
    record(output / policy / 'baseline-after.json', {
        'path': str(baseline['capture_path']), 'retained_bytes': len(after),
        'sha256': hashlib.sha256(after).hexdigest(),
        'expected_sha256': baseline['capture_sha256'], 'external_expected_policy': policy,
        'equals_original_accepted_bytes': after == baseline['raw'],
    })
    need(after == baseline['raw'] and hashlib.sha256(after).hexdigest() == baseline['capture_sha256'],
         'external accepted baseline unchanged: ' + policy)
    proof_after = read_bounded(baseline['provenance_path'], PROVENANCE_MAX_BYTES)
    record(output / policy / 'provenance-after.json', {
        'path': str(baseline['provenance_path']), 'retained_bytes': len(proof_after),
        'sha256': hashlib.sha256(proof_after).hexdigest(),
        'expected_sha256': baseline['provenance_sha256'],
        'equals_original_external_result_bytes': proof_after == baseline['provenance'],
    })
    need(proof_after == baseline['provenance'] and
         hashlib.sha256(proof_after).hexdigest() == baseline['provenance_sha256'],
         'external raw result unchanged: ' + policy)


def run(args):
    output = args.output
    expected_output = Path(__file__).resolve().parent.parent / 'artifacts/v162-reader-controls01'
    need(output.is_absolute() and output == expected_output, 'fixed absolute fresh output directory')
    output.mkdir()
    phase, current, completed = 'request', None, []
    try:
        inputs = (
            ('point', args.point_capture, args.point_capture_sha256,
             args.point_provenance, args.point_provenance_sha256),
            ('curves', args.curves_capture, args.curves_capture_sha256,
             args.curves_provenance, args.curves_provenance_sha256),
        )
        record(output / 'request.json', {
            'inputs': [{'external_expected_policy': policy, 'capture': str(capture),
                        'expected_capture_sha256': capture_sha, 'raw_native_result': str(proof),
                        'expected_raw_result_sha256': proof_sha}
                       for policy, capture, capture_sha, proof, proof_sha in inputs],
            'reader_bytes': READER_BYTES, 'reader_sha256': READER_SHA,
            'contract_bytes': CONTRACT_BYTES, 'contract_sha256': CONTRACT_SHA,
            'controls': 4, 'capture_files_expected': CAPTURE_FILES,
            'capture_bytes_total_expected': CAPTURE_TOTAL_BYTES, 'success_files_expected': SUCCESS_FILES,
            'native_execution': False, 'synthesis': False,
            'actual_capture_origin_and_runtime_admission_require_external_review': True,
        })
        for policy, capture, capture_sha, proof, proof_sha in inputs:
            need(capture.is_absolute() and proof.is_absolute(), 'absolute actual input paths: ' + policy)
            need(hex_sha(capture_sha) and hex_sha(proof_sha),
                 'external lowercase SHA256 inputs: ' + policy)
        phase = 'qualified-reader-sources'
        reader = load_reader(output)
        baselines = {}
        for policy, capture, capture_sha, proof, proof_sha in inputs:
            phase, current = 'actual-baseline-provenance-and-full-reader', policy
            baselines[policy] = retain_baseline(reader, output, policy, capture, capture_sha, proof, proof_sha)
        # Both complete originals must pass before any copied fault is presented.
        capture_bytes = sum(len(item['raw']) for item in baselines.values())
        for case in CASES:
            name, policy = case[:2]
            phase, current = 'actual-original-precondition', name
            folder = output / name
            folder.mkdir()
            original = baselines[policy]
            mutant, edits, error = mutation(original['raw'], case, folder)
            expected = 'C162 capture refused: ' + error
            phase = 'copied-mutation-evidence'
            save(folder / 'capture.bin', mutant)
            record(folder / 'mutation.json', {
                'name': name, 'external_expected_policy': policy,
                'basis_sha256': original['capture_sha256'], 'bytes': len(mutant),
                'sha256': hashlib.sha256(mutant).hexdigest(), 'edits': edits,
                'expected_exception_type': 'ValueError', 'expected_error': expected,
                'mutant_hash_is_not_a_reader_refusal_gate': True,
                'machine_code_mutation': False, 'policy_not_selected_from_mutated_header': True,
            })
            phase = 'copied-mutation-reader'
            verdict = inspect(reader, mutant, policy)
            record(folder / 'verdict.json', verdict)
            need(len(mutant) == CAPTURE_BYTES and mutant != original['raw'], 'one copied word changed: ' + name)
            need(not verdict['accepted'] and verdict.get('external_expected_policy') == policy and
                 verdict.get('exception_type') == 'ValueError' and verdict.get('error') == expected,
                 'exact intended reader refusal: ' + name)
            completed.append({'name': name, 'external_expected_policy': policy,
                              'capture_bytes': len(mutant), 'expected_error': expected,
                              'verdict': name + '/verdict.json'})
            capture_bytes += len(mutant)
        for policy in ('point', 'curves'):
            phase, current = 'external-originals-after-readback', policy
            reread_baseline(output, policy, baselines[policy])
        phase, current = 'summary', None
        need(len(completed) == 4 and capture_bytes == CAPTURE_TOTAL_BYTES,
             'finite fault/capture-byte census')
        need(sum(path.is_file() for path in output.rglob('*')) == SUCCESS_FILES - 1,
             'complete pre-summary evidence file census')
        record(output / 'summary.json', {
            'schema': 'C162-two-policy-actual-capture-reader-controls-v1', 'status': 'PASSED',
            'baselines': {policy: {'capture_sha256': item['capture_sha256'],
                                  'raw_result_sha256': item['provenance_sha256'],
                                  'reader_status': item['reader_status'],
                                  'SDK_interpolation_requirement': item['SDK_interpolation_requirement']}
                          for policy, item in baselines.items()},
            'full_word_baselines_accepted': 2, 'capture_files': CAPTURE_FILES,
            'all_capture_bytes': capture_bytes, 'success_files': SUCCESS_FILES,
            'both_original_captures_and_raw_results_unchanged': True,
            'reader_sha256': READER_SHA, 'reader_contract_sha256': CONTRACT_SHA,
            'controls': completed, 'controls_refused_as_intended': len(completed),
            'native_execution': False, 'synthesis': False, 'execution_authority': False,
            'fault_scope': 'Four copied words, not machine-code changes, new arithmetic execution or a generic matrix.',
            'no_compiler_qualifier_SDK_provider_subprocess_Host_or_DLL_loader_calls': True,
        })
        print(json.dumps({'status': 'PASSED', 'baselines': 2, 'controls': 4,
                          'all_capture_bytes': capture_bytes, 'native_execution': False}, sort_keys=True), flush=True)
    except BaseException as error:
        record(output / 'FAILED.json', {
            'status': 'FAILED', 'phase': phase, 'current_baseline_or_control': current,
            'exception_type': type(error).__name__, 'error': str(error), 'completed_controls': completed,
            'native_execution': False, 'synthesis': False,
        })
        raise


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('point_capture', type=Path)
    parser.add_argument('point_capture_sha256')
    parser.add_argument('point_provenance', type=Path)
    parser.add_argument('point_provenance_sha256')
    parser.add_argument('curves_capture', type=Path)
    parser.add_argument('curves_capture_sha256')
    parser.add_argument('curves_provenance', type=Path)
    parser.add_argument('curves_provenance_sha256')
    parser.add_argument('output', type=Path)
    run(parser.parse_args())
