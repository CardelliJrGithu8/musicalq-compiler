import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF, TEST = P / 'scripts/c085_validate.py', P / 'tests/c083_llvm_completion.rs'
H, PD, A, B, T = (P / name for name in ('artifacts/development-C085', 'docs/development/C085',
    'artifacts/checkpoint-C085-01', 'artifacts/build-C085-01', 'artifacts/temp-C085-01'))
FREEZE, REVIEW, REUSE = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'REUSE_INPUTS_01.json'
OLD = P / 'scripts/c083_validate.py'
OLD_SHA = '5847c59f9d9755cc4f7771f64e2dc0d3634c07652a6a6d428cf58f1f3e8fbba5'
REUSE_SHA = '8d40398b804b51e0163fc589f56baefd557d20fd59d23516194eebe004d5928f'
ORIGINAL_TEST_SHA = '53cfdf36ad15d643e5ea0ae55174480fb83ddc8137ae7406393c2f339b673459'
CURRENT_TEST_SHA = '790d89a3290ac63b908f10ea2b203affee80da6f51877bb801ab19dd176442d1'
METHOD = 'c083_program_only_eligibility_and_closed_defaults'
REQUIRED_C, REQUIRED_D = 96623761341, 4 * 1024**3
CAP, STREAM_CAP, SECONDS = 64 * 1024**2, 2 * 1024**2, 180


def need(ok, reason):
    if not ok:
        raise ValueError('C085 validation refused: ' + reason)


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


def relative(name):
    need(type(name) is str and name and '\\' not in name and not name.startswith('/') and
         PurePosixPath(name).as_posix() == name, 'canonical retained member')
    for part in name.split('/'):
        need(part not in ('', '.', '..') and not part.endswith(('.', ' ')) and
             not any(ord(c) < 32 or c in ':<>"|?*' for c in part) and
             re.fullmatch(r'(?i)(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\..*)?', part) is None,
             'unambiguous Windows retained member')
    return name


def authenticated(record, expected=None):
    need(type(record) is dict and set(record) >= {'path', 'sha256'} and
         re.fullmatch('[0-9a-f]{64}', record['sha256']) is not None, 'bound record')
    path = Path(record['path'])
    need(path.is_absolute() and (expected is None or path == expected) and sha(path) == record['sha256'],
         'retained physical identity ' + str(path))
    return path


def closed_trees(o, trees, expected_roots):
    need(set(trees) == {str(root) for root in expected_roots}, 'exact retained root set')
    total_files = total_bytes = 0
    for root, expected in trees.items():
        root = Path(root)
        need(expected['exists'] is True, 'retained root exists')
        o.ordinary(root, True)
        files, directories, aliases = {}, [], set()
        for directory, dirs, names in os.walk(root, followlinks=False):
            for name in dirs + names:
                path = Path(directory) / name
                rel = relative(path.relative_to(root).as_posix())
                need(rel.casefold() not in aliases, 'retained member alias')
                aliases.add(rel.casefold()); need(len(aliases) <= 100000, 'retained entry bound')
                o.ordinary(path, name in dirs)
                if name in dirs:
                    directories.append(rel)
                else:
                    files[rel] = {'sha256': sha(path), 'bytes': path.stat().st_size}
        need(sorted(directories) == expected['directories'] and files == expected['files'],
             'unchanged complete retained tree ' + str(root))
        total_files += len(files); total_bytes += sum(row['bytes'] for row in files.values())
    return {'files_hashed': total_files, 'bytes_hashed': total_bytes}


def reuse_check(o, reuse):
    need(sha(REUSE) == REUSE_SHA and reuse['schema'] == 'C085-retained-v1' and
         reuse['status'] == 'C085_RETAINED_C084_FINITE_EMISSION_ACCEPTED' and
         reuse['original_campaign_status'] == 'FAILED' and reuse['generated_DSP_executions'] == 0,
         'accepted finite failed-campaign reuse scope')
    for name in ('c084_runner', 'c084_source_freeze', 'c084_source_review', 'c083_source_freeze',
                 'c083_source_review', 'c083_retained', 'compiler_rlib', 'frontend_rlib', 'audioc',
                 'tests_invocation', 'tests_result', 'tests_stdout', 'tests_stderr', 'ir_scope',
                 'object_scope', 'postcheck', 'failed', 'root_exit'):
        authenticated(reuse[name])
    h84, pd84, a84, t84 = (P / name for name in ('artifacts/development-C084', 'docs/development/C084',
                                              'artifacts/checkpoint-C084-01', 'artifacts/temp-C084-01'))
    current = closed_trees(o, reuse['closed_trees'], (h84, pd84, a84, t84))
    retained = read(authenticated(reuse['c083_retained'], h84 / 'RETAINED_C083_01.json'))
    need(retained['status'] == 'C084_RETAINED_C083_CARGO_ACCEPTED' and
         retained['original_campaign_status'] == 'FAILED' and retained['emission_tests_executed'] == 0,
         'original C083 retained compilation remains distinct from campaign failure')
    previous = closed_trees(o, retained['closed_trees'], (o.H, o.PD, o.A, o.B, o.T))
    messages = [json.loads(line) for line in authenticated(retained['cargo_stdout']).read_bytes().splitlines()
                if line.strip()]
    for name, role in [('musicalqcompiler', 'compiler_rlib'), ('musicalqlang', 'frontend_rlib')]:
        candidates = [row for row in messages if row.get('reason') == 'compiler-artifact' and
                      row['target']['name'] == name and row['target']['kind'] == ['lib'] and
                      row['profile']['test'] is False]
        library = authenticated(reuse[role])
        need(len(candidates) == 1 and library.suffix == '.rlib' and library.is_relative_to(o.B / 'debug/deps') and
             library in [Path(path) for path in candidates[0]['filenames']], 'normal retained library ' + name)
    need(Path(reuse['audioc']['path']) == Path(retained['audioc']['path']) and
         reuse['audioc']['sha256'] == retained['audioc']['sha256'], 'same compiled CLI dependency')
    return {'reuse_manifest': bound(REUSE), 'C084_closed': current, 'C083_closed': previous,
            'passing_emission_methods_replayed': 0, 'Cargo_rerun': False}


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C085_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(OLD)) == sha(OLD) == OLD_SHA and
         frozen['sources'].get(str(REUSE)) == sha(REUSE) == REUSE_SHA and
         frozen['sources'].get(str(TEST)) == sha(TEST) == CURRENT_TEST_SHA,
         'review binds current graph, original definitions and reuse authority')
    reuse = read(REUSE)
    alias = reuse['source_alias']
    need(set(alias) == {'logical_path', 'physical_path', 'sha256', 'bytes'} and
         Path(alias['logical_path']) == TEST and Path(alias['physical_path']) == H / 'c083_llvm_completion-before-c085.rs' and
         alias['sha256'] == ORIGINAL_TEST_SHA and alias['bytes'] == 30446 and
         frozen['sources'].get(str(Path(alias['physical_path']))) == ORIGINAL_TEST_SHA,
         'one exact historical test alias')
    original = Path(alias['physical_path']).read_bytes()
    repaired = original.replace(b'ParamInfo{steps:Some(2),', b'ParamInfo{range:Some((0.0,1.0)),steps:Some(2),', 1)
    repaired = repaired.replace(b'"stepped-control"', b'"ranged-stepped-control"', 1)
    need(len(original) == alias['bytes'] and hashlib.sha256(original).hexdigest() == ORIGINAL_TEST_SHA and
         repaired == TEST.read_bytes(), 'only reviewed range-and-label fixture correction')
    spec = importlib.util.spec_from_file_location('_c083_definitions_for_c085', OLD)
    o = importlib.util.module_from_spec(spec); spec.loader.exec_module(o)
    old = read(authenticated(reuse['c083_source_freeze'], o.FREEZE))
    previous = read(authenticated(reuse['c084_source_freeze'], P / 'docs/development/C084/SOURCE_FREEZE_01.json'))
    need(len(old['sources']) == 289 and all(previous['sources'].get(path) == digest for path, digest in old['sources'].items()) and
         frozen['tools'] == old['tools'] and frozen['source_namespaces'] == old['source_namespaces'] and
         frozen['optional_configuration_presence'] == old['optional_configuration_presence'], 'unchanged inherited compile graph policy')
    for role, status in [('c083_source_review', 'C083_SOURCE_ACCEPTED'), ('c084_source_review', 'C084_SOURCE_ACCEPTED')]:
        review = authenticated(reuse[role]).read_text(encoding='utf-8')
        parent_freeze = reuse[role.replace('review', 'freeze')]['sha256']
        need('Status: ' + status in review and parent_freeze in review, 'accepted historical source review')
    return o, old, previous, frozen, reuse


def source_check(o, old, previous, frozen, reuse):
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'], 'unchanged C085 authority')
    alias = reuse['source_alias']; expected, aliases = {}, {}
    def add(path, digest):
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             Path(path).is_absolute(), 'physical source hash shape')
        folded = path.casefold()
        need(folded not in aliases or aliases[folded] == (path, digest), 'source origin conflict')
        aliases[folded] = (path, digest); expected[path] = digest
    for path, digest in previous['sources'].items():
        if Path(path) == TEST:
            need(digest == ORIGINAL_TEST_SHA, 'original historical test identity')
            add(str(Path(alias['physical_path'])), digest)
        else:
            need(frozen['sources'].get(path) == digest, 'unchanged inherited physical source pin')
            add(path, digest)
    for path, digest in frozen['sources'].items():
        add(path, digest)
    for path, digest in expected.items():
        o.ordinary(path); need(sha(path) == digest, 'fresh physical source ' + path)
    need(frozen['tools'] == old['tools'] and all(frozen['sources'].get(path) == digest for path, digest in old['tools'].items()),
         'all eight original tools in current closure')
    roots = frozen['source_namespaces']
    for root, names in roots.items():
        need(names == sorted(set(names)) and o.namespace(Path(root)) == names, 'exact current compile namespace ' + root)
        need(all(str(Path(root) / name) in frozen['sources'] for name in names), 'all namespace files are pinned')
    for path, digest in frozen['optional_configuration_presence'].items():
        need((digest is None and not Path(path).exists()) or
             (type(digest) is str and Path(path).exists() and sha(path) == digest == frozen['sources'].get(path)),
             'unchanged optional configuration presence ' + path)
    for path in frozen['sources']:
        current = Path(path)
        if current.suffix == '.rs' and any(current.is_relative_to(Path(root)) for root in roots):
            text = current.read_text(encoding='utf-8')
            includes = re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', text)
            includes += re.findall(r'#\s*\[\s*path\s*=\s*"([^"\n]+)"\s*\]', text)
            need(all(str((current.parent / name).resolve()) in frozen['sources'] for name in includes), 'pinned literal Rust includes')
    return {'current_sources': len(frozen['sources']), 'unique_physical_source_hashes': len(expected),
            'historical_alias': alias, 'retained': reuse_check(o, reuse), 'freeze_sha256': frozen['_freeze_sha256']}


def resources(o, windows, job=None, include_git=False):
    old = o.resources(windows, job, include_git)
    old_sources = [OLD, TEST, P / 'scripts/test_c083_runner.py']
    h84, pd84, a84, t84 = (P / name for name in ('artifacts/development-C084', 'docs/development/C084',
                                              'artifacts/checkpoint-C084-01', 'artifacts/temp-C084-01'))
    script84 = P / 'scripts/c084_validate.py'
    for path in old_sources + [script84, SELF]:
        o.ordinary(path)
    operational = [{'path': str(path), 'bytes': path.stat().st_size} for path in old_sources]
    old_total = sum(row['bytes'] for row in old['output']) + sum(row['bytes'] for row in operational)
    previous_output = [o.inventory(root, True) for root in (h84, pd84, a84)]
    previous_temp = o.inventory(t84)
    previous_total = sum(row['bytes'] for row in previous_output) + script84.stat().st_size
    output = [o.inventory(root, True) for root in (H, PD, A)]
    build, temporary = o.inventory(B), o.inventory(T)
    output_total = sum(row['bytes'] for row in output) + SELF.stat().st_size
    errors = list(old['errors'])
    if old['free_c_bytes'] < REQUIRED_C or old['free_d_bytes'] < REQUIRED_D:
        errors.append('C085 actual free disk below inherited holds plus new three pools')
    if old_total > old['output_cap_bytes'] or previous_total > CAP or previous_temp['bytes'] > CAP:
        errors.append('retained C083/C084 pool including operational sources exceeds unchanged cap')
    if output_total > CAP or build['bytes'] > CAP or temporary['bytes'] > CAP:
        errors.append('C085 output/build/temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in previous_output + output):
        errors.append('nested tool stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C083': old,
            'C083_operational_overlay': {'files': operational, 'output_total_bytes': old_total,
                'current_fixture_bytes': TEST.stat().st_size, 'historical_fixture_bytes': 30446,
                'fixture_growth_bytes': TEST.stat().st_size - 30446, 'closed_records_mutated': False},
            'C084_output': previous_output, 'C084_runner_bytes': script84.stat().st_size,
            'C084_output_total_bytes': previous_total, 'C084_temporary': previous_temp,
            'output': output, 'runner_bytes': SELF.stat().st_size, 'output_total_bytes': output_total,
            'build': build, 'temporary': temporary, 'each_new_pool_cap_bytes': CAP,
            'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'errors': errors,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def command(o, windows, usage, argv, environment, label, image, source_provider, resource_provider):
    need(argv[0] == str(Path(image['path'])) and all(type(arg) is str and arg and '\0' not in arg for arg in argv), 'explicit command')
    source, before, permission = source_provider(), resource_provider(label + '-before'), usage.check()
    authenticated(image)
    stem = A / label
    save(str(stem) + '.invocation.json', {'argv': argv, 'cwd': str(P), 'environment': environment,
         'executable': image, 'source_check': source, 'resources_before': before, 'usage': permission,
         'timeout_seconds': SECONDS, 'cleanup_seconds': o.CLEANUP_SECONDS, 'combined_stdio_cap_bytes': STREAM_CAP,
         'primary_exit_ends_wait_then_descendants_are_cleaned': True, 'generated_DSP_executions': 0})
    child = o.Job(windows); started = time.monotonic(); captured = observed = polls = 0
    error = code = launch_gate = primary_job = None
    timed_out = overflow = False; last_sample = before
    with Path(str(stem) + '.stdout').open('xb') as stdout, Path(str(stem) + '.stderr').open('xb') as stderr:
        streams = {'stdout': stdout, 'stderr': stderr}
        def drain():
            nonlocal observed, captured, overflow
            for name, destination in streams.items():
                block = child.drain(name, min(65536, STREAM_CAP - captured + 1)); observed += len(block)
                kept = min(len(block), STREAM_CAP - captured)
                destination.write(block[:kept]); destination.flush(); captured += kept; overflow |= observed > STREAM_CAP
        try:
            authenticated(image); launch_gate = usage.check(); child.start(argv, environment)
            next_poll = time.monotonic()
            while True:
                drain(); need(not overflow, 'continuous stdio cap exceeded; bounded prefix retained')
                code = child.poll()
                if time.monotonic() - started >= SECONDS:
                    timed_out = True; raise TimeoutError('primary command deadline expired')
                if code is not None:
                    primary_job = child.accounting(); break
                if time.monotonic() >= next_poll:
                    last_sample = resource_provider(None, child); polls += 1
                    need(not last_sample['errors'], '; '.join(last_sample['errors']))
                    usage.check(); next_poll = time.monotonic() + o.POLL_SECONDS
                time.sleep(.01)
        except BaseException:
            error = traceback.format_exc()
        finally:
            cleanup = child.cleanup()
            try:
                while captured <= STREAM_CAP:
                    prior = observed; drain()
                    if observed == prior or overflow:
                        break
                if overflow and error is None:
                    error = 'stdio overflow during final bounded drain'
                if child.created:
                    code = child.poll()
            except BaseException:
                if error is None:
                    error = traceback.format_exc()
            close_errors = child.close()
    result = {'exit_code': code, 'elapsed_seconds': time.monotonic() - started, 'created': child.created,
              'assigned_before_resume': child.assigned, 'resumed': child.resumed, 'process_id': child.pid,
              'timed_out': timed_out, 'stdio_overflow': overflow, 'error': error,
              'stdout_bytes': Path(str(stem) + '.stdout').stat().st_size,
              'stderr_bytes': Path(str(stem) + '.stderr').stat().st_size,
              'observed_stdio_bytes': observed, 'captured_stdio_bytes': captured, 'launch_gate': launch_gate,
              'job_at_primary_exit': primary_job, 'cleanup': cleanup, 'handle_close_errors': close_errors,
              'last_resource_sample': last_sample, 'resource_polls': polls, 'generated_DSP_executions': 0,
              'nested_file_caps_are_polled_and_may_overshoot': True}
    save(str(stem) + '.result.json', result)
    need(child.created and child.assigned and child.resumed and cleanup['cleanup_verified'] and not close_errors and
         error is None and code == 0 and not overflow and not timed_out, 'command passed: ' + label)
    return Path(str(stem) + '.stdout').read_bytes()


def main():
    parser = argparse.ArgumentParser(); parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True); args = parser.parse_args()
    o, old, previous, frozen, reuse = admission(args.source_review_sha256)
    o.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'reuse': bound(REUSE), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'Cargo_rerun': False, 'generated_DSP_executions': 0})
    windows = usage = outcome = None; error, checks, failures = None, {}, []
    source_provider = lambda: source_check(o, old, previous, frozen, reuse)
    def resource_provider(label, job=None):
        sample = resources(o, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider(); windows, usage = o.Windows(), o.Usage(args.usage_context)
        usage.check(); resource_provider('preflight')
        need(not any(root.exists() for root in (A, B, T)), 'fresh C085 output/build/temp roots')
        for root in (A, B, T):
            root.mkdir()
        (A / 'tests').mkdir()
        environment = dict(read(authenticated(reuse['tests_invocation']))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P),
            CARGO_BIN_EXE_audioc=str(authenticated(reuse['audioc'])), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'tests'))
        need(environment['C083_BASELINES'] == str(o.BASELINES) and environment['CARGO_BUILD_JOBS'] == '1' and
             environment['CARGO_INCREMENTAL'] == '0' and len({key.upper() for key in environment}) == len(environment),
             'explicit retained single-job environment and baseline')
        rustc = Path(environment['RUSTC']); linker = Path(environment['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER'])
        need(str(rustc) in old['tools'] and str(linker) in old['tools'], 'pinned rustc and explicit linker')
        executable = B / 'c085_fixture_fix.exe'
        argv = [str(rustc), '--crate-name', 'c083_llvm_completion', '--edition=2021', '--test', str(TEST), '--emit=link',
                '-C', 'opt-level=0', '-C', 'debuginfo=2', '-C', 'debug-assertions=yes', '-C', 'overflow-checks=yes',
                '-C', 'target-cpu=x86-64', '-C', 'no-vectorize-loops', '-C', 'no-vectorize-slp',
                '-C', 'metadata=c085_fixture_fix_01', '-C', 'linker=' + str(linker),
                '-L', 'dependency=' + str(o.B / 'debug/deps'),
                '--extern', 'musicalqcompiler=' + str(authenticated(reuse['compiler_rlib'])),
                '--extern', 'musicalqlang=' + str(authenticated(reuse['frontend_rlib'])), '-o', str(executable)]
        command(o, windows, usage, argv, environment, 'rustc-test', {'path': str(rustc), 'sha256': old['tools'][str(rustc)]},
                source_provider, resource_provider)
        o.ordinary(executable)
        image = bound(executable); save(A / 'TEST_EXECUTABLE_01.json', image)
        raw = command(o, windows, usage, [str(executable), '--exact', METHOD, '--test-threads=1', '--nocapture'],
                      environment, 'admission-test', image, source_provider, resource_provider)
        counts = re.findall(rb'^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out;', raw, re.M)
        need(len(counts) == 1, 'one repaired admission method passed; two emission methods filtered out')
        outcome = {'status': 'C085_REPAIRED_ADMISSION_TEST_PASS', 'test_method': METHOD, 'test_methods': 1,
                   'filtered_test_methods': 2, 'retained_emission_reuse': bound(REUSE), 'source_alias': reuse['source_alias'],
                   'direct_test_crate_compilations': 1, 'compiler_library_rebuilds': 0, 'Cargo_rerun': False,
                   'passing_emission_methods_replayed': 0, 'retained_command_controls_replayed': 0,
                   'only_selected_rust_test_harness_ran': True, 'generated_DSP_executions': 0,
                   'linked_image_admission': False, 'machine_semantic_admission': False, 'runtime_DSP_evidence': False,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256']}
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
             'unchanged_retry_authorized': False, 'Cargo_rerun': False, 'generated_DSP_executions': 0})
        raise RuntimeError('C085 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C085 repaired admission method passed; retained emission methods not replayed and no generated DSP')


if __name__ == '__main__':
    main()
