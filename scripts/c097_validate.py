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
SELF, HELPER, PARENT = (P / 'scripts' / name for name in
    ('c097_validate.py', 'c097_bounded_command.py', 'c096_validate.py'))
H, PD, A, B, T = (P / name for name in ('artifacts/development-C097', 'docs/development/C097',
    'artifacts/checkpoint-C097-01', 'artifacts/build-C097-01', 'artifacts/temp-C097-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
BEFORE = H / 'BEFORE_SOURCE_01.json'
PARENT_SHA = 'd5ec313b0a2cbc4dbd020b7e58858835bb2859ed4a376319feb942bdd1fcd381'
PARENT_REVIEW_SHA = '894be72adfac43c90abf3e3041cd4f6e6abd89441c88a50263526204a88bf17d'
BEFORE_SHA = '7469de6bdd26971afcabdb848c0b9cbf7a12a839ab0939b9e2ac9c40c789ecb0'
OLD_HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
ENVIRONMENT = P / 'artifacts/development-C075/SOURCE_FREEZE_01.json'
CARGO_BASELINE = P / 'artifacts/checkpoint-C083-01/cargo.stdout'
LEGACY = P / 'artifacts/build-C083-01/debug/audioc.exe'
LEGACY_SHA = 'edfcee352678829ee526e480bc88f893389ae1ee6817782450951eb8304e8c6b'
TEST = P / 'tests/c097_diagnostics.rs'
REQUIRED_C, REQUIRED_D = 100066236349, 4294967296
OUTPUT_CAP, TEMP_CAP, BUILD_CAP = 67108864, 67108864, 2147483648
TARGET = 'c097_diagnostics'


def need(ok, reason):
    if not ok:
        raise ValueError('C097 validation refused: ' + reason)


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
    need('Status: C097_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'accepted current freeze')
    for name, path in (('runner', SELF), ('command_helper', HELPER), ('inputs', INPUTS)):
        need(sha(path) == frozen[name + '_sha256'] == frozen['sources'].get(str(path)),
             'current admitted definition ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(BEFORE) == BEFORE_SHA == frozen['sources'].get(str(BEFORE)), 'fixed predecessor/before-source evidence')
    parent = load(PARENT, '_c096_metadata_for_c097')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    api = inherited['job_api']
    inputs, before = read(INPUTS), read(BEFORE)
    need(inputs['schema'] == 'C097-inputs-v1' and inputs['status'] == 'C097_SOURCE_EPOCH_READY' and
         inputs['before_source'] == bound(BEFORE) and inputs['parent_commit'] == before['parent_commit'] ==
         '7d72d9b3742b676d288e6871d24c1d573481651f', 'source epoch intake and parent')
    need(frozen['historical_aliases'] == inputs['historical_aliases'] and
         frozen['source_namespaces'] == inputs['source_namespaces'] and
         frozen['optional_configuration_presence'] == inputs['optional_configuration_presence'] ==
         inherited['frozen']['optional_configuration_presence'] and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9 and
         len(frozen['optional_configuration_presence']) == 23, 'unchanged tool/configuration policy')
    need(frozen['current_sources'] == inputs['current_sources'] and
         all(frozen['sources'].get(path) == digest for path, digest in inputs['current_sources'].items()) and
         frozen['fast_sources'] == inputs['fast_sources'] and
         all(frozen['sources'].get(path) == digest for path, digest in frozen['fast_sources'].items()),
         'explicit current source epoch')
    for key, path in (('environment_definition', ENVIRONMENT), ('cargo_target_baseline', CARGO_BASELINE),
                      ('legacy_CLI', LEGACY)):
        need(inputs[key] == bound(path) and frozen['sources'].get(str(path)) == inputs[key]['sha256'],
             'consumed data-only predecessor definition ' + key)
    need(inputs['legacy_CLI']['sha256'] == LEGACY_SHA, 'exact retained compatibility CLI')
    need(frozen['expected_reset'] == 1793293898 and frozen['remaining_percentage_floor'] is None and
         frozen['resource_policy'] == inputs['resource_policy'] == {
             'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'output_cap_bytes': OUTPUT_CAP,
             'temporary_cap_bytes': TEMP_CAP, 'build_cap_bytes': BUILD_CAP} and
         frozen['selected_test_target'] == TARGET and frozen['expected_command_controls'] == 2 and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'old_campaign_replay_authorized', 'unchanged_retry_authorized')), 'source/CLI-only phase policy')
    need(frozen['expected_test_methods'] == len(re.findall(r'^\s*#\[test\]',
         TEST.read_text(encoding='utf-8'), re.M)) > 0, 'selected source-declared test methods')
    need(sha(P / 'scripts/c086_bounded_command.py') == OLD_HELPER_SHA, 'immutable containment predecessor')
    helper = load(HELPER, '_c097_expected_exit_command')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            'before': before, 'job_api': api, 'helper': helper, 'q': inherited['q']}


def source_check(context, full=True):
    frozen, inputs, api = (context[name] for name in ('frozen', 'inputs', 'job_api'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == frozen['inputs_sha256'] and sha(BEFORE) == BEFORE_SHA, 'unchanged current authority')
    old = context['inherited']['frozen']['sources']
    need(len(old) == 1008, 'all predecessor logical expectations')
    candidates = {row['logical_path']: row for row in context['before']['candidate_historical_aliases']}
    aliases = {row['logical_path']: row for row in inputs['historical_aliases']}
    need(len(aliases) == len(inputs['historical_aliases']) == 3 and set(aliases) ==
         {str(P / 'src' / name) for name in ('lib.rs', 'main.rs', 'plan.rs')}, 'only three changed historical aliases')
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
    need(sorted(len(names) for names in frozen['source_namespaces'].values()) == [14, 16, 29, 61],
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
            ('artifacts/development-C096', 'docs/development/C096', 'artifacts/checkpoint-C096-01',
             'artifacts/temp-C096-01')))
        need(closed == {'files_hashed': 76, 'bytes_hashed': 6654367}, 'complete C096 closed roots')
    return {'historical_logical_sources': len(old), 'physical_sources_checked': len(expected),
            'historical_aliases': inputs['historical_aliases'], 'current_namespace_counts':
            {root: len(names) for root, names in frozen['source_namespaces'].items()}, 'tools': 9,
            'optional_configurations': 23, 'closed_C096': closed, 'full_history': full,
            'freeze_sha256': frozen['_freeze_sha256'], 'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    api = context['job_api']
    output = [api.inventory(path, True) for path in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    operational = [{'path': str(path), 'bytes': path.stat().st_size} for path in
                   (SELF, HELPER, P / 'src/diagnostics.rs', P / 'src/lib.rs', P / 'src/main.rs', P / 'src/plan.rs', TEST)]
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
        errors.append('C097 free disk below all old holds plus2GiB build/64MiB output/64MiB temp')
    if total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C097 output/build/temp cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C097 nested stream exceeds observed2MiB per-file bound')
    return {'observed_at': int(time.time()), 'inherited_C096': old, 'output': output, 'build': build,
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


def target_signature(row):
    return (row['target']['name'], tuple(row['target']['kind']), row['profile']['test'], row['target']['src_path'])


def cargo_inventory(context, raw):
    messages = [json.loads(line) for line in raw.splitlines() if line.strip()]
    need([row['success'] for row in messages if row.get('reason') == 'build-finished'] == [True],
         'one actual successful Cargo build-finished')
    artifacts = [row for row in messages if row.get('reason') == 'compiler-artifact']
    baseline = [json.loads(line) for line in CARGO_BASELINE.read_bytes().splitlines() if line.strip()]
    expected = sorted(target_signature(row) for row in baseline if row.get('reason') == 'compiler-artifact')
    need(len(expected) == 40, 'actual retained40 target baseline')
    expected.append((TARGET, ('test',), True, str(TEST)))
    need(sorted(target_signature(row) for row in artifacts) == sorted(expected),
         'exact actual old target inventory plus new diagnostics test')
    examples = [row for row in artifacts if 'example' in row['target']['kind']]
    names = sorted(Path(name).stem for name in context['frozen']['source_namespaces'][str(P / 'examples')]
                   if Path(name).parent == Path('.') and Path(name).suffix == '.rs')
    need(len(examples) == len(names) == 6 and sorted(row['target']['name'] for row in examples) == names,
         'all six current frozen Rust examples actually compiled')
    files = {}
    for row in artifacts:
        for name in row['filenames'] + ([row['executable']] if row.get('executable') else []):
            path = Path(name)
            need(path.is_absolute() and path.is_relative_to(B), 'Cargo output under new build root')
            context['job_api'].ordinary(path)
            files[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    selected = [row['executable'] for row in artifacts if row['target']['name'] == TARGET and
                row['target']['kind'] == ['test'] and row['profile']['test'] and row.get('executable')]
    cli = [row['executable'] for row in artifacts if row['target']['name'] == 'audioc' and
           row['target']['kind'] == ['bin'] and row['profile']['test'] is False and row.get('executable')]
    need(len(selected) == len(cli) == 1, 'one actual selected harness and normal CLI')
    return {'targets': artifacts, 'compiler_artifact_count': len(artifacts), 'compiled_examples': names,
            'artifact_files': files, 'test_executable': bound(selected[0]), 'audioc': bound(cli[0]),
            'test_and_example_executions_by_compile_command': 0,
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
    return {'status': 'C097_BUILD_PASS', 'inputs': bound(INPUTS), 'source_freeze_sha256': sha(FREEZE),
            'runner_sha256': sha(SELF), 'command_helper_sha256': sha(HELPER),
            'cargo_result': bound(str(root / 'cargo') + '.result.json'),
            'cargo_stdout': bound(str(root / 'cargo') + '.stdout'), 'target_inventory': bound(root / 'CARGO_TARGETS_01.json'),
            **inventory, 'selected_test_harnesses_executed': 0, 'generated_DSP_executions': 0}


def build_receipt(context):
    receipt = read(A / 'build/RECEIPT_01.json')
    need(receipt['status'] == 'C097_BUILD_PASS' and receipt['inputs'] == bound(INPUTS) and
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


def command_controls(context, invoke, env, root):
    python = str(Path(sys.executable).resolve())
    need(python in context['frozen']['tools'], 'pinned harmless control Python')
    results = []
    for label, actual in [('expected-exit1', 1), ('unexpected-exit2', 2)]:
        stem = root / label
        caught = None
        try:
            invoke([python, '-I', '-E', '-B', '-c', 'raise SystemExit(' + str(actual) + ')'],
                   env, stem, bound(python), expected_exit_code=1)
        except ValueError as error:
            caught = str(error)
        result = read(str(stem) + '.result.json')
        need(result['exit_code'] == actual and result['expected_exit_code'] == 1 and
             result['error'] is None and result['created'] and result['assigned_before_resume'] and
             result['resumed'] and result['cleanup']['cleanup_verified'] and not result['handle_close_errors'] and
             not result['timed_out'] and not result['stdio_overflow'], 'causal exit-code control with clean process')
        need((actual == 1 and caught is None) or (actual == 2 and caught is not None and
             caught.startswith('C097 bounded command refused: command passed:')), 'intended exit acceptance/refusal')
        results.append({'label': label, 'expected_exit_code': 1, 'actual_exit_code': actual,
                        'refused': caught is not None, 'reason': caught, 'result': bound(str(stem) + '.result.json')})
    return results


def span(source, token):
    start = source.index(token)
    return {'start': start, 'end': start + len(token)}


def json_diagnostic(raw, source, path, code, phase, token, related=None):
    value = json.loads(raw)
    need(value.keys() == {'schema', 'version', 'ok', 'diagnostics'} and
         value['schema'] == 'musicalqcompiler.diagnostics' and type(value['version']) is int and
         value['version'] == 1 and value['ok'] is False and len(value['diagnostics']) == 1, 'actual JSON envelope')
    item = value['diagnostics'][0]
    need(item['code'] == code and item['severity'] == 'error' and item['phase'] == phase and
         item['source_path'] == str(path) and type(item['message']) is str and item['message'] and
         item['primary'] == span(source, token) and
         source[item['primary']['start']:item['primary']['end']] == token, 'actual source-derived byte span/category')
    if related is None:
        need(item['related'] == [], 'no invented related locations')
    else:
        need(len(item['related']) == 1 and item['related'][0]['span'] == span(source, related) and
             type(item['related'][0]['message']) is str and item['related'][0]['message'], 'actual related declaration')
    return value


def cli_checks(context, invoke, env, cli, root):
    plan = context['inputs']['cli_cases']
    need([row['label'] for row in plan] == ['valid', 'frontend', 'delay'], 'three fixed source fixtures')
    fixtures = root / 'fixtures'; fixtures.mkdir()
    checks = []
    legacy = {'path': str(LEGACY), 'sha256': LEGACY_SHA}
    authenticated(legacy, context['job_api'])
    for row in plan:
        source = bytes.fromhex(row['source_hex'])
        path = fixtures / (row['label'] + '.aud')
        with path.open('xb') as output:
            output.write(source)
        need(hashlib.sha256(source).hexdigest() == row['source_sha256'], 'literal planned source bytes')
        streams = {}
        for name, image, suffix in [('legacy', legacy, []), ('current', cli, []),
                                     ('human', cli, ['--diagnostics', 'human']), ('json', cli, ['--diagnostics', 'json'])]:
            stem = root / (row['label'] + '-' + name)
            raw, result = invoke([image['path'], 'check', str(path), *suffix], env, stem, image,
                                 expected_exit_code=row['expected_exit_code'])
            stderr = Path(str(stem) + '.stderr').read_bytes()
            streams[name] = (raw, stderr)
            if name == 'json':
                if row['expected_exit_code'] == 0:
                    need(stderr == b'' and json.loads(raw) == {'schema': 'musicalqcompiler.diagnostics',
                         'version': 1, 'ok': True, 'diagnostics': []}, 'actual successful JSON check')
                    value = json.loads(raw)
                else:
                    need(raw == b'', 'JSON diagnostic only on stderr')
                    value = json_diagnostic(stderr, source, path, row['code'], row['phase'],
                        bytes.fromhex(row['primary_hex']), bytes.fromhex(row['related_hex']) if row['related_hex'] else None)
            checks.append({'label': row['label'] + '-' + name, 'source': bound(path), 'result': bound(str(stem) + '.result.json'),
                           'stdout': bound(str(stem) + '.stdout'), 'stderr': bound(str(stem) + '.stderr')})
        need(streams['legacy'] == streams['current'] == streams['human'], 'exact legacy/default/explicit-human compatibility')
        checks.append({'label': row['label'] + '-json-data', 'value': value, 'legacy_bytes_equal': True})
    for label, argv, message in [('bad-format', ['check', str(fixtures / 'valid.aud'), '--diagnostics', 'yaml'],
                                  b'diagnostics must be human or json'),
                                 ('check-only', ['inspect', str(fixtures / 'valid.aud'), '--diagnostics', 'json'],
                                  b'--diagnostics requires check')]:
        stem = root / label
        raw, result = invoke([cli['path'], *argv], env, stem, cli, expected_exit_code=1)
        stderr = Path(str(stem) + '.stderr').read_bytes()
        need(raw == b'' and stderr.startswith(b'error: ') and message in stderr,
             'legacy-human argument refusal and no structured envelope')
        checks.append({'label': label, 'result': bound(str(stem) + '.result.json'),
                       'stderr': bound(str(stem) + '.stderr')})
    return checks


def library_markers(context, markers):
    cases = {row['label']: row for row in context['inputs']['cli_cases']}
    for label, key, path in [('frontend', 'FRONTEND', Path('C:\\sources\\quoted"é.aud')),
                             ('delay', 'DELAY', Path('delay.aud'))]:
        row = cases[label]
        json_diagnostic(json.dumps(markers[key]).encode('utf-8'), bytes.fromhex(row['source_hex']),
                        path, row['code'], row['phase'], bytes.fromhex(row['primary_hex']),
                        bytes.fromhex(row['related_hex']) if row['related_hex'] else None)
    unavailable = markers['UNLOCATED']
    need(unavailable['schema'] == 'musicalqcompiler.diagnostics' and unavailable['version'] == 1 and
         unavailable['ok'] is False and len(unavailable['diagnostics']) == 1, 'unavailable actual lowering envelope')
    item = unavailable['diagnostics'][0]
    need(item['code'] == 'MQC-L0000' and item['severity'] == 'error' and item['phase'] == 'lowering' and
         item['source_path'] == 'malformed-ir.aud' and item['primary'] is None and item['related'] == [] and
         item['message'] == 'invalid compiler Program value/output bound', 'unavailable locations stay absent')
    expected = {'code': 'MQC-F0001', 'severity': 'error', 'phase': 'frontend',
                'source_path': 'C:\\root\\"é"\tfile.aud', 'message': 'line1\nline2\r\t\0\b\f"\\🙂',
                'primary': {'start': 5, 'end': 9},
                'related': [{'message': 'decl\n\t"é"\\', 'span': {'start': 0, 'end': 4}}]}
    need(markers['ESCAPE'] == expected and markers['ESCAPE_ENVELOPE'] == {
         'schema': 'musicalqcompiler.diagnostics', 'version': 1, 'ok': False, 'diagnostics': [expected]} and
         markers['SUCCESS'] == {'schema': 'musicalqcompiler.diagnostics', 'version': 1,
         'ok': True, 'diagnostics': []}, 'independent stdlib parsing preserves every escaped literal word')
    return {'parsed_actual_markers': sorted(markers), 'source_spans_checked': 2,
            'synthetic_serialization_is_separate_from_compilation_diagnostics': True}


def test(context, invoke, env):
    compiled = build_receipt(context)
    root = A / 'test'; root.mkdir()
    controls = command_controls(context, invoke, env, root)
    raw, result = invoke([compiled['test_executable']['path'], '--test-threads=1', '--nocapture'], env,
                         root / 'library', compiled['test_executable'])
    count = context['frozen']['expected_test_methods']
    need(re.findall(rb'^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;', raw, re.M)
         == [str(count).encode()], 'all and only selected library test methods passed')
    markers = {}
    for line in raw.splitlines():
        match = re.search(rb'C097_JSON_([A-Z_]+)=(.*)$', line)
        if match:
            key = match[1].decode()
            need(key not in markers, 'one actual marker per library case')
            markers[key] = json.loads(match[2])
    need(sorted(markers) == sorted(context['inputs']['library_json_markers']), 'actual library JSON marker inventory')
    marker_inspection = library_markers(context, markers)
    checks = cli_checks(context, invoke, env, compiled['audioc'], root)
    return {'status': 'C097_DIAGNOSTIC_LIBRARY_CLI_TESTS_PASS', 'inputs': bound(INPUTS),
            'source_freeze_sha256': sha(FREEZE), 'runner_sha256': sha(SELF), 'build_receipt': bound(A / 'build/RECEIPT_01.json'),
            'test_target': TARGET, 'test_methods': count, 'command_controls': controls,
            'library_json_markers': markers, 'library_marker_inspection': marker_inspection,
            'CLI_checks': checks, 'legacy_comparisons': 3,
            'only_selected_rust_test_harness_ran': True, 'unselected_test_harnesses_and_examples_compiled_not_executed': True,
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
    print('C097 ' + args.phase + ' PASS; source/library/check CLI only; zero generated DSP executions')


if __name__ == '__main__':
    main()
