import argparse
from copy import deepcopy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H, PD, A, B, T = (P / name for name in ('artifacts/development-C106', 'docs/development/C106',
    'artifacts/checkpoint-C106-01', 'artifacts/build-C106-01', 'artifacts/temp-C106-01'))
SELF = PD / 'c106_validate_candidate.py'
HARNESS = PD / 'workload_correctness_01.rs'
HARNESS_SHA = '7ca7b9917aa00c966c76664d78dd9fb114aee5141bb3426a1c5534728a2a9350'
PARENT, PARENT_REVIEW = P / 'scripts/c105_validate.py', P / 'docs/development/C105/SOURCE_REVIEW_01.md'
FREEZE, REVIEW, BUILD_REVIEW = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'BUILD_DATA_REVIEW_01.md'
HARNESS_REVIEW = P / 'artifacts/development-C105/C106_SOURCE_DATA_REVIEW_01.md'
HARNESS_REVIEW_SHA = 'c8c3dd639e9712fd0ad3c6b7dda9136ef2a107248e64858a3fcea3b0ccef633a'
HELPER = P / 'scripts/c097_bounded_command.py'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
EXE = B / 'c106_workload_correctness.exe'
PAYLOAD = A / 'correctness'
CAP, PAYLOAD_CAP = 2 * 1024**2, 4 * 1024**2
BUILD_CAP, OUTPUT_CAP, TEMP_CAP = 64 * 1024**2, 16 * 1024**2, 16 * 1024**2
REQUIRED_C, REQUIRED_D = 81695043485, 4294967296
COMPILER = P / 'artifacts/build-C101-01/libmusicalqcompiler.rlib'
FRONTEND = P / 'artifacts/build-C098-01/debug/deps/libmusicalqlang-5e97850df4775a51.rlib'
LIBRARIES = {'compiler_rlib': (COMPILER, 'a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98'),
             'frontend_rlib': (FRONTEND, 'ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d')}
FIXED_INPUTS = {
    'source': ('examples/math_voice.aud', 'a1a77b9665672885d09b80c7988eeab53909bb58e4e8845809c7443b9d74d448'),
    'workload': ('docs/development/C102/WORKLOAD_01.json', 'd769e7adfefa9591527a1efb9af4b0e4242a01d75c8ef138177bc1d5d2c3fd05'),
    'development': ('docs/development/C102/AUTOMATION_DEV_01.json', '9ba64fb3d46f620468bda3646c3a26a660d139115b96cde133c196797d6915f6'),
    'evaluation': ('docs/development/C102/AUTOMATION_HOLDOUT_01.json', 'd3efc2a0009e29a853a87e8f63ff541a68f3cf198a58f3e6dbacb278f1852641'),
    'protocol': ('docs/development/C102/MATCHED_PROTOCOL_01.md', 'fca39e6291dfdd44d7f6292c6a7e168cd7350e794f5b8437a35beefad4ce031f'),
    'image': ('artifacts/build-C104-01/link/llvm.dll', '52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347'),
    'descriptor': ('artifacts/checkpoint-C104-01/emission/llvm.descriptor.bin', 'af9363c9766b8fc198f91c18b2109653e0f6f0f400cb06324e5570dda645bd20'),
    'plan': ('artifacts/checkpoint-C104-01/emission/llvm.plan', 'd409bf33b53733a9f53741a8973c004517a7867eba6df7fa47893e5abba7ea72')}
EXPECTED_COUNTERS = {'frontend_compile_calls': 1, 'plan_lower_calls': 1, 'descriptor_calls': 1, 'plan_dump_calls': 1,
    'independent_source_trace_calls': 2, 'independent_source_frame_steps': 32768, 'reference_instances': 2,
    'reference_tick_calls': 32768, 'host_load_prepared_attempts': 1, 'host_load_prepared_successes': 1,
    'query_entries_inferred_from_successful_loads': 1, 'host_reprepare_calls': 6,
    'host_process_events_attempts': 648, 'host_process_events_successes': 648,
    'processed_source_frames_on_successful_returns': 98304, 'submitted_parameter_events': 126,
    'process_entries_inferred_from_successful_host_segments': 752, 'oracle_word_comparisons': 1114112,
    'native_word_comparisons': 119688, 'partition_word_comparisons': 65668, 'emitter_calls': 0,
    'artifact_build_calls': 0, 'tick_export_calls': 0, 'benchmark_calls': 0}
READER_CONTROL_EXPECTATIONS = [
    {'label': 'native_output_word', 'leaf_path': ['scenarios', 0, 'output_words', 1],
     'expected_exception': 'builtins.ValueError', 'expected_message': 'C106 refused: all exact native output timeline words'},
    {'label': 'typed_i32_state_word', 'leaf_path': ['scenarios', 0, 'boundaries', 0, 'actual_state_words', 1],
     'expected_exception': 'builtins.ValueError', 'expected_message': 'C106 refused: all exact callback typed state words'},
    {'label': 'parameter_transport_word', 'leaf_path': ['scenarios', 0, 'boundaries', 0, 'actual_parameter_words', 0],
     'expected_exception': 'builtins.ValueError', 'expected_message': 'C106 refused: all exact callback parameter words and independent event assignment'}]


def need(value, reason):
    if not value:
        raise ValueError('C106 refused: ' + reason)


def pairs(rows):
    result = {}
    for key, value in rows:
        need(key not in result, 'duplicate JSON key')
        result[key] = value
    return result


def decode(data):
    return json.loads(data, object_pairs_hook=pairs,
        parse_constant=lambda value: need(False, 'nonfinite JSON token ' + value))


def identity(row):
    return row.st_dev, row.st_ino, row.st_size, row.st_mtime_ns


def ordinary(path):
    need(path.is_absolute(), 'absolute selected path')
    for part in (path, *path.parents):
        need(not part.lstat().st_file_attributes & 0x400, 'no reparse selected path')


def raw(path, wanted=None, cap=CAP):
    path = Path(path)
    ordinary(path)
    before = path.stat()
    need(path.is_file() and type(cap) is int and 0 < cap <= PAYLOAD_CAP and before.st_size <= cap, 'bounded selected file before allocation')
    with path.open('rb') as stream:
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened input identity')
        data = stream.read(cap + 1)
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened input after read')
    need(len(data) == before.st_size <= cap and identity(path.stat()) == identity(before), 'same bounded input after read')
    need(wanted is None or hashlib.sha256(data).hexdigest() == wanted, 'authenticated selected bytes ' + str(path))
    return data


def bound(path, cap=CAP):
    data = raw(path, cap=cap)
    return {'path': str(path), 'sha256': hashlib.sha256(data).hexdigest()}


def sized(path, cap=CAP):
    data = raw(path, cap=cap)
    return {'path': str(path), 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data)}


def large_bound(path, cap):
    path = Path(path)
    ordinary(path)
    before = path.stat()
    need(path.is_file() and type(cap) is int and 0 < before.st_size <= cap <= BUILD_CAP, 'bounded held library or build artifact')
    digest, total = hashlib.sha256(), 0
    with path.open('rb') as stream:
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened large input')
        while True:
            data = stream.read(min(1024**2, cap - total + 1))
            if not data:
                break
            total += len(data)
            need(total <= cap, 'bounded streaming large input')
            digest.update(data)
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened large input after hashing')
    need(total == before.st_size and identity(path.stat()) == identity(before), 'stable streaming large input extent')
    return {'path': str(path), 'sha256': digest.hexdigest()}


def save(path, value):
    data = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    with Path(path).open('xb') as stream:
        stream.write(data[:CAP])
    need(len(data) <= CAP, 'bounded metadata; overflow prefix retained')


def load(path, wanted, name):
    source = raw(path, wanted)
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    exec(compile(source, str(path), 'exec', dont_inherit=True), module.__dict__)
    return module


def record(value, path=None):
    need(type(value) is dict and set(value) == {'path', 'sha256'} and
         type(value['path']) is str and re.fullmatch('[0-9a-f]{64}', value['sha256']) is not None, 'exact binding shape')
    selected = Path(value['path'])
    need(selected.is_absolute() and (path is None or selected == path), 'fixed binding path')
    need(value == bound(selected), 'actual bound selected input')
    return value


def environment(context):
    result = context['parent'].environment(context['inherited'])
    result.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P), MUSICALQ_TEST_ARTIFACT_ROOT=str(A))
    return result


def compile_command(context, env):
    c104 = context['inherited']['inherited']
    delegate, selected = c104['delegate'], c104['inherited']
    previous = delegate.compile_command(selected, env)
    replacements = {str(delegate.HARNESS): str(HARNESS), 'c104_internal_llvm_emission': 'c106_workload_correctness',
        'metadata=c104_internal_llvm_emission_01': 'metadata=c106_workload_correctness_01',
        str(delegate.B / 'c104_internal_llvm_emission.exe'): str(EXE)}
    result = [replacements.get(value, value) for value in previous]
    need(result != previous and str(HARNESS) in result and str(EXE) in result and 'panic=unwind' in result, 'thin inherited one-harness rustc adaptation')
    return result


def libraries(context):
    selected = context['inherited']['inherited']['inherited']['inputs']
    result = {}
    for name, (path, wanted) in LIBRARIES.items():
        actual = large_bound(path, BUILD_CAP)
        need(actual == {'path': str(path), 'sha256': wanted} == selected[name] == context['frozen']['libraries'][name], 'same actual held library ' + name)
        result[name] = actual
    need(set(context['frozen']['libraries']) == set(LIBRARIES), 'exact two actual used held library roles')
    return result


def c105_predecessor(context):
    frozen = context['frozen']
    receipt = decode(raw(Path(frozen['c105_receipt']['path']), frozen['c105_receipt']['sha256']))
    post = decode(raw(Path(frozen['c105_postcheck']['path']), frozen['c105_postcheck']['sha256']))
    need(receipt['status'] == 'C105_INTERNAL_LLVM_STRUCTURAL_ADMISSION_PASS' and receipt['fresh_tool_commands'] == 1 and
         receipt['baseline_inspections'] == 1 and receipt['control_checks'] == 17 and
         receipt['typed_control_counts'] == {'structural': 13, 'canonical': 3, 'prerequisite': 1} and
         receipt['whole_text_bound_bytes'] == 10248 and receipt['relocation_fields'] == 20 and
         receipt['exported_functions'] == 3 and receipt['runtime_entries'] == 2 and
         receipt['structural_object_admission'] is True and receipt['linked_image_admission'] is True,
         'complete finite actual C105 artifact/image admission')
    need(post['action_error'] is None and post['errors'] == [] and post['receipt'] == frozen['c105_receipt'] and
         all(value.get(key) == receipt.get(key) for value in (post,) for key in ('runner', 'source_freeze', 'source_review')) and
         receipt['runner'] == frozen['parent_runner'] and receipt['source_review'] == frozen['parent_review'], 'clean same-epoch C105 postcheck')
    need(all(receipt[key] is False for key in ('runtime_admission', 'external_alias_safety', 'native_runner_authority', 'full_public_module_authority')) and
         all(type(receipt[key]) is int and receipt[key] == 0 for key in ('generated_DSP_executions', 'host_executions', 'reference_ticks', 'benchmarks')),
         'C105 finite structural authority does not claim runtime qualification')
    need(receipt['consumed_inputs']['image']['sha256'] == FIXED_INPUTS['image'][1] and
         receipt['consumed_inputs']['descriptor']['sha256'] == FIXED_INPUTS['descriptor'][1], 'same C104 artifact admitted by C105')
    baseline = decode(raw(Path(receipt['baseline']['path']), receipt['baseline']['sha256']))
    need(baseline['status'] == 'C105_INTERNAL_LLVM_OBJECT_IMAGE_STRUCTURAL_ADMITTED' and
         baseline['image_sha256'] == FIXED_INPUTS['image'][1] and len(baseline['frames']) == 3, 'actual C105 baseline image and frames')
    need(len(frozen['c105_data_reviews']) >= 1, 'independent completed C105 data review required')
    for review in frozen['c105_data_reviews']:
        selected = record(review['record'])
        path = Path(selected['path'])
        need(path.is_relative_to(P / 'artifacts/development-C105') or path.is_relative_to(P / 'docs/development/C105'), 'fixed C105 review roots')
        status = review['accepted_status']
        need(type(status) is str and status.startswith('C105_') and status.endswith(('ACCEPTED', 'PASS')), 'explicit completed data acceptance token')
        text = raw(path, selected['sha256']).decode('utf-8')
        need('Status: ' + status in text and frozen['c105_receipt']['sha256'] in text and frozen['c105_postcheck']['sha256'] in text,
             'accepted actual C105 receipt and postcheck review')
    return receipt


def closure(context):
    selected = context['frozen']['closed_C105']
    actual = decode(raw(Path(selected['record']['path']), selected['record']['sha256']))
    need(actual['schema'] == selected['schema'] and actual['status'] == selected['status'] and
         selected['schema'].startswith('C105') and selected['status'].startswith('C105') and selected['status'].endswith('CLOSED'),
         'actual separately frozen C105 closure contract')
    trees = actual['root_members_before_this_record']
    roots = {str(P / name) for name in ('artifacts/development-C105', 'docs/development/C105', 'artifacts/checkpoint-C105-01', 'artifacts/temp-C105-01')}
    need(set(trees) == roots, 'exact four closed C105 roots')
    row = trees[str(Path(selected['record']['path']).parent)]
    filename = Path(selected['record']['path']).name
    need(filename not in row['files'], 'sole closure self exclusion')
    row['files'][filename] = {'sha256': selected['record']['sha256'], 'bytes': len(raw(Path(selected['record']['path'])))}
    row['file_count'] += 1
    row['bytes'] += row['files'][filename]['bytes']
    need(trees == selected['trees'] and sum(value['file_count'] for value in trees.values()) == selected['files'] and
         sum(value['bytes'] for value in trees.values()) == selected['bytes'], 'frozen inclusive actual C105 closure population')
    return trees


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows C106 candidate')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None, 'accepted source review digest')
    freeze_raw, review_raw = raw(FREEZE), raw(REVIEW, review_sha)
    frozen = decode(freeze_raw)
    need('Status: C106_OPERATIONAL_SOURCE_ACCEPTED' in review_raw.decode('utf-8') and
         hashlib.sha256(freeze_raw).hexdigest() in review_raw.decode('utf-8') and
         frozen['schema'] == 'C106-operational-source-freeze-v1' and frozen['status'] == 'SOURCE_FROZEN_NOT_EXECUTED' and
         frozen['execution_authorized'] is False and frozen['runner'] == bound(SELF), 'accepted exact frozen source without execution permission')
    need(frozen['expected_commands'] == {'build': 1, 'correctness': 1} and
         all(type(value) is int for value in frozen['expected_commands'].values()) and
         frozen['expected_counters'] == EXPECTED_COUNTERS and all(type(value) is int for value in frozen['expected_counters'].values()) and
         frozen['expected_reset'] == 1793382055 and type(frozen['expected_reset']) is int and frozen['remaining_percentage_floor'] is None and
         (frozen['required_c_bytes'], frozen['required_d_bytes'], frozen['build_cap_bytes'], frozen['output_cap_bytes'], frozen['temporary_cap_bytes']) ==
         (REQUIRED_C, REQUIRED_D, BUILD_CAP, OUTPUT_CAP, TEMP_CAP) and all(frozen[key] is False for key in
         ('generated_DSP_execution_authorized', 'old_campaign_replay_authorized', 'unchanged_retry_authorized', 'compiler_or_frontend_rebuild_authorized')),
         'exact finite workload resources counts and authority')
    need(frozen['reader_control_expectations'] == READER_CONTROL_EXPECTATIONS and
         type(frozen['expected_reader_baselines']) is int and frozen['expected_reader_baselines'] == 1 and
         type(frozen['expected_reader_controls']) is int and frozen['expected_reader_controls'] == 3,
         'three frozen pure reader controls and separate baseline count')
    roles = {'parent_runner': PARENT, 'parent_review': PARENT_REVIEW, 'helper': HELPER, 'harness': HARNESS,
             'harness_review': HARNESS_REVIEW,
             'c105_receipt': P / 'artifacts/checkpoint-C105-01/RECEIPT_01.json',
             'c105_postcheck': P / 'artifacts/development-C105/POSTCHECK_01.json'}
    for name, path in roles.items():
        record(frozen[name], path)
    need(frozen['helper']['sha256'] == HELPER_SHA and frozen['harness']['sha256'] == HARNESS_SHA and
         frozen['harness_review']['sha256'] == HARNESS_REVIEW_SHA,
         'qualified helper and exact source-reviewed workload harness')
    harness_review = raw(Path(frozen['harness_review']['path']), frozen['harness_review']['sha256']).decode('utf-8')
    need('Status: C106_SOURCE_DATA_ACCEPTED' in harness_review and HARNESS_SHA in harness_review, 'independent exact harness source acceptance')
    need(set(frozen['inputs']) == set(FIXED_INPUTS), 'exact eight fixed workload and artifact roles')
    for name, (relative, wanted) in FIXED_INPUTS.items():
        record(frozen['inputs'][name], P / relative)
        need(frozen['inputs'][name]['sha256'] == wanted, 'fixed workload identity ' + name)
    record(frozen['closed_C105']['record'], P / 'artifacts/development-C105/CLOSED_01.json')
    for value in [frozen[name] for name in roles] + list(frozen['inputs'].values()) + [frozen['runner'], frozen['closed_C105']['record']] + [row['record'] for row in frozen['c105_data_reviews']]:
        need(frozen['additional_sources'].get(value['path']) == value['sha256'], 'every consumed small source role additionally pinned')
    parent = load(PARENT, frozen['parent_runner']['sha256'], '_accepted_c105_for_c106')
    inherited = parent.admission(frozen['parent_review']['sha256'])
    context = {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'freeze_record': bound(FREEZE),
               'review_record': {'path': str(REVIEW), 'sha256': review_sha}, 'api': inherited['api'], 'q': inherited['q'],
               'helper': inherited['helper'], 'phase_bindings': {}}
    need(frozen['tools'] == inherited['frozen']['tools'] and frozen['environment'] == environment(context) and
         frozen['compile_command'] == compile_command(context, frozen['environment']) and
         frozen['execution_command'] == [str(EXE)], 'exact inherited tools explicit environment and two one-child argv plans')
    need(frozen['compile_command'][0] in frozen['tools'] and frozen['environment']['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER'] in frozen['tools'],
         'held rustc and named linker pins')
    libraries(context)
    c105_predecessor(context)
    context['closed'] = closure(context)
    return context


def provenance(context):
    return {'runner': bound(SELF), 'source_freeze': context['freeze_record'], 'source_review': context['review_record'],
            'parent_runner': context['frozen']['parent_runner'], 'parent_review': context['frozen']['parent_review'],
            'c105_receipt': context['frozen']['c105_receipt'], 'c105_postcheck': context['frozen']['c105_postcheck'],
            'closed_C105': context['frozen']['closed_C105']['record'], 'harness_source': context['frozen']['harness'],
            'harness_source_review': context['frozen']['harness_review'], 'inputs': context['frozen']['inputs'],
            'command_helper': context['frozen']['helper']}


def source_check(context, full=True):
    need(bound(FREEZE) == context['freeze_record'] and bound(REVIEW) == context['review_record'], 'unchanged source authority')
    old = context['parent'].source_check(context['inherited'], full)
    seen = set()
    for path, wanted in context['frozen']['additional_sources'].items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', wanted) is not None,
             'unique absolute small source binding')
        seen.add(path.casefold())
        raw(Path(path), wanted)
    for path, wanted in context['phase_bindings'].items():
        raw(Path(path), wanted)
    if 'build_artifact_files' in context:
        need(build_files(context) == context['build_artifact_files'], 'same reviewed executable and optional debug companion before native execution')
    for name in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', raw(HARNESS, HARNESS_SHA).decode('utf-8')):
        need(str((HARNESS.parent / name).resolve()) in context['frozen']['additional_sources'], 'complete direct harness include closure')
    states = {root: context['inherited']['parent'].strict_walk(Path(root)) for root in context['closed']}
    verified = context.get('_closed_verified')
    if verified is not None:
        need(states == verified, 'same-process unchanged C105 closure namespaces and identities')
    checked = None
    if full and verified is None:
        checked = context['q'].closed_trees(context['api'], context['closed'], tuple(Path(root) for root in context['closed']))
        need(checked == {'files_hashed': context['frozen']['closed_C105']['files'], 'bytes_hashed': context['frozen']['closed_C105']['bytes']}, 'full inclusive actual C105 closure content')
        need(states == {root: context['inherited']['parent'].strict_walk(Path(root)) for root in context['closed']}, 'C105 closure stable across content verification')
        context['_closed_verified'] = states
    libraries(context)
    c105_predecessor(context)
    return {'inherited_C105': old, 'additional_sources': len(seen), 'phase_bindings': len(context['phase_bindings']),
            'closed_C105_content': checked, 'same_process_closed_content_reused': verified is not None, 'project_semantic_calls': 0}


def local_pools(context):
    pools = {str(root): context['inherited']['parent'].strict_walk(root, absent=True) for root in (H, PD, A, B, T)}
    overlay = 0 if SELF.is_relative_to(PD) else SELF.stat().st_size
    output = sum(pools[str(root)]['bytes'] for root in (H, PD, A)) + overlay
    return pools, overlay, output


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    actual = old['inherited_C104']
    errors = list(old['errors'])
    pools, overlay, output = local_pools(context)
    if actual.get('actual_free_c_bytes', -1) < REQUIRED_C or actual.get('actual_free_d_bytes', -1) < REQUIRED_D:
        errors.append('C106 free disk below retained prospective holds plus96MiB')
    if output > OUTPUT_CAP or pools[str(B)]['bytes'] > BUILD_CAP or pools[str(T)]['bytes'] > TEMP_CAP:
        errors.append('C106 combined output/source/evidence16MiB build64MiB or temporary16MiB cap')
    return {'inherited_C105': old, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'output_total_bytes': output, 'output_cap_bytes': OUTPUT_CAP, 'build_bytes': pools[str(B)]['bytes'],
            'build_cap_bytes': BUILD_CAP, 'temporary_bytes': pools[str(T)]['bytes'], 'temporary_cap_bytes': TEMP_CAP,
            'operational_script_overlay_bytes': overlay, 'errors': errors, 'remaining_percentage_floor': None,
            'non_atomic_observations_not_OS_quotas': True,
            'pool_observations': {root: {'exists': value['exists'], 'files': len(value['files']), 'bytes': value['bytes']} for root, value in pools.items()}}


def build_files(context):
    state = context['inherited']['parent'].strict_walk(B)
    need(not state['directories'] and set(state['files']) in ({EXE.name}, {EXE.name, EXE.with_suffix('.pdb').name}), 'one exact harness and optional PDB only')
    return {name: {'sha256': large_bound(B / name, BUILD_CAP)['sha256'], 'bytes': row['bytes']} for name, row in state['files'].items()}


def previous_build(context, usage_context, build_review_sha):
    receipt_path, post_path = A / 'build/RECEIPT_01.json', H / 'BUILD_POSTCHECK_01.json'
    receipt, post = decode(raw(receipt_path)), decode(raw(post_path))
    need(receipt['status'] == 'C106_WORKLOAD_HARNESS_BUILD_PASS' and post['action_error'] is None and post['errors'] == [] and
         post['receipt'] == bound(receipt_path) and all(value.get(key) == expected for value in (receipt, post) for key, expected in provenance(context).items()),
         'clean exact same-epoch C106 build and postcheck')
    need(receipt['artifact_files'] == build_files(context) and receipt['dependencies'] == libraries(context) and
         receipt['compile_command'] == context['frozen']['compile_command'] and receipt['fresh_commands'] == 1, 'unchanged one-command harness build')
    need(re.fullmatch('[0-9a-f]{64}', build_review_sha or '') is not None, 'accepted independent actual build review SHA required')
    review = raw(BUILD_REVIEW, build_review_sha).decode('utf-8')
    need('Status: C106_BUILD_DATA_ACCEPTED' in review and 'Independent of the C106 harness and launcher authors' in review and
         all(value['sha256'] in review for value in (bound(receipt_path), bound(post_path), context['freeze_record'], receipt['harness'])),
         'independent actual build/source/artifact review before native execution')
    context['phase_bindings'][str(BUILD_REVIEW)] = build_review_sha
    for selected in (receipt_path, post_path, H / 'BUILD_ATTEMPT_01.json'):
        context['phase_bindings'][str(selected)] = bound(selected)['sha256']
    context['build_artifact_files'] = receipt['artifact_files']
    current = decode(raw(usage_context))
    prior = decode(raw(H / 'BUILD_ATTEMPT_01.json'))['usage_context']
    need(prior != bound(usage_context) and current['usage']['observed_at'] >= post['checks']['usage_after']['checked_at'], 'distinct fresh usage after clean reviewed build')
    return receipt


def word_list(value, length=None, finite=False):
    need(type(value) is list and (length is None or len(value) == length), 'exact raw-word vector extent')
    need(all(type(word) is str and re.fullmatch('0x[0-9a-f]{8}', word) is not None for word in value), 'canonical raw u32 hexadecimal transport')
    decoded = [int(word, 16) for word in value]
    need(not finite or all(word & 0x7f800000 != 0x7f800000 for word in decoded), 'finite F32 transport')
    return decoded


def typed_state(value):
    state = word_list(value, 16)
    need(all((word <= 1 if index % 4 == 3 else word & 0x7f800000 != 0x7f800000 if index % 4 in (0, 2) else True)
             for index, word in enumerate(state)), 'finite F32 canonical Bool and raw I32 persistent transport')
    return state


def validate_observations(context, payload):
    need(payload['schema'] == 'musicalqcompiler.workload-correctness-observations' and payload['version'] == 1 and
         payload['state_types'] == ['f32', 'i32', 'f32', 'bool'] * 4 and payload['oracle_failure_witness'] is None and
         len(payload['roles']) == 2 and len(payload['scenarios']) == 6, 'complete fixed successful observation matrix')
    workload = decode(raw(Path(context['frozen']['inputs']['workload']['path'])))
    state_initial = [int(value, 16) for value in workload['source_default_persistent_words']]
    oracle_outputs, role_events = {}, {}
    for index, key in enumerate(('development', 'evaluation')):
        schedule = decode(raw(Path(context['frozen']['inputs'][key]['path'])))
        role = payload['roles'][index]
        need(role['role'] == schedule['role'] and word_list(role['initial_parameters'], 17, True) == [int(value, 16) for value in schedule['initial_parameter_words']] and
             typed_state(role['initial_state']) == state_initial and len(role['events']) == 21, 'frozen role source defaults and complete initial vector')
        expected_events = [{'sequence': event['sequence'], 'frame': event['frame'], 'parameter_index': event['parameter_index'], 'value_word': event['value_bits']} for event in schedule['events']]
        need(role['events'] == expected_events, 'all 21 frozen raw events in preserved order')
        source = word_list(role['source_output_words'], 16384, True)
        reference = word_list(role['reference_output_words'], 16384, True)
        need(source == reference and any(value & 0x7fffffff for value in source) and len(set(source)) > 1, 'complete exact finite nondegenerate source/reference output words')
        need(typed_state(role['last_source_state']) == typed_state(role['last_reference_state']) and
             word_list(role['last_source_parameters'], 17, True) == word_list(role['last_reference_parameters'], 17, True), 'complete final independent typed oracle state and parameters')
        need(len(role['active_source_frames_by_voice']) == 4 and len(role['resting_source_frames_by_voice']) == 4 and
             all(type(value) is int and 0 <= value <= 16384 for value in role['active_source_frames_by_voice'] + role['resting_source_frames_by_voice']) and
             all(active + resting == 16384 for active, resting in zip(role['active_source_frames_by_voice'], role['resting_source_frames_by_voice'])), 'complete active/rest source-frame accounting')
        oracle_outputs[role['role']], role_events[role['role']] = reference, schedule
    total_callbacks = total_frames = total_events = total_segments = 0
    final_by_role = {}
    modes = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5]
    for index, scenario in enumerate(payload['scenarios']):
        role = payload['roles'][index // 3]['role']
        size = (64, 256, 4096)[index % 3]
        schedule = role_events[role]
        need(scenario['role'] == role and scenario['frames_per_call'] == size and scenario['caller_mxcsr'] == modes[index] and scenario['complete'] is True,
             'fixed role partition caller mode and complete scenario')
        need(typed_state(scenario['initial_state_words']) == state_initial and
             word_list(scenario['initial_parameter_words'], 17, True) == [int(value, 16) for value in schedule['initial_parameter_words']], 'full state and parameter reset per scenario')
        output = word_list(scenario['output_words'], 16384, True)
        need(len(scenario['boundaries']) == 16384 // size, 'exact callback extents')
        need(output == oracle_outputs[role], 'all exact native output timeline words')
        parameters = [int(value, 16) for value in schedule['initial_parameter_words']]
        final_state = None
        for call, boundary in enumerate(scenario['boundaries']):
            start, end = call * size, (call + 1) * size
            expected_events = [{'sequence': event['sequence'], 'frame': event['frame'], 'parameter_index': event['parameter_index'], 'value_word': event['value_bits']}
                               for event in schedule['events'] if start <= event['frame'] < end]
            need(boundary['start'] == start and boundary['end'] == end and boundary['events'] == expected_events and boundary['process_succeeded'] is True and
                 boundary['caller_mxcsr_before'] == modes[index] and boundary['caller_mxcsr_after'] == modes[index], 'complete half-open ordered callback and caller restoration')
            previous, segments = start, 0
            for event in expected_events:
                parameters[event['parameter_index']] = int(event['value_word'], 16)
                segments += event['frame'] > previous
                previous = event['frame']
            segments += end > previous
            final_state = typed_state(boundary['actual_state_words'])
            need(final_state == typed_state(boundary['expected_state_words']), 'all exact callback typed state words')
            need(word_list(boundary['actual_parameter_words'], 17, True) == word_list(boundary['expected_parameter_words'], 17, True) == parameters,
                 'all exact callback parameter words and independent event assignment')
            total_callbacks += 1
            total_frames += end - start
            total_events += len(expected_events)
            total_segments += segments
        role_oracle = payload['roles'][index // 3]
        need(final_state == typed_state(role_oracle['last_reference_state']) and parameters == word_list(role_oracle['last_reference_parameters'], 17, True), 'final callback joins complete reference role')
        if role in final_by_role:
            need(final_by_role[role] == (output, final_state, parameters), 'complete whole-fragment output and final typed state/parameter partition identity')
        else:
            final_by_role[role] = output, final_state, parameters
    need((total_callbacks, total_frames, total_events, total_segments) == (648, 98304, 126, 752), 'actual complete successful workload population')
    return {'roles': 2, 'scenarios': 6, 'checked_host_callbacks': total_callbacks, 'checked_source_frames': total_frames,
            'parameter_events': total_events, 'process_segments_inferred': total_segments, 'raw_generated_entry_instrumentation': False}


def semantic_identity(value):
    data = json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=False, allow_nan=False).encode('utf-8')
    need(len(data) <= PAYLOAD_CAP, 'bounded copied semantic observation JSON')
    return {'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data),
            'encoding': 'utf8-json-sort-keys-compact-ensure-ascii-false-allow-nan-false'}


def changed_leaves(before, after, path=()):
    if type(before) is not type(after):
        return [list(path)]
    if type(before) is dict:
        if before.keys() != after.keys():
            return [list(path)]
        result = []
        for key in before:
            result.extend(changed_leaves(before[key], after[key], (*path, key)))
        return result
    if type(before) is list:
        if len(before) != len(after):
            return [list(path)]
        result = []
        for index, (a, b) in enumerate(zip(before, after)):
            result.extend(changed_leaves(a, b, (*path, index)))
        return result
    return [] if before == after else [list(path)]


def reader_controls(context, payload, original_binding, usage):
    need(context['frozen']['reader_control_expectations'] == READER_CONTROL_EXPECTATIONS,
         'unchanged exact copied reader control definitions')
    root = A / 'run/reader-controls'
    root.mkdir()
    original_semantic = semantic_identity(payload)
    accepted = []
    for specification in READER_CONTROL_EXPECTATIONS:
        gate = usage.check()
        pools, overlay, output = local_pools(context)
        need(output <= OUTPUT_CAP and pools[str(B)]['bytes'] <= BUILD_CAP and pools[str(T)]['bytes'] <= TEMP_CAP,
             'reader control finite local output build and temporary caps')
        changed = deepcopy(payload)
        parent = changed
        for part in specification['leaf_path'][:-1]:
            parent = parent[part]
        index = specification['leaf_path'][-1]
        before = parent[index]
        need(type(before) is str and re.fullmatch('0x[0-9a-f]{8}', before) is not None, 'selected original raw-word leaf')
        after = f'0x{int(before, 16) ^ 1:08x}'
        parent[index] = after
        need(changed_leaves(payload, changed) == [specification['leaf_path']], 'exact sole copied semantic leaf mutation')
        if specification['label'] != 'typed_i32_state_word':
            need(int(before, 16) & 0x7f800000 != 0x7f800000 and int(after, 16) & 0x7f800000 != 0x7f800000,
                 'finite before and after F32 corruption control')
        changed_semantic = semantic_identity(changed)
        patch_path = root / (specification['label'] + '.patch.json')
        save(patch_path, {**specification, 'original_immutable_raw_payload': original_binding,
             'original_semantic_json': original_semantic, 'copied_semantic_json': changed_semantic,
             'before_word': before, 'after_word': after, 'xor_mask': '0x00000001',
             'sole_changed_leaf_verified': True, 'full_payload_copy_written': False,
             'control_credit': False, 'actual_usage_before': gate, 'local_output_bytes_observed_before': output,
             'wrapper_overlay_bytes_observed_before': overlay})
        failure = returned = None
        try:
            returned = validate_observations(context, changed)
        except BaseException as caught:
            failure = caught
        diagnostic_path = root / (specification['label'] + '.diagnostic.json')
        actual_exception = type(failure).__module__ + '.' + type(failure).__qualname__ if failure is not None else None
        save(diagnostic_path, {'label': specification['label'], 'target': 'validate_observations',
             'patch': bound(patch_path), 'returned_success': failure is None, 'returned_report': returned,
             'actual_exception': actual_exception, 'actual_message': str(failure) if failure is not None else None,
             'actual_traceback': ''.join(traceback.format_exception(failure)) if failure is not None else None,
             'control_credit': False, 'project_semantic_calls': 0, 'additional_host_reference_or_DSP_calls': 0})
        need(type(failure) is ValueError and actual_exception == specification['expected_exception'] and
             str(failure) == specification['expected_message'], 'reader control exact typed causal refusal ' + specification['label'])
        verdict_path = root / (specification['label'] + '.verdict.json')
        save(verdict_path, {'label': specification['label'], 'status': 'C106_READER_CONTROL_EXPECTED_REFUSAL',
             'expected_exception': specification['expected_exception'], 'expected_message': specification['expected_message'],
             'patch': bound(patch_path), 'diagnostic': bound(diagnostic_path),
             'control_credit': True, 'project_semantic_calls': 0, 'additional_host_reference_or_DSP_calls': 0})
        accepted.append({'label': specification['label'], 'verdict': bound(verdict_path)})
    need(len(accepted) == 3 and sized(Path(original_binding['path']), PAYLOAD_CAP) == original_binding,
         'three exact controls with immutable shared original payload')
    return accepted


def validate_payload(context, stdout, usage):
    state = context['inherited']['parent'].strict_walk(PAYLOAD)
    need(not state['directories'] and set(state['files']) == {'REPORT_01.json', 'OBSERVATIONS_01.json'}, 'exclusive exact two-file harness observation namespace')
    report_raw = raw(PAYLOAD / 'REPORT_01.json', cap=65536)
    data = raw(PAYLOAD / 'OBSERVATIONS_01.json', cap=PAYLOAD_CAP)
    need(stdout == report_raw and stdout.endswith(b'\n') and stdout.count(b'\n') == 1, 'stdout exactly one retained summary JSON line')
    report, payload = decode(report_raw), decode(data)
    need(report['schema'] == 'musicalqcompiler.workload-correctness' and report['version'] == 1 and
         report['status'] == 'C106_SELECTED_WORKLOAD_CORRECTNESS_REPORTED' and report['stage'] == 'complete' and report['error'] is None and
         report['source'] == 'examples/math_voice.aud' and report['entry'] == 'MathVoice' and
         report['language_revision'] == '55551872c837bba9b8aef4390ea86ed459f607aa' and
         report['image'] == FIXED_INPUTS['image'][0] and report['image_expected_sha256'] == FIXED_INPUTS['image'][1] and
         report['descriptor_expected_sha256'] == FIXED_INPUTS['descriptor'][1] and report['processing_mxcsr'] == 40896 and
         report['sample_rate_hz'] == 48000 and report['frames_per_role'] == 16384 and report['max_prepared_frames'] == 4096 and report['input_frames'] == 0,
         'fixed exact completed harness summary')
    need(report['output_directory'] == str(PAYLOAD.relative_to(P)).replace('\\', '/') and report['output_directory_created'] is True and
         report['observations_written'] is True and report['observations_bytes'] == len(data) and
         report['initial_caller_mxcsr'] == report['final_caller_mxcsr'] and type(report['initial_caller_mxcsr']) is int and
         report['identity_checks'] == {'fresh_descriptor_exact_bytes': True, 'fresh_plan_exact_dump': True, 'held_image_exact_bytes': True},
         'actual complete evidence and source/image identity checks')
    need(all(type(value) is bool and value is True for value in report['identity_checks'].values()), 'typed exact positive identity booleans')
    need(report['counters'] == EXPECTED_COUNTERS and all(type(value) is int for value in report['counters'].values()) and
         all(report[key] is False for key in ('raw_generated_entry_instrumentation', 'performance_measured', 'host_production_qualification')),
         'exact counters with no runtime timing or production claims')
    checked = validate_observations(context, payload)
    original_binding = sized(PAYLOAD / 'OBSERVATIONS_01.json', PAYLOAD_CAP)
    controls = reader_controls(context, payload, original_binding, usage)
    return {'report': sized(PAYLOAD / 'REPORT_01.json'), 'observations': sized(PAYLOAD / 'OBSERVATIONS_01.json', PAYLOAD_CAP),
            'actual_counters': report['counters'], 'raw_population_checks': checked,
            'reader_baseline_checks': 1, 'reader_control_checks': 3, 'reader_control_records': controls,
            'reader_controls_additional_host_reference_or_DSP_calls': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'correctness'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--build-review-sha256')
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual per-phase usage context')
    need(args.phase == 'correctness' or args.build_review_sha256 is None, 'build review applies only after actual build')
    context = admission(args.source_review_sha256)
    phase = args.phase
    attempt, post = H / (phase.upper() + '_ATTEMPT_01.json'), H / (phase.upper() + '_POSTCHECK_01.json')
    need(H.is_dir() and not attempt.exists() and not post.exists() and not (H / (phase.upper() + '_FAILED_01.json')).exists(), 'fresh exclusive single phase attempt')
    ordinary(H)
    need(not any(root.exists() for root in (A, B, T)) if phase == 'build' else A.is_dir() and B.is_dir() and T.is_dir() and not PAYLOAD.exists() and not (A / 'run').exists(),
         'fresh build roots or exact non-replayed correctness phase')
    context['usage_context'] = bound(args.usage_context)
    build_receipt = previous_build(context, args.usage_context, args.build_review_sha256) if phase == 'correctness' else None
    save(attempt, {**provenance(context), 'phase': phase, 'usage_context': context['usage_context'],
         'build_data_review': bound(BUILD_REVIEW) if build_receipt is not None else None,
         'unchanged_retry_authorized': False, 'runtime_status': 'NOT_STARTED'})
    windows = usage = None
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (phase.upper() + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        windows = context['api'].Windows()
        ancestor = context
        for _ in range(5):
            ancestor = ancestor['inherited']
        usage = ancestor['parent'].Usage(context['api'], args.usage_context)
        checks['usage_before'] = usage.check()
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        need(env == context['frozen']['environment'], 'same explicit frozen environment immediately before phase')
        if phase == 'build':
            for root in (A, B, T):
                root.mkdir()
            root = A / 'build'
            root.mkdir()
            argv = compile_command(context, env)
            dependencies = libraries(context)
            save(root / 'dependencies.json', dependencies)
            executable = {'path': argv[0], 'sha256': context['frozen']['tools'][argv[0]]}
        else:
            root = A / 'run'
            root.mkdir()
            argv = [str(EXE)]
            executable = build_receipt['harness']
            dependencies = libraries(context)
        stdout, command = context['helper'].command(context['api'], windows, usage, argv, env, root / 'harness', executable,
            lambda: source_check(context, False), resource_provider)
        need(command['exit_code'] == 0 and command['stderr_bytes'] == 0 and command['cleanup']['cleanup_verified'] and
             command['handle_close_errors'] == [] and command['error'] is None and not command['stdio_overflow'] and not command['timed_out'],
             'actual complete bounded phase and cleanup')
        need(libraries(context) == dependencies, 'held compiler/frontend libraries unchanged after child')
        if phase == 'build':
            need(stdout == b'' and not PAYLOAD.exists(), 'build does not invoke workload or write observations')
            outcome = {'status': 'C106_WORKLOAD_HARNESS_BUILD_PASS', 'harness': large_bound(EXE, BUILD_CAP),
                'artifact_files': build_files(context), 'compile_command': argv, 'dependencies': dependencies,
                'generated_DSP_executions': 0, 'host_calls': 0, 'reference_ticks': 0}
        else:
            checks['usage_before_payload'] = usage.check()
            need(build_files(context) == build_receipt['artifact_files'], 'same reviewed executable and PDB after correctness child')
            outcome = {'status': 'C106_SELECTED_WORKLOAD_CORRECTNESS_PASS', **validate_payload(context, stdout, usage),
                'predecessor_receipt': bound(A / 'build/RECEIPT_01.json'), 'predecessor_postcheck': bound(H / 'BUILD_POSTCHECK_01.json'),
                'independent_build_data_review': bound(BUILD_REVIEW), 'artifact_files': build_files(context),
                'runtime_scope': 'exact selected internal LLVM C104 artifact and finite C102 schedules only',
                'raw_generated_entry_instrumentation': False, 'performance_measured': False, 'host_production_qualification': False}
        outcome.update(**provenance(context), phase=phase, fresh_commands=1, compiler_library_rebuilds=0,
            frontend_rebuilds=0, Cargo_commands=0, benchmarks=0, usage_context=context['usage_context'], command_result=bound(root / 'harness.result.json'))
        save(root / 'RECEIPT_01.json', outcome)
    except BaseException:
        error = traceback.format_exc()
        failure = {'action_error': error, 'completed_outcome': outcome, 'phase': phase, **provenance(context)}
        try:
            failure['harness_summary_if_present'] = decode(raw(PAYLOAD / 'REPORT_01.json', cap=65536)) if (PAYLOAD / 'REPORT_01.json').exists() else None
            failure['raw_observations_if_present'] = sized(PAYLOAD / 'OBSERVATIONS_01.json', PAYLOAD_CAP) if (PAYLOAD / 'OBSERVATIONS_01.json').exists() else None
        except BaseException:
            failure['partial_payload_read_error'] = traceback.format_exc()
        save(H / (phase.upper() + '_FAILED_01.json'), failure)
    finally:
        for label, action in (('source', lambda: source_check(context)), ('resources', lambda: resource_provider('postcheck')), ('usage', lambda: usage.check())):
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        receipt_path = A / ('build' if phase == 'build' else 'run') / 'RECEIPT_01.json'
        save(post, {**provenance(context), 'phase': phase, 'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(receipt_path) if receipt_path.exists() else None,
             'runtime_prefix_unknown_if_child_failed': phase == 'correctness' and error is not None})
    need(error is None and not errors and outcome is not None, 'phase plus independent final source/resource/usage gates passed')
    print('C106 ' + phase + ' PASS; selected correctness only, no performance or production-host qualification')


if __name__ == '__main__':
    main()
