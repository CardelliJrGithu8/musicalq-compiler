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
SELF, CASES, NATIVE_PLAN = (P / 'scripts' / name for name in
                          ('c093_validate.py', 'c093_event_cases.py', 'c093_native_plan.py'))
PARENT, HELPER = (P / 'scripts' / name for name in ('c092_validate.py', 'c086_bounded_command.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C093', 'docs/development/C093',
                                    'artifacts/checkpoint-C093-01', 'artifacts/temp-C093-01'))
FUTURE = P / 'artifacts/checkpoint-C094-01'
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = 'b4551a41905e9795e19e0b32d58624c6691e30c827a9b833bc35add0ba3e1434'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = '6278bc960ea9663c6720e3bcc927556c226493f2a81949a9cadc7e2932cc100c'
REQUIRED_C, REQUIRED_D, CAP = 97697503165, 4 * 1024**3, 64 * 1024**2
COUNTS = {'fixture_profiles': 3, 'records_per_profile': 42, 'expected_requests': 126,
          'expected_requested_frames': 90, 'expected_successful_frames': 30,
          'expected_event_records': 81, 'expected_response_words': 1051992,
          'shared_optimization_consumers': 2, 'offline_jobs': 1,
          'host_executions': 0, 'generated_DSP_executions': 0,
          'fresh_compiler_or_object_emissions': 0, 'project_model_calls': 0,
          'old_campaign_replays': 0}


def need(ok, reason):
    if not ok:
        raise ValueError('C093 validation refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'small metadata bound before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'small metadata actual read bound')
    return json.loads(raw)


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C093_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'integrated exact source freeze accepted')
    for name, path in (('runner', SELF), ('cases', CASES), ('native_plan', NATIVE_PLAN),
                       ('inputs', INPUTS), ('command_helper', HELPER)):
        need(frozen[name + '_sha256'] == frozen['sources'].get(str(path)) == sha(path),
             'fixed current definition ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(HELPER) == HELPER_SHA and sha(INPUTS) == INPUTS_SHA, 'exact parent/helper/intake')
    for name, expected in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == expected,
             'frozen finite count ' + name)
    need(frozen['remaining_percentage_floor'] is None and
         all(frozen[name] is False for name in ('old_campaign_replay_authorized',
             'generated_DSP_execution_authorized', 'host_execution_authorized',
             'fresh_compiler_or_object_emission_authorized', 'native_plan_execution_authorized')),
         'offline-only frozen authority')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C093-inputs-v1' and
         inputs['status'] == 'C093_RETAINED_HOST_FIXTURE_PLAN_INPUTS_READY' and
         inputs['parent_commit'] == '276b97349341c5d90d4f317140926bd5775c8e1c' and
         inputs['generated_DSP_executions'] == 0 and
         all(inputs[name] is False for name in ('host_execution_authorized',
             'old_campaign_replay_authorized', 'native_plan_execution_authorized')), 'exact offline intake')
    parent = load(PARENT, '_c092_definitions_for_c093')
    inherited = parent.admission(inputs['roles']['c092_source_review']['sha256'])
    need(all(frozen['sources'].get(path) == value for path, value in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9,
         'unchanged 590-source parent closure and nine tools')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    q, job_api = context['q'], context['job_api']
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    prior = parent.source_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous source map')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            job_api.ordinary(path)
            need(sha(path) == digest, 'fresh selected source/input ' + path)
    for record in list(inputs['roles'].values()) + list(inputs['design_references'].values()):
        q.authenticated(record)
    q.authenticated(inputs['roles']['c092_source_freeze'], parent.FREEZE)
    q.authenticated(inputs['roles']['c092_source_review'], parent.REVIEW)
    need(inputs['roles']['c092_source_freeze']['sha256'] == inherited['frozen']['_freeze_sha256'] and
         all(inputs[name] == inherited['inputs'][name] for name in
             ('event_objects', 'canonical_sources', 'structural_reports')), 'unchanged source/object/report roles')
    preserved = q.closed_trees(job_api, inputs['closed_trees'], (parent.H, parent.PD, parent.A, parent.T))
    need(preserved == {'files_hashed': 214, 'bytes_hashed': 1582657}, 'complete closed C092 conservation')
    checkpoint = read(q.authenticated(inputs['roles']['c092_checkpoint']))
    post = read(q.authenticated(inputs['roles']['c092_checkpoint_postcheck']))
    need(checkpoint['commit'] == post['commit'] == inputs['parent_commit'] and post['status'] == 'PASS' and
         checkpoint['linked_image_admission'] is True and checkpoint['generated_DSP_executions'] == 0,
         'accepted image checkpoint and postcheck')
    need(len(inputs['linked_images']) == 6 and
         {(row['profile'], row['optimization']) for row in inputs['linked_images']} ==
         {(profile, opt) for profile in ('incoming', 'computed', 'latched') for opt in (0, 3)},
         'six distinct admitted image roles')
    for row in inputs['linked_images']:
        q.authenticated(row['image'])
        q.authenticated(row['positive_report'])
    return {'inherited': prior, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'closed_C092': preserved, 'inputs': bound(INPUTS), 'freeze_sha256': frozen['_freeze_sha256'],
            'old_campaigns_replayed': False, 'host_build_or_execution': False}


def resources(context, windows, job=None, include_git=False):
    parent, inherited, job_api = context['parent'], context['inherited'], context['job_api']
    old = parent.resources(inherited, windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, CASES, NATIVE_PLAN):
        job_api.ordinary(path)
        operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors, actual = list(old['errors']), old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'unique inherited resource observation')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry')
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C093 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C093 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C092': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def produce(context, output):
    need(output == A / 'offline' and not output.exists() and not FUTURE.exists(),
         'fresh exact offline root and absent future native root')
    output.mkdir()
    fixtures = load(CASES, '_c093_fixture_producer')
    plans = load(NATIVE_PLAN, '_c093_native_plan')
    fixture_receipt = fixtures.build(output / 'fixtures', INPUTS)
    need(fixture_receipt.get('status') == 'C093_LITERAL_EVENT_FIXTURES_PASS', 'actual literal fixture verdict')
    for name in ('fixture_profiles', 'records_per_profile', 'expected_requests', 'expected_requested_frames',
                 'expected_successful_frames', 'expected_event_records', 'expected_response_words',
                 'shared_optimization_consumers'):
        need(type(fixture_receipt.get(name)) is int and fixture_receipt[name] == COUNTS[name],
             'actual fixture-derived finite count ' + name)
    plan = plans.build_plan(context['inputs'], fixture_receipt, FUTURE)
    admitted = plans.admit_plan(plan, context['inputs'], fixture_receipt, FUTURE)
    need(admitted.get('status') == 'C093_OFFLINE_NATIVE_PLAN_ADMITTED' and
         admitted['jobs'] == 11 and admitted['parser_jobs'] == 5 and admitted['DSP_jobs'] == 6 and
         admitted['outer_input_locks'] == 15 and
         all(admitted[name] is False for name in ('native_plan_execution_authorized',
             'host_execution_authorized', 'generated_DSP_execution_authorized', 'runtime_evidence')),
         'actual fixed offline plan verdict and retained limits')
    save(output / 'NATIVE_PLAN_01.json', plan)
    save(output / 'PLAN_ADMISSION_01.json', admitted)
    result = {'status': 'C093_HOST_FIXTURE_PLAN_OFFLINE_PASS', **COUNTS,
              'inputs': bound(INPUTS), 'source_freeze_sha256': context['frozen']['_freeze_sha256'],
              'source_review_sha256': context['frozen']['_review_sha256'],
              'fixture_receipt': bound(output / 'fixtures/RECEIPT_01.json'),
              'native_plan': bound(output / 'NATIVE_PLAN_01.json'),
              'plan_admission': bound(output / 'PLAN_ADMISSION_01.json'),
              'native_plan_execution_authorized': False, 'runtime_DSP_evidence': False,
              'fresh_host_builds': 0}
    result['artifacts'] = {path.relative_to(output).as_posix(): sha(path)
                           for path in output.rglob('*') if path.is_file()}
    save(output / 'RECEIPT_01.json', result)
    print('C093 offline host/fixture/plan admission complete; no host or DSP execution')


def inspect_receipt(context):
    root = A / 'offline'
    receipt_path = root / 'RECEIPT_01.json'
    receipt = read(receipt_path)
    need(receipt['status'] == 'C093_HOST_FIXTURE_PLAN_OFFLINE_PASS' and
         receipt['native_plan_execution_authorized'] is False and receipt['runtime_DSP_evidence'] is False and
         receipt['fresh_host_builds'] == 0, 'offline-only actual result')
    for name, expected in COUNTS.items():
        need(type(receipt.get(name)) is int and receipt[name] == expected,
             'exact typed offline count ' + name)
    need(receipt['inputs'] == bound(INPUTS) and
         receipt['source_freeze_sha256'] == context['frozen']['_freeze_sha256'] and
         receipt['source_review_sha256'] == context['frozen']['_review_sha256'], 'same frozen authority')
    for name, path in (('fixture_receipt', root / 'fixtures/RECEIPT_01.json'),
                       ('native_plan', root / 'NATIVE_PLAN_01.json'),
                       ('plan_admission', root / 'PLAN_ADMISSION_01.json')):
        need(receipt[name] == bound(path), 'same actual output role ' + name)
    actual = {context['q'].relative(path.relative_to(root).as_posix()): sha(path)
              for path in root.rglob('*') if path.is_file() and path != receipt_path}
    need(actual == receipt['artifacts'], 'exact offline artifact map')
    return {'receipt': bound(receipt_path), **COUNTS, 'artifact_count': len(actual),
            'native_plan_execution_authorized': False, 'runtime_DSP_evidence': False}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--produce-offline', action='store_true')
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    context = admission(args.source_review_sha256)
    if args.produce_offline:
        need(args.usage_context is None, 'offline producer receives no inherited operational context')
        produce(context, args.output)
        return
    need(args.usage_context is not None and args.output is None, 'outer runner receives fresh usage context only')
    q, job_api, helper, frozen = (context[name] for name in ('q', 'job_api', 'helper', 'frozen'))
    job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'cases': bound(CASES),
         'native_plan_builder': bound(NATIVE_PLAN), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'inputs': bound(INPUTS),
         'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False,
         'offline_jobs_planned': 1, 'project_model_calls': 0, 'host_executions': 0,
         'generated_DSP_executions': 0})
    windows = usage = outcome = None
    error, checks, failures = None, {}, []
    source_provider = lambda: source_check(context)
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider()
        windows, usage = job_api.Windows(), job_api.Usage(args.usage_context)
        usage.check()
        resource_provider('preflight')
        need(not A.exists() and not T.exists() and not FUTURE.exists(), 'fresh output, temporary and future roots')
        A.mkdir()
        T.mkdir()
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'pinned isolated Python')
        environment = {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32',
                       'TEMP': str(T), 'TMP': str(T)}
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(SELF), '--produce-offline', '--output', str(A / 'offline'),
             '--source-review-sha256', frozen['_review_sha256']], environment,
            A / 'offline-command', {'path': python, 'sha256': frozen['tools'][python]},
            source_provider, resource_provider)
        admitted = inspect_receipt(context)
        outcome = {'status': 'C093_HOST_FIXTURE_PLAN_TESTS_PASS', 'admission': admitted, **COUNTS,
                   'source_freeze_sha256': frozen['_freeze_sha256'],
                   'source_review_sha256': frozen['_review_sha256'], 'inputs': bound(INPUTS),
                   'native_plan_execution_authorized': False, 'runtime_DSP_evidence': False}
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
             'unchanged_retry_authorized': False, 'host_executions': 0, 'generated_DSP_executions': 0})
        raise RuntimeError('C093 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C093 admitted retained host, three literal fixtures and six-image plan offline')


if __name__ == '__main__':
    main()
