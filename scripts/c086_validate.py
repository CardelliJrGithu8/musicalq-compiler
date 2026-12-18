import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF, HELPER, AUDITOR = (P / 'scripts' / name for name in ('c086_validate.py', 'c086_bounded_command.py',
                                                         'c086_event_object_admission.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C086', 'docs/development/C086',
                                    'artifacts/checkpoint-C086-01', 'artifacts/temp-C086-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT = P / 'scripts/c085_validate.py'
PARENT_SHA = '3ebba418ba452745efb946c3fb32eb56e4f8b85356d4f0d41af1f37a773921d2'
INPUTS_SHA = '450b4a84bfadf60111a1d731ba92a96bafeae1563962a49404d8ed86c9988de6'
REQUIRED_C, REQUIRED_D, CAP = 96757979069, 4 * 1024**3, 64 * 1024**2


def need(ok, reason):
    if not ok:
        raise ValueError('C086 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def read(path):
    raw = Path(path).read_bytes()
    need(len(raw) <= 2 * 1024**2, 'bounded JSON')
    return json.loads(raw)


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def normal_module(path, expected, name):
    need(sha(path) == expected, 'authenticated definition module ' + str(path))
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
    return module


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha, 'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C086_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         all(str(path) in frozen['sources'] for path in (HELPER, AUDITOR)), 'reviewed current and inherited definitions')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C086-inputs-v1' and inputs['status'] == 'C086_STATIC_INPUTS_READY' and
         inputs['generated_DSP_executions'] == 0, 'static input scope')
    q = normal_module(PARENT, PARENT_SHA, '_c085_definitions_for_c086')
    q.authenticated(inputs['roles']['c085_runner'], PARENT)
    inherited = q.admission(inputs['roles']['c085_source_review']['sha256'])
    old_frozen = inherited[3]
    need(all(frozen['sources'].get(path) == digest for path, digest in old_frozen['sources'].items()) and
         frozen['tools'] == old_frozen['tools'], 'all 302 inherited source and tool pins unchanged')
    need(type(frozen.get('expected_negative_controls')) is int and 0 < frozen['expected_negative_controls'] <= 2048,
         'frozen finite negative-control count')
    need(type(frozen.get('expected_primitive_controls')) is int and frozen['expected_primitive_controls'] == 1,
         'frozen POP provenance primitive count')
    helper = normal_module(HELPER, frozen['sources'][str(HELPER)], '_c086_bounded_command')
    return q, inherited, frozen, inputs, helper


def source_check(q, inherited, frozen, inputs):
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    parent = q.source_check(*inherited)
    old_sources = inherited[3]['sources']; aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous current source map')
        aliases.add(path.casefold())
        if path not in old_sources:
            inherited[0].ordinary(path); need(sha(path) == digest, 'fresh current source ' + path)
    roles = inputs['roles']
    for record in roles.values():
        q.authenticated(record)
    need(Path(roles['c085_source_freeze']['path']) == q.FREEZE and
         roles['c085_source_freeze']['sha256'] == inherited[3]['_freeze_sha256'], 'exact accepted C085 freeze')
    preserved = q.closed_trees(inherited[0], inputs['closed_trees'], (q.H, q.PD, q.A, q.B, q.T))
    rows = inputs['event_objects']
    need(len(rows) == 6 and {(row['profile'], row['optimization']) for row in rows} ==
         {(profile, opt) for profile in ('incoming', 'computed', 'latched') for opt in (0, 3)},
         'six canonical event objects only')
    for row in rows:
        for name in ('object', 'ir', 'details', 'listing', 'compile_result', 'details_result', 'disassembly_result'):
            q.authenticated(row[name])
    return {'inherited': parent, 'current_sources': len(frozen['sources']), 'closed_C085': preserved,
            'event_object_profiles': 6, 'inputs': bound(INPUTS), 'freeze_sha256': frozen['_freeze_sha256']}


def resources(q, job_api, windows, job=None, include_git=False):
    old = q.resources(job_api, windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, HELPER, AUDITOR):
        job_api.ordinary(path); operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors = list(old['errors'])
    actual = old['inherited_C083']
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C086 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C086 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C085': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def inspect_receipt(q, frozen):
    root = A / 'audit'; receipt_path = root / 'RECEIPT_01.json'; receipt = read(receipt_path)
    need(receipt['status'] == 'C086_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS' and receipt['positive_profiles'] == 6 and
         receipt['negative_controls'] == frozen['expected_negative_controls'] and receipt['generated_DSP_executions'] == 0 and
         type(receipt.get('primitive_controls')) is int and
         receipt['primitive_controls'] == frozen['expected_primitive_controls'] == 1 and
         receipt['machine_semantic_admission'] is False and receipt['linked_image_admission'] is False and
         receipt['runtime_DSP_evidence'] is False, 'auditor finite structural verdict and scope')
    expected = receipt['artifacts']; actual = {}
    for path in root.rglob('*'):
        if path.is_file() and path != receipt_path:
            name = q.relative(path.relative_to(root).as_posix())
            actual[name] = sha(path)
    need(actual == expected, 'all actual auditor artifacts bound exactly')
    return {'receipt': bound(receipt_path), 'positive_profiles': 6, 'negative_controls': receipt['negative_controls'],
            'primitive_controls': receipt['primitive_controls'],
            'artifact_count': len(actual), 'machine_semantic_admission': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser(); parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True); args = parser.parse_args()
    q, inherited, frozen, inputs, helper = admission(args.source_review_sha256)
    job_api = inherited[0]; job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'command_helper': bound(HELPER),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'inputs': bound(INPUTS),
         'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False, 'generated_DSP_executions': 0})
    windows = usage = outcome = None; error, checks, failures = None, {}, []
    source_provider = lambda: source_check(q, inherited, frozen, inputs)
    def resource_provider(label, job=None):
        sample = resources(q, job_api, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider(); windows, usage = job_api.Windows(), job_api.Usage(args.usage_context)
        usage.check(); resource_provider('preflight')
        need(not A.exists() and not T.exists(), 'fresh C086 output and temporary roots')
        A.mkdir(); T.mkdir()
        prior_invocation = q.A / 'admission-test.invocation.json'
        prior_digest = inputs['closed_trees'][str(q.A)]['files']['admission-test.invocation.json']['sha256']
        environment = dict(read(q.authenticated({'path': str(prior_invocation), 'sha256': prior_digest}))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'audit'))
        python = str(Path(sys.executable).resolve())
        need(python in inherited[3]['tools'], 'pinned Python auditor executable')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(AUDITOR), '--inputs', str(INPUTS), '--output', str(A / 'audit')],
            environment, A / 'audit-command', {'path': python, 'sha256': inherited[3]['tools'][python]},
            source_provider, resource_provider)
        audited = inspect_receipt(q, frozen)
        outcome = {'status': 'C086_EVENT_OBJECT_STRUCTURAL_TESTS_PASS', 'auditor': audited,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'inputs': bound(INPUTS), 'Python_auditor_campaigns': 1, 'fresh_compiler_linker_disassembler_runs': 0,
                   'machine_semantic_admission': False, 'linked_image_admission': False,
                   'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}
    except BaseException:
        error = traceback.format_exc()
    finally:
        actions = [('sources', source_provider)]
        if usage is not None:
            actions.append(('usage', usage.check))
        else:
            failures.append({'check': 'usage', 'error': 'Actual usage context not initialized'})
        if windows is not None:
            actions.append(('resources', lambda: resource_provider('postflight')))
        else:
            failures.append({'check': 'resources', 'error': 'Windows resource provider not initialized'})
        for name, action in actions:
            try:
                checks[name] = action()
            except BaseException:
                failures.append({'check': name, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_01.json', {'action_error': error, 'postcheck_errors': failures,
             'unchanged_retry_authorized': False, 'generated_DSP_executions': 0})
        raise RuntimeError('C086 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C086 six event objects passed finite structural admission; no interpreter or generated DSP execution')


if __name__ == '__main__':
    main()
