import hashlib
import json
from pathlib import Path
import time
import traceback


def need(ok, reason):
    if not ok:
        raise ValueError('C097 bounded command refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def command(job_api, windows, usage, argv, environment, output_stem, executable,
            source_provider, resource_provider, timeout_seconds=180, stream_cap=2 * 1024**2, *, expected_exit_code=0):
    stem = Path(output_stem)
    need(stem.is_absolute() and type(timeout_seconds) is int and 0 < timeout_seconds <= 180 and
         type(stream_cap) is int and 0 < stream_cap <= 2 * 1024**2 and
         argv[0] == str(Path(executable['path'])) and
         all(type(arg) is str and arg and '\0' not in arg for arg in argv), 'bounded explicit command')
    need(type(expected_exit_code) is int and expected_exit_code in (0, 1), 'reviewed expected exit0 or1')
    source, before, permission = source_provider(), resource_provider(stem.name + '-before'), usage.check()
    need(sha(argv[0]) == executable['sha256'], 'admitted executable')
    save(str(stem) + '.invocation.json', {'argv': argv, 'cwd': str(job_api.P), 'environment': environment,
         'executable': executable, 'source_check': source, 'resources_before': before, 'usage': permission,
         'timeout_seconds': timeout_seconds, 'cleanup_seconds': job_api.CLEANUP_SECONDS,
         'combined_stdio_cap_bytes': stream_cap, 'primary_exit_ends_wait_then_descendants_are_cleaned': True,
         'generated_DSP_executions': 0, 'expected_exit_code': expected_exit_code})
    child = job_api.Job(windows)
    started = time.monotonic(); captured = observed = polls = 0
    error = code = launch_gate = primary_job = None
    timed_out = overflow = False; last_sample = before
    with Path(str(stem) + '.stdout').open('xb') as stdout, Path(str(stem) + '.stderr').open('xb') as stderr:
        streams = {'stdout': stdout, 'stderr': stderr}
        def drain():
            nonlocal observed, captured, overflow
            for name, destination in streams.items():
                block = child.drain(name, min(65536, stream_cap - captured + 1)); observed += len(block)
                kept = min(len(block), stream_cap - captured)
                destination.write(block[:kept]); destination.flush(); captured += kept; overflow |= observed > stream_cap
        try:
            need(sha(argv[0]) == executable['sha256'], 'same executable immediately before launch')
            launch_gate = usage.check(); child.start(argv, environment)
            next_poll = time.monotonic()
            while True:
                drain(); need(not overflow, 'continuous stdio cap exceeded; bounded prefix retained')
                code = child.poll()
                if time.monotonic() - started >= timeout_seconds:
                    timed_out = True; raise TimeoutError('primary command deadline expired')
                if code is not None:
                    primary_job = child.accounting(); break
                if time.monotonic() >= next_poll:
                    last_sample = resource_provider(None, child); polls += 1
                    need(not last_sample['errors'], '; '.join(last_sample['errors']))
                    usage.check(); next_poll = time.monotonic() + job_api.POLL_SECONDS
                time.sleep(.01)
        except BaseException:
            error = traceback.format_exc()
        finally:
            cleanup = child.cleanup()
            try:
                while captured <= stream_cap:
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
              'job_at_primary_exit': primary_job, 'cleanup': cleanup, 'expected_exit_code': expected_exit_code, 'handle_close_errors': close_errors,
              'last_resource_sample': last_sample, 'resource_polls': polls, 'generated_DSP_executions': 0,
              'nested_file_caps_are_polled_and_may_overshoot': True}
    save(str(stem) + '.result.json', result)
    need(child.created and child.assigned and child.resumed and cleanup['cleanup_verified'] and not close_errors and
         error is None and code == expected_exit_code and not overflow and not timed_out, 'command passed: ' + stem.name)
    return Path(str(stem) + '.stdout').read_bytes(), result
