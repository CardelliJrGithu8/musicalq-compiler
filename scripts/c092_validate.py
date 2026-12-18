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
SELF, ADAPTER = (P / 'scripts' / name for name in ('c092_validate.py', 'c092_event_linked_image.py'))
PARENT, HELPER = (P / 'scripts' / name for name in ('c091_validate.py', 'c086_bounded_command.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C092', 'docs/development/C092',
                                    'artifacts/checkpoint-C092-01', 'artifacts/temp-C092-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PLAN = H / 'LINK_PLAN_01.json'
LLD = Path(r'C:\Program Files\LLVM\bin\lld-link.exe')
PARENT_SHA = 'e21ed74468890bd3aa19cb525802ea7b58071cd6322d6413ecd473a22e73e444'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = '058d33cd3fa7c84662ee456511c45c9b9e045fc807f8e8577b2e62456735b5a3'
LLD_SHA = '72de1900946337aba56616b14713a2efa293ecdf54b945a9d7d0f6676c3b9ecd'
REQUIRED_C, REQUIRED_D, CAP = 97563285437, 4 * 1024**3, 64 * 1024**2
ROLES = (('incoming', 0), ('incoming', 3), ('computed', 0), ('computed', 3), ('latched', 0), ('latched', 3))
FLAGS = ('/dll', '/noentry', '/nodefaultlib', '/machine:x64', '/timestamp:0',
         '/incremental:no', '/opt:noref', '/opt:noicf', '/nxcompat', '/dynamicbase')
COUNTS = {'positive_profiles': 6, 'image_controls': 60, 'exported_functions': 60,
          'runtime_entries': 36, 'literal_fixups': 17, 'whole_text_bound_bytes': 19963,
          'fresh_model_calls': 0, 'old_campaign_replays': 0, 'generated_DSP_executions': 0,
          'host_executions': 0}


def need(ok, reason):
    if not ok:
        raise ValueError('C092 validation refused: ' + reason)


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


def link_plan(inputs):
    rows = {(row['profile'], row['optimization']): row for row in inputs['event_objects']}
    need(len(rows) == len(inputs['event_objects']) == 6 and set(rows) == set(ROLES), 'exact six object roles')
    exports = inputs['expected_exports']
    need(len(exports) == len(set(exports)) == 10 and all(type(name) is str and name.startswith('aud_') for name in exports),
         'ten explicit exports')
    jobs = []
    for profile, optimization in ROLES:
        row = rows[(profile, optimization)]
        root = A / 'linked' / (profile + '-' + str(optimization))
        outputs = [root / ('wrapper.' + suffix) for suffix in ('dll', 'lib', 'map')]
        argv = [str(LLD), *FLAGS, '/out:' + str(outputs[0]), '/implib:' + str(outputs[1]),
                '/map:' + str(outputs[2]), row['object']['path'], *('/export:' + name for name in exports)]
        jobs.append({'profile': profile, 'optimization': optimization, 'object': row['object'],
                     'argv': argv, 'outputs': [str(path) for path in outputs]})
    return {'schema': 'C092-link-plan-v1', 'status': 'C092_FIXED_OFFLINE_LINK_PLAN_READY',
            'linker': inputs['linker'], 'jobs': jobs,
            'environment': {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32',
                            'TEMP': str(T), 'TMP': str(T)},
            'link_jobs': 6, 'offline_admission_jobs': 1, 'per_child_timeout_seconds': 180,
            'combined_stdio_cap_bytes_per_child': 2 * 1024**2,
            'host_execution_authorized': False, 'generated_DSP_execution_authorized': False}


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C092_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['adapter_sha256'] == frozen['sources'].get(str(ADAPTER)) == sha(ADAPTER) and
         frozen['inputs_sha256'] == frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['sources'].get(str(HELPER)) == sha(HELPER) == HELPER_SHA and
         frozen['link_plan_sha256'] == frozen['sources'].get(str(PLAN)) == sha(PLAN),
         'reviewed fixed definitions and immutable input/link plan')
    for name, expected in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == expected,
             'frozen finite count ' + name)
    need(frozen['expected_link_jobs'] == 6 and frozen['expected_offline_admission_jobs'] == 1 and
         frozen['remaining_percentage_floor'] is None and
         all(frozen[name] is False for name in ('old_campaign_replay_authorized',
              'generated_DSP_execution_authorized', 'host_execution_authorized',
              'fresh_compiler_or_object_emission_authorized')), 'offline-only frozen authority')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C092-inputs-v1' and inputs['status'] == 'C092_LINK_IMAGE_INPUTS_READY' and
         inputs['parent_commit'] == '3c57b04a05cee96087ce5bf358dab986a21c097d' and
         inputs['old_campaign_replay_authorized'] is False and inputs['host_execution_authorized'] is False and
         inputs['generated_DSP_executions'] == 0 and inputs['linker'] == {'path': str(LLD), 'sha256': LLD_SHA},
         'same six-object offline intake and explicit held linker')
    spec = importlib.util.spec_from_file_location('_c091_definitions_for_c092', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    inherited = parent.admission(inputs['roles']['c091_source_review']['sha256'])
    q, job_api, helper = (inherited[name] for name in ('q', 'job_api', 'helper'))
    need(all(frozen['sources'].get(path) == value for path, value in inherited['frozen']['sources'].items()) and
         frozen['tools'] == dict(inherited['frozen']['tools'], **{str(LLD): LLD_SHA}) and len(frozen['tools']) == 9 and
         Path(helper.__file__) == HELPER, 'unchanged 558-source parent closure/eight tools plus historical ninth LLD')
    plan = read(PLAN)
    need(plan == link_plan(inputs), 'exact six frozen link argv/output/environment rows')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            'q': q, 'job_api': job_api, 'helper': helper, 'plan': plan}


def source_check(context):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    q, job_api = context['q'], context['job_api']
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA and sha(PLAN) == frozen['link_plan_sha256'], 'unchanged current authority')
    prior = parent.source_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous source map')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            job_api.ordinary(path)
            need(sha(path) == digest, 'fresh current source ' + path)
    for path, digest in frozen['tools'].items():
        if path not in inherited['frozen']['tools']:
            job_api.ordinary(path)
            need(sha(path) == digest == LLD_SHA and path == str(LLD), 'fresh explicitly added linker identity')
    for record in list(inputs['roles'].values()) + list(inputs['design_references'].values()):
        q.authenticated(record)
    q.authenticated(inputs['roles']['c091_source_freeze'], parent.FREEZE)
    q.authenticated(inputs['roles']['c091_source_review'], parent.REVIEW)
    need(inputs['roles']['c091_source_freeze']['sha256'] == inherited['frozen']['_freeze_sha256'] and
         all(inputs[name] == inherited['inputs'][name] for name in
             ('event_objects', 'canonical_sources', 'structural_reports')), 'unchanged object/report/source role maps')
    preserved = q.closed_trees(job_api, inputs['closed_trees'], (parent.H, parent.PD, parent.A, parent.T))
    need(preserved == {'files_hashed': 64, 'bytes_hashed': 1192780}, 'complete closed C091 conservation')
    checkpoint = read(q.authenticated(inputs['roles']['c091_checkpoint']))
    post = read(q.authenticated(inputs['roles']['c091_checkpoint_postcheck']))
    need(checkpoint['commit'] == post['commit'] == inputs['parent_commit'] and post['status'] == 'PASS' and
         checkpoint['finite_named_export_qualification_complete'] is True and
         checkpoint['generated_DSP_executions'] == 0, 'accepted parent checkpoint and fresh postcheck')
    historical = read(q.authenticated(inputs['design_references']['c047_declaration']))
    need(historical['tools']['lld-link'] == inputs['linker'], 'historical and current linker binding')
    return {'inherited': prior, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'closed_C091': preserved, 'inputs': bound(INPUTS), 'link_plan': bound(PLAN),
            'freeze_sha256': frozen['_freeze_sha256'], 'old_campaigns_replayed': False}


def resources(context, windows, job=None, include_git=False):
    parent, inherited, job_api = context['parent'], context['inherited'], context['job_api']
    old = parent.resources(inherited, windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, ADAPTER):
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
        errors.append('C092 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C092 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C091': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def inspect_receipt(context):
    root = A / 'admission'
    receipt_path = root / 'RECEIPT_01.json'
    receipt = read(receipt_path)
    frozen, q = context['frozen'], context['q']
    need(receipt['status'] == 'C092_LLVM_EVENT_LINKED_IMAGE_ADMISSION_PASS' and
         receipt['linked_image_admission'] is True and
         all(receipt[name] is False for name in ('full_public_module_authority', 'external_alias_safety',
              'native_runner_authority', 'runtime_DSP_evidence')), 'finite image verdict and retained limits')
    for name, expected in COUNTS.items():
        need(type(receipt.get(name)) is int and receipt[name] == frozen['expected_' + name] == expected,
             'exact typed admission count ' + name)
    need(receipt['inputs'] == bound(INPUTS) and receipt['source_freeze_sha256'] == frozen['_freeze_sha256'] and
         receipt['adapter_sha256'] == frozen['adapter_sha256'] and
         receipt['control_expectations'] == frozen['control_expectations'], 'same input/source/control authority')
    actual = {q.relative(path.relative_to(root).as_posix()): sha(path)
              for path in root.rglob('*') if path.is_file() and path != receipt_path}
    need(actual == receipt['artifacts'], 'exact actual offline admission artifact map')
    return {'receipt': bound(receipt_path), **COUNTS, 'artifact_count': len(actual),
            'linked_image_admission': True, 'full_public_module_authority': False,
            'external_alias_safety': False, 'native_runner_authority': False, 'runtime_DSP_evidence': False}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    context = admission(args.source_review_sha256)
    q, job_api, helper, frozen = (context[name] for name in ('q', 'job_api', 'helper', 'frozen'))
    job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'adapter': bound(ADAPTER),
         'command_helper': bound(HELPER), 'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW),
         'inputs': bound(INPUTS), 'link_plan': bound(PLAN), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'link_jobs_planned': 6, 'offline_admission_jobs_planned': 1,
         'project_model_calls': 0, 'host_executions': 0, 'generated_DSP_executions': 0})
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
        need(not A.exists() and not T.exists(), 'fresh output and temporary roots')
        A.mkdir()
        T.mkdir()
        environment = context['plan']['environment']
        for row in context['plan']['jobs']:
            output = Path(row['outputs'][0]).parent
            output.mkdir(parents=True)
            helper.command(job_api, windows, usage, row['argv'], environment,
                A / ('link-' + row['profile'] + '-' + str(row['optimization'])), context['inputs']['linker'],
                source_provider, resource_provider)
            for path in row['outputs']:
                job_api.ordinary(path)
                need(0 < Path(path).stat().st_size <= 2 * 1024**2, 'nonempty bounded declared linker output')
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'pinned isolated Python')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(ADAPTER), '--inputs', str(INPUTS), '--output', str(A / 'admission')],
            environment, A / 'admission-command', {'path': python, 'sha256': frozen['tools'][python]},
            source_provider, resource_provider)
        admitted = inspect_receipt(context)
        outcome = {'status': 'C092_LLVM_EVENT_LINKED_IMAGE_TESTS_PASS', 'admission': admitted,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'inputs': bound(INPUTS), 'link_plan': bound(PLAN), 'link_jobs': 6, 'offline_admission_jobs': 1,
                   'fresh_compiler_or_object_emissions': 0, 'project_model_calls': 0, 'old_campaign_replays': 0,
                   'host_executions': 0, 'generated_DSP_executions': 0, 'linked_image_admission': True,
                   'full_public_module_authority': False, 'external_alias_safety': False,
                   'native_runner_authority': False, 'runtime_DSP_evidence': False}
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
        raise RuntimeError('C092 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C092 linked and admitted6 LLVM event images with60 controls; no model, host or DSP execution')


if __name__ == '__main__':
    main()
