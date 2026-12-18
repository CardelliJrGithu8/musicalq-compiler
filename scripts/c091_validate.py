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
SELF, READER = (P / 'scripts' / name for name in ('c091_validate.py', 'c091_function_transfer.py'))
PARENT, HELPER = (P / 'scripts' / name for name in ('c090_validate.py', 'c086_bounded_command.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C091', 'docs/development/C091',
                                    'artifacts/checkpoint-C091-01', 'artifacts/temp-C091-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = '456555140de8a55402a444cee4216c52d910ab16ea6935336c506d2a2bccec9d'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = 'fecc1779416eacba629f160f351c78ff3fea5a4597ecaea41ca8d087500b8080'
REQUIRED_C, REQUIRED_D, CAP = 97429067709, 4 * 1024**3, 64 * 1024**2
REPORT_CAP = 24 * 1024**2
COUNTS = {'transferred_functions': 48, 'retained_report_bindings': 30, 'ordinary_object_comparisons': 6,
          'fresh_model_calls': 0, 'old_campaign_replays': 0}


def need(ok, reason):
    if not ok:
        raise ValueError('C091 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'small metadata bound before allocation')
    return json.loads(Path(path).read_bytes())


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    need('Status: C091_SOURCE_ACCEPTED' in REVIEW.read_text(encoding='utf-8') and
         frozen['_freeze_sha256'] in REVIEW.read_text(encoding='utf-8') and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['reader_sha256'] == frozen['sources'].get(str(READER)) == sha(READER) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['sources'].get(str(HELPER)) == sha(HELPER) == HELPER_SHA,
         'reviewed fixed source and inherited definitions')
    for name, expected in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == expected,
             'frozen finite count ' + name)
    controls = frozen['control_expectations']
    need(type(controls) in (dict, list) and 0 < len(controls) <= 32 and
         type(frozen['expected_transfer_controls']) is int and frozen['expected_transfer_controls'] == len(controls),
         'bounded nonempty independently reviewed transfer controls')
    need(frozen['retained_report_json_cap_bytes'] == REPORT_CAP and
         frozen['remaining_percentage_floor'] is None and
         all(frozen[name] is False for name in ('old_campaign_replay_authorized',
              'generated_DSP_execution_authorized', 'fresh_compiler_linker_disassembler_runs_authorized',
              'finite_DSP_semantic_interpreter_authorized')), 'data-only frozen authority and separate report reader')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C091-inputs-v1' and inputs['status'] == 'C091_RETAINED_TRANSFER_INPUTS_READY' and
         inputs['generated_DSP_executions'] == 0 and inputs['old_campaign_replay_authorized'] is False and
         inputs['retained_report_json_cap_bytes'] == REPORT_CAP, 'finite data-only intake')
    spec = importlib.util.spec_from_file_location('_c090_definitions_for_c091', PARENT)
    parent = importlib.util.module_from_spec(spec); spec.loader.exec_module(parent)
    inherited = parent.admission(inputs['roles']['c090_source_review']['sha256'])
    base = inherited[1][1][1][1]
    q, job_api, helper = base[0], base[1][0], base[4]
    q.authenticated(inputs['roles']['c090_runner'], PARENT)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited[2]['sources'].items()) and
         frozen['tools'] == inherited[2]['tools'] and Path(helper.__file__) == HELPER,
         'complete unchanged C090 source/tool closure and command helper')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            'q': q, 'job_api': job_api, 'helper': helper}


def source_check(context):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    q, job_api = context['q'], context['job_api']
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    prior = parent.source_check(*inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous current source map')
        aliases.add(path.casefold())
        if path not in inherited[2]['sources']:
            job_api.ordinary(path); need(sha(path) == digest, 'fresh current source ' + path)
    for record in inputs['roles'].values():
        q.authenticated(record)
    q.authenticated(inputs['roles']['c090_source_freeze'], parent.FREEZE)
    q.authenticated(inputs['roles']['c090_source_review'], parent.REVIEW)
    need(inputs['roles']['c090_source_freeze']['sha256'] == inherited[2]['_freeze_sha256'] and
         inputs['event_objects'] == inherited[3]['event_objects'] and
         inputs['canonical_sources'] == inherited[3]['canonical_sources'] and
         inputs['structural_reports'] == inherited[3]['structural_reports'],
         'same accepted source freeze and original role/report/source joins')
    preserved = q.closed_trees(job_api, inputs['closed_trees'], (parent.H, parent.PD, parent.A, parent.T))
    bindings = []
    for family in inputs['retained_families']:
        bindings.extend(family[name] for name in ('source', 'acceptance', 'validation'))
        bindings.extend(row['report'] for row in family['reports'])
    for row in inputs['ordinary_objects']:
        bindings.extend(row[name] for name in ('object', 'listing', 'c083_object', 'c083_ir', 'c084_compatibility'))
    need(len(bindings) == 75 and len({row['path'] for row in bindings}) == 75 and
         inputs['retained_file_count'] == 75 and inputs['retained_total_bytes'] == 163318407 and
         set(inputs['retained_file_sizes']) == {row['path'] for row in bindings}, 'exact selected retained-file inventory')
    for record in bindings:
        need(frozen['sources'].get(record['path']) == record['sha256'] and
             type(inputs['retained_file_sizes'][record['path']]) is int and
             Path(record['path']).stat().st_size == inputs['retained_file_sizes'][record['path']],
             'frozen and freshly hashed selected retained identity and size')
    need(sum(inputs['retained_file_sizes'].values()) == 163318407, 'selected retained-byte conservation')
    return {'inherited': prior, 'current_sources': len(frozen['sources']), 'closed_C090': preserved,
            'retained_file_count': 75, 'retained_total_bytes': 163318407, 'inputs': bound(INPUTS),
            'freeze_sha256': frozen['_freeze_sha256'], 'old_campaigns_replayed': False}


def resources(context, windows, job=None, include_git=False):
    parent, inherited, job_api = context['parent'], context['inherited'], context['job_api']
    old = parent.resources(inherited[0], inherited[1], windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, READER):
        job_api.ordinary(path); operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors, actual = list(old['errors']), old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'unique inherited actual resource observation')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry')
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C091 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C091 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C090': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'retained_data_read_in_place_no_new_copy_capacity': True,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def inspect_receipt(context):
    q, frozen = context['q'], context['frozen']
    root = A / 'transfer'; receipt_path = root / 'RECEIPT_01.json'; receipt = read(receipt_path)
    need(receipt['status'] == 'C091_RETAINED_FUNCTION_TRANSFER_PASS' and
         receipt['finite_named_export_qualification_complete'] is True and receipt['named_exports_per_profile'] == 10 and
         receipt['full_public_module_authority'] is False and receipt['external_alias_safety'] is False and
         receipt['linked_image_admission'] is False and receipt['runtime_DSP_evidence'] is False and
         type(receipt['generated_DSP_executions']) is int and receipt['generated_DSP_executions'] == 0,
         'finite named-function transfer verdict and inherited authority limits')
    for name, expected in COUNTS.items():
        need(type(receipt.get(name)) is int and receipt[name] == frozen['expected_' + name] == expected,
             'exact typed retained/fresh count ' + name)
    need(type(receipt['transfer_controls']) is int and receipt['transfer_controls'] == frozen['expected_transfer_controls'] and
         receipt['inputs'] == bound(INPUTS) and receipt['source_freeze_sha256'] == frozen['_freeze_sha256'] and
         receipt['reader_sha256'] == frozen['reader_sha256'], 'same control inventory and source/input authority')
    actual = {q.relative(path.relative_to(root).as_posix()): sha(path)
              for path in root.rglob('*') if path.is_file() and path != receipt_path}
    need(actual == receipt['artifacts'], 'all actual transfer artifacts bound exactly')
    return {'receipt': bound(receipt_path), **COUNTS, 'transfer_controls': receipt['transfer_controls'],
            'artifact_count': len(actual), 'finite_named_export_qualification_complete': True,
            'named_exports_per_profile': 10, 'full_public_module_authority': False,
            'external_alias_safety': False, 'linked_image_admission': False,
            'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser(); parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True); args = parser.parse_args()
    context = admission(args.source_review_sha256)
    q, job_api, helper, frozen = (context[name] for name in ('q', 'job_api', 'helper', 'frozen'))
    inherited = context['inherited']
    job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'command_helper': bound(HELPER),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'inputs': bound(INPUTS),
         'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False,
         'project_model_calls': 0, 'generated_DSP_executions': 0})
    windows = usage = outcome = None; error, checks, failures = None, {}, []
    source_provider = lambda: source_check(context)
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider(); windows, usage = job_api.Windows(), job_api.Usage(args.usage_context)
        usage.check(); resource_provider('preflight')
        need(not A.exists() and not T.exists(), 'fresh C091 output and temporary roots')
        A.mkdir(); T.mkdir()
        base = inherited[1][1][1][1]
        previous = q.A / 'admission-test.invocation.json'
        digest = base[3]['closed_trees'][str(q.A)]['files']['admission-test.invocation.json']['sha256']
        environment = dict(read(q.authenticated({'path': str(previous), 'sha256': digest}))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'transfer'))
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'pinned Python executable')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(READER), '--inputs', str(INPUTS), '--output', str(A / 'transfer')],
            environment, A / 'transfer-command', {'path': python, 'sha256': frozen['tools'][python]},
            source_provider, resource_provider)
        transferred = inspect_receipt(context)
        outcome = {'status': 'C091_RETAINED_FUNCTION_TRANSFER_TESTS_PASS', 'transfer': transferred,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'inputs': bound(INPUTS), 'Python_transfer_campaigns': 1, 'project_model_calls': 0,
                   'old_campaign_replays': 0, 'fresh_compiler_linker_disassembler_runs': 0,
                   'full_public_module_authority': False, 'external_alias_safety': False,
                   'linked_image_admission': False, 'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}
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
        raise RuntimeError('C091 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C091 retained finite named-function qualification transferred without old model replay or generated DSP execution')


if __name__ == '__main__':
    main()
