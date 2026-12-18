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
SELF, ENGINE, WITNESS = (P / 'scripts' / name for name in
                         ('c090_validate.py', 'c090_event_semantics.py', 'c090_event_witness.py'))
PARENT, HELPER = (P / 'scripts' / name for name in ('c089_validate.py', 'c086_bounded_command.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C090', 'docs/development/C090',
                                    'artifacts/checkpoint-C090-01', 'artifacts/temp-C090-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = 'deb4401f295fb6996901758be0bf062804b904dd645485ed20291d663fcc84cc'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = '2699859259453505c00acea86532f5b4ca3a9c52503de4557eb8181db7483de1'
REQUIRED_C, REQUIRED_D, CAP = 97294849981, 4 * 1024**3, 64 * 1024**2
COUNTS = {'positive_profiles': 6, 'baseline_calls': 144, 'baseline_successful_frames': 30,
          'negative_controls': 12, 'control_probe_calls': 12, 'total_calls': 156}
SELECTED = ['aud_query_events', 'aud_process_events']
BUDGETS = {'call_limit': 512, 'per_call_step_limit': 500000, 'aggregate_step_limit': 5000000,
           'role_report_cap_bytes': 2 * 1024**2, 'control_failure_cap_bytes': 256 * 1024}


def need(ok, reason):
    if not ok:
        raise ValueError('C090 validation refused: ' + reason)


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


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C090_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['sources'].get(str(HELPER)) == sha(HELPER) == HELPER_SHA and
         frozen['engine_sha256'] == frozen['sources'].get(str(ENGINE)) == sha(ENGINE) and
         frozen['witness_sha256'] == frozen['sources'].get(str(WITNESS)) == sha(WITNESS),
         'reviewed current and immutable inherited definitions')
    for name, expected in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == expected,
             'frozen finite count ' + name)
    need(frozen['selected_functions'] == SELECTED and frozen['budgets'] == BUDGETS and
         frozen['finite_DSP_semantic_interpreter_authorized'] is True and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'fresh_compiler_linker_disassembler_runs_authorized', 'retained_results_replay_authorized')) and
         frozen['remaining_percentage_floor'] is None, 'frozen selected-function authority and budgets')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C090-inputs-v1' and inputs['status'] == 'C090_SEMANTIC_INPUTS_READY' and
         inputs['generated_DSP_executions'] == 0, 'finite input scope')
    spec = importlib.util.spec_from_file_location('_c089_definitions_for_c090', PARENT)
    parent = importlib.util.module_from_spec(spec); spec.loader.exec_module(parent)
    state = parent.admission(inputs['roles']['c089_source_review']['sha256'])
    base = state[1][1][1]
    q, helper = base[0], base[4]
    q.authenticated(inputs['roles']['c089_runner'], PARENT)
    need(all(frozen['sources'].get(path) == digest for path, digest in state[2]['sources'].items()) and
         frozen['tools'] == state[2]['tools'] and Path(helper.__file__) == HELPER,
         'complete unchanged C089 source/tool closure and command helper')
    return parent, state, frozen, inputs


def source_check(parent, state, frozen, inputs):
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    prior = parent.source_check(*state)
    base = state[1][1][1]; q, job_api = base[0], base[1][0]
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous current source map')
        aliases.add(path.casefold())
        if path not in state[2]['sources']:
            job_api.ordinary(path); need(sha(path) == digest, 'fresh current source ' + path)
    for record in inputs['roles'].values():
        q.authenticated(record)
    q.authenticated(inputs['roles']['c089_source_freeze'], parent.FREEZE)
    q.authenticated(inputs['roles']['c089_source_review'], parent.REVIEW)
    need(inputs['roles']['c089_source_freeze']['sha256'] == state[2]['_freeze_sha256'] and
         inputs['event_objects'] == state[3]['event_objects'], 'accepted source freeze and six canonical object roles')
    preserved = q.closed_trees(job_api, inputs['closed_trees'], (parent.H, parent.PD, parent.A, parent.T))
    reports = {(row['profile'], row['optimization']): row['report'] for row in inputs['structural_reports']}
    roles = {(row['profile'], row['optimization']): row for row in inputs['event_objects']}
    need(len(reports) == len(roles) == 6 and reports.keys() == roles.keys(), 'exact six report-role joins')
    for key, record in reports.items():
        path = q.authenticated(record)
        need(frozen['sources'].get(str(path)) == record['sha256'], 'frozen original structural report')
    sources = {row['profile']: row['source'] for row in inputs['canonical_sources']}
    need(len(sources) == 3 and set(sources) == {'incoming', 'computed', 'latched'}, 'three independent canonical sources')
    for record in sources.values():
        path = q.authenticated(record)
        need(frozen['sources'].get(str(path)) == record['sha256'], 'frozen canonical source')
    return {'inherited': prior, 'current_sources': len(frozen['sources']), 'closed_C089': preserved,
            'event_object_profiles': 6, 'selected_functions': SELECTED, 'inputs': bound(INPUTS),
            'freeze_sha256': frozen['_freeze_sha256'], 'prior_campaigns_replayed': False}


def resources(parent, state, windows, job=None, include_git=False):
    job_api = state[1][1][1][1][0]
    old = parent.resources(state[0], state[1], windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, ENGINE, WITNESS):
        job_api.ordinary(path); operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors = list(old['errors'])
    actual = old['inherited_C088']['inherited_C087']['inherited_C086']['inherited_C085']['inherited_C083']
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C090 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C090 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C089': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def inspect_receipt(q, frozen, inputs):
    root = A / 'semantics'; receipt_path = root / 'RECEIPT_01.json'; receipt = read(receipt_path)
    need(receipt['status'] == 'C090_EVENT_SELECTED_SEMANTICS_PASS' and
         receipt['selected_functions'] == SELECTED and receipt['selected_function_semantic_admission'] is True and
         receipt['all_export_semantic_admission'] is False and receipt['linked_image_admission'] is False and
         receipt['runtime_DSP_evidence'] is False and type(receipt['generated_DSP_executions']) is int and
         receipt['generated_DSP_executions'] == 0, 'finite semantic verdict and exact authority limits')
    for name, expected in COUNTS.items():
        need(type(receipt.get(name)) is int and receipt[name] == frozen['expected_' + name] == expected,
             'exact typed semantic count ' + name)
    need(type(receipt['aggregate_steps']) is int and 0 < receipt['aggregate_steps'] <= BUDGETS['aggregate_step_limit'] and
         receipt['total_calls'] == receipt['baseline_calls'] + receipt['control_probe_calls'] <= BUDGETS['call_limit'],
         'finite aggregate instruction and conserved request counts')
    need(receipt['inputs'] == bound(INPUTS) and
         receipt['source_freeze_sha256'] == frozen['_freeze_sha256'] and
         receipt['engine_sha256'] == frozen['engine_sha256'] and
         receipt['witness_sha256'] == frozen['witness_sha256'] and
         receipt['physical_facts_sha256'] == frozen['physical_facts_sha256'],
         'same admitted input, source, witness and physical-fact authority')
    actual = {}
    for path in root.rglob('*'):
        if path.is_file() and path != receipt_path:
            actual[q.relative(path.relative_to(root).as_posix())] = sha(path)
    need(actual == receipt['artifacts'], 'all actual semantic artifacts bound exactly')
    return {'receipt': bound(receipt_path), **COUNTS, 'aggregate_steps': receipt['aggregate_steps'],
            'artifact_count': len(actual), 'selected_functions': SELECTED,
            'selected_function_semantic_admission': True, 'all_export_semantic_admission': False,
            'linked_image_admission': False, 'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser(); parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True); args = parser.parse_args()
    parent, state, frozen, inputs = admission(args.source_review_sha256)
    base = state[1][1][1]; q, job_api, helper = base[0], base[1][0], base[4]
    job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'command_helper': bound(HELPER),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'inputs': bound(INPUTS),
         'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False,
         'selected_functions': SELECTED, 'generated_DSP_executions': 0})
    windows = usage = outcome = None; error, checks, failures = None, {}, []
    source_provider = lambda: source_check(parent, state, frozen, inputs)
    def resource_provider(label, job=None):
        sample = resources(parent, state, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider(); windows, usage = job_api.Windows(), job_api.Usage(args.usage_context)
        usage.check(); resource_provider('preflight')
        need(not A.exists() and not T.exists(), 'fresh C090 output and temporary roots')
        A.mkdir(); T.mkdir()
        prior_invocation = q.A / 'admission-test.invocation.json'
        prior_digest = base[3]['closed_trees'][str(q.A)]['files']['admission-test.invocation.json']['sha256']
        environment = dict(read(q.authenticated({'path': str(prior_invocation), 'sha256': prior_digest}))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'semantics'))
        python = str(Path(sys.executable).resolve())
        need(python in state[2]['tools'], 'pinned Python interpreter executable')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(ENGINE), '--inputs', str(INPUTS), '--output', str(A / 'semantics')],
            environment, A / 'semantics-command', {'path': python, 'sha256': state[2]['tools'][python]},
            source_provider, resource_provider)
        audited = inspect_receipt(q, frozen, inputs)
        outcome = {'status': 'C090_EVENT_SELECTED_SEMANTIC_TESTS_PASS', 'semantics': audited,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'inputs': bound(INPUTS), 'Python_interpreter_campaigns': 1,
                   'fresh_compiler_linker_disassembler_runs': 0, 'selected_function_semantic_admission': True,
                   'all_export_semantic_admission': False, 'linked_image_admission': False,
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
        raise RuntimeError('C090 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C090 selected LLVM event functions passed finite semantics; no generated DSP execution')


if __name__ == '__main__':
    main()
