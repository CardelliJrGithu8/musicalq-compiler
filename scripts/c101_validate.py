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
SELF, PARENT = P / 'scripts/c101_validate.py', P / 'scripts/c100_validate.py'
H, PD, A, B, T = (P / name for name in ('artifacts/development-C101', 'docs/development/C101',
    'artifacts/checkpoint-C101-01', 'artifacts/build-C101-01', 'artifacts/temp-C101-01'))
INPUTS, BEFORE = H / 'INPUTS_01.json', H / 'BEFORE_SOURCE_01.json'
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md'
HARNESS, GOLDEN = PD / 'numerical_policy_checks_01.rs', PD / 'POLICY_EXPECTED_01.json'
PARENT_SHA = '896a237f8ed4fb2ec3e17b74d09ed4a04caeb0af407ce54b563c4c4b1a3b4a17'
PARENT_REVIEW_SHA = 'd4a0755ce9b8622ed3b060ec8a4d2917dc1b8d4fe2dfa3d2c604651645e916ea'
PARENT_FREEZE_SHA = '3870ba7c6ca95849b49d07b8e2f1cc8ca621e1f5896ad81d20714594a2b5e687'
BEFORE_SHA = 'b8f34f1cab0804e4dbb6cce2ae93d05c53eb2d3bde788614275d27ec79007cc0'
CLOSED_SHA = '3932d895d5a648557daab6de29db7d545634821ebc882c1924c12ac2baf449f1'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
REQUIRED_C, REQUIRED_D = 103153244093, 4294967296
BUILD_CAP, OUTPUT_CAP, TEMP_CAP = 134217728, 33554432, 33554432
MODES = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5]


def need(ok, reason):
    if not ok:
        raise ValueError('C101 refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            value.update(block)
    return value.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata before-allocation cap')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'actual metadata cap')
    return json.loads(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'retained metadata prefix exceeded cap')


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def inherited_context():
    need(sha(PARENT) == PARENT_SHA, 'fixed parent definition before import')
    parent = load(PARENT, '_c100_metadata_for_c101')
    need(sha(parent.FREEZE) == PARENT_FREEZE_SHA and sha(parent.REVIEW) == PARENT_REVIEW_SHA,
         'fixed accepted parent authority')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    return {'parent': parent, 'inherited': inherited,
            **{name: inherited[name] for name in ('job_api', 'helper', 'q')}}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and
         sys.flags.dont_write_bytecode and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independently accepted review')
    frozen = read(FREEZE)
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C101_SOURCE_ACCEPTED' in text and sha(FREEZE) in text and
         frozen['runner'] == bound(SELF) and frozen['inputs'] == bound(INPUTS) and sha(BEFORE) == BEFORE_SHA,
         'accepted exact freeze/runner/intake before imports')
    context = inherited_context()
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C101-inputs-v1' and inputs['before_source'] == bound(BEFORE) and
         inputs['parent_commit'] == 'b9a4977794f7b642b6c870ccf8f53f5c522beaa8', 'explicit current source epoch')
    for name in ('historical_aliases', 'current_sources', 'source_namespaces',
                 'optional_configuration_presence', 'tools', 'frontend_rlib', 'resource_policy'):
        need(frozen[name] == inputs[name], 'frozen intake field ' + name)
    need(all(frozen['fast_sources'].get(path) == digest for path, digest in inputs['fast_sources'].items()) and
         all(frozen['sources'].get(path) == digest for path, digest in frozen['fast_sources'].items()),
         'inherited/current fast map plus reviewed current metadata')
    frontend = context['inherited']['frozen']['frontend_rlib']
    need(inputs['frontend_rlib'] == frozen['frontend_rlib'] == frontend and
         frozen['sources'].get(frontend['path']) == frozen['fast_sources'].get(frontend['path']) == frontend['sha256'],
         'used frontend role is the actual accepted parent library and current physical pin')
    context['job_api'].ordinary(frontend['path'])
    need(bound(frontend['path']) == frontend, 'fresh actual retained frontend dependency')
    need(frozen['resource_policy'] == {'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
         'output_cap_bytes': OUTPUT_CAP, 'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP} and
         frozen['expected_reset'] == 1793382055 and frozen['remaining_percentage_floor'] is None and
         frozen['expected_commands'] == {'build': 3, 'test': 7} and
         frozen['command_helper_sha256'] == HELPER_SHA == sha(P / 'scripts/c097_bounded_command.py') and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'host_execution_authorized', 'old_campaign_replay_authorized', 'unchanged_retry_authorized')),
         'ten finite commands and unchanged containment/scope policy')
    context.update(frozen=frozen, inputs=inputs, source_freeze=bound(FREEZE), source_review=bound(REVIEW))
    return context


def historical_sources(inputs):
    records = [inputs['source_freeze_C099'], inputs['source_freeze_C100']]
    result = {}
    authorities = [(P / 'docs/development/C099/SOURCE_FREEZE_01.json',
                    '74d827101fc6efd9dfe6ec9d25b9615aede65176bb2f2e9fbaa658cd47c66c17'),
                   (P / 'docs/development/C100/SOURCE_FREEZE_02.json', PARENT_FREEZE_SHA)]
    for record, count, (path, digest) in zip(records, (1095, 24), authorities):
        need(record == {'path': str(path), 'sha256': digest}, 'fixed named predecessor source authority')
        need(bound(record['path']) == record, 'fixed predecessor source map')
        sources = read(record['path'])['sources']
        need(len(sources) == count, 'complete predecessor source-map count')
        for path, digest in sources.items():
            need(path not in result or result[path] == digest, 'no inherited source-origin conflict')
            result[path] = digest
    return result


def epoch_check(inputs, sources, fast_sources, before, api, q, full=True):
    need(bound(BEFORE) == inputs['before_source'] and sha(BEFORE) == BEFORE_SHA, 'unchanged before-source proof')
    old = historical_sources(inputs)
    aliases = {row['logical_path']: row for row in inputs['historical_aliases']}
    need(len(aliases) == len(inputs['historical_aliases']) == 2 and
         inputs['historical_aliases'] == before['candidate_historical_aliases'] and
         set(aliases) == {str(P / 'src/lib.rs'), str(P / 'src/main.rs')}, 'exact two before-source aliases')
    expected = dict(sources if full else fast_sources)
    for logical, digest in old.items():
        physical = aliases[logical]['physical_path'] if logical in aliases else logical
        need(sources.get(physical) == digest, 'every inherited physical expectation retained')
        if logical in aliases:
            row = aliases[logical]
            need(row['sha256'] == digest and Path(physical).stat().st_size == row['bytes'] and
                 inputs['current_sources'][logical] != digest, 'old/new physical source epochs stay distinct')
        if full:
            expected[physical] = digest
    need(all(sources.get(path) == digest for name in ('current_sources', 'fast_sources')
             for path, digest in inputs[name].items()), 'complete declared current/fast source maps')
    seen = set()
    for path, digest in expected.items():
        need(Path(path).is_absolute() and path.casefold() not in seen and
             re.fullmatch('[0-9a-f]{64}', digest) is not None, 'unique absolute physical source identity')
        seen.add(path.casefold()); api.ordinary(path)
        need(sha(path) == digest, 'physical source ' + path)
    previous = read(inputs['source_freeze_C099']['path'])
    roots = inputs['source_namespaces']
    need(set(roots) == set(previous['source_namespaces']) and sorted(map(len, roots.values())) == [14, 16, 32, 62],
         'complete frontend/examples/src/tests roots/counts')
    for root, names in roots.items():
        old_names = previous['source_namespaces'][root]
        need(names == sorted(old_names + (['numerics.rs'] if Path(root) == P / 'src' else [])) and
             api.namespace(Path(root)) == names, 'only new numerical-policy source membership')
        for name in names:
            path = str(Path(root) / name)
            need(fast_sources.get(path) == sources.get(path), 'all current namespace members are fast pinned')
            if Path(path).suffix == '.rs':
                text = Path(path).read_text(encoding='utf-8')
                includes = re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', text)
                includes += re.findall(r'#\s*\[\s*path\s*=\s*"([^"\n]+)"\s*\]', text)
                need(all(str((Path(path).parent / value).resolve()) in fast_sources for value in includes),
                     'all current static Rust dependencies are fast pinned')
    for path, digest in previous['fast_sources'].items():
        physical = aliases[path]['physical_path'] if path in aliases else path
        need(fast_sources.get(physical) == digest, 'all218 inherited fast expectations through exact aliases')
    need(inputs['tools'] == previous['tools'] and len(inputs['tools']) == 9 and
         inputs['optional_configuration_presence'] == previous['optional_configuration_presence'] and
         len(inputs['optional_configuration_presence']) == 23, 'unchanged nine tools/23 configurations')
    for path, digest in inputs['tools'].items():
        need(sources.get(path) == digest == fast_sources.get(path), 'every tool fast pinned')
    for path, digest in inputs['optional_configuration_presence'].items():
        need((digest is None and not Path(path).exists()) or
             (digest is not None and sha(path) == digest == fast_sources.get(path)), 'optional configuration presence')
    closed = {}
    if full:
        wanted = {'C100': (58, 1401974), 'C099': (120, 5847173), 'C098': (65, 2656490), 'C097': (139, 4410468)}
        need(set(inputs['closed_parents']) == set(wanted) and
             inputs['closed_parents']['C100']['trees'] == before['closed_trees'], 'all four fixed closed parent populations')
        for name, item in inputs['closed_parents'].items():
            need((item['files'], item['bytes']) == wanted[name] and set(item['roots']) ==
                 {str(P / relative) for relative in ('artifacts/development-' + name, 'docs/development/' + name,
                  'artifacts/checkpoint-' + name + '-01', 'artifacts/temp-' + name + '-01')}, 'fixed closed parent scope')
            value = q.closed_trees(api, item['trees'], tuple(Path(root) for root in item['roots']))
            need(value == {'files_hashed': item['files'], 'bytes_hashed': item['bytes']}, 'closed parent ' + name)
            closed[name] = value
    return {'old_C099_sources': 1095, 'old_C100_sources': 24, 'deduplicated_historical_sources': len(old),
            'physical_sources_checked': len(expected), 'historical_aliases': inputs['historical_aliases'],
            'namespace_counts': {root: len(names) for root, names in roots.items()}, 'tools': 9,
            'optional_configurations': 23, 'closed_parents': closed, 'full_history': full,
            'old_source_guards_called': False, 'generated_DSP_executions': 0}


def source_check(context, full=True):
    need(context['source_freeze'] == bound(FREEZE) and context['source_review'] == bound(REVIEW) and
         context['frozen']['inputs'] == bound(INPUTS), 'unchanged source authority')
    result = epoch_check(context['inputs'], context['frozen']['sources'], context['frozen']['fast_sources'],
                         read(BEFORE), context['job_api'], context['q'], full)
    for relative in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', HARNESS.read_text(encoding='utf-8')):
        need(str((HARNESS.parent / relative).resolve()) in context['frozen']['fast_sources'], 'standalone harness static dependency pinned')
    result['source_freeze'] = bound(FREEZE)
    return result


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    actual = old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'unique bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry')
    api = context['job_api']
    output = [api.inventory(root, True) for root in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    operational = [{'path': str(path), 'bytes': path.stat().st_size} for path in
                   (SELF, P / 'src/lib.rs', P / 'src/main.rs', P / 'src/numerics.rs', P / 'docs/NUMERICAL_POLICY.md')]
    total = sum(row['bytes'] for row in output + operational)
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C101 free disk below retained holds plus128MiB build/32MiB output/32MiB temp')
    if total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C101 output/build/temp cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C101 nested stream exceeds observed2MiB bound')
    return {'observed_at': int(time.time()), 'inherited_C100': old, 'output': output, 'build': build,
            'temporary': temporary, 'operational_sources': operational, 'output_total_bytes': total,
            'output_cap_bytes': OUTPUT_CAP, 'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP,
            'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def environment(context):
    env = context['parent'].environment(context['inherited'])
    env.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P),
               MUSICALQ_TEST_ARTIFACT_ROOT=str(A))
    return env


def compile_commands(inputs, tools, env, admitted_frontend):
    need(inputs['frontend_rlib'] == admitted_frontend and bound(admitted_frontend['path']) == admitted_frontend,
         'actual admitted parent frontend is the used compile dependency')
    frontend = Path(inputs['frontend_rlib']['path'])
    rustc = env['RUSTC']; linker = env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER']
    need(rustc in tools and linker in tools, 'held rustc and explicit linker')
    common = ['--edition=2021', '--emit=link', '-C', 'opt-level=0', '-C', 'debuginfo=2',
              '-C', 'debug-assertions=yes', '-C', 'overflow-checks=yes', '-C', 'panic=unwind',
              '-C', 'target-cpu=x86-64', '-C', 'no-vectorize-loops', '-C', 'no-vectorize-slp',
              '-C', 'linker=' + linker, '-L', 'dependency=' + str(frontend.parent),
              '--extern', 'musicalqlang=' + str(frontend)]
    library = B / 'libmusicalqcompiler.rlib'
    return [
        {'label': 'library', 'argv': [rustc, '--crate-name', 'musicalqcompiler', '--crate-type=rlib',
            str(P / 'src/lib.rs'), *common, '-C', 'metadata=c101_policy_library_01', '-o', str(library)], 'output': str(library)},
        {'label': 'cli', 'argv': [rustc, '--crate-name', 'audioc', str(P / 'src/main.rs'), *common,
            '--extern', 'musicalqcompiler=' + str(library), '-C', 'metadata=c101_policy_cli_01', '-o', str(B / 'audioc.exe')],
            'output': str(B / 'audioc.exe')},
        {'label': 'harness', 'argv': [rustc, '--crate-name', 'c101_numerical_policy_checks', str(HARNESS), *common,
            '--extern', 'musicalqcompiler=' + str(library), '-C', 'metadata=c101_policy_checks_01',
            '-o', str(B / 'c101_numerical_policy_checks.exe')], 'output': str(B / 'c101_numerical_policy_checks.exe')}]


def build(context, invoke, env):
    need(not any(root.exists() for root in (A, B, T)), 'fresh build/output/temp roots')
    for root in (A, B, T):
        root.mkdir()
    root = A / 'build'; root.mkdir()
    commands = compile_commands(context['inputs'], context['frozen']['tools'], env,
                                context['inherited']['frozen']['frontend_rlib'])
    need(commands == context['frozen']['compile_commands'], 'exact frozen reconstructed three rustc commands')
    results = []
    dependencies = None
    for command in commands:
        argv = command['argv']
        if dependencies is not None:
            need(bound(dependencies['path']) == dependencies, 'same fresh compiler library before dependent compilation')
            save(root / (command['label'] + '.dependencies.json'), {'fresh_compiler_library': dependencies,
                 'retained_frontend': context['inputs']['frontend_rlib']})
        invoke(argv, env, root / command['label'], {'path': argv[0], 'sha256': context['frozen']['tools'][argv[0]]})
        context['job_api'].ordinary(command['output'])
        if dependencies is not None:
            need(bound(dependencies['path']) == dependencies, 'same fresh compiler library after dependent compilation')
        else:
            dependencies = bound(command['output'])
        results.append(bound(root / (command['label'] + '.result.json')))
    files = {}
    for path in sorted(B.rglob('*')):
        context['job_api'].ordinary(path, path.is_dir())
        need(path.is_file() and path.suffix in ('.exe', '.pdb', '.rlib'), 'only explicit Rust executable/library/debug outputs')
        files[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    need(all(row['output'] in files for row in commands) and len(files) <= 6, 'three actual output identities and bounded companions')
    return {'status': 'C101_POLICY_BUILD_PASS', 'inputs': bound(INPUTS), 'source_freeze': bound(FREEZE),
            'runner': bound(SELF), 'command_helper_sha256': HELPER_SHA, 'compile_commands': commands,
            'compiler_results': results, 'artifact_files': files,
            'library': bound(B / 'libmusicalqcompiler.rlib'), 'audioc': bound(B / 'audioc.exe'),
            'harness': bound(B / 'c101_numerical_policy_checks.exe'), 'frontend_rlib': context['inputs']['frontend_rlib'],
            'Cargo_commands': 0, 'frontend_rebuilds': 0, 'generated_DSP_executions': 0}


def exact_json(actual, expected):
    if type(actual) is not type(expected):
        return False
    if type(expected) is dict:
        return actual.keys() == expected.keys() and all(exact_json(actual[key], expected[key]) for key in expected)
    if type(expected) is list:
        return len(actual) == len(expected) and all(exact_json(a, b) for a, b in zip(actual, expected))
    return actual == expected


def parse_json(raw):
    def pairs(items):
        result = {}
        for key, value in items:
            need(key not in result, 'no duplicate JSON member')
            result[key] = value
        return result
    def nonfinite(value):
        raise ValueError('C101 nonfinite JSON token refused: ' + value)
    return json.loads(raw, object_pairs_hook=pairs, parse_constant=nonfinite)


def policy_data(raw):
    expected_raw = GOLDEN.read_bytes()
    need(expected_raw.endswith(b'\n') and not expected_raw.endswith(b'\n\n'), 'exact literal Golden plus one LF')
    expected = parse_json(expected_raw)
    actual = parse_json(raw)
    need(exact_json(actual, expected), 'independent exact JSON keys/types/values')
    return actual


def inspect_harness(raw):
    rows = [parse_json(line) for line in raw.splitlines()]
    need(len(rows) == 7, 'exact six observation rows plus summary')
    expected = parse_json(GOLDEN.read_bytes())
    keys = {'schema', 'kind', 'caller_mxcsr', 'outer_before', 'before', 'after', 'outer_after',
            'policy_id', 'policy_version', 'schema_version', 'fp_mode', 'plan_fp_mode', 'language_revision',
            'report_json', 'panicked', 'failures', 'source_compiles', 'plan_lowers', 'model_calls',
            'generated_DSP_executions', 'runtime_qualification'}
    for row, mode in zip(rows[:-1], MODES):
        need(set(row) == keys and row['schema'] == 'C101-policy-harness-v1' and
             row['kind'] == 'policy-observation', 'actual complete observation schema')
        for key, value in [('caller_mxcsr', mode), ('before', mode), ('after', mode), ('policy_version', 1),
                           ('schema_version', 1), ('fp_mode', 0x9fc0), ('plan_fp_mode', 0x9fc0),
                           ('source_compiles', 0), ('plan_lowers', 0), ('model_calls', 0), ('generated_DSP_executions', 0)]:
            need(type(row[key]) is int and row[key] == value, 'literal caller/getter/work field ' + key)
        need(type(row['outer_before']) is int and type(row['outer_after']) is int and
             0 <= row['outer_before'] <= 0xffffffff and row['outer_before'] == row['outer_after'] and
             row['policy_id'] == expected['policy_id'] and row['language_revision'] == expected['language_revision'] and
             row['panicked'] is False and row['failures'] == [] and row['runtime_qualification'] is False,
             'full caller restoration/getter/no-failure observations')
        need(type(row['report_json']) is str and row['report_json'].encode('utf-8') == GOLDEN.read_bytes()[:-1],
             'actual library report text equals independent literal Golden')
        policy_data(row['report_json'])
    summary = {'schema': 'C101-policy-harness-v1', 'kind': 'summary', 'status': 'C101_POLICY_LIBRARY_PASS',
               'observations': 6, 'expected_observations': 6, 'policy_calls_started': 6, 'report_reads_completed': 6,
               'failed_observations': 0, 'failures': 0, 'panic_observations': 0, 'source_compiles': 0,
               'plan_lowers': 0, 'model_calls': 0, 'generated_DSP_executions': 0, 'runtime_qualification': False}
    need(exact_json(rows[-1], summary), 'complete actual summary with exact counter types')
    return {'observations': rows[:-1], 'summary': rows[-1], 'independent_literal_json_comparisons': 6}


def cli_commands(inputs):
    old = read(inputs['roles']['dependencies_invocation']['path'])
    need(old['argv'][1:] == ['analyze', str(P / 'docs/development/C035/fixtures/computed.aud')] and
         old['cwd'] == str(P), 'exact retained default dependency command shape')
    return [
        {'label': 'policy', 'args': ['numerical-policy'], 'expected_exit': 0},
        {'label': 'source-refusal', 'args': ['numerical-policy', str(A / 'NONEXISTENT.aud')], 'expected_exit': 1},
        {'label': 'backend-refusal', 'args': ['numerical-policy', '--backend', 'native'], 'expected_exit': 1},
        {'label': 'unknown-refusal', 'args': ['numerical-policy', '--unknown'], 'expected_exit': 1},
        {'label': 'help', 'args': ['help'], 'expected_exit': 0},
        {'label': 'dependencies-default', 'args': old['argv'][1:], 'expected_exit': 0}]


def test(context, invoke, env):
    build_path, post_path = A / 'build/RECEIPT_01.json', H / 'BUILD_POSTCHECK_01.json'
    compiled, post = read(build_path), read(post_path)
    need(compiled['status'] == 'C101_POLICY_BUILD_PASS' and compiled['source_freeze'] == bound(FREEZE) and
         compiled['runner'] == bound(SELF) and compiled['inputs'] == bound(INPUTS) and
         compiled['compile_commands'] == context['frozen']['compile_commands'] and
         compiled['frontend_rlib'] == context['inputs']['frontend_rlib'] and compiled['command_helper_sha256'] == HELPER_SHA and
         post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(build_path) and
         post['source_freeze'] == bound(FREEZE), 'clean receipt-bound source/build/postcheck admission')
    actual = {}
    for path in B.rglob('*'):
        context['job_api'].ordinary(path, path.is_dir())
        if path.is_file():
            actual[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    need(actual == compiled['artifact_files'], 'exact unchanged fresh build artifact namespace/bytes')
    for key in ('library', 'audioc', 'harness'):
        record = compiled[key]
        context['job_api'].ordinary(record['path'])
        need(Path(record['path']).is_relative_to(B) and actual[record['path']]['sha256'] == record['sha256'],
             'actual selected build output ' + key)
    before = read(H / 'BUILD_ATTEMPT_01.json')['usage_context']
    usage_now = read(context['usage_context']['path'])
    need(before != context['usage_context'] and usage_now['usage']['observed_at'] >=
         post['checks']['usage_after']['checked_at'], 'fresh separate post-build actual test usage context')
    root = A / 'test'; root.mkdir()
    raw, result = invoke([compiled['harness']['path']], env, root / 'harness', compiled['harness'])
    need(Path(str(root / 'harness') + '.stderr').read_bytes() == b'', 'no hidden harness panic/error stderr')
    harness = inspect_harness(raw)
    plan = cli_commands(context['inputs'])
    need(plan == context['frozen']['cli_commands'] and not (A / 'NONEXISTENT.aud').exists(), 'exact frozen six CLI cases')
    captures = []
    for item in plan:
        stem = root / item['label']
        raw, result = invoke([compiled['audioc']['path'], *item['args']], env, stem, compiled['audioc'], item['expected_exit'])
        stderr = Path(str(stem) + '.stderr').read_bytes()
        if item['label'] == 'policy':
            need(raw == GOLDEN.read_bytes() and stderr == b'', 'actual no-argument CLI JSON bytes')
            policy_data(raw)
        elif item['expected_exit'] == 1:
            need(raw == b'' and stderr == b'error: numerical-policy accepts no source or options\n',
                 'exact argument refusal before source/option parsing')
        elif item['label'] == 'help':
            need(raw == bytes.fromhex(context['inputs']['help_expectation']['expected_stdout_hex']) and stderr == b'',
                 'source-derived old literal help plus one new line')
        else:
            roles = context['inputs']['roles']
            need(read(roles['dependencies_result']['path'])['exit_code'] == 0 and
                 raw == Path(roles['dependencies_stdout']['path']).read_bytes() and
                 stderr == Path(roles['dependencies_stderr']['path']).read_bytes(), 'actual retained default dependency bytes')
        captures.append({'label': item['label'], 'argv': [compiled['audioc']['path'], *item['args']],
                         'expected_exit': item['expected_exit'], 'result': bound(str(stem) + '.result.json'),
                         'stdout': bound(str(stem) + '.stdout'), 'stderr': bound(str(stem) + '.stderr')})
    need(not (A / 'NONEXISTENT.aud').exists(), 'source-looking refusal operand remained absent')
    return {'status': 'C101_POLICY_LIBRARY_CLI_PASS', 'source_freeze': bound(FREEZE), 'runner': bound(SELF),
            'inputs': bound(INPUTS), 'build_receipt': bound(build_path), 'build_postcheck': bound(post_path),
            'harness': harness, 'harness_result': bound(root / 'harness.result.json'), 'CLI_commands': captures,
            'fresh_test_commands': 7, 'help_origin': context['inputs']['help_expectation']['origin'],
            'retained_dependency_invocation': context['inputs']['roles']['dependencies_invocation'],
            'old_binary_executions': 0, 'fresh_command_control_executions': 0, 'generated_DSP_executions': 0,
            'host_executions': 0, 'old_campaign_replays': 0, 'runtime_qualification_added': False}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'test'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute fresh actual usage context')
    context = admission(args.source_review_sha256)
    context['usage_context'] = bound(args.usage_context)
    api = context['job_api']; windows = api.Windows()
    usage = context['parent'].Usage(api, args.usage_context)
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
    def invoke(argv, env, stem, executable, expected_exit_code=0):
        return context['helper'].command(api, windows, usage, argv, env, stem, executable,
            lambda: source_check(context, full=False), resource_provider, expected_exit_code=expected_exit_code)
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        outcome = build(context, invoke, env) if args.phase == 'build' else test(context, invoke, env)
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
    need(error is None and not errors and outcome is not None, 'phase and independent postchecks passed')
    print('C101 ' + args.phase + ' PASS; numerical-policy report only; no generated DSP execution')


if __name__ == '__main__':
    main()
