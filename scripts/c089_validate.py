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
SELF, AUDITOR = (P / 'scripts' / name for name in ('c089_validate.py', 'c089_event_object_admission.py'))
PARENT, HELPER = (P / 'scripts' / name for name in ('c088_validate.py', 'c086_bounded_command.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C089', 'docs/development/C089',
                                    'artifacts/checkpoint-C089-01', 'artifacts/temp-C089-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = 'b6ca579f8174022c39a60aa3e302a9f255c3d2bbad58f10b8854bd75ec57d18c'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = 'c30fe1a9256abece3a3ec80f7c965b7d961e1bf9ff74b99bb919eef9dfad2e62'
REQUIRED_C, REQUIRED_D, CAP = 97160632253, 4 * 1024**3, 64 * 1024**2
COUNTS = {'negative_controls': 10, 'decoder_controls': 4,
          'decoder_positive_controls': 1, 'decoder_negative_controls': 3}
RETAINED_COUNTS = {'positive_profiles': 5, 'negative_controls': 50, 'alias_primitives': 10,
                   'alias_positive_primitives': 6, 'alias_negative_primitives': 4}


def need(ok, reason):
    if not ok:
        raise ValueError('C089 validation refused: ' + reason)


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
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha, 'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C089_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['sources'].get(str(HELPER)) == sha(HELPER) == HELPER_SHA and
         str(AUDITOR) in frozen['sources'], 'reviewed current and immutable inherited definitions')
    for name, expected in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == expected,
             'frozen finite control count ' + name)
    for name, expected in RETAINED_COUNTS.items():
        need(type(frozen.get('retained_expected_' + name)) is int and
             frozen['retained_expected_' + name] == expected, 'frozen retained-result count ' + name)
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C089-inputs-v1' and inputs['status'] == 'C089_STATIC_INPUTS_READY' and
         inputs['generated_DSP_executions'] == 0, 'static input scope')
    spec = importlib.util.spec_from_file_location('_c088_definitions_for_c089', PARENT)
    parent = importlib.util.module_from_spec(spec); spec.loader.exec_module(parent)
    state = parent.admission(inputs['roles']['c088_source_review']['sha256'])
    q, helper = state[1][1][0], state[1][1][4]
    q.authenticated(inputs['roles']['c088_runner'], PARENT)
    need(all(frozen['sources'].get(path) == digest for path, digest in state[2]['sources'].items()) and
         frozen['tools'] == state[2]['tools'] and Path(helper.__file__) == HELPER,
         'complete unchanged C088 source/tool closure and command helper')
    return parent, state, frozen, inputs


def retained_check(q, frozen, inputs):
    record = inputs['retained_results']
    path = q.authenticated(record, H / 'RETAINED_C088_RESULTS_01.json')
    need(frozen['sources'].get(str(path)) == record['sha256'], 'frozen retained-result manifest')
    retained = read(path)
    need(retained['schema'] == 'C089-retained-structural-results-v1' and
         retained['campaign_pass'] is False and retained['expected_counts'] == RETAINED_COUNTS,
         'partial C088 results only; original campaign failed')
    need(retained['actual_review'] == inputs['roles']['c088_actual_review'] and
         retained['source_freeze'] == inputs['roles']['c088_source_freeze'], 'fixed partial-review and freeze authority')
    previous = read(q.authenticated(retained['source_freeze']))
    need(previous['sources'].get(retained['auditor']['path']) == retained['auditor']['sha256'],
         'retained auditor belongs to accepted C088 source freeze')
    for name in ('actual_review', 'source_freeze', 'auditor'):
        q.authenticated(retained[name])
    need('Status: C088_ACTUAL_PARTIAL_FAILURE_REVIEWED' in
         Path(retained['actual_review']['path']).read_text(encoding='utf-8'), 'retained partial-failure review status')
    known = {path.casefold(): digest for path, digest in frozen['sources'].items()}
    for root, tree in inputs['closed_trees'].items():
        for name, row in tree['files'].items():
            physical = str(Path(root) / q.relative(name)).casefold()
            need(physical not in known or known[physical] == row['sha256'], 'consistent closed-result identity')
            known[physical] = row['sha256']
    for row in inputs['event_objects']:
        for name in ('object', 'listing'):
            value = row[name]; physical = value['path'].casefold()
            need(physical not in known or known[physical] == value['sha256'], 'consistent canonical object identity')
            known[physical] = value['sha256']
    def bindings(value, depth=0):
        need(depth <= 8, 'bounded retained-result record nesting')
        if type(value) is dict:
            if 'path' in value and 'sha256' in value:
                yield value
            else:
                for item in value.values():
                    yield from bindings(item, depth + 1)
        elif type(value) is list:
            for item in value:
                yield from bindings(item, depth + 1)
    checked = 0
    for name in ('positive_profiles', 'negative_controls', 'alias_primitives'):
        rows = retained[name]
        need(type(rows) is list and len(rows) == RETAINED_COUNTS[name], 'exact retained rows ' + name)
        for row in rows:
            records = list(bindings(row))
            need(records, 'each retained result has physical evidence')
            for value in records:
                need(known.get(value['path'].casefold()) == value['sha256'],
                     'retained evidence belongs to closed tree, canonical role or accepted source')
                q.authenticated(value); checked += 1
    return {**record, **RETAINED_COUNTS, 'campaign_pass': False, 'physical_bindings_checked': checked}


def source_check(parent, state, frozen, inputs):
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    prior = parent.source_check(*state)
    q, job_api = state[1][1][0], state[1][1][1][0]
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous current source map')
        aliases.add(path.casefold())
        if path not in state[2]['sources']:
            job_api.ordinary(path); need(sha(path) == digest, 'fresh current source ' + path)
    for record in inputs['roles'].values():
        q.authenticated(record)
    q.authenticated(inputs['roles']['c088_source_freeze'], parent.FREEZE)
    q.authenticated(inputs['roles']['c088_source_review'], parent.REVIEW)
    need(inputs['roles']['c088_source_freeze']['sha256'] == state[2]['_freeze_sha256'] and
         inputs['event_objects'] == state[3]['event_objects'], 'same accepted source freeze and six canonical object roles')
    preserved = q.closed_trees(job_api, inputs['closed_trees'], (parent.H, parent.PD, parent.A, parent.T))
    retained = retained_check(q, frozen, inputs)
    return {'inherited': prior, 'current_sources': len(frozen['sources']), 'closed_C088': preserved,
            'event_object_profiles': 6, 'retained_results': retained,
            'inputs': bound(INPUTS), 'freeze_sha256': frozen['_freeze_sha256']}


def resources(parent, state, windows, job=None, include_git=False):
    job_api = state[1][1][1][0]
    old = parent.resources(state[0], state[1], windows, job, include_git)
    output = [job_api.inventory(root, True) for root in (H, PD, A)]
    temporary = job_api.inventory(T)
    operational = []
    for path in (SELF, AUDITOR):
        job_api.ordinary(path); operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors = list(old['errors'])
    actual = old['inherited_C087']['inherited_C086']['inherited_C085']['inherited_C083']
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C089 actual free disk below inherited holds plus output and temporary pools')
    if total > CAP or temporary['bytes'] > CAP:
        errors.append('C089 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C088': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'each_new_pool_cap_bytes': CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'errors': errors, 'new_build_capacity_bytes': 0,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def inspect_receipt(q, frozen, inputs):
    root = A / 'audit'; receipt_path = root / 'RECEIPT_01.json'; receipt = read(receipt_path)
    need(receipt['status'] == 'C089_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS' and receipt['positive_profiles'] == 1 and
         receipt['generated_DSP_executions'] == 0 and receipt['machine_semantic_admission'] is False and
         receipt['linked_image_admission'] is False and receipt['runtime_DSP_evidence'] is False,
         'auditor finite structural verdict and scope')
    for name, expected in COUNTS.items():
        need(type(receipt.get(name)) is int and receipt[name] == frozen['expected_' + name] == expected,
             'exact typed auditor count ' + name)
    retained = retained_check(q, frozen, inputs)
    expected_retained = {**inputs['retained_results'], **RETAINED_COUNTS, 'campaign_pass': False}
    combined = {**RETAINED_COUNTS, 'positive_profiles': 6, 'negative_controls': 60, 'structural_only': True}
    need(receipt['retained_results'] == expected_retained and receipt['combined_qualification'] == combined,
         'fresh one-profile result plus exact retained five-profile qualification without replay')
    actual = {}
    for path in root.rglob('*'):
        if path.is_file() and path != receipt_path:
            actual[q.relative(path.relative_to(root).as_posix())] = sha(path)
    need(actual == receipt['artifacts'], 'all actual auditor artifacts bound exactly')
    return {'receipt': bound(receipt_path), 'positive_profiles': 1, **COUNTS,
            'retained_results': retained, 'combined_qualification': combined,
            'artifact_count': len(actual), 'machine_semantic_admission': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser(); parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True); args = parser.parse_args()
    parent, state, frozen, inputs = admission(args.source_review_sha256)
    q, job_api, helper = state[1][1][0], state[1][1][1][0], state[1][1][4]
    job_api.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'command_helper': bound(HELPER),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'inputs': bound(INPUTS),
         'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False, 'generated_DSP_executions': 0})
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
        need(not A.exists() and not T.exists(), 'fresh C089 output and temporary roots')
        A.mkdir(); T.mkdir()
        prior_invocation = q.A / 'admission-test.invocation.json'
        prior_digest = state[1][1][3]['closed_trees'][str(q.A)]['files']['admission-test.invocation.json']['sha256']
        environment = dict(read(q.authenticated({'path': str(prior_invocation), 'sha256': prior_digest}))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'audit'))
        python = str(Path(sys.executable).resolve())
        need(python in state[2]['tools'], 'pinned Python auditor executable')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(AUDITOR), '--inputs', str(INPUTS), '--output', str(A / 'audit')],
            environment, A / 'audit-command', {'path': python, 'sha256': state[2]['tools'][python]},
            source_provider, resource_provider)
        audited = inspect_receipt(q, frozen, inputs)
        outcome = {'status': 'C089_EVENT_OBJECT_STRUCTURAL_TESTS_PASS', 'auditor': audited,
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
        raise RuntimeError('C089 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C089 Latched O3 passed fresh finite structural admission; retained five profiles bound without replay; no generated DSP execution')


if __name__ == '__main__':
    main()
