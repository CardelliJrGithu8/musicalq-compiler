import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF = P / 'scripts/c100_validate.py'
H, PD, A, B, T = (P / value for value in ('artifacts/development-C100', 'docs/development/C100',
    'artifacts/checkpoint-C100-01', 'artifacts/build-C100-01', 'artifacts/temp-C100-01'))
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_02.json', PD / 'SOURCE_REVIEW_02.md'
PARENT = P / 'scripts/c099_validate.py'
PARENT_SHA = 'c8cd72d3f9a0896abf3a3cc32af035ffbbb2e043105fe4cb4bdf9b83145e8b6a'
PARENT_REVIEW_SHA = '884aeb2102bce7cfcdd662e855a6fcd85a566ac14d465ed46122f2e0cb2d8d34'
CLOSED = P / 'artifacts/development-C099/CLOSED_01.json'
CLOSED_SHA = 'ebc28058a05d18b870ff31e4689732f5783007a998381c8995e15b92c052e20a'
REQUIRED_C = 102951917501
OUTPUT_CAP, BUILD_CAP, TEMP_CAP = 33554432, 134217728, 33554432
EXPECTED_RESET = 1793382055


def need(ok, reason):
    if not ok:
        raise ValueError('C100 refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            digest.update(block)
    return digest.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'bounded metadata before read')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'bounded actual metadata')
    return json.loads(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'metadata retained prefix exceeds bound')


class Usage:
    def __init__(self, api, path):
        self.path = path
        api.ordinary(path)
        self.digest = sha(path)
        self.context = read(path)
        self.last_clock = 0

    def check(self):
        need(sha(self.path) == self.digest, 'immutable actual usage context')
        context = self.context
        need(context.get('ordinary_usage_allowed') is True and context.get('expected_reset') == EXPECTED_RESET,
             'actual ordinary usage and reviewed current reset')
        usage = context.get('usage')
        need(type(usage) is dict and all(type(usage.get(key)) is int for key in ('observed_at', 'reset')),
             'integer actual clock/reset fields')
        raw = context.get('raw_tool_result')
        need(type(raw) is dict and raw.get('ordinaryUsageAllowed') is True,
             'actual usage tool agrees with ordinary permission')
        limits = raw.get('rateLimitsByLimitId', {}).get('codex') or raw.get('rateLimits')
        need(type(limits) is dict and type(limits.get('primary')) is dict and
             limits['primary'].get('resetsAt') == usage['reset'] == EXPECTED_RESET,
             'actual usage tool reviewed reset binding')
        now = int(time.time())
        need(now >= self.last_clock and 0 <= now - usage['observed_at'] <= 300 and now < usage['reset'],
             'fresh unexpired usage context and nondecreasing clock')
        self.last_clock = now
        return {'context': bound(self.path), 'ordinary_usage_allowed': True, 'checked_at': now,
                'observed_at': usage['observed_at'], 'reset': usage['reset'],
                'age_seconds': now - usage['observed_at'], 'remaining_percentage_floor': None}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode
         and Path(__file__).resolve() == SELF, 'isolated fixed Windows runner')
    need(sha(REVIEW) == review_sha, 'exact independent source review')
    frozen = read(FREEZE)
    need('Status: C100_SOURCE_ACCEPTED' in REVIEW.read_text() and sha(FREEZE) in REVIEW.read_text(),
         'accepted exact source freeze')
    need(frozen['schema'] == 'C100-source-freeze-v1' and frozen['runner'] == bound(SELF)
         and sha(PARENT) == PARENT_SHA and sha(CLOSED) == CLOSED_SHA,
         'fixed current and parent authority before import')
    need(frozen['resource_policy'] == {'required_c_bytes': REQUIRED_C, 'required_d_bytes': 4294967296,
         'output_cap_bytes': OUTPUT_CAP, 'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP}
         and frozen['remaining_percentage_floor'] is None and frozen['expected_reset'] == EXPECTED_RESET
         and frozen['generated_DSP_execution_authorized'] is False
         and frozen['unchanged_retry_authorized'] is False, 'bounded scope and no percentage floor')
    spec = importlib.util.spec_from_file_location('_c099_metadata_for_c100', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(frozen['retained_controls'] == inherited['parent'].retained_controls(inherited['inherited']),
         'same independently qualified bounded-command controls')
    context = {'parent': parent, 'inherited': inherited, 'frozen': frozen,
               'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW),
               'job_api': inherited['job_api'], 'helper': inherited['helper'], 'q': inherited['q']}
    for field in ('compiler_rlib', 'frontend_rlib'):
        record = frozen[field]
        context['job_api'].ordinary(record['path'])
        need(sha(record['path']) == record['sha256'], 'exact retained library ' + field)
    return context


def source_check(context, full=True):
    need(context['source_freeze'] == bound(FREEZE) and context['source_review'] == bound(REVIEW),
         'unchanged admitted freeze and review')
    inherited = context['parent'].source_check(context['inherited'], full)
    for path, digest in context['frozen']['sources'].items():
        context['job_api'].ordinary(path)
        need(sha(path) == digest, 'unchanged C100 source ' + path)
    need(bound(SELF) == context['frozen']['runner'] and sha(CLOSED) == CLOSED_SHA, 'unchanged root authorities')
    previous = PD / 'SOURCE_FREEZE_01.json'
    need(context['frozen']['preceding_unexecuted_freeze'] == bound(previous) and sha(previous) ==
         'd8990e57c074f5031564d39034827e0c22a42d830857ee73ff9dba756f11632f', 'exact unexecuted original freeze')
    aliases = context['frozen']['historical_aliases']
    need(aliases == [{'logical_path': str(SELF), 'physical_path': str(H / 'source-review-before/c100_validate-before-reset-rebind.py'),
          'sha256': '69e596ccab50cf895286e2ec104e13d0b58a3eff3cf838811c4d1898d1e8b386'}], 'single original runner alias')
    for logical, digest in read(previous)['sources'].items():
        physical = aliases[0]['physical_path'] if logical == str(SELF) else logical
        need(context['frozen']['sources'].get(physical) == digest, 'every unexecuted original C100 expectation retained')
    closed = None
    if full:
        marker = read(CLOSED)
        trees = marker['root_members_before_this_record']
        row = trees[str(CLOSED.parent)]
        row['files'][CLOSED.name] = {'bytes': CLOSED.stat().st_size, 'sha256': CLOSED_SHA}
        row['file_count'] += 1
        row['bytes'] += CLOSED.stat().st_size
        roots = tuple(P / value for value in ('artifacts/development-C099', 'docs/development/C099',
            'artifacts/checkpoint-C099-01', 'artifacts/temp-C099-01'))
        closed = context['q'].closed_trees(context['job_api'], trees, roots)
        need(closed == {'files_hashed': 120, 'bytes_hashed': 5847173}, 'complete sealed C099 evidence')
    return {'inherited_C099': inherited, 'additional_pins': len(context['frozen']['sources']),
            'closed_C099': closed, 'full_history': full, 'generated_DSP_executions': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    actual = old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'single bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'resource ancestry depth')
    api = context['job_api']
    output = [api.inventory(path, True) for path in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    total = sum(row['bytes'] for row in output) + SELF.stat().st_size
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < 4294967296:
        errors.append('C100 free disk below inherited holds plus128MiB build/32MiB output/32MiB temp')
    if total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C100 output/build/temp cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C100 nested stream exceeds2MiB observation')
    return {'observed_at': int(time.time()), 'inherited_C099': old, 'output': output, 'build': build,
            'temporary': temporary, 'output_total_bytes': total, 'output_cap_bytes': OUTPUT_CAP,
            'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP, 'required_c_bytes': REQUIRED_C,
            'required_d_bytes': 4294967296, 'errors': errors, 'disk_and_file_caps_are_polled_observations': True}


def environment(context):
    env = context['parent'].environment(context['inherited'])
    env.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), MUSICALQ_TEST_ARTIFACT_ROOT=str(A))
    return env


def build(context, invoke, env):
    need(not any(path.exists() for path in (A, B, T)), 'fresh build/output/temp roots')
    for path in (A, B, T):
        path.mkdir()
    root = A / 'build'
    root.mkdir()
    argv = context['frozen']['rustc_argv']
    need(argv == compile_argv(context['frozen'], env), 'exact frozen reconstructed compile command')
    invoke(argv, env, root / 'rustc', {'path': argv[0], 'sha256': context['inherited']['frozen']['tools'][argv[0]]})
    image = B / 'c100_numerical_characterization.exe'
    files = {}
    for path in sorted(B.rglob('*')):
        context['job_api'].ordinary(path, path.is_dir())
        need(path.is_file() and path.suffix in ('.exe', '.pdb'), 'only explicit executable/debug outputs')
        files[str(path)] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    need(str(image) in files and len(files) <= 2, 'one bounded harness image and debug companion')
    return {'status': 'C100_HARNESS_BUILD_PASS', 'source_freeze': bound(FREEZE), 'runner': bound(SELF),
            'rustc_argv': argv, 'rustc_result': bound(root / 'rustc.result.json'), 'artifact_files': files,
            'executable': bound(image), 'generated_DSP_executions': 0, 'Cargo_commands': 0}


def compile_argv(frozen, env):
    frontend, compiler = (Path(frozen[key]['path']) for key in ('frontend_rlib', 'compiler_rlib'))
    need(frontend.parent == compiler.parent, 'same retained dependency directory')
    return [env['RUSTC'], '--crate-name', 'c100_numerical_characterization', '--edition=2021',
            str(PD / 'numerical_characterization_01.rs'), '--emit=link', '-C', 'opt-level=0',
            '-C', 'debuginfo=2', '-C', 'debug-assertions=yes', '-C', 'overflow-checks=yes',
            '-C', 'panic=unwind',
            '-C', 'target-cpu=x86-64', '-C', 'no-vectorize-loops', '-C', 'no-vectorize-slp',
            '-C', 'metadata=c100_numerical_characterization_01',
            '-C', 'linker=' + env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER'],
            '-L', 'dependency=' + str(frontend.parent), '--extern', 'musicalqlang=' + str(frontend),
            '--extern', 'musicalqcompiler=' + str(compiler), '-o', str(B / 'c100_numerical_characterization.exe')]


def observe(context, invoke, env):
    receipt_path = A / 'build/RECEIPT_01.json'
    compiled = read(receipt_path)
    post_path = H / 'BUILD_POSTCHECK_01.json'
    post = read(post_path)
    need(compiled['status'] == 'C100_HARNESS_BUILD_PASS' and compiled['source_freeze'] == bound(FREEZE)
         and compiled['runner'] == bound(SELF) and compiled['rustc_argv'] == context['frozen']['rustc_argv']
         and post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(receipt_path)
         and post['source_freeze'] == bound(FREEZE), 'clean admitted build receipt and postchecks')
    for path, record in compiled['artifact_files'].items():
        need(Path(path).is_relative_to(B) and sha(path) == record['sha256']
             and Path(path).stat().st_size == record['bytes'], 'unchanged compiled harness')
    image = compiled['executable']
    need(compiled['artifact_files'].get(image['path'], {}).get('sha256') == image['sha256'], 'exact built harness')
    root = A / 'observe'
    root.mkdir()
    raw, unused = invoke([image['path']], env, root / 'numerical', image)
    need(Path(str(root / 'numerical') + '.stderr').read_bytes() == b'', 'no hidden harness stderr')
    rows = [json.loads(line) for line in raw.splitlines()]
    need(rows and rows[-1].get('kind') == 'summary', 'literal observation summary present')
    return {'status': 'C100_CHARACTERIZATION_CAPTURED_REQUIRES_DATA_REVIEW', 'source_freeze': bound(FREEZE),
            'runner': bound(SELF), 'build_receipt': bound(receipt_path), 'build_postcheck': bound(post_path),
            'stdout': bound(root / 'numerical.stdout'), 'process_result': bound(root / 'numerical.result.json'),
            'row_count': len(rows), 'summary': rows[-1], 'semantic_policy_qualified': False,
            'generated_DSP_executions': 0, 'host_executions': 0, 'old_campaign_replays': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'observe'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    api = context['job_api']
    windows, usage = api.Windows(), Usage(api, args.usage_context)
    usage.check()
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {'phase': args.phase, 'runner': bound(SELF),
        'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW),
        'usage_context': bound(args.usage_context), 'unchanged_retry_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, env, stem, executable):
        return context['helper'].command(api, windows, usage, argv, env, stem, executable,
            lambda: source_check(context, full=False), resource_provider)
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        outcome = build(context, invoke, env) if args.phase == 'build' else observe(context, invoke, env)
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {'action_error': error, 'completed_outcome': outcome,
             'phase': args.phase, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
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
    need(error is None and not errors and outcome is not None, 'capture phase and independent postchecks passed')
    print('C100 ' + args.phase + ' capture PASS; semantic conclusions require independent actual-data review')


if __name__ == '__main__':
    main()
