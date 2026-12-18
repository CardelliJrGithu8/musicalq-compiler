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
SELF, PARENT = P / 'scripts/c103_validate.py', P / 'scripts/c101_validate.py'
H, PD, A, B, T = (P / value for value in ('artifacts/development-C103', 'docs/development/C103',
    'artifacts/checkpoint-C103-01', 'artifacts/build-C103-01', 'artifacts/temp-C103-01'))
INPUTS, FREEZE, REVIEW = H / 'INPUTS_01.json', PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md'
HARNESS = PD / 'program_plan_inspection_01.rs'
PARENT_SHA = '20443b7548d5fba2d976b2524af6d09766eefa394c99949ad4bb30dba7db9bf5'
PARENT_FREEZE_SHA = '5c684aeb4e8b9c46126b62159c183d92cea728ef4ee8014a515d4c0fc72472e1'
PARENT_REVIEW_SHA = 'dfb95abfbee96b14ec73ff8ee8c7ffdfc9e03efcad464a3089b10302103f6f0e'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
LIBRARY = P / 'artifacts/build-C101-01/libmusicalqcompiler.rlib'
LIBRARY_SHA = 'a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98'
FRONTEND = P / 'artifacts/build-C098-01/debug/deps/libmusicalqlang-5e97850df4775a51.rlib'
FRONTEND_SHA = 'ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d'
BUILD_RECEIPT_SHA = '935f7eb1fe3c7413ec5b0dd74b3bd6abe4a28fe1b0a6f2278846877677859dc5'
CLOSED = {'C101': ('aedaa1002b394944fb2246ccfccb479c8a23668ca4008539b75e038a4637a96a', 107, 3993948),
          'C102': ('422f2448eb6ab215df4b1b30b645ed4f88be56d6234c373bbe6b1035eccb5389', 29, 418114)}
REQUIRED_C, REQUIRED_D = 103254955965, 4294967296
BUILD_CAP, OUTPUT_CAP, TEMP_CAP, C102_CAP = 67108864, 16777216, 16777216, 1048576
POLICY = {'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'build_cap_bytes': BUILD_CAP,
          'output_cap_bytes': OUTPUT_CAP, 'temporary_cap_bytes': TEMP_CAP, 'retained_C102_metadata_cap_bytes': C102_CAP}
CONTROL_EXPECTATIONS = {
    'parameter-name': {'path': 'program.parameters[0].name', 'replacement': 'v[0].on',
                       'boundary': 'parameter-name', 'reason': 'ordered Program parameter names'},
    'persistent-default-word': {'path': 'program.states[3].initial_word', 'replacement': '0x3f800000',
                               'boundary': 'persistent-default-word', 'reason': 'raw persistent source defaults'},
    'commit-coverage': {'path': 'plan.writes[1][0]', 'replacement': 0,
                        'boundary': 'commit-coverage', 'reason': 'exact ordered unique Plan commit coverage'},
}


class InspectionMismatch(ValueError):
    def __init__(self, boundary, reason):
        super().__init__('C103 inspection mismatch: ' + boundary + ': ' + reason)
        self.boundary, self.reason = boundary, reason


def field_check(value, boundary):
    if not value:
        raise InspectionMismatch(boundary, CONTROL_EXPECTATIONS[boundary]['reason'])


def need(value, reason):
    if not value:
        raise ValueError('C103 refused: ' + reason)


def sha(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def unique(pairs):
    value = {}
    for key, item in pairs:
        need(key not in value, 'duplicate JSON key')
        value[key] = item
    return value


def decode(raw):
    def invalid(value):
        need(False, 'nonfinite JSON constant ' + value)
    return json.loads(raw, object_pairs_hook=unique, parse_constant=invalid)


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata bound before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'actual metadata bound')
    return decode(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'retained metadata prefix exceeded bound')


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def inherited_context():
    need(sha(PARENT) == PARENT_SHA, 'exact parent before normal definition import')
    parent = load(PARENT, '_c101_metadata_for_c103')
    need(sha(parent.FREEZE) == PARENT_FREEZE_SHA and sha(parent.REVIEW) == PARENT_REVIEW_SHA,
         'fixed accepted parent source authority')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    return {'parent': parent, 'inherited': inherited,
            **{name: inherited[name] for name in ('job_api', 'q', 'helper')}}


def closed_maps():
    result = {}
    for name, (digest, files, size) in CLOSED.items():
        path = P / ('artifacts/development-' + name) / 'CLOSED_01.json'
        need(sha(path) == digest, 'fixed closed ' + name)
        trees = read(path)['root_members_before_this_record']
        expected_roots = {str(P / ('artifacts/development-' + name)), str(P / ('docs/development/' + name))}
        if name == 'C101':
            expected_roots |= {str(P / 'artifacts/checkpoint-C101-01'), str(P / 'artifacts/temp-C101-01')}
        need(set(trees) == expected_roots and path.name not in trees[str(path.parent)]['files'],
             'fixed roots and self-excluding recorded closure')
        row = trees[str(path.parent)]
        row['files'][path.name] = {'sha256': digest, 'bytes': path.stat().st_size}
        row['file_count'] += 1
        row['bytes'] += path.stat().st_size
        need(sum(len(value['files']) for value in trees.values()) == files and
             sum(item['bytes'] for value in trees.values() for item in value['files'].values()) == size,
             'inclusive closed population ' + name)
        result[name] = {'record': bound(path), 'trees': trees, 'files': files, 'bytes': size}
    return result


def closed_role(closed, path):
    path = Path(path)
    rows = [tree['files'][path.relative_to(Path(root)).as_posix()]
            for root, tree in closed['trees'].items()
            if path.is_relative_to(Path(root)) and path.relative_to(Path(root)).as_posix() in tree['files']]
    need(len(rows) == 1 and sha(path) == rows[0]['sha256'] and path.stat().st_size == rows[0]['bytes'],
         'exact named retained role ' + str(path))
    return bound(path)


def make_inputs(context):
    closed = closed_maps()
    receipt = P / 'artifacts/checkpoint-C101-01/build/RECEIPT_01.json'
    receipt_role = closed_role(closed['C101'], receipt)
    need(receipt_role['sha256'] == BUILD_RECEIPT_SHA, 'fixed actual C101 build receipt')
    compiled = read(receipt)
    frontend = context['inherited']['frozen']['frontend_rlib']
    need(compiled['status'] == 'C101_POLICY_BUILD_PASS' and compiled['library'] == bound(LIBRARY) ==
         {'path': str(LIBRARY), 'sha256': LIBRARY_SHA} and LIBRARY.stat().st_size == 49695368 and
         compiled['artifact_files'][str(LIBRARY)] == {'sha256': LIBRARY_SHA, 'bytes': 49695368} and
         compiled['frontend_rlib'] == frontend == bound(FRONTEND) ==
         {'path': str(FRONTEND), 'sha256': FRONTEND_SHA}, 'actual used retained library/frontend roles')
    post = P / 'artifacts/development-C101/BUILD_POSTCHECK_01.json'
    post_role = closed_role(closed['C101'], post)
    observed = read(post)
    need(observed['action_error'] is None and observed['errors'] == [] and observed['receipt'] == receipt_role,
         'clean receipt-bound retained compiler build postcheck')
    package = {}
    for name in ('WORKLOAD_01.json', 'AUTOMATION_DEV_01.json', 'AUTOMATION_HOLDOUT_01.json',
                 'PROPOSAL_01.md', 'MATCHED_PROTOCOL_01.md', 'INDEPENDENT_SOURCE_DATA_REVIEW_01.md'):
        path = P / 'docs/development/C102' / name
        package[name] = closed_role(closed['C102'], path)
    workload = read(package['WORKLOAD_01.json']['path'])
    need(workload['id'] == 'math-voice-four-voice-v1' and workload['entry'] == 'MathVoice', 'one retained source workload')
    dependencies = []
    for row in [workload['source'], *workload['selected_source_bindings']]:
        path = P / row['path']
        need(sha(path) == row['sha256'] and path.stat().st_size == row['bytes'], 'selected workload dependency')
        dependencies.append(bound(path))
    return {'schema': 'C103-inputs-v1', 'status': 'C103_PROGRAM_PLAN_INPUTS_READY',
            'parent_source_freeze': bound(context['parent'].FREEZE), 'parent_source_review': bound(context['parent'].REVIEW),
            'closed_parents': closed, 'compiler_rlib': compiled['library'], 'frontend_rlib': frontend,
            'retained_build_receipt': receipt_role, 'retained_build_postcheck': post_role,
            'package': package, 'workload_dependencies': dependencies, 'harness': bound(HARNESS),
            'resource_policy': POLICY, 'frontend_rebuilds': 0, 'compiler_library_rebuilds': 0,
            'reference_emission_host_DSP_or_benchmark_authorized': False}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) and sha(REVIEW) == review_sha, 'exact independent source acceptance')
    frozen = read(FREEZE)
    need('Status: C103_SOURCE_ACCEPTED' in REVIEW.read_text(encoding='utf-8') and sha(FREEZE) in
         REVIEW.read_text(encoding='utf-8') and frozen['runner'] == bound(SELF) and frozen['inputs'] == bound(INPUTS),
         'accepted exact source/input before inherited imports')
    context = inherited_context()
    inputs = read(INPUTS)
    need(inputs == make_inputs(context), 'frozen explicit role and closure intake')
    need(frozen['resource_policy'] == POLICY and frozen['expected_commands'] == {'build': 1, 'inspect': 1} and
         frozen['expected_reset'] == 1793382055 and frozen['remaining_percentage_floor'] is None and
         exact(frozen['control_expectations'], CONTROL_EXPECTATIONS) and
         type(frozen['expected_comparator_controls']) is int and frozen['expected_comparator_controls'] == 3 and
         frozen['command_helper_sha256'] == HELPER_SHA == sha(P / 'scripts/c097_bounded_command.py') and
         all(frozen[name] is False for name in ('old_campaign_replay_authorized', 'unchanged_retry_authorized',
             'reference_emission_host_DSP_or_benchmark_authorized')), 'finite report-only campaign')
    parent = context['inherited']['frozen']
    need(all(frozen['sources'].get(path) == digest for path, digest in parent['sources'].items()) and
         all(frozen['fast_sources'].get(path) == digest for path, digest in parent['fast_sources'].items()) and
         frozen['tools'] == parent['tools'] and frozen['source_namespaces'] == parent['source_namespaces'] and
         frozen['optional_configuration_presence'] == parent['optional_configuration_presence'],
         'complete unchanged inherited source/fast/tool/namespace/configuration maps')
    records = [frozen['runner'], frozen['inputs'], frozen['producer'], frozen['runner_source_review'],
               frozen['harness_source_review'], inputs['harness'], inputs['parent_source_freeze'],
               inputs['parent_source_review'], inputs['retained_build_receipt'], inputs['retained_build_postcheck'],
               *inputs['package'].values(), *inputs['workload_dependencies'],
               *(row['record'] for row in inputs['closed_parents'].values())]
    for record in records:
        need(frozen['sources'].get(record['path']) == frozen['fast_sources'].get(record['path']) == record['sha256'],
             'every selected producing input is fast pinned')
    for role in ('compiler_rlib', 'frontend_rlib'):
        record = inputs[role]
        need(frozen['sources'].get(record['path']) == frozen['fast_sources'].get(record['path']) == record['sha256'],
             'actual used held library fast pinned')
    context.update(inputs=inputs, frozen=frozen, source_freeze=bound(FREEZE), source_review=bound(REVIEW))
    return context


def source_check(context, full=True):
    need(context['source_freeze'] == bound(FREEZE) and context['source_review'] == bound(REVIEW) and
         context['frozen']['inputs'] == bound(INPUTS), 'unchanged current source authorities')
    inherited = context['parent'].source_check(context['inherited'], full)
    api, frozen = context['job_api'], context['frozen']
    selected = frozen['sources'] if full else frozen['fast_sources']
    inherited_map = context['inherited']['frozen']['sources' if full else 'fast_sources']
    seen = set()
    for path, digest in selected.items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', digest),
             'unique absolute frozen source')
        seen.add(path.casefold())
        if path not in inherited_map:
            api.ordinary(path)
            need(sha(path) == digest, 'current physical source ' + path)
    for value in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', HARNESS.read_text(encoding='utf-8')):
        need(str((HARNESS.parent / value).resolve()) in frozen['fast_sources'], 'standalone Rust include closure')
    closed = {}
    if full:
        for name, row in context['inputs']['closed_parents'].items():
            actual = context['q'].closed_trees(api, row['trees'], tuple(Path(root) for root in row['trees']))
            need(actual == {'files_hashed': row['files'], 'bytes_hashed': row['bytes']}, 'closed parent ' + name)
            closed[name] = actual
    return {'inherited_C101': inherited, 'physical_sources_checked': len(selected), 'closed_parents': closed,
            'full_history': full, 'source_freeze': bound(FREEZE), 'project_semantic_calls': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    actual = old
    for _ in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'single bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'resource ancestry bound')
    api = context['job_api']
    retained = [api.inventory(P / root, True) for root in ('artifacts/development-C102', 'docs/development/C102')]
    output = [api.inventory(root, True) for root in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    total = sum(row['bytes'] for row in output) + SELF.stat().st_size
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('retained holds plus C102 metadata and C10364/16/16MiB')
    if sum(row['bytes'] for row in retained) > C102_CAP or total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('retained metadata or new build/output/temp cap')
    if any(row['nested_stream_overflows'] for row in retained + output):
        errors.append('nested stream exceeds observed2MiB cap')
    return {'observed_at': int(time.time()), 'inherited_C101': old, 'retained_C102': retained,
            'output': output, 'operational_runner_bytes': SELF.stat().st_size, 'output_total_bytes': total,
            'build': build, 'temporary': temporary, **POLICY, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def environment(context):
    env = context['parent'].environment(context['inherited'])
    env.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P), MUSICALQ_TEST_ARTIFACT_ROOT=str(A))
    return env


def compile_command(context, env):
    rustc, linker = env['RUSTC'], env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER']
    need(rustc in context['frozen']['tools'] and linker in context['frozen']['tools'], 'held explicit compiler/linker')
    return [rustc, '--crate-name', 'c103_program_plan_inspection', str(HARNESS), '--edition=2021', '--emit=link',
            '-C', 'opt-level=0', '-C', 'debuginfo=2', '-C', 'debug-assertions=yes', '-C', 'overflow-checks=yes',
            '-C', 'panic=unwind', '-C', 'target-cpu=x86-64', '-C', 'no-vectorize-loops', '-C', 'no-vectorize-slp',
            '-C', 'linker=' + linker, '-L', 'dependency=' + str(FRONTEND.parent), '-L', 'dependency=' + str(LIBRARY.parent),
            '--extern', 'musicalqlang=' + str(FRONTEND), '--extern', 'musicalqcompiler=' + str(LIBRARY),
            '-C', 'metadata=c103_program_plan_inspection_01', '-o', str(B / 'c103_program_plan_inspection.exe')]


def libraries(context):
    result = {name: bound(context['inputs'][name]['path']) for name in ('compiler_rlib', 'frontend_rlib')}
    need(all(result[name] == context['inputs'][name] for name in result), 'same actual used retained dependencies')
    return result


def build_files(api):
    result = {}
    for path in sorted(B.rglob('*')):
        api.ordinary(path, path.is_dir())
        need(path.is_file() and path.name in ('c103_program_plan_inspection.exe', 'c103_program_plan_inspection.pdb'),
             'one executable and optional debug companion only')
        result[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    need(str(B / 'c103_program_plan_inspection.exe') in result and 1 <= len(result) <= 2, 'actual one-harness output namespace')
    return result


def build(context, invoke, env):
    need(not any(path.exists() for path in (A, B, T)), 'fresh output/build/temp roots')
    for path in (A, B, T):
        path.mkdir()
    root = A / 'build'; root.mkdir()
    argv = compile_command(context, env)
    need(argv == context['frozen']['compile_command'], 'exact frozen one-harness rustc command')
    before = libraries(context)
    save(root / 'dependencies.json', before)
    invoke(argv, env, root / 'harness', {'path': argv[0], 'sha256': context['frozen']['tools'][argv[0]]})
    need(libraries(context) == before, 'held dependencies unchanged after compilation')
    return {'status': 'C103_INSPECTION_BUILD_PASS', 'source_freeze': bound(FREEZE), 'inputs': bound(INPUTS),
            'runner': bound(SELF), 'compile_command': argv, 'harness': bound(B / 'c103_program_plan_inspection.exe'),
            'artifact_files': build_files(context['job_api']), 'dependencies': before,
            'compiler_result': bound(root / 'harness.result.json'), 'fresh_build_commands': 1,
            'Cargo_commands': 0, 'compiler_library_rebuilds': 0, 'frontend_rebuilds': 0, 'generated_DSP_executions': 0}


def exact(actual, expected):
    if type(actual) is not type(expected):
        return False
    if type(expected) is dict:
        return actual.keys() == expected.keys() and all(exact(actual[key], value) for key, value in expected.items())
    if type(expected) is list:
        return len(actual) == len(expected) and all(exact(a, b) for a, b in zip(actual, expected))
    return actual == expected


def inspect_report(raw, workload):
    need(len(raw) <= 1024**2, 'inspection report1MiB cap before scanning or parsing')
    need(raw.endswith(b'\n') and raw.count(b'\n') == 1, 'one complete JSON line')
    value = decode(raw)
    expected_top = {'schema', 'version', 'kind', 'status', 'stage', 'error', 'source', 'entry_request',
                    'language_revision', 'program', 'plan', 'counters', 'runtime_admission', 'artifact_admission'}
    need(type(value) is dict and set(value) == expected_top and value['schema'] == 'musicalqcompiler.program-plan-inspection' and
         type(value['version']) is int and value['version'] == 1 and value['kind'] == 'inspection' and
         value['status'] == 'C103_PROGRAM_PLAN_INSPECTION_REPORTED' and value['stage'] == 'complete' and
         value['error'] is None and value['entry_request'] == workload['entry'] and
         value['language_revision'] == workload['language_revision'] and value['runtime_admission'] is False and
         value['artifact_admission'] is False, 'actual complete report identity and authority limits')
    need(exact(value['source'], {'path': workload['source']['path'], 'embedded': True, 'utf8_bytes': workload['source']['bytes']}),
         'exact embedded source identity')
    counts = {'frontend_compile_calls': 1, 'plan_lower_calls': 1, 'emitter_calls': 0, 'descriptor_calls': 0,
              'reference_ticks': 0, 'host_calls': 0, 'generated_dsp_executions': 0, 'benchmark_calls': 0}
    need(exact(value['counters'], counts), 'one actual frontend compile and one lowering, no other semantic phase')
    program, plan = value['program'], value['plan']
    need(type(program) is dict and set(program) == {'name', 'has_input', 'node_count', 'parameter_count',
         'parameters', 'state_count', 'states', 'table_count', 'tables', 'delay_count', 'delays',
         'delay_write_count', 'completion', 'voice_group_count', 'voice_groups', 'write_count', 'writes', 'output'} and
         type(plan) is dict and set(plan) == {'name', 'has_input', 'value_count', 'parameter_count',
         'parameter_initial_words', 'state_count', 'state_initial_words', 'state_types', 'persistent_types',
         'table_count', 'table_element_counts', 'completion', 'write_count', 'writes', 'output', 'context_words', 'fp_mode'},
         'exact observed Program18 and Plan17 field sets')
    for key, expected in {'name': workload['entry'], 'has_input': False, 'parameter_count': 17, 'state_count': 16,
                          'table_count': 0, 'completion': None, 'write_count': 16}.items():
        need(exact(program.get(key), expected) and exact(plan.get(key), expected), 'Program/Plan field ' + key)
    slots = []
    for key, output_key in (('parameter_layout', 'parameters'), ('persistent_layout', 'states')):
        rows = [{'index': row['index'], 'name': row['name'], 'owner': row['name'].rsplit('.', 1)[0],
                 'type': row['type'], 'initial_word': row['source_default_bits']} for row in workload[key]]
        need(type(program[output_key]) is list and len(program[output_key]) == len(rows) and
             all(type(item) is dict for item in program[output_key]), 'actual ordered slot objects')
        if output_key == 'parameters':
            field_check(exact([row.get('name') for row in program[output_key]], [row['name'] for row in rows]),
                        'parameter-name')
        else:
            field_check(exact([row.get('initial_word') for row in program[output_key]],
                              [row['initial_word'] for row in rows]), 'persistent-default-word')
        need(exact(program[output_key], rows), 'ordered actual slot names/owners/types/raw defaults ' + output_key)
        slots.append(rows)
    need(type(program['node_count']) is int and 0 < program['node_count'] <= 16384 and
         type(plan['value_count']) is int and plan['value_count'] == program['node_count'], 'actual value-count transport')
    count = program['node_count']
    def node(value):
        return type(value) is int and 0 <= value < count
    need(node(program['output']) and exact(plan['output'], program['output']), 'actual output ID transport')
    need(exact(program['tables'], []) and exact(program['delays'], []) and exact(program['delay_count'], 0) and
         exact(program['delay_write_count'], 0) and exact(program['voice_group_count'], 1), 'no resources and one source voice group')
    groups = program['voice_groups']
    need(type(groups) is list and len(groups) == 1, 'one actual group')
    group = groups[0]
    need(type(group) is dict and set(group) == {'name', 'processor', 'notes', 'shared', 'member_count', 'members', 'sum'},
         'exact observed group seven fields')
    need(group['name'] == workload['expected_plan']['voice_group'] and group['processor'] == 'MusicalVoice' and
         exact(group['member_count'], 4) and exact(group['notes'], [list(range(v * 4, v * 4 + 4)) for v in range(4)]) and
         exact(group['shared'], [16]) and node(group['sum']) and group['sum'] == program['output'], 'actual group ownership and slot mapping')
    need(type(group['members']) is list and len(group['members']) == 4, 'four actual members')
    for index, member in enumerate(group['members']):
        need(type(member) is dict and set(member) == {'index', 'owner', 'states', 'delays', 'output', 'rest'},
             'exact observed member six fields')
        need(exact(member['index'], index) and member['owner'] == 'MathVoice.v[' + str(index) + ']' and
             exact(member['states'], list(range(index * 4, index * 4 + 4))) and exact(member['delays'], []) and
             node(member['output']) and node(member['rest']), 'source member owns exact state slots and actual roots')
    writes = program['writes']
    need(type(writes) is list and len(writes) == 16 and
         all(type(row) is dict and set(row) == {'slot', 'value', 'owner'} for row in writes) and
         all(exact(row['slot'], i) and row['owner'] == slots[1][i]['owner'] and node(row['value']) for i, row in enumerate(writes)),
         'each ordered persistent write has its actual owner and bounded root')
    field_check(type(plan['writes']) is list and len(plan['writes']) == 16 and
                all(type(row) is list and len(row) == 2 and type(row[0]) is int and type(row[1]) is int
                    for row in plan['writes']) and [row[0] for row in plan['writes']] == list(range(16)), 'commit-coverage')
    need(exact(plan['writes'], [[row['slot'], row['value']] for row in writes]) and
         exact(plan['parameter_initial_words'], workload['source_default_parameter_words']) and
         exact(plan['state_initial_words'], workload['source_default_persistent_words']) and
         exact(plan['state_types'], workload['expected_plan']['persistent_types']) and
         exact(plan['persistent_types'], workload['expected_plan']['persistent_types']) and
         exact(plan['table_element_counts'], []) and exact(plan['context_words'], 16 + count + 2) and
         exact(plan['fp_mode'], 0x9fc0), 'actual Plan raw vectors/types/writes and existing context formula')
    return {'status': 'C103_PROGRAM_PLAN_FIELDS_MATCH', 'actual_report': value,
            'frontend_compile_calls': 1, 'plan_lower_calls': 1, 'audio_or_automation_evaluated': False}


def comparator_controls(context, root, baseline, workload):
    root.mkdir()
    results = []
    for label, expected in CONTROL_EXPECTATIONS.items():
        changed = decode(json.dumps(baseline))
        if label == 'parameter-name':
            changed['program']['parameters'][0]['name'] = expected['replacement']
        elif label == 'persistent-default-word':
            changed['program']['states'][3]['initial_word'] = expected['replacement']
        else:
            need(baseline['plan']['writes'][0][0] == 0 and baseline['plan']['writes'][1][0] == 1,
                 'literal commit-control prerequisites')
            changed['plan']['writes'][1][0] = expected['replacement']
        path = root / (label + '.json')
        changed_raw = (json.dumps(changed, separators=(',', ':'), allow_nan=False) + '\n').encode('utf-8')
        need(len(changed_raw) <= 1024**2, 'changed comparator report1MiB byte cap')
        with path.open('xb') as output:
            output.write(changed_raw)
        verdict = {'label': label, 'changed_report': bound(path), 'expected': expected,
                   'actual_boundary': None, 'actual_reason': None, 'error': None,
                   'accepted_control': False, 'extra_frontend_compile_calls': 0, 'extra_plan_lower_calls': 0}
        try:
            inspect_report(path.read_bytes(), workload)
        except InspectionMismatch as error:
            verdict.update(actual_boundary=error.boundary, actual_reason=error.reason,
                           accepted_control=error.boundary == expected['boundary'] and error.reason == expected['reason'])
        except BaseException:
            verdict['error'] = traceback.format_exc()
        verdict_path = root / (label + '.verdict.json')
        save(verdict_path, verdict)
        need(verdict['accepted_control'] and verdict['error'] is None, 'intended typed comparator control ' + label)
        results.append({'label': label, 'changed_report': bound(path), 'verdict': bound(verdict_path)})
    need(len(results) == context['frozen']['expected_comparator_controls'], 'all three comparator controls')
    return results


def inspect(context, invoke, env):
    receipt_path, post_path = A / 'build/RECEIPT_01.json', H / 'BUILD_POSTCHECK_01.json'
    compiled, post = read(receipt_path), read(post_path)
    need(compiled['status'] == 'C103_INSPECTION_BUILD_PASS' and compiled['source_freeze'] == bound(FREEZE) and
         compiled['inputs'] == bound(INPUTS) and compiled['runner'] == bound(SELF) and
         compiled['dependencies'] == libraries(context) and compiled['compile_command'] == context['frozen']['compile_command'] and
         post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(receipt_path) and
         post['source_freeze'] == bound(FREEZE), 'clean receipt-bound actual harness build/postcheck')
    need(build_files(context['job_api']) == compiled['artifact_files'] and compiled['harness'] ==
         bound(B / 'c103_program_plan_inspection.exe'), 'unchanged actual harness output namespace')
    before = read(H / 'BUILD_ATTEMPT_01.json')['usage_context']
    now = read(context['usage_context']['path'])
    need(before != context['usage_context'] and now['usage']['observed_at'] >= post['checks']['usage_after']['checked_at'],
         'separate fresh actual usage after clean build postcheck')
    root = A / 'inspect'; root.mkdir()
    dependencies = libraries(context)
    save(root / 'dependencies.json', dependencies)
    raw, result = invoke([compiled['harness']['path']], env, root / 'inspection', compiled['harness'])
    need(Path(str(root / 'inspection') + '.stderr').read_bytes() == b'', 'inspection has no hidden panic/error stderr')
    need(libraries(context) == dependencies, 'held libraries unchanged after inspection')
    workload = read(context['inputs']['package']['WORKLOAD_01.json']['path'])
    observed = inspect_report(raw, workload)
    save(root / 'OBSERVATION_01.json', observed)
    controls = comparator_controls(context, root / 'controls', observed['actual_report'], workload)
    return {'status': 'C103_PROGRAM_PLAN_INSPECTION_PASS', 'source_freeze': bound(FREEZE), 'inputs': bound(INPUTS),
            'runner': bound(SELF), 'build_receipt': bound(receipt_path), 'build_postcheck': bound(post_path),
            'harness': compiled['harness'], 'dependencies': dependencies, 'result': bound(root / 'inspection.result.json'),
            'stdout': bound(root / 'inspection.stdout'), 'stderr': bound(root / 'inspection.stderr'),
            'observation': bound(root / 'OBSERVATION_01.json'), 'fresh_inspection_commands': 1,
            'comparator_controls': len(controls), 'control_records': controls,
            'frontend_compile_calls': 1, 'plan_lower_calls': 1, 'reference_ticks': 0, 'emitter_calls': 0,
            'descriptor_calls': 0, 'host_calls': 0, 'generated_DSP_executions': 0, 'benchmarks': 0,
            'runtime_qualification_added': False, 'artifact_qualification_added': False}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'inspect'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual fresh usage context')
    context = admission(args.source_review_sha256)
    context['usage_context'] = bound(args.usage_context)
    api = context['job_api']; windows = api.Windows()
    usage = context['inherited']['parent'].Usage(api, args.usage_context)
    usage.check()
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {'phase': args.phase, 'runner': bound(SELF), 'inputs': bound(INPUTS),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'generated_DSP_execution_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, env, stem, executable):
        return context['helper'].command(api, windows, usage, argv, env, stem, executable,
            lambda: source_check(context, False), resource_provider)
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        outcome = build(context, invoke, env) if args.phase == 'build' else inspect(context, invoke, env)
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {'phase': args.phase, 'action_error': error,
             'completed_outcome': outcome, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
    finally:
        for label, action in [('source', lambda: source_check(context)),
                              ('resources', lambda: resource_provider('postcheck')), ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(receipt) if receipt.exists() else None, 'source_freeze': bound(FREEZE),
             'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'actual phase and independent postchecks passed')
    print('C103 ' + args.phase + ' PASS; Program/Plan inspection only; no emitted DSP execution')


if __name__ == '__main__':
    main()
