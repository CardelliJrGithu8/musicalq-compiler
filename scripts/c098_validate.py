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
SELF, PARENT, HELPER = (P / 'scripts' / name for name in
    ('c098_validate.py', 'c097_validate.py', 'c097_bounded_command.py'))
H, PD, A, B, T = (P / name for name in ('artifacts/development-C098', 'docs/development/C098',
    'artifacts/checkpoint-C098-01', 'artifacts/build-C098-01', 'artifacts/temp-C098-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
BEFORE = H / 'BEFORE_SOURCE_01.json'
PARENT_SHA = 'ac06e42436691376bbb1deee867ee6428e4375e273ac9c5e36c59d2bcba64946'
PARENT_REVIEW_SHA = 'e1982e133ead80f68ffecc772f79527ded02929b07075884cbbcdf8d8f246e04'
BEFORE_SHA = 'c5ceddae57c3955dda6ae505babda1a8ee857968c366c40bf6c346251d51d76e'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
ENVIRONMENT = P / 'artifacts/development-C075/SOURCE_FREEZE_01.json'
INTEGRATION, PRIVATE = P / 'tests/c098_processing.rs', P / 'src/processing_tests.rs'
REQUIRED_C, REQUIRED_D = 102347937725, 4294967296
OUTPUT_CAP, TEMP_CAP, BUILD_CAP = 67108864, 67108864, 2147483648
TARGET, FILTER = 'c098_processing', 'processing::tests::'
CONTROL_LABELS = [
    'BODY_ALLOCATOR', 'TRANSITIVE_ALLOCATOR', 'DECLARED_BODY', 'INDIRECT_CALL', 'CHANGED_ASM',
    'DYNAMIC_ALLOCA', 'EXTRA_FIXED_ALLOCA', 'CONTEXT_COUNT', 'BLOCK_ALIGNMENT', 'EVENT_BOUND',
    'CURSOR_PROGRESS', 'FRAME_PROGRESS', 'DUPLICATE_BODY', 'MALFORMED_BODY', 'UNKNOWN_OPCODE',
    'ATOMIC_LOAD', 'ATOMIC_STORE', 'REACHABLE_CYCLE', 'VIOLATION_DOMINATES_UNKNOWN',
    'MODULE_BYTE_LIMIT', 'MODULE_LINE_LIMIT', 'FUNCTION_LIMIT', 'GRAPH_DEPTH_LIMIT',
    'SYMBOL_BYTE_LIMIT', 'HELPER_CFG_CYCLE']



def need(ok, reason):
    if not ok:
        raise ValueError('C098 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            digest.update(block)
    return digest.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata size before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'actual metadata size')
    return json.loads(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'metadata retained prefix exceeded cap')


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def authenticated(record, api):
    need(set(record) >= {'path', 'sha256'} and Path(record['path']).is_absolute(), 'absolute binding')
    api.ordinary(record['path'])
    need(sha(record['path']) == record['sha256'], 'bound physical identity ' + record['path'])
    return Path(record['path'])


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and
         sys.flags.dont_write_bytecode and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent source review')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C098_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'accepted current source freeze')
    for name, path in (('runner', SELF), ('command_helper', HELPER), ('inputs', INPUTS)):
        need(sha(path) == frozen[name + '_sha256'] == frozen['sources'].get(str(path)), 'current definition ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(BEFORE) == BEFORE_SHA == frozen['sources'].get(str(BEFORE)) and sha(HELPER) == HELPER_SHA,
         'unchanged predecessor, before-source epoch and qualified helper')
    parent = load(PARENT, '_c097_metadata_for_c098')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    inputs, before = read(INPUTS), read(BEFORE)
    need(inputs['schema'] == 'C098-inputs-v1' and inputs['status'] == 'C098_SOURCE_EPOCH_READY' and
         inputs['before_source'] == bound(BEFORE) and inputs['parent_commit'] == before['parent_commit'] ==
         'acca8e1de3e8d419b37e80613bc359674d0fae14', 'exact new source epoch intake/parent')
    for key in ('historical_aliases', 'current_sources', 'fast_sources', 'source_namespaces',
                'optional_configuration_presence'):
        need(frozen[key] == inputs[key], 'frozen source epoch field ' + key)
    need(set(frozen['source_namespaces']) == set(inherited['frozen']['source_namespaces']) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9 and
         frozen['optional_configuration_presence'] == inherited['frozen']['optional_configuration_presence'] and
         len(frozen['optional_configuration_presence']) == 23, 'unchanged namespace roots/tool/configuration policy')
    need(all(frozen['sources'].get(path) == digest for key in ('current_sources', 'fast_sources')
             for path, digest in frozen[key].items()), 'all explicit current/fast physical pins')
    need(frozen['resource_policy'] == inputs['resource_policy'] == {
         'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'output_cap_bytes': OUTPUT_CAP,
         'temporary_cap_bytes': TEMP_CAP, 'build_cap_bytes': BUILD_CAP} and
         frozen['expected_reset'] == 1793293898 and frozen['remaining_percentage_floor'] is None and
         frozen['selected_integration_target'] == TARGET and frozen['selected_private_filter'] == FILTER and
         frozen['expected_control_labels'] == CONTROL_LABELS and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'old_campaign_replay_authorized', 'unchanged_retry_authorized')), 'bounded source/emission-only scope')
    for key, path in (('expected_integration_methods', INTEGRATION), ('expected_private_methods', PRIVATE)):
        count = len(re.findall(r'^\s*#\[test\]', path.read_text(encoding='utf-8'), re.M))
        need(count > 0 and frozen[key] == count, 'actual selected source-declared test methods')
    for record in [inputs['environment_definition'], *inputs['roles'].values(), *inputs['fixture_sources'].values()]:
        authenticated(record, inherited['job_api'])
        need(frozen['sources'].get(record['path']) == record['sha256'], 'direct consumed evidence pin')
    need(inputs['environment_definition']['path'] == str(ENVIRONMENT), 'held data-only build environment')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs, 'before': before,
            **{key: inherited[key] for key in ('job_api', 'helper', 'q')}}


def retained_controls(context):
    roles = context['inputs']['roles']
    receipt = read(roles['test_receipt']['path'])
    compiled = read(roles['build_receipt']['path'])
    need(receipt['status'] == 'C097_DIAGNOSTIC_LIBRARY_CLI_TESTS_PASS' and
         receipt['build_receipt'] == roles['build_receipt'] and
         compiled['status'] == 'C097_BUILD_PASS' and compiled['command_helper_sha256'] == HELPER_SHA and
         receipt['runner_sha256'] == compiled['runner_sha256'] == PARENT_SHA and
         receipt['source_freeze_sha256'] == compiled['source_freeze_sha256'] ==
         context['inherited']['frozen']['_freeze_sha256'], 'accepted predecessor source/helper/test receipt join')
    rows = receipt['command_controls']
    need(len(rows) == 2 and [row['label'] for row in rows] == ['expected-exit1', 'unexpected-exit2'],
         'exact two already-qualified command controls')
    for row, key, actual in zip(rows, ('expected_exit1', 'unexpected_exit2'), (1, 2)):
        need(row['result'] == roles[key] and row['actual_exit_code'] == actual and row['expected_exit_code'] == 1 and
             row['refused'] is (actual == 2), 'actual prior causal result join')
        result = read(roles[key]['path'])
        need(result['exit_code'] == actual and result['expected_exit_code'] == 1 and result['error'] is None and
             result['created'] and result['assigned_before_resume'] and result['resumed'] and
             result['cleanup']['cleanup_verified'] and not result['handle_close_errors'] and
             not result['timed_out'] and not result['stdio_overflow'], 'prior control process gates')
    review = Path(roles['process_review']['path']).read_text(encoding='utf-8')
    need('Status: C097_ACTUAL_PROCESS_DATA_ACCEPTED' in review, 'independent actual control-process acceptance')
    return {'retained_control_count': 2, 'fresh_control_executions': 0, 'helper': bound(HELPER),
            'test_receipt': roles['test_receipt'], 'independent_process_review': roles['process_review'], 'controls': rows}


def source_check(context, full=True):
    frozen, inputs, api = (context[name] for name in ('frozen', 'inputs', 'job_api'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == frozen['inputs_sha256'] and sha(BEFORE) == BEFORE_SHA, 'unchanged current authority')
    old = context['inherited']['frozen']['sources']
    need(len(old) == 1034, 'all predecessor logical expectations')
    candidates = {row['logical_path']: row for row in context['before']['candidate_historical_aliases']}
    aliases = {row['logical_path']: row for row in inputs['historical_aliases']}
    need(len(aliases) == len(inputs['historical_aliases']) == 3 and set(aliases) ==
         {str(P / 'src' / name) for name in ('lib.rs', 'main.rs', 'diagnostics.rs')}, 'only three changed historical aliases')
    for logical, row in aliases.items():
        need(row == candidates[logical] and old[logical] == row['sha256'] and
             Path(row['physical_path']).stat().st_size == row['bytes'] and
             frozen['sources'].get(row['physical_path']) == row['sha256'] and
             frozen['current_sources'][logical] != row['sha256'], 'exact immutable old/current alias join')
    expected = dict(frozen['sources']) if full else dict(frozen['fast_sources'])
    for logical, digest in old.items():
        physical = aliases[logical]['physical_path'] if logical in aliases else logical
        need(frozen['sources'].get(physical) == digest, 'every inherited logical source retained')
        if full:
            expected[physical] = digest
    seen = set()
    for path, digest in expected.items():
        need(type(path) is str and Path(path).is_absolute() and type(digest) is str and
             re.fullmatch('[0-9a-f]{64}', digest) is not None and path.casefold() not in seen,
             'unique absolute physical source identity')
        seen.add(path.casefold()); api.ordinary(path)
        need(sha(path) == digest, 'physical source hash ' + path)
    for root, names in frozen['source_namespaces'].items():
        need(api.namespace(Path(root)) == names, 'complete current source namespace ' + root)
        for name in names:
            need(str(Path(root) / name) in frozen['current_sources'] and
                 frozen['fast_sources'].get(str(Path(root) / name)) == frozen['current_sources'][str(Path(root) / name)],
                 'every current namespace member directly pinned')
    need(sorted(len(names) for names in frozen['source_namespaces'].values()) == [14, 16, 31, 62],
         'all current frontend/examples/src/tests members')
    for path, digest in frozen['optional_configuration_presence'].items():
        need((digest is None and not Path(path).exists()) or
             (digest is not None and sha(path) == digest == frozen['fast_sources'].get(path)), 'scoped config presence')
    for path in frozen['current_sources']:
        current = Path(path)
        if current.suffix == '.rs' and any(current.is_relative_to(Path(root)) for root in frozen['source_namespaces']):
            text = current.read_text(encoding='utf-8')
            includes = re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', text)
            includes += re.findall(r'#\s*\[\s*path\s*=\s*"([^"\n]+)"\s*\]', text)
            for relative in includes:
                target = str((current.parent / relative).resolve())
                need(target in frozen['fast_sources'], 'static Rust dependency pinned ' + target)
    need(all(frozen['sources'].get(path) == digest == frozen['fast_sources'].get(path)
             for path, digest in frozen['tools'].items()), 'all nine unchanged tool identities')
    closed = None
    if full:
        closed = context['q'].closed_trees(api, context['before']['closed_trees'], tuple(P / name for name in
            ('artifacts/development-C097', 'docs/development/C097', 'artifacts/checkpoint-C097-01',
             'artifacts/temp-C097-01')))
        need(closed == {'files_hashed': 139, 'bytes_hashed': 4410468}, 'complete C097 closed roots')
    return {'historical_logical_sources': len(old), 'physical_sources_checked': len(expected),
            'historical_aliases': inputs['historical_aliases'], 'current_namespace_counts':
            {root: len(names) for root, names in frozen['source_namespaces'].items()}, 'tools': 9,
            'optional_configurations': 23, 'closed_C097': closed, 'full_history': full,
            'freeze_sha256': frozen['_freeze_sha256'], 'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    api = context['job_api']
    output = [api.inventory(path, True) for path in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    operational = [{'path': str(path), 'bytes': path.stat().st_size} for path in
                   (SELF, P / 'src/processing.rs', PRIVATE, INTEGRATION, P / 'src/lib.rs', P / 'src/main.rs', P / 'src/diagnostics.rs')]
    total = sum(row['bytes'] for row in output + operational)
    actual = old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'single resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry')
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C098 free disk below all old holds plus2GiB build/64MiB output/64MiB temp')
    if total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C098 output/build/temp cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C098 nested stream exceeds observed2MiB per-file bound')
    return {'observed_at': int(time.time()), 'inherited_C097': old, 'output': output, 'build': build,
            'temporary': temporary, 'operational_sources': operational, 'output_total_bytes': total,
            'output_cap_bytes': OUTPUT_CAP, 'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP,
            'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def environment(context):
    old = read(ENVIRONMENT)
    env = dict(old['environment'])
    env.update(CARGO_TARGET_DIR=str(B), TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'test/library'))
    need(env['CARGO_BUILD_JOBS'] == '1' and env['CARGO_INCREMENTAL'] == '0' and
         env['PROCESSOR_ARCHITECTURE'] == 'AMD64' and
         not any(key in env for key in ('RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'CARGO_ENCODED_RUSTFLAGS',
             'RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTDOCFLAGS')) and
         len({key.upper() for key in env}) == len(env), 'pinned single-job environment without wrappers')
    need(all(type(key) is str and type(value) is str and '\0' not in key + value for key, value in env.items()),
         'explicit NUL-free child environment')
    return env, old['argv'][0]


def cargo_inventory(context, raw):
    messages = [json.loads(line) for line in raw.splitlines() if line.strip()]
    need([row['success'] for row in messages if row.get('reason') == 'build-finished'] == [True],
         'one actual successful Cargo build-finished')
    artifacts = [row for row in messages if row.get('reason') == 'compiler-artifact']
    baseline = [json.loads(line) for line in Path(context['inputs']['roles']['cargo_target_baseline']['path']).read_bytes().splitlines() if line.strip()]
    signature = context['parent'].target_signature
    expected = [signature(row) for row in baseline if row.get('reason') == 'compiler-artifact']
    need(len(expected) == 41, 'actual retained41 target baseline')
    expected.append((TARGET, ('test',), True, str(INTEGRATION)))
    need(sorted(signature(row) for row in artifacts) == sorted(expected), 'all actual41 predecessor targets plus new integration target')
    names = sorted(Path(name).stem for name in context['frozen']['source_namespaces'][str(P / 'examples')]
                   if Path(name).parent == Path('.') and Path(name).suffix == '.rs')
    examples = [row['target']['name'] for row in artifacts if 'example' in row['target']['kind']]
    need(len(examples) == len(names) == 6 and sorted(examples) == names, 'all six Rust examples actually compiled')
    files = {}
    for row in artifacts:
        for name in row['filenames'] + ([row['executable']] if row.get('executable') else []):
            path = Path(name)
            need(path.is_absolute() and path.is_relative_to(B), 'all Cargo artifact paths under new build root')
            context['job_api'].ordinary(path)
            files[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    def selected(name, kind, test_profile):
        paths = [row['executable'] for row in artifacts if row['target']['name'] == name and
                 row['target']['kind'] == [kind] and row['profile']['test'] is test_profile and row.get('executable')]
        need(len(paths) == 1, 'unique actual target ' + name + '/' + kind)
        return bound(paths[0])
    def warnings(rows):
        return sorted((row['message']['code']['code'] if row['message'].get('code') else '', row['message']['message'])
                      for row in rows if row.get('reason') == 'compiler-message' and row['message']['level'] == 'warning')
    need(warnings(messages) == warnings(baseline), 'warning identities and multiplicities unchanged from retained actual build')
    return {'targets': artifacts, 'compiler_artifact_count': len(artifacts), 'compiled_examples': names,
            'artifact_files': files, 'test_executable': selected(TARGET, 'test', True),
            'private_test_executable': selected('musicalqcompiler', 'lib', True), 'audioc': selected('audioc', 'bin', False),
            'warnings': warnings(messages), 'test_and_example_executions_by_compile_command': 0,
            'dependency_build_scripts_and_compiler_tools_may_execute': True}


def build(context, invoke, env, cargo):
    need(not any(path.exists() for path in (A, B, T)), 'fresh build/output/temp roots')
    for path in (A, B, T):
        path.mkdir()
    root = A / 'build'; root.mkdir()
    raw, result = invoke([cargo, 'test', '--offline', '--locked', '--all-targets', '--no-run', '--jobs', '1',
                         '--message-format=json'], env, root / 'cargo', bound(cargo))
    inventory = cargo_inventory(context, raw)
    save(root / 'CARGO_TARGETS_01.json', inventory)
    return {'status': 'C098_BUILD_PASS', 'inputs': bound(INPUTS), 'source_freeze_sha256': sha(FREEZE),
            'runner_sha256': sha(SELF), 'command_helper_sha256': sha(HELPER),
            'cargo_result': bound(str(root / 'cargo') + '.result.json'),
            'cargo_stdout': bound(str(root / 'cargo') + '.stdout'), 'target_inventory': bound(root / 'CARGO_TARGETS_01.json'),
            **inventory, 'selected_test_harnesses_executed': 0, 'generated_DSP_executions': 0}


def build_receipt(context):
    receipt = read(A / 'build/RECEIPT_01.json')
    need(receipt['status'] == 'C098_BUILD_PASS' and receipt['inputs'] == bound(INPUTS) and
         receipt['source_freeze_sha256'] == sha(FREEZE) and receipt['runner_sha256'] == sha(SELF) and
         receipt['command_helper_sha256'] == sha(HELPER), 'same accepted build/source receipt')
    post = read(H / 'BUILD_POSTCHECK_01.json')
    need(post['action_error'] is None and not post['errors'] and
         post['receipt'] == bound(A / 'build/RECEIPT_01.json'), 'independent successful build postchecks')
    for path, row in receipt['artifact_files'].items():
        need(Path(path).is_relative_to(B) and Path(path).stat().st_size == row['bytes'] and
             sha(path) == row['sha256'], 'all Cargo-reported retained artifact bytes unchanged')
    inventory = read(authenticated(receipt['target_inventory'], context['job_api']))
    need(inventory['artifact_files'] == receipt['artifact_files'] and
         inventory['targets'] == receipt['targets'], 'actual complete build inventory join')
    return receipt


def report(value, status, path, request):
    need(value['schema'] == 'musicalqcompiler.processing' and type(value['version']) is int and value['version'] == 1 and
         value['scope'] == 'llvm-completion-event-source-effects' and value['entry'] == 'aud_process_events' and
         value['status'] == status and value['admitted'] is (status == 'permitted') and
         value['source_path'] == str(path) and value['request'] == request and
         value['observation_kind'] == 'static-emitted-sites', 'actual source-effect report identity/status/request')
    need(all(value[key] is False for key in ('physical_stack_admitted', 'machine_qualified', 'image_qualified',
             'runtime_permitted', 'wcet_established')) and value['optimizer_report'] == 'unestablished',
         'report does not grant physical stack/machine/image/runtime/WCET/optimization permission')
    resources = value['resources']
    need(resources['public_max_frames'] == resources['public_max_events'] == 4096 and
         resources['physical_stack_bytes'] is None and type(resources['fixed_ir_allocation_accounting_complete']) is bool and
         all(type(resources[key]) is int and resources[key] >= 0 for key in ('state_bytes', 'context_bytes',
             'layout_frame_bookkeeping_bytes', 'event_frame_bookkeeping_bytes', 'fixed_ir_allocation_bytes')),
         'separate actual layout/fixed-IR accounting and absent physical stack bound')
    limits = {'module_bytes': 2097152, 'lines': 65536, 'line_bytes': 8192, 'symbol_bytes': 128,
              'functions': 64, 'graph_depth': 32, 'effects': 16384, 'call_edges': 4096, 'diagnostics': 64}
    need(value['limits'] == limits and type(value['module_ir_bytes']) is int and value['module_ir_bytes'] > 0 and
         len(value['effects']) <= limits['effects'] and len(value['call_edges']) <= limits['call_edges'] and
         len(value['diagnostics']) <= limits['diagnostics'] and len(value['assumptions']) == 8 and
         any('not a general termination proof' in word for word in value['assumptions']) and
         any('not an SSA pointer or alias proof' in word for word in value['assumptions']), 'bounded facts and trust assumptions')
    need(value['module_descriptor'] and all(type(byte) is int and 0 <= byte <= 255 for byte in value['module_descriptor']),
         'actual descriptor bytes')
    for field in ('effects', 'call_edges'):
        for row in value[field]:
            need(type(row['ir_line']) is int and row['ir_line'] > 0 and row['chain'] and
                 row['chain'][0] == 'aud_process_events' and len(row['chain']) <= 33 and
                 all(type(name) is str and 0 < len(name.encode()) <= 128 for name in row['chain']),
                 'bounded emitted-line and reached-root provenance')
            if field == 'call_edges':
                need(row['chain'][-1] == row['callee'] and row['caller'] in row['chain'], 'actual edge chain')
            else:
                need(row['function'] in row['chain'] and row['kind'] and row['detail'], 'actual effect provenance')
    for diagnostic in value['diagnostics']:
        need(diagnostic['severity'] == 'error' and diagnostic['phase'] == 'processing' and
             diagnostic['source_path'] == str(path) and diagnostic['primary'] is None and diagnostic['related'] == [] and
             diagnostic['message'].startswith('aud_process_events') and
             diagnostic['code'] in ('MQC-P0001', 'MQC-P0002'), 'honest emitted-cause diagnostic')
    codes = {row['code'] for row in value['diagnostics']}
    need((status == 'permitted' and not codes) or (status == 'violation' and 'MQC-P0001' in codes) or
         (status == 'unknown' and codes == {'MQC-P0002'}), 'status dominance matches actual diagnostic categories')
    if status == 'permitted':
        need(resources['fixed_ir_allocation_accounting_complete'] and
             resources['fixed_ir_allocation_bytes'] == resources['context_bytes'] + 24 and
             any(row['caller'] == 'aud_process_events' and row['callee'] == 'mq_public_body_v1' for row in value['call_edges']) and
             any(row['function'] == 'mq_public_body_v1' and 'asm sideeffect "stmxcsr $0"' in row['detail'] for row in value['effects']),
             'actual body/scoped-asm/fixed-allocation positive facts')
    return value


def cli_checks(context, invoke, env, cli, root):
    fixtures, checks, streams = context['inputs']['fixture_sources'], [], {}
    def call(label, image, argv, exit_code):
        stem = root / label
        raw, result = invoke([image['path'], *argv], env, stem, image, expected_exit_code=exit_code)
        stderr = Path(str(stem) + '.stderr').read_bytes()
        checks.append({'label': label, 'result': bound(str(stem) + '.result.json'),
                       'stdout': bound(str(stem) + '.stdout'), 'stderr': bound(str(stem) + '.stderr')})
        return raw, stderr
    source = fixtures['computed']['path']
    legacy = context['inputs']['roles']['legacy_CLI']
    for label, image, flags in [('dependencies-legacy', legacy, []), ('dependencies-default', cli, []),
                                 ('dependencies-explicit', cli, ['--analysis', 'dependencies'])]:
        streams[label] = call(label, image, ['analyze', source, *flags], 0)
    need(len(set(streams.values())) == 1 and streams['dependencies-default'][1] == b'',
         'byte-exact actual retained/default/explicit dependency CLI compatibility')
    for name in ('incoming', 'computed', 'latched', 'dyadic'):
        path = fixtures[name]['path']
        raw, stderr = call('processing-' + name, cli, ['analyze', path, '--analysis', 'processing'], 0)
        need(stderr == b'', 'permitted processing JSON only on stdout')
        value = report(json.loads(raw), 'permitted', path, {'frames': 4096, 'events': 4096})
        need(any(row['kind'] == 'constrained-fp' for row in value['effects']) is (name == 'dyadic'),
             'only actual reached arithmetic, not unused declarations')
        checks[-1]['report'] = value
    for label, frames, events in [('frames-over', 4097, 0), ('events-over', 1, 4097), ('zero-frames-events', 0, 1)]:
        raw, stderr = call(label, cli, ['analyze', source, '--analysis', 'processing',
            '--analysis-frames', str(frames), '--analysis-events', str(events)], 1)
        need(raw == b'', 'profile refusal JSON only on stderr')
        checks[-1]['report'] = report(json.loads(stderr), 'violation', source, {'frames': frames, 'events': events})
    for label, argv, message in [
            ('analysis-command', ['check', source, '--analysis', 'processing'], b'require analyze'),
            ('request-analysis', ['analyze', source, '--analysis-frames', '1'], b'require --analysis processing'),
            ('setup-none', ['analyze', fixtures['none']['path'], '--analysis', 'processing'], b'completion')]:
        raw, stderr = call(label, cli, argv, 1)
        need(raw == b'' and stderr.startswith(b'error: ') and message in stderr and
             b'"schema":"musicalqcompiler.processing"' not in stderr, 'human argument/setup refusal route')
    need(len(checks) == 13, 'exact thirteen planned CLI commands')
    return checks


def test(context, invoke, env):
    compiled = build_receipt(context)
    controls = retained_controls(context)
    root = A / 'test'; root.mkdir()
    collected = {}
    for label, executable, flags, expected_count in [
            ('integration', compiled['test_executable'], [], context['frozen']['expected_integration_methods']),
            ('private', compiled['private_test_executable'], [FILTER], context['frozen']['expected_private_methods'])]:
        raw, result = invoke([executable['path'], *flags, '--test-threads=1', '--nocapture'], env, root / label, executable)
        need(re.findall(rb'^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out;', raw, re.M)
             == [str(expected_count).encode()], 'all and only selected ' + label + ' methods passed')
        need(Path(str(root / label) + '.stderr').read_bytes() == b'', 'selected harness stderr empty')
        for line in raw.splitlines():
            match = re.search(rb'C098_([A-Z_]+)=(.*)$', line)
            if match:
                collected.setdefault(match[1].decode(), []).append(json.loads(match[2]))
    wanted = ['PROCESSING_' + name for name in ('INCOMING', 'COMPUTED', 'LATCHED', 'DYADIC')]
    wanted += ['CONTROL_' + name for name in CONTROL_LABELS] + ['ACYCLIC_HELPER', 'REQUEST_REJECTION']
    need(set(collected) == set(wanted) and all(len(rows) == (3 if key == 'REQUEST_REJECTION' else 1)
         for key, rows in collected.items()), 'exact actual marker inventory including repeated request markers')
    for name in ('INCOMING', 'COMPUTED', 'LATCHED', 'DYADIC'):
        value = report(collected['PROCESSING_' + name][0], 'permitted', name.lower(), {'frames': 4096, 'events': 4096})
        need(any(row['kind'] == 'constrained-fp' for row in value['effects']) is (name == 'DYADIC'),
             'canonical library actual arithmetic reachability')
    for value, request in zip(collected['REQUEST_REJECTION'],
            [{'frames': 4097, 'events': 0}, {'frames': 1, 'events': 4097}, {'frames': 0, 'events': 1}]):
        report(value, 'violation', 'request.aud', request)
    violations = {'BODY_ALLOCATOR', 'TRANSITIVE_ALLOCATOR', 'VIOLATION_DOMINATES_UNKNOWN'}
    for label in CONTROL_LABELS:
        report(collected['CONTROL_' + label][0], 'violation' if label in violations else 'unknown',
               'changed-ir.aud', {'frames': 64, 'events': 64})
    for label, caller in [('BODY_ALLOCATOR', 'mq_public_body_v1'), ('TRANSITIVE_ALLOCATOR', 'processing_bridge')]:
        value = collected['CONTROL_' + label][0]
        need(any(row['caller'] == caller and row['callee'] == 'malloc' and 'mq_public_body_v1' in row['chain']
             for row in value['call_edges']), 'actual causal allocator edge propagates to root')
    mixed = collected['CONTROL_VIOLATION_DOMINATES_UNKNOWN'][0]
    need({row['code'] for row in mixed['diagnostics']} == {'MQC-P0001', 'MQC-P0002'}, 'violation dominates actual unknown cause')
    cycle = collected['CONTROL_HELPER_CFG_CYCLE'][0]
    need(any('uncontracted helper CFG cycle' in row['message'] and 'processing_cfg_cycle' in row['message']
         for row in cycle['diagnostics']), 'actual helper-loop refusal cause')
    finite = report(collected['ACYCLIC_HELPER'][0], 'permitted', 'changed-ir.aud', {'frames': 64, 'events': 64})
    need(any(row['callee'] == 'processing_pure_helper' for row in finite['call_edges']), 'finite reached helper accepted')
    checks = cli_checks(context, invoke, env, compiled['audioc'], root)
    return {'status': 'C098_PROCESSING_LIBRARY_CLI_TESTS_PASS', 'inputs': bound(INPUTS),
            'source_freeze_sha256': sha(FREEZE), 'runner_sha256': sha(SELF), 'command_helper_sha256': sha(HELPER),
            'build_receipt': bound(A / 'build/RECEIPT_01.json'), 'retained_command_controls': controls,
            'integration_methods': 3, 'private_methods': 7, 'negative_controls': 25,
            'violation_controls': 3, 'unknown_controls': 22, 'library_json_markers': collected,
            'CLI_checks': checks, 'CLI_command_count': 13, 'legacy_comparison_commands': 3,
            'selected_rust_test_harness_commands': 2, 'fresh_command_control_executions': 0,
            'unselected_test_harnesses_and_examples_compiled_not_executed': True,
            'generated_DSP_executions': 0, 'old_model_campaigns_replayed': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', required=True, choices=('build', 'test'))
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    api = context['job_api']; windows, usage = api.Windows(), api.Usage(args.usage_context)
    usage.check()
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {'phase': args.phase, 'runner': bound(SELF), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'inputs': bound(INPUTS), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'generated_DSP_execution_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, env, stem, executable, **kwargs):
        return context['helper'].command(api, windows, usage, argv, env, stem, executable,
            lambda: source_check(context, full=False), resource_provider, **kwargs)
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env, cargo = environment(context)
        need(cargo in context['frozen']['tools'], 'pinned offline Cargo executable')
        outcome = build(context, invoke, env, cargo) if args.phase == 'build' else test(context, invoke, env)
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {'action_error': error, 'completed_outcome': outcome,
             'phase': args.phase, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
    finally:
        for label, action in [('source', lambda: source_check(context)),
                              ('resources', lambda: resource_provider('postcheck')),
                              ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(receipt) if receipt.exists() else None, 'source_freeze': bound(FREEZE),
             'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'phase passed with independent full postchecks')
    print('C098 ' + args.phase + ' PASS; source/library/analyze CLI only; zero generated DSP executions')


if __name__ == '__main__':
    main()
