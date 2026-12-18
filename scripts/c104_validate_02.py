import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H, PD, A, B = (P / x for x in ('artifacts/development-C104', 'docs/development/C104', 'artifacts/checkpoint-C104-01', 'artifacts/build-C104-01'))
SELF, DELEGATE = P / 'scripts/c104_validate_02.py', P / 'scripts/c104_validate.py'
POLICY, FREEZE, REVIEW = (PD / x for x in ('RESOURCE_POLICY_02.json', 'RESOURCE_FREEZE_02.json', 'RESOURCE_SOURCE_REVIEW_02.md'))
DELEGATE_REVIEW = PD / 'SOURCE_REVIEW_01.md'
DELEGATE_SHA = '375814214402519e151e058d33564c08237f4f22b39632ba5bf4a848c1dd5ef4'
DELEGATE_REVIEW_SHA = 'e577358c0f3c2c4b4de83339805c6ab2210293056aad74a5d51b7a365b6dfc90'
POLICY_SHA = '12034cdf3e81f19f8a1f90ee296fad7bbce47f91fceedb39733437354039155d'
CREDIT, ORIGINAL_C, REQUIRED_C, REQUIRED_D = 9663676416, 103355619261, 93691942845, 4294967296
W = Path(r'C:\Users\profe\.codex\worktrees')
ROOTS = [W / 'c35/MusicalQCompiler/artifacts/build-C053-01', W / 'c35/MusicalQCompiler/artifacts/temp-C055-01',
    W / 'c057-native-completion-events/MusicalQCompiler/artifacts/temp-C057-01',
    W / 'c060-native-event-arithmetic/MusicalQCompiler/artifacts/temp-C060-01',
    W / 'c060-native-event-arithmetic-r2/MusicalQCompiler/artifacts/temp-C060-02', P / 'artifacts/temp-C064-01', P / 'artifacts/temp-C064-02']
ROWS = [
    (83, 96288217021, 'free disk below unchanged inherited holds plus C083 additions'),
    (85, 96623761341, 'C085 actual free disk below inherited holds plus new three pools'),
    (86, 96757979069, 'C086 actual free disk below inherited holds plus output and temporary pools'),
    (87, 96892196797, 'C087 actual free disk below inherited holds plus output and temporary pools'),
    (88, 97026414525, 'C088 actual free disk below inherited holds plus output and temporary pools'),
    (89, 97160632253, 'C089 actual free disk below inherited holds plus output and temporary pools'),
    (90, 97294849981, 'C090 actual free disk below inherited holds plus output and temporary pools'),
    (91, 97429067709, 'C091 actual free disk below inherited holds plus output and temporary pools'),
    (92, 97563285437, 'C092 actual free disk below inherited holds plus output and temporary pools'),
    (93, 97697503165, 'C093 actual free disk below inherited holds plus output and temporary pools'),
    (94, 97715328957, 'C094 free disk below inherited holds plus new capture/temp capacity'),
    (95, 97749931965, 'C095 free disk below inherited holds plus32MiB output/1MiB temp'),
    (96, 97784534973, 'C096 free disk below inherited holds plus32MiB output/1MiB temp'),
    (97, 100066236349, 'C097 free disk below all old holds plus2GiB build/64MiB output/64MiB temp'),
    (98, 102347937725, 'C098 free disk below all old holds plus2GiB build/64MiB output/64MiB temp'),
    (99, 102750590909, 'C099 free disk below all old holds plus256MiB build/64MiB output/64MiB temp'),
    (100, 102951917501, 'C100 free disk below inherited holds plus128MiB build/32MiB output/32MiB temp'),
    (101, 103153244093, 'C101 free disk below retained holds plus128MiB build/32MiB output/32MiB temp'),
    (103, 103254955965, 'retained holds plus C102 metadata and C10364/16/16MiB'),
    (104, 103355619261, 'retained holds plus C104 additional96MiB')]
CHAIN = [104, 103, 101, 100, 99, 98, 97, 96, 95, 94, 94, 94, 93, 93, 92, 91, 90, 89, 88, 87, 86, 85, 83]


def need(value, reason):
    if not value:
        raise ValueError('C104 resource successor refused: ' + reason)


def ordinary(path, directory=False):
    path = Path(path)
    for item in (path, *path.parents):
        need(not item.lstat().st_file_attributes & 0x400, 'ordinary path without reparses ' + str(item))
    need(path.is_dir() if directory else path.is_file(), 'expected ordinary type ' + str(path))


def sha(path):
    ordinary(path)
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def pairs(rows):
    out = {}
    for key, value in rows:
        need(key not in out, 'duplicate JSON key')
        out[key] = value
    return out


def read(path):
    ordinary(path)
    need(Path(path).stat().st_size <= 2 * 1024**2, 'bounded metadata before allocation')
    return json.loads(Path(path).read_bytes(), object_pairs_hook=pairs,
        parse_constant=lambda value: need(False, 'nonfinite JSON token ' + value))


def save(path, value):
    raw = (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as out:
        out.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'bounded metadata prefix retained')


def exact(a, b):
    if type(a) is not type(b):
        return False
    if type(b) is dict:
        return a.keys() == b.keys() and all(exact(a[k], v) for k, v in b.items())
    if type(b) is list:
        return len(a) == len(b) and all(exact(x, y) for x, y in zip(a, b))
    return a == b


def policy_check(policy):
    expected = {'schema': 'C104-prospective-resource-policy-v2', 'status': 'PROSPECTIVE_UNUSED_CAPACITY_RETIREMENT',
        'credit_bytes': CREDIT, 'original_required_c_bytes': ORIGINAL_C, 'required_c_bytes': REQUIRED_C,
        'required_d_bytes': REQUIRED_D, 'contingency_bytes': 68719476736, 'active_C104_capacity_bytes': 100663296,
        'remaining_percentage_floor': None}
    need(all(key in policy and exact(policy[key], value) for key, value in expected.items()), 'exact nine-GiB prospective accounting')
    need(all(policy[key] is False for key in ('physical_deletion_authorized', 'retired_roots_future_writes_authorized',
        'execution_authorized', 'old_results_relabelled', 'existing_caps_changed', 'previous_build_credit_reapplied')), 'unchanged physical/history/authority boundaries')
    groups = [{'id': 'C053-failed-attempt01-build-and-temp', 'capacity_bytes': 5 * 1024**3, 'roots': [str(ROOTS[0])]},
        {'id': 'C055-temp', 'capacity_bytes': 1024**3, 'roots': [str(ROOTS[1])]},
        {'id': 'C057-temp', 'capacity_bytes': 1024**3, 'roots': [str(ROOTS[2])]},
        {'id': 'C060-shared-temp', 'capacity_bytes': 1024**3, 'roots': [str(x) for x in ROOTS[3:5]]},
        {'id': 'C064-shared-temp', 'capacity_bytes': 1024**3, 'roots': [str(x) for x in ROOTS[5:7]]}]
    roots = [{'path': str(path), 'directories': ['temp'] if index == 0 else [], 'files': {}} for index, path in enumerate(ROOTS)]
    predicates = [{'era': 'C%03d' % era, 'required_c_bytes': minimum, 'error': error} for era, minimum, error in ROWS]
    need(exact(policy['retirement_groups'], groups) and exact(policy['empty_roots'], roots) and
         exact(policy['era_predicates'], predicates) and sum(row['capacity_bytes'] for row in groups) == CREDIT,
         'fixed groups, shared attempts, empty populations and era predicates')
    need(type(policy['basis']) is list and 1 <= len(policy['basis']) <= 64, 'bounded actual source/evidence basis')


def empty_check():
    for index, root in enumerate(ROOTS):
        ordinary(root, True)
        directories, files, entries = [], [], 0
        for current, names, leaves in os.walk(root, followlinks=False):
            for name in sorted(names + leaves):
                entries += 1
                need(entries <= 32, 'bounded retired-root membership')
                path = Path(current) / name
                ordinary(path, path.is_dir())
                (directories if path.is_dir() else files).append(path.relative_to(root).as_posix())
        need(not files and directories == (['temp'] if index == 0 else []), 'exact immutable retired empty root ' + str(root))
    return {'roots': 7, 'files': 0, 'directories': 1, 'future_writes_authorized': False}


def authority_check(context):
    need(context['freeze_record'] == bound(FREEZE) and context['review_record'] == bound(REVIEW), 'unchanged successor authority')
    need(bound(POLICY) == context['frozen']['policy'] and sha(POLICY) == POLICY_SHA, 'unchanged exact prospective policy')
    policy_check(context['policy'])
    seen = set()
    for path, digest in context['frozen']['additional_sources'].items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', digest), 'unique absolute successor source')
        seen.add(path.casefold())
        need(sha(path) == digest, 'successor physical source ' + path)
    seen = set()
    for record in context['policy']['basis']:
        need(type(record) is dict and set(record) == {'path', 'sha256'} and Path(record['path']).is_absolute() and
             record['path'].casefold() not in seen, 'unique explicit source/evidence basis')
        seen.add(record['path'].casefold())
        need(context['frozen']['additional_sources'].get(record['path']) == record['sha256'] == sha(record['path']), 'physical basis hash')
    return {'additional_sources': len(context['frozen']['additional_sources']), 'basis_files': len(seen),
        'retired_empty_populations': empty_check(), 'policy': bound(POLICY)}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows successor')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) and sha(REVIEW) == review_sha, 'exact accepted successor review')
    frozen = read(FREEZE)
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C104_RESOURCE_SUCCESSOR_ACCEPTED' in text and sha(FREEZE) in text and
         frozen['schema'] == 'C104-resource-successor-freeze-v2' and frozen['status'] == 'SOURCE_FROZEN_NOT_EXECUTED' and
         frozen['execution_authorized'] is False, 'accepted frozen plan without automatic execution permission')
    need(type(frozen['expected_reset']) is int and frozen['expected_reset'] == 1793382055 and
         frozen['remaining_percentage_floor'] is None and exact(frozen['expected_commands'], {'build': 1, 'emit': 1, 'artifacts': 7}) and
         all(frozen[key] is False for key in ('generated_DSP_execution_authorized', 'old_campaign_replay_authorized',
             'unchanged_retry_authorized', 'retired_roots_future_writes_authorized')), 'exact frozen reset, counts and scope')
    need(frozen['runner'] == bound(SELF) and frozen['delegate'] == bound(DELEGATE) and sha(DELEGATE) == DELEGATE_SHA and
         frozen['delegate_review'] == bound(DELEGATE_REVIEW) and sha(DELEGATE_REVIEW) == DELEGATE_REVIEW_SHA and
         frozen['policy'] == bound(POLICY) and sha(POLICY) == POLICY_SHA, 'fixed definitions and authorities before import')
    context = {'frozen': frozen, 'policy': read(POLICY), 'freeze_record': bound(FREEZE), 'review_record': bound(REVIEW)}
    for record in [frozen[x] for x in ('runner', 'delegate', 'delegate_review', 'policy')]:
        need(frozen['additional_sources'].get(record['path']) == record['sha256'], 'consumed successor role pinned')
    authority_check(context)
    spec = importlib.util.spec_from_file_location('_c104_unchanged_definitions_for_resource02', DELEGATE)
    delegate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(delegate)
    context.update(delegate=delegate, inherited=delegate.admission(DELEGATE_REVIEW_SHA))
    return context


def source_check(context, full=True):
    own = authority_check(context)
    old = context['delegate'].source_check(context['inherited'], full)
    return {'definition_epoch': bound(DELEGATE), 'unchanged_definition_sources': old, 'successor': own,
        'operational_launcher': bound(SELF), 'project_semantic_calls': 0}


def qualify_resource_sample(raw, policy):
    policy_check(policy)
    rules = {minimum: (era, error) for era, minimum, error in ROWS}
    minima = {era: minimum for era, minimum, _ in ROWS}
    nodes, node = [], raw
    for depth in range(32):
        need(type(node) is dict and type(node.get('required_c_bytes')) is int and node['required_c_bytes'] in rules and
             type(node.get('required_d_bytes')) is int and node['required_d_bytes'] == REQUIRED_D and
             type(node.get('errors')) is list and all(type(x) is str for x in node['errors']), 'exact local resource schema')
        nodes.append(node)
        children = [x for x in node if x.startswith('inherited_C')]
        need(len(children) <= 1, 'one resource ancestry edge')
        if not children:
            break
        node = node[children[0]]
    else:
        need(False, 'bounded resource ancestry')
    need([x['required_c_bytes'] for x in nodes] == [minima[era] for era in CHAIN], 'exact twenty-three-node resource ancestry')
    actual = nodes[-1]
    free_c, free_d = actual.get('free_c_bytes'), actual.get('free_d_bytes')
    need(type(free_c) is type(free_d) is int and free_c >= 0 and free_d >= 0, 'actual unchanged free byte observations')
    known = {error for _, _, error in ROWS}
    qualified, verdicts = [], []
    if free_d < REQUIRED_D:
        qualified.append('unchanged actual D free-space requirement failed')
    for index, local in enumerate(nodes):
        child = nodes[index + 1] if index + 1 < len(nodes) else None
        prior = child['errors'] if child else []
        need(local['errors'][:len(prior)] == prior, 'preserved cumulative resource error prefix')
        own = local['errors'][len(prior):]
        minimum = local['required_c_bytes']; era, disk_error = rules[minimum]
        owns_predicate = child is None or child['required_c_bytes'] != minimum
        if owns_predicate:
            expected_old_failure = free_c < minimum or free_d < REQUIRED_D
            need(own.count(disk_error) == int(expected_old_failure), 'old local disk flag agrees with actual C/D and era')
            need(not any(error in known and error != disk_error for error in own), 'no foreign era free-C error')
            revised = minimum - CREDIT
            if free_c < revised:
                qualified.append('C%03d actual C free bytes below prospective %d' % (era, revised))
            verdicts.append({'era': 'C%03d' % era, 'original_required_c_bytes': minimum, 'prospective_required_c_bytes': revised,
                'raw_disk_error_present': expected_old_failure, 'actual_c_bytes': free_c, 'actual_d_bytes': free_d,
                'prospective_C_eligible': free_c >= revised, 'unchanged_D_eligible': free_d >= REQUIRED_D})
            qualified.extend(error for error in own if error != disk_error)
        else:
            need(not any(error in known for error in own), 'recovery has no independent free-C predicate')
            qualified.extend(own)
    return {'raw_definition_resources': raw, 'raw_definition_errors': list(raw['errors']), 'credit_bytes': CREDIT,
        'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'era_verdicts': verdicts,
        'actual_free_c_bytes': free_c, 'actual_free_d_bytes': free_d, 'errors': qualified,
        'raw_observations_or_errors_modified': False, 'new_percentage_floor': None}


def resources(context, windows, job=None, include_git=False):
    physical = authority_check(context)
    raw = context['delegate'].resources(context['inherited'], windows, job, include_git)
    try:
        result = qualify_resource_sample(raw, context['policy'])
    except BaseException:
        result = {'raw_definition_resources': raw, 'raw_definition_errors': list(raw.get('errors', [])),
            'errors': ['prospective resource transformation refused'], 'transformation_error': traceback.format_exc(),
            'raw_observations_or_errors_modified': False}
    total = raw['output_total_bytes'] + SELF.stat().st_size
    if total > context['delegate'].POLICY['output_cap_bytes']:
        result['errors'].append('C104 shared output including operational successor exceeds cap')
    result.update(successor_physical_authority=physical, operational_launcher_bytes=SELF.stat().st_size,
        output_total_bytes=total, output_cap_bytes=context['delegate'].POLICY['output_cap_bytes'], resource_policy=bound(POLICY))
    return result


def provenance(context):
    return {'runner': bound(DELEGATE), 'definition_epoch': bound(DELEGATE), 'operational_launcher': bound(SELF),
        'resource_policy': bound(POLICY), 'resource_source_freeze': bound(FREEZE), 'resource_source_review': bound(REVIEW),
        'source_freeze': context['inherited']['source_freeze'], 'inputs': context['inherited']['frozen']['inputs']}


def predecessor(context, phase):
    if phase == 'build':
        return
    old = 'build' if phase == 'emit' else 'emit'
    receipt_path, post_path, attempt_path = A / old / 'RECEIPT_01.json', H / (old.upper() + '_POSTCHECK_01.json'), H / (old.upper() + '_ATTEMPT_01.json')
    receipt, post, attempt = read(receipt_path), read(post_path), read(attempt_path)
    for value in (receipt, post, attempt):
        need(all(value.get(key) == expected for key, expected in provenance(context).items()), 'same operational launcher, policy and definition epoch in predecessor')
    need(post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(receipt_path), 'clean accepted predecessor postcheck')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'emit', 'artifacts'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    delegate, old = context['delegate'], context['inherited']
    old['usage_context'] = bound(args.usage_context)
    api = old['job_api']; windows = api.Windows()
    usage = old['inherited']['inherited']['parent'].Usage(api, args.usage_context)
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {**provenance(context), 'phase': args.phase,
        'usage_context': old['usage_context'], 'unchanged_retry_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, stem, dependencies):
        def check():
            observed = source_check(context, False)
            for record in dependencies:
                need(bound(record['path']) == record, 'accepted artifact input before job')
            return {'source': observed, 'actual_artifact_inputs': dependencies}
        executable = {'path': argv[0], 'sha256': old['frozen']['tools'][argv[0]]} if argv[0] in old['frozen']['tools'] else bound(B / 'c104_internal_llvm_emission.exe')
        raw, result = old['helper'].command(api, windows, usage, argv, env, stem, executable, check, resource_provider)
        for record in dependencies:
            need(bound(record['path']) == record, 'same accepted artifact input after job')
        return raw, result
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['usage_before'] = usage.check()
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        predecessor(context, args.phase)
        env = delegate.environment(old)
        need(exact(env, old['frozen']['environment']), 'unchanged frozen explicit environment')
        outcome = {'build': delegate.build, 'emit': delegate.emit, 'artifacts': delegate.artifacts}[args.phase](old, invoke, env)
        outcome.update(**provenance(context), runtime_admission=False, reference_ticks=0, host_calls=0, generated_DSP_executions=0, benchmarks=0)
        if args.phase != 'build':
            before = 'build' if args.phase == 'emit' else 'emit'
            outcome.update(predecessor_receipt=bound(A / before / 'RECEIPT_01.json'), predecessor_postcheck=bound(H / (before.upper() + '_POSTCHECK_01.json')))
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {**provenance(context), 'action_error': error, 'completed_outcome': outcome, 'generated_DSP_executions': 0})
    finally:
        for label, action in [('source', lambda: source_check(context)), ('resources', lambda: resource_provider('postcheck')), ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {**provenance(context), 'action_error': error, 'errors': errors, 'checks': checks,
            'receipt': bound(receipt) if receipt.exists() else None, 'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'phase and full final checks passed')
    print('C104 resource02 ' + args.phase + ' PASS; static construction only; no generated DSP executed')


if __name__ == '__main__':
    main()
