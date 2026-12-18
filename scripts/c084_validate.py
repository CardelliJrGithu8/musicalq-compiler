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
SELF = P / 'scripts/c084_validate.py'
H, PD, A, T = (P / name for name in ('artifacts/development-C084', 'docs/development/C084',
                                     'artifacts/checkpoint-C084-01', 'artifacts/temp-C084-01'))
FREEZE, REVIEW, RETAINED = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'RETAINED_C083_01.json'
OLD = P / 'scripts/c083_validate.py'
OLD_SHA = '5847c59f9d9755cc4f7771f64e2dc0d3634c07652a6a6d428cf58f1f3e8fbba5'
RETAINED_SHA = 'ecc400d8e9f504e5b04c39a079cbf4e38e64df04c68c8fed665fdc14370ee6b4'
REQUIRED_C, REQUIRED_D = 96422434749, 4 * 1024**3
CAP, STREAM_CAP, SECONDS = 64 * 1024**2, 2 * 1024**2, 180


def need(ok, reason):
    if not ok:
        raise ValueError('C084 validation refused: ' + reason)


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
    need(type(name) is str and name and '\\' not in name and
         PurePosixPath(name).as_posix() == name and not name.startswith('/'), 'canonical retained member')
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
    need(path.is_absolute() and (expected is None or path == expected) and
         sha(path) == record['sha256'], 'retained physical identity ' + str(path))
    return path


def retained_check(o, retained):
    need(sha(RETAINED) == RETAINED_SHA and retained['status'] == 'C084_RETAINED_C083_CARGO_ACCEPTED' and
         retained['original_campaign_status'] == 'FAILED' and retained['emission_tests_executed'] == 0 and
         retained['generated_DSP_executions'] == 0, 'accepted failed-build reuse scope')
    for name in ('runner', 'source_freeze', 'source_review', 'cargo_invocation', 'cargo_result',
                 'cargo_stdout', 'cargo_stderr', 'failed', 'postcheck', 'root_exit', 'smoke_result',
                 'test_executable', 'audioc'):
        authenticated(retained[name])
    roots = retained['closed_trees']
    need(set(roots) == {str(root) for root in (o.H, o.PD, o.A, o.B, o.T)}, 'five exact retained roots')
    total_files = total_bytes = 0
    for root, expected in roots.items():
        root = Path(root)
        need(expected['exists'] is True, 'retained root exists')
        o.ordinary(root, True)
        files, directories, aliases = {}, [], set()
        for directory, dirs, names in os.walk(root, followlinks=False):
            for name in dirs + names:
                path = Path(directory) / name
                rel = relative(path.relative_to(root).as_posix())
                need(rel.casefold() not in aliases, 'retained member alias')
                aliases.add(rel.casefold())
                need(len(aliases) <= 100000, 'retained entry bound')
                o.ordinary(path, name in dirs)
                if name in dirs:
                    directories.append(rel)
                else:
                    files[rel] = {'sha256': sha(path), 'bytes': path.stat().st_size}
        need(sorted(directories) == expected['directories'] and files == expected['files'],
             'unchanged complete retained tree ' + str(root))
        total_files += len(files)
        total_bytes += sum(row['bytes'] for row in files.values())
    messages = [json.loads(line) for line in authenticated(retained['cargo_stdout']).read_bytes().splitlines()
                if line.strip()]
    artifacts = [row for row in messages if row.get('reason') == 'compiler-artifact']
    finished = [row for row in messages if row.get('reason') == 'build-finished']
    examples = sorted(row['target']['name'] for row in artifacts if 'example' in row['target']['kind'])
    selected = [Path(row['executable']) for row in artifacts if row['target']['name'] == o.TARGET and
                row.get('profile', {}).get('test') and row.get('executable')]
    result = read(authenticated(retained['cargo_result']))
    need(len(artifacts) == retained['compiler_artifact_count'] == 40 and examples == retained['compiled_examples']
         and len(examples) == 6 and len(finished) == 1 and finished[0]['success'] is True,
         'actual successful retained Cargo build and six examples')
    test = authenticated(retained['test_executable'])
    cli = authenticated(retained['audioc'], o.B / 'debug/audioc.exe')
    need(selected == [test] and test.is_relative_to(o.B) and test.suffix.lower() == '.exe' and
         any(Path(row.get('executable') or '.') == cli for row in artifacts) and
         result['exit_code'] == 0 and result['timed_out'] is True and result['cleanup']['cleanup_verified'] is True,
         'retained primary success is distinct from failed outer descendant wait')
    return {'retained_manifest': bound(RETAINED), 'files_hashed': total_files, 'bytes_hashed': total_bytes,
            'compiler_artifacts': len(artifacts), 'examples': examples, 'Cargo_rerun': False}


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed Windows runner with -I -E -B')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review SHA')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C084_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(OLD)) == sha(OLD) == OLD_SHA and
         frozen['sources'].get(str(RETAINED)) == sha(RETAINED) == RETAINED_SHA,
         'review binds new source, immutable C083 definitions and retained authority')
    spec = importlib.util.spec_from_file_location('_c083_definitions_for_c084', OLD)
    o = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(o)
    retained = read(RETAINED)
    authenticated(retained['runner'], OLD)
    old_frozen = o.admission(retained['source_review']['sha256'])
    authenticated(retained['source_freeze'], o.FREEZE)
    need(all(frozen['sources'].get(path) == digest for path, digest in old_frozen['sources'].items()) and
         frozen['tools'] == old_frozen['tools'], 'all 289 inherited source and tool pins unchanged')
    return o, old_frozen, frozen, retained


def source_check(o, old_frozen, frozen, retained):
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'],
         'unchanged C084 freeze and review')
    old = o.source_check(old_frozen)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous current source hash map')
        aliases.add(path.casefold())
        if path not in old_frozen['sources']:
            o.ordinary(path)
            need(sha(path) == digest, 'current physical source ' + path)
    return {'current_sources': len(frozen['sources']), 'inherited': old,
            'retained': retained_check(o, retained), 'freeze_sha256': frozen['_freeze_sha256']}


def resources(o, windows, job=None, include_git=False):
    old = o.resources(windows, job, include_git)
    output = [o.inventory(root, True) for root in (H, PD, A)]
    temporary = o.inventory(T)
    old_sources = [OLD, P / 'tests/c083_llvm_completion.rs', P / 'scripts/test_c083_runner.py']
    for path in old_sources + [SELF]:
        o.ordinary(path)
    old_operational = [{'path': str(path), 'bytes': path.stat().st_size} for path in old_sources]
    operational = {'path': str(SELF), 'bytes': SELF.stat().st_size}
    inherited_output = sum(row['bytes'] for row in old['output'])
    inherited_total = inherited_output + sum(row['bytes'] for row in old_operational)
    output_total = sum(row['bytes'] for row in output) + operational['bytes']
    errors = list(old['errors'])
    if old['free_c_bytes'] < REQUIRED_C or old['free_d_bytes'] < REQUIRED_D:
        errors.append('C084 actual free disk below inherited holds plus new output and temp')
    if inherited_total > old['output_cap_bytes']:
        errors.append('C083 output including its three operational sources exceeds unchanged cap')
    if output_total > CAP or temporary['bytes'] > CAP:
        errors.append('C084 combined output or temporary cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested tool stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C083': old, 'output': output, 'temporary': temporary,
            'inherited_C083_accounting_overlay': {'operational_sources': old_operational,
                'root_output_bytes': inherited_output, 'corrected_output_bytes': inherited_total,
                'output_cap_bytes': old['output_cap_bytes'], 'closed_records_mutated': False},
            'operational_source': operational, 'output_total_bytes': output_total,
            'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'output_cap_bytes': CAP,
            'temporary_cap_bytes': CAP, 'errors': errors, 'no_new_build': True,
            'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}


def checked_resources(o, windows, label):
    sample = resources(o, windows, include_git=True)
    save(H / (label + '.resources.json'), sample)
    need(not sample['errors'], '; '.join(sample['errors']))
    return sample


def command(o, old_frozen, frozen, retained, windows, usage, argv, environment, label, image,
            stream_cap=STREAM_CAP, expected_overflow=False):
    need(type(stream_cap) is int and 0 < stream_cap <= STREAM_CAP and argv[0] == str(Path(image['path'])) and
         all(type(arg) is str and arg and '\0' not in arg for arg in argv), 'bounded explicit command')
    source = source_check(o, old_frozen, frozen, retained)
    before, permission = checked_resources(o, windows, label + '-before'), usage.check()
    authenticated(image)
    stem = A / label
    save(str(stem) + '.invocation.json', {'argv': argv, 'cwd': str(P), 'environment': environment,
         'executable': image, 'source_check': source, 'resources_before': before, 'usage': permission,
         'timeout_seconds': SECONDS, 'cleanup_seconds': o.CLEANUP_SECONDS,
         'combined_stdio_cap_bytes': stream_cap, 'expected_stdio_overflow_refusal': expected_overflow,
         'primary_exit_ends_wait_then_descendants_are_cleaned': True, 'generated_DSP_executions': 0})
    child = o.Job(windows)
    started = time.monotonic()
    captured = observed = polls = 0
    error = failure_kind = code = launch_gate = primary_job = None
    timed_out = overflow = False
    last_sample = before
    with Path(str(stem) + '.stdout').open('xb') as stdout, Path(str(stem) + '.stderr').open('xb') as stderr:
        streams = {'stdout': stdout, 'stderr': stderr}
        def drain():
            nonlocal observed, captured, overflow
            for name, destination in streams.items():
                block = child.drain(name, min(65536, stream_cap - captured + 1))
                observed += len(block)
                kept = min(len(block), stream_cap - captured)
                destination.write(block[:kept]); destination.flush(); captured += kept
                overflow |= observed > stream_cap
        try:
            authenticated(image)
            launch_gate = usage.check()
            child.start(argv, environment)
            next_poll = time.monotonic()
            while True:
                drain()
                if overflow:
                    failure_kind = 'stdio_overflow'
                    raise RuntimeError('continuous stdio cap exceeded; bounded prefix retained')
                code = child.poll()
                if time.monotonic() - started >= SECONDS:
                    timed_out, failure_kind = True, 'timeout'
                    raise TimeoutError('primary command deadline expired')
                if code is not None:
                    primary_job = child.accounting()
                    break
                if time.monotonic() >= next_poll:
                    last_sample = resources(o, windows, child); polls += 1
                    need(not last_sample['errors'], '; '.join(last_sample['errors']))
                    usage.check(); next_poll = time.monotonic() + o.POLL_SECONDS
                time.sleep(.01)
        except BaseException:
            error = traceback.format_exc()
        finally:
            cleanup = child.cleanup()
            try:
                while captured <= stream_cap:
                    prior = observed
                    drain()
                    if observed == prior or overflow:
                        break
                if overflow and error is None:
                    failure_kind, error = 'stdio_overflow', 'stdio overflow during final bounded drain'
                if child.created:
                    code = child.poll()
            except BaseException:
                if error is None:
                    error = traceback.format_exc()
            close_errors = child.close()
    result = {'exit_code': code, 'elapsed_seconds': time.monotonic() - started, 'created': child.created,
              'assigned_before_resume': child.assigned, 'resumed': child.resumed, 'process_id': child.pid,
              'timed_out': timed_out, 'stdio_overflow': overflow, 'failure_kind': failure_kind, 'error': error,
              'stdout_bytes': Path(str(stem) + '.stdout').stat().st_size,
              'stderr_bytes': Path(str(stem) + '.stderr').stat().st_size,
              'observed_stdio_bytes': observed, 'captured_stdio_bytes': captured, 'launch_gate': launch_gate,
              'job_at_primary_exit': primary_job, 'cleanup': cleanup, 'handle_close_errors': close_errors,
              'last_resource_sample': last_sample, 'resource_polls': polls, 'generated_DSP_executions': 0,
              'nested_file_caps_are_polled_and_may_overshoot': True}
    save(str(stem) + '.result.json', result)
    need(child.created and child.assigned and child.resumed and cleanup['cleanup_verified'] and not close_errors,
         'verified command containment and cleanup')
    if expected_overflow:
        need(overflow and failure_kind == 'stdio_overflow' and not timed_out and captured <= stream_cap,
             'intentional command-layer overflow refusal')
    else:
        need(error is None and code == 0 and not overflow and not timed_out, 'command passed: ' + label)
    return Path(str(stem) + '.stdout').read_bytes(), result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    o, old_frozen, frozen, retained = admission(args.source_review_sha256)
    o.ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'retained': bound(RETAINED), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'Cargo_rerun': False, 'generated_DSP_executions': 0})
    windows = usage = outcome = None
    error, checks, failures = None, {}, []
    try:
        source_check(o, old_frozen, frozen, retained)
        windows, usage = o.Windows(), o.Usage(args.usage_context)
        usage.check(); checked_resources(o, windows, 'preflight')
        need(not A.exists() and not T.exists(), 'fresh C084 output and temporary roots')
        A.mkdir(); T.mkdir(); (A / 'tests').mkdir()
        environment = dict(read(authenticated(retained['cargo_invocation']))['environment'])
        environment.update(TEMP=str(T), TMP=str(T), MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'tests'))
        need(environment['CARGO_TARGET_DIR'] == str(o.B) and environment['C083_BASELINES'] == str(o.BASELINES),
             'same retained build and immutable baseline paths')
        python = {'path': str(Path(sys.executable).resolve()),
                  'sha256': old_frozen['tools'][str(Path(sys.executable).resolve())]}
        orphan = "import subprocess,sys; p=subprocess.Popen([sys.executable,'-I','-E','-B','-c','import time; time.sleep(30)'],creationflags=0x08000000); print('orphan_pid='+str(p.pid),flush=True)"
        raw, result = command(o, old_frozen, frozen, retained, windows, usage,
                              [python['path'], '-I', '-E', '-B', '-c', orphan], environment, 'control-orphan', python)
        match = re.fullmatch(rb'orphan_pid=([1-9][0-9]*)\r?\n', raw)
        orphan_pid = int(match[1]) if match else None
        observed_pids = [row['pid'] for row in result['job_at_primary_exit']['process_memory']]
        save(A / 'ORPHAN_CONTROL_01.json', {'reported_descendant_pid': orphan_pid,
             'observed_job_pids_at_primary_exit': observed_pids, 'reported_pid_observed': orphan_pid in observed_pids,
             'command_result': bound(A / 'control-orphan.result.json'), 'generated_DSP_executions': 0})
        need(orphan_pid is not None and orphan_pid in observed_pids and
             result['job_at_primary_exit']['active_processes'] >= 1 and result['cleanup']['tree_termination_requested'],
             'observed lingering child cleaned immediately after successful primary')
        overflow = "import sys; sys.stdout.buffer.write(b'x'*8192); sys.stdout.buffer.flush()"
        command(o, old_frozen, frozen, retained, windows, usage,
                [python['path'], '-I', '-E', '-B', '-c', overflow], environment, 'control-overflow', python,
                stream_cap=1024, expected_overflow=True)
        image = retained['test_executable']
        raw, _ = command(o, old_frozen, frozen, retained, windows, usage,
                         [str(Path(image['path'])), '--test-threads=1', '--nocapture'], environment, 'tests', image)
        expected = len(re.findall(r'^\s*#\[test\]', (P / 'tests/c083_llvm_completion.rs').read_text(encoding='utf-8'), re.M))
        counts = re.findall(rb'^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;', raw, re.M)
        need(expected > 0 and counts == [str(expected).encode()], 'all source-declared selected Rust tests passed')
        outcome = {'status': 'C084_RETAINED_BUILD_SOURCE_IR_OBJECT_TESTS_PASS', 'test_methods': expected,
                   'retained_compilation': bound(RETAINED), 'Cargo_rerun': False, 'command_controls': 2,
                   'expected_command_refusals': 1, 'only_selected_rust_test_harness_ran': True,
                   'unselected_test_harnesses_and_examples_compiled_not_executed': True,
                   'nested_compiler_and_CLI_tool_provenance': 'retained tests subtree; not generated DSP',
                   'generated_DSP_executions': 0, 'linked_image_admission': False,
                   'machine_semantic_admission': False, 'runtime_DSP_evidence': False,
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256']}
    except BaseException:
        error = traceback.format_exc()
    finally:
        actions = [('sources', lambda: source_check(o, old_frozen, frozen, retained))]
        if usage is not None:
            actions.append(('usage', usage.check))
        else:
            failures.append({'check': 'usage', 'error': 'Actual usage context not initialized'})
        if windows is not None:
            actions.append(('resources', lambda: checked_resources(o, windows, 'postflight')))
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
        raise RuntimeError('C084 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C084 command controls and retained-build source/IR/object tests passed; no Cargo rerun or generated DSP')


if __name__ == '__main__':
    main()
