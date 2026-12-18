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
H, PD, A, T = (P / name for name in ('artifacts/development-C105', 'docs/development/C105',
    'artifacts/checkpoint-C105-01', 'artifacts/temp-C105-01'))
PREPARATION = P / 'docs/development/C106'
SELF, PARENT = P / 'scripts/c105_validate.py', P / 'scripts/c104_validate_03.py'
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md'
PARENT_REVIEW = P / 'docs/development/C104/RESOURCE_SOURCE_REVIEW_03.md'
PARENT_SHA = '8923eb61e9009660b6bbd0b227689fde371c031f07d3bba6422b46a97da1ba0e'
PARENT_REVIEW_SHA = '19eefab1c9effd0d8c9e0ca9537b0841cf14bf805247727ee5548de860a48970'
CANDIDATE = H / 'c105_admission_candidate.py'
CANDIDATE_SHA = '08566b43a13cc5c52344577c1114d2186d8aa4416ae2ee74bd40b1f410224d35'
CONTROLS = H / 'c105_controls_candidate.py'
CONTROLS_SHA = 'fe54c77545ba7deddc659dec270ecc8a03d8c92da8080537fd81503da86a72f9'
CANONICAL = P / 'scripts/audit_c014.py'
CANONICAL_SHA = 'cf836c1c644d47190179404b705b84f1d11d3fcf8c3b8cbd045b6868d6182e73'
HELPER = P / 'scripts/c097_bounded_command.py'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
CLOSED = P / 'artifacts/development-C104/CLOSED_01.json'
CLOSED_SHA = '77a8999b4b110260aefa0bf58b1d882aa819697f8b31ed720eda7d67972e2c23'
OBJDUMP = Path('C:/Program Files/LLVM/bin/llvm-objdump.exe')
OBJDUMP_SHA = 'bfdc5de7c990d201a1393dea95a9dae6dac2dd42f50f5f367b215ec73ae1f5aa'
LINK = P / 'artifacts/build-C104-01/link'
CAP, OUTPUT_CAP, TEMP_CAP = 2 * 1024**2, 8 * 1024**2, 1024**2
REQUIRED_C, REQUIRED_D = 81594380189, 4294967296
INPUTS = {
    'artifacts_receipt': ('artifacts/checkpoint-C104-01/artifacts/RECEIPT_01.json', '753ca12e458e86c02cc780d872894b0dbe37d3a45b2240bfa88af09a2310a644'),
    'artifacts_postcheck': ('artifacts/development-C104/ARTIFACTS_POSTCHECK_01.json', 'a82220a886358351705872cf9e264f1e8285bf5f31a7827d9f45037e21383118'),
    'emit_receipt': ('artifacts/checkpoint-C104-01/emit/RECEIPT_01.json', 'cc949471bc1e94735e20124848a6f69964621598aefa7faade8bda692290ef4e'),
    'emit_postcheck': ('artifacts/development-C104/EMIT_POSTCHECK_01.json', 'be6a4c3b94a215268af2f6d91744367bdb4ec5e0fa18760bde000f31903ac714'),
    'emission_report': ('artifacts/checkpoint-C104-01/emission/REPORT_01.json', '1612d9998da78d9c810317d920d49b0cb0d88bfb3d0d6e62ea93ff061e91a3fd'),
    'object': ('artifacts/build-C104-01/link/llvm.obj', 'c2e269c044ed30999cf9412d65d25a20e150d5f81680f37d76da5b7fcce3c143'),
    'image': ('artifacts/build-C104-01/link/llvm.dll', '52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347'),
    'descriptor': ('artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin', 'af9363c9766b8fc198f91c18b2109653e0f6f0f400cb06324e5570dda645bd20'),
    'object_listing': ('artifacts/checkpoint-C104-01/artifacts/objdump.stdout', '913e1cb4b9267ccc69547c21d3bc7f1cf2e4f1ff1e41c949cd30e2fd2bc8e242'),
    'readobj': ('artifacts/checkpoint-C104-01/artifacts/readobj.stdout', 'a45e71f29f40aef599b29cc3707a08cc786e4f88c7de5f211c97ee06a71f37c5')}
FORBIDDEN = ('build_authorized', 'generated_DSP_execution_authorized', 'old_campaign_replay_authorized', 'unchanged_retry_authorized')


def need(value, reason):
    if not value:
        raise ValueError('C105 refused: ' + reason)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def pairs(rows):
    result = {}
    for key, value in rows:
        need(key not in result, 'duplicate JSON key')
        result[key] = value
    return result


def decode(raw):
    return json.loads(raw, object_pairs_hook=pairs,
        parse_constant=lambda value: need(False, 'nonfinite JSON token ' + value))


def raw(path, wanted=None):
    path = Path(path)
    need(path.is_absolute(), 'absolute selected input')
    for component in (path, *path.parents):
        row = component.lstat()
        need(not row.st_file_attributes & 0x400, 'no reparse selected input')
    before = path.stat()
    need(path.is_file() and before.st_size <= CAP, 'bounded selected file before allocation')
    identity = lambda row: (row.st_dev, row.st_ino, row.st_size, row.st_mtime_ns)
    with path.open('rb') as stream:
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened selected identity')
        data = stream.read(CAP + 1)
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened selected identity after read')
    after = path.stat()
    need(len(data) == before.st_size <= CAP and identity(before) == identity(after), 'same bounded selected file identity')
    need(wanted is None or digest(data) == wanted, 'authenticated selected bytes ' + str(path))
    return data


def bound(path):
    return {'path': str(path), 'sha256': digest(raw(path))}


def sized(path):
    data = raw(path)
    return {'path': str(path), 'sha256': digest(data), 'bytes': len(data)}


def save(path, value):
    data = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    with Path(path).open('xb') as stream:
        stream.write(data[:CAP])
    need(len(data) <= CAP, 'bounded metadata; overflow prefix retained')


def save_bytes(path, data):
    need(type(data) is bytes and len(data) <= CAP, 'bounded immutable retained raw bytes')
    with Path(path).open('xb') as stream:
        stream.write(data)


def load(path, wanted, name):
    source = raw(path, wanted)
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    exec(compile(source, str(path), 'exec', dont_inherit=True), module.__dict__)
    return module


def command_argv():
    return [str(OBJDUMP), '-d', '--x86-asm-syntax=intel', str(LINK / 'llvm.dll')]


def environment(context):
    result = context['inherited']['delegate'].environment(context['inherited']['inherited'])
    result.update(TEMP=str(T), TMP=str(T))
    return result


def closed_maps():
    record = decode(raw(CLOSED, CLOSED_SHA))
    need(record['schema'] == 'C104-static-construction-evidence-closure-v1' and
         record['status'] == 'C104_STATIC_CONSTRUCTION_EVIDENCE_CLOSED', 'actual C104 closed evidence status')
    trees = record['root_members_before_this_record']
    roots = {str(P / name) for name in ('artifacts/development-C104', 'docs/development/C104',
        'artifacts/checkpoint-C104-01', 'artifacts/build-C104-01', 'artifacts/temp-C104-01')}
    need(set(trees) == roots and CLOSED.name not in trees[str(CLOSED.parent)]['files'], 'five closed roots and sole closure self-exclusion')
    row = trees[str(CLOSED.parent)]
    row['files'][CLOSED.name] = {'bytes': len(raw(CLOSED, CLOSED_SHA)), 'sha256': CLOSED_SHA}
    row['file_count'] += 1
    row['bytes'] += row['files'][CLOSED.name]['bytes']
    need(sum(value['file_count'] for value in trees.values()) == 402 and
         sum(value['bytes'] for value in trees.values()) == 35066393, 'inclusive closed C104 population')
    return trees


def provenance(context):
    return {'runner': bound(SELF), 'source_freeze': context['freeze_record'], 'source_review': context['review_record'],
            'parent_runner': bound(PARENT), 'parent_review': bound(PARENT_REVIEW), 'closed_C104': bound(CLOSED),
            'candidate': bound(CANDIDATE), 'controls': bound(CONTROLS), 'canonical': bound(CANONICAL),
            'command_helper': bound(HELPER), 'consumed_inputs': context['frozen']['consumed_inputs']}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows launcher')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None, 'exact accepted review SHA shape')
    review_raw, freeze_raw = raw(REVIEW, review_sha), raw(FREEZE)
    frozen = decode(freeze_raw)
    need('Status: C105_OPERATIONAL_SOURCE_ACCEPTED' in review_raw.decode('utf-8') and digest(freeze_raw) in review_raw.decode('utf-8'),
         'accepted exact C105 frozen source authority')
    need(frozen['schema'] == 'C105-operational-source-freeze-v1' and frozen['status'] == 'SOURCE_FROZEN_NOT_EXECUTED' and
         frozen['execution_authorized'] is False and frozen['runner_sha256'] == digest(raw(SELF)), 'fixed frozen source epoch')
    need(type(frozen['expected_reset']) is int and frozen['expected_reset'] == 1793382055 and frozen['remaining_percentage_floor'] is None and
         frozen['expected_commands'] == 1 and type(frozen['expected_commands']) is int and
         frozen['expected_controls'] == 17 and type(frozen['expected_controls']) is int and
         (frozen['expected_structural_controls'], frozen['expected_canonical_controls'], frozen['expected_prerequisite_controls']) == (13, 3, 1) and
         all(type(frozen[name]) is int for name in ('expected_structural_controls', 'expected_canonical_controls', 'expected_prerequisite_controls')) and
         frozen['required_c_bytes'] == REQUIRED_C and frozen['required_d_bytes'] == REQUIRED_D and
         frozen['output_cap_bytes'] == OUTPUT_CAP and frozen['temporary_cap_bytes'] == TEMP_CAP and
         all(frozen[name] is False for name in FORBIDDEN), 'exact finite counts resources and authority')
    roles = {'parent_runner': (PARENT, PARENT_SHA), 'parent_review': (PARENT_REVIEW, PARENT_REVIEW_SHA),
             'candidate': (CANDIDATE, CANDIDATE_SHA), 'controls': (CONTROLS, CONTROLS_SHA),
             'canonical': (CANONICAL, CANONICAL_SHA), 'helper': (HELPER, HELPER_SHA), 'closed_C104': (CLOSED, CLOSED_SHA)}
    for key, (path, wanted) in roles.items():
        need(frozen[key] == {'path': str(path), 'sha256': wanted} == bound(path), 'fixed consumed source role ' + key)
    need(set(frozen['consumed_inputs']) == set(INPUTS), 'exact ten selected C104 data roles')
    for key, (relative, wanted) in INPUTS.items():
        row = frozen['consumed_inputs'][key]
        need(row == sized(P / relative) and row['sha256'] == wanted, 'fixed selected actual C104 role ' + key)
    for path, wanted in [(SELF, frozen['runner_sha256']), *roles.values(),
                         *((P / relative, wanted) for relative, wanted in INPUTS.values())]:
        need(frozen['additional_sources'].get(str(path)) == wanted, 'selected source additionally pinned')
    parent = load(PARENT, PARENT_SHA, '_c104_resource03_for_c105')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    context = {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'freeze_record': bound(FREEZE),
               'review_record': {'path': str(REVIEW), 'sha256': review_sha}, 'closed': closed_maps()}
    need(frozen['tools'] == inherited['inherited']['frozen']['tools'] and frozen['tools'].get(str(OBJDUMP)) == OBJDUMP_SHA and
         frozen['commands'] == [command_argv()] and frozen['environment'] == environment(context), 'exact one tool command and explicit environment')
    candidate = load(CANDIDATE, CANDIDATE_SHA, '_c105_structural_candidate')
    controls = load(CONTROLS, CONTROLS_SHA, '_c105_controls_candidate')
    need(frozen['control_expectations'] == controls.CONTROL_EXPECTATIONS and len(controls.CONTROL_EXPECTATIONS) == 17 and
         all(frozen['additional_sources'].get(path) == wanted for path, wanted in candidate.dependencies().items()),
         'frozen controls and complete candidate provider definitions')
    context.update(candidate=candidate, controls=controls, api=inherited['inherited']['job_api'],
                   q=inherited['inherited']['q'], helper=inherited['inherited']['helper'])
    predecessor(context)
    return context


def predecessor(context):
    rows = context['frozen']['consumed_inputs']
    artifacts = decode(raw(Path(rows['artifacts_receipt']['path']), rows['artifacts_receipt']['sha256']))
    post = decode(raw(Path(rows['artifacts_postcheck']['path']), rows['artifacts_postcheck']['sha256']))
    emit = decode(raw(Path(rows['emit_receipt']['path']), rows['emit_receipt']['sha256']))
    emit_post = decode(raw(Path(rows['emit_postcheck']['path']), rows['emit_postcheck']['sha256']))
    need(artifacts['status'] == 'C104_INTERNAL_LLVM_ARTIFACTS_BUILT' and artifacts['fresh_commands'] == 7 and
         post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(Path(rows['artifacts_receipt']['path'])) and
         emit_post['action_error'] is None and emit_post['errors'] == [] and emit_post['receipt'] == bound(Path(rows['emit_receipt']['path'])) and
         artifacts['predecessor_receipt'] == bound(Path(rows['emit_receipt']['path'])) and
         artifacts['predecessor_postcheck'] == bound(Path(rows['emit_postcheck']['path'])), 'clean exact receipt-bound C104 predecessors')
    for name in ('object', 'image'):
        filename = 'llvm.obj' if name == 'object' else 'llvm.dll'
        need(artifacts['artifact_files'][filename] == {key: rows[name][key] for key in ('sha256', 'bytes')}, 'actual compiled artifact identity')
    need(all(value.get('generated_DSP_executions') == 0 and value.get('runtime_admission') is False for value in (artifacts, emit)),
         'construction predecessors carry no runtime admission')


def source_check(context, full=True):
    need(bound(FREEZE) == context['freeze_record'] and bound(REVIEW) == context['review_record'], 'unchanged C105 authority')
    seen = set()
    for path, wanted in context['frozen']['additional_sources'].items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', wanted), 'unique selected source identity')
        seen.add(path.casefold())
        need(digest(raw(path, wanted)) == wanted, 'selected physical source identity')
    old = context['parent'].source_check(context['inherited'], full)
    states = {root: context['parent'].strict_walk(Path(root)) for root in context['closed']}
    verified = context.get('_closed_verified')
    if verified is not None:
        need(states == verified, 'same-process closed C104 namespace and file identities')
    checked = None
    if full and verified is None:
        checked = context['q'].closed_trees(context['api'], context['closed'], tuple(Path(root) for root in context['closed']))
        need(checked == {'files_hashed': 402, 'bytes_hashed': 35066393}, 'full inclusive C104 content closure')
        need(states == {root: context['parent'].strict_walk(Path(root)) for root in context['closed']}, 'closed C104 stable across content hashes')
        context['_closed_verified'] = states
    predecessor(context)
    return {'inherited_C104': old, 'additional_sources': len(seen), 'closed_C104_content': checked,
            'same_process_closed_content_reused': verified is not None, 'closed_C104_files': 402,
            'closed_C104_bytes': 35066393, 'project_semantic_calls': 0}


def local_pools(context):
    pools = {str(root): context['parent'].strict_walk(root, absent=True) for root in (H, PD, A, T, PREPARATION)}
    output = sum(pools[str(root)]['bytes'] for root in (H, PD, A, PREPARATION)) + SELF.stat().st_size + CANONICAL.stat().st_size
    return pools, output


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    errors = list(old['errors'])
    pools, output = local_pools(context)
    if old.get('actual_free_c_bytes', -1) < REQUIRED_C or old.get('actual_free_d_bytes', -1) < REQUIRED_D:
        errors.append('C105 free disk below retained prospective holds plus9MiB')
    if output > OUTPUT_CAP or pools[str(T)]['bytes'] > TEMP_CAP:
        errors.append('C105 output/source/evidence8MiB or temporary1MiB cap')
    return {'inherited_C104': old, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'output_total_bytes': output, 'output_cap_bytes': OUTPUT_CAP, 'temporary_cap_bytes': TEMP_CAP,
            'temporary_bytes': pools[str(T)]['bytes'], 'operational_script_bytes': SELF.stat().st_size,
            'canonical_operational_source_bytes_conservatively_charged': CANONICAL.stat().st_size,
            'C106_unconsumed_source_preparation_charged_bytes': pools[str(PREPARATION)]['bytes'],
            'C106_preparation_imported_compiled_or_admitted': False,
            'pool_observations': {root: {'exists': row['exists'], 'files': len(row['files']), 'bytes': row['bytes']}
                                  for root, row in pools.items()}, 'errors': errors, 'remaining_percentage_floor': None,
            'non_atomic_observations_not_OS_quotas': True}


def artifact_map(context):
    state = context['parent'].strict_walk(A)
    return {name: {'sha256': digest(raw(A / name)), 'bytes': row['bytes']} for name, row in state['files'].items()
            if name != 'RECEIPT_01.json'}


def evaluate(context, listing_raw, usage):
    rows = context['frozen']['consumed_inputs']
    data = {key: raw(Path(rows[key]['path']), rows[key]['sha256']) for key in ('object', 'image', 'descriptor', 'object_listing')}
    listing = listing_raw.decode('utf-8')
    binding = {key: {name: rows[key][name] for name in ('path', 'sha256')} for key in data}
    binding['linked_listing'] = bound(A / 'linked-listing.stdout')
    baseline = context['candidate'].inspect(data['object'], data['image'], data['descriptor'], data['object_listing'].decode('utf-8'), listing, binding)
    need(baseline['status'] == 'C105_INTERNAL_LLVM_OBJECT_IMAGE_STRUCTURAL_ADMITTED' and
         baseline['image_sha256'] == INPUTS['image'][1] and baseline['object_sha256'] == INPUTS['object'][1] and
         baseline['text_bound_bytes'] == 10248 and baseline['relocation_fields'] == 20 and len(baseline['frames']) == 3 and
         len(baseline['image']['runtime_functions']) == 2 and all(baseline[key] is False for key in
         ('machine_semantics', 'external_alias_safety', 'full_public_module_authority', 'native_runner_authority', 'runtime_admission')),
         'exact finite actual baseline structural facts and authority')
    save(A / 'BASELINE_01.json', baseline)
    cases = context['controls'].build_cases(baseline, data['object'], data['image'], data['descriptor'],
                                           data['object_listing'].decode('utf-8'), listing, binding)
    need([case['label'] for case in cases] == list(context['controls'].CONTROL_EXPECTATIONS), 'exact copied control order')
    directory = A / 'controls'
    directory.mkdir()
    canonical_source = raw(CANONICAL, CANONICAL_SHA)
    canonical = load(CANONICAL, CANONICAL_SHA, '_c105_direct_canonical_controls')
    accepted = []
    for case in cases:
        gate = usage.check()
        pools, output_bytes = local_pools(context)
        need(output_bytes <= OUTPUT_CAP and pools[str(T)]['bytes'] <= TEMP_CAP, 'finite metadata control local pool caps')
        label = case['label']
        changed = case['mutation']['input']
        payload = case['object_bytes'] if changed == 'object' else case['image_bytes']
        destination = directory / (label + ('.obj' if changed == 'object' else '.dll'))
        save_bytes(destination, payload)
        mutation = {key: value for key, value in case.items() if key not in
                    ('object_bytes', 'image_bytes', 'descriptor_bytes', 'object_listing', 'linked_listing', 'retained_binding')}
        mutation.update(raw_changed_input=sized(destination), listing_binding=binding['linked_listing'],
                        source_binding=binding, control_credit=False)
        save(directory / (label + '.mutation.json'), mutation)
        failure, returned = None, None
        try:
            if case['target'] == 'candidate':
                returned = context['candidate'].inspect(case['object_bytes'], case['image_bytes'], case['descriptor_bytes'],
                            case['object_listing'], case['linked_listing'], case['retained_binding'])
            else:
                returned = canonical.audit_bytes(case['image_bytes'], case['canonical_function'], case['linked_listing'],
                            binding['linked_listing'], leaf_end=case['canonical_leaf_end'], source_name=binding['image']['path'])
        except BaseException as error:
            failure = error
        diagnostic = {'label': label, 'target': case['target'], 'returned_success': failure is None,
                      'exception_type': type(failure).__name__ if failure is not None else None,
                      'error': str(failure) if failure is not None else None,
                      'traceback': ''.join(traceback.format_exception(failure)) if failure is not None else None,
                      'actual_stage': getattr(failure, 'stage', None), 'actual_reason': getattr(failure, 'reason', None),
                      'returned_report': returned, 'control_credit': False, 'changed_input': sized(destination)}
        save(directory / (label + '.diagnostic.json'), diagnostic)
        need(failure is not None, 'control unexpectedly accepted: ' + label)
        verdict = context['controls'].verify_refusal(case, failure, context['candidate'], canonical_source)
        save(directory / (label + '.verdict.json'), {'label': label, 'verdict': verdict, 'actual_usage': gate,
             'output_bytes_observed_before_control': output_bytes,
             'diagnostic': bound(directory / (label + '.diagnostic.json')), 'mutation': bound(directory / (label + '.mutation.json'))})
        accepted.append({'label': label, 'kind': case['kind'], 'verdict': verdict,
                         'record': bound(directory / (label + '.verdict.json'))})
    counts = {kind: sum(row['kind'] == kind for row in accepted) for kind in ('structural', 'canonical', 'prerequisite')}
    need(len(accepted) == 17 and counts == {'structural': 13, 'canonical': 3, 'prerequisite': 1}, 'actual exact typed control accounting')
    return {'baseline': bound(A / 'BASELINE_01.json'), 'accepted_controls': accepted, 'typed_control_counts': counts,
            'baseline_inspections': 1, 'control_checks': 17, 'whole_text_bound_bytes': 10248,
            'relocation_fields': 20, 'exported_functions': 3, 'runtime_entries': 2}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', required=True, type=Path)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    api = context['api']
    old = context['inherited']['inherited']
    usage_record = bound(args.usage_context)
    need(not A.exists() and not T.exists() and not (H / 'ATTEMPT_01.json').exists(), 'exclusive fresh C105 attempt and pools')
    save(H / 'ATTEMPT_01.json', {**provenance(context), 'usage_context': usage_record, 'commands': [command_argv()],
         'unchanged_retry_authorized': False, 'generated_DSP_executions': 0})
    error, errors, checks, outcome = None, [], {}, None
    windows = usage = None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        windows = api.Windows()
        usage = old['inherited']['inherited']['parent'].Usage(api, args.usage_context)
        checks['usage_before'] = usage.check()
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        need(environment(context) == context['frozen']['environment'], 'same frozen explicit environment')
        T.mkdir()
        A.mkdir()
        output, command = context['helper'].command(api, windows, usage, command_argv(), context['frozen']['environment'],
            A / 'linked-listing', {'path': str(OBJDUMP), 'sha256': OBJDUMP_SHA}, lambda: source_check(context, False), resource_provider)
        need(command['exit_code'] == 0 and command['stderr_bytes'] == 0 and command['cleanup']['cleanup_verified'] and
             command['handle_close_errors'] == [] and command['error'] is None and not command['stdio_overflow'] and not command['timed_out'],
             'complete bounded disassembly process and cleanup')
        checks['usage_before_metadata'] = usage.check()
        checks['source_before_metadata'] = source_check(context, False)
        resource_provider('metadata-before')
        outcome = evaluate(context, output, usage)
        outcome.update(**provenance(context), status='C105_INTERNAL_LLVM_STRUCTURAL_ADMISSION_PASS',
             fresh_tool_commands=1, builds=0, versions=0, old_campaign_replays=0, fresh_model_calls=0,
             generated_DSP_executions=0, host_executions=0, reference_ticks=0, benchmarks=0,
             runtime_admission=False, full_public_module_authority=False, external_alias_safety=False,
             native_runner_authority=False, structural_object_admission=True, linked_image_admission=True,
             disassembly_result=bound(A / 'linked-listing.result.json'), usage_context=usage_record)
        outcome['artifacts'] = artifact_map(context)
        save(A / 'RECEIPT_01.json', outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / 'FAILED_01.json', {**provenance(context), 'action_error': error, 'completed_outcome': outcome,
             'generated_DSP_executions': 0, 'runtime_admission': False})
    finally:
        for label, action in (('source', lambda: source_check(context)), ('resources', lambda: resource_provider('postcheck')), ('usage', lambda: usage.check())):
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'POSTCHECK_01.json', {**provenance(context), 'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(A / 'RECEIPT_01.json') if (A / 'RECEIPT_01.json').exists() else None,
             'generated_DSP_executions': 0, 'runtime_admission': False})
    need(error is None and not errors and outcome is not None, 'structural phase and independent final gates passed')
    print('C105 structural admission PASS; no generated DSP or host execution')


if __name__ == '__main__':
    main()
