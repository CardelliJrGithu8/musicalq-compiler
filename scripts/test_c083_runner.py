import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import time
import traceback
import unittest


P = Path(__file__).resolve().parents[1]
RUNNER = P / 'scripts/c083_validate.py'
ROOT = P / 'artifacts/development-C083/runner-smoke-01'


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(65536), b''):
            value.update(block)
    return value.hexdigest()


def save_raw(path, raw):
    with Path(path).open('xb') as destination:
        destination.write(raw)
        destination.flush()
        os.fsync(destination.fileno())


def save(path, value):
    save_raw(path, (json.dumps(value, indent=2, sort_keys=True) + '\n').encode())


class RunnerSmoke(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if os.name != 'nt' or sys.maxsize <= 2**32:
            raise RuntimeError('C083 runner smoke requires actual Windows x64')
        if not sys.dont_write_bytecode:
            raise RuntimeError('root must launch these tests with Python -B')
        pins = {key: os.environ[key] for key in ('C083_RUNNER_SHA256', 'C083_SMOKE_PYTHON_SHA256')}
        if not all(re.fullmatch('[0-9a-f]{64}', value) for value in pins.values()):
            raise RuntimeError('explicit frozen source and Python pins required')
        if digest(RUNNER) != pins['C083_RUNNER_SHA256']:
            raise RuntimeError('runner source differs from root-reviewed pin')
        cls.python = Path(sys.executable).resolve()
        if digest(cls.python) != pins['C083_SMOKE_PYTHON_SHA256']:
            raise RuntimeError('smoke child Python differs from root-reviewed pin')
        ROOT.mkdir()
        save(ROOT / 'declaration.json', {'runner': str(RUNNER), 'runner_sha256': pins['C083_RUNNER_SHA256'],
             'python': str(cls.python), 'python_sha256': pins['C083_SMOKE_PYTHON_SHA256'],
             'test_methods': 5, 'maximum_child_seconds': 2, 'calls_runner_main': False,
             'calls_runner_command': False, 'compiler_or_generated_dsp_executions': 0,
             'command_layer_overflow_kill_qualified': False})
        spec = importlib.util.spec_from_file_location('c083_runner_smoke_subject', RUNNER)
        module = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = module
        spec.loader.exec_module(module)
        cls.runner = module

    def setUp(self):
        self.directory = ROOT / self._testMethodName
        self.directory.mkdir()

    def exercise(self, code, *, seconds=2, cap=4096, stop_after_parent=False):
        if not 0 < seconds <= 2 or not 0 < cap <= 4096:
            raise ValueError('small explicit smoke bounds')
        r = self.runner
        windows = r.Windows()
        child = r.Job(windows)
        argv = [str(self.python), '-I', '-E', '-B', '-c', code]
        environment = {'SystemRoot': os.environ['SystemRoot'],
                       'PATH': str(Path(os.environ['SystemRoot']) / 'System32'),
                       'TEMP': str(self.directory), 'TMP': str(self.directory)}
        save(self.directory / 'invocation.json', {'argv': argv, 'environment': environment,
             'child_deadline_seconds': seconds, 'combined_retained_stdio_bytes': cap,
             'cleanup_bound_seconds': r.CLEANUP_SECONDS, 'root_owns_outer_test_containment': True,
             'scope': 'direct Job mechanism; no command/main/usage/resource bypass'})
        captures = {'stdout': bytearray(), 'stderr': bytearray()}
        observed = captured = 0
        stop = error = result_code = None
        limits_observed = last_accounting = None
        peak_active = 0
        started = time.monotonic()

        def drain():
            nonlocal observed, captured, stop
            for name in ('stdout', 'stderr'):
                block = child.drain(name, min(4096, cap - captured + 1))
                observed += len(block)
                remaining = cap - captured
                captures[name].extend(block[:remaining])
                captured += min(len(block), remaining)
                if observed > cap:
                    stop = 'combined-stdio-overflow'
                    return False
            return True

        try:
            child.start(argv, environment)
            limits = r.ExtendedLimit()
            windows.checked(windows.k.QueryInformationJobObject(child.handles['job'], 9,
                            r.C.byref(limits), r.C.sizeof(limits), None))
            limits_observed = {'flags': limits.basic.flags, 'active_process_limit': limits.basic.active_limit,
                               'job_memory_bytes': limits.job_memory}
            while True:
                if not drain():
                    break
                result_code = child.poll()
                active = child.active()
                peak_active = max(peak_active, active)
                last_accounting = child.accounting()
                if result_code is not None:
                    if not active:
                        stop = 'completed'
                        break
                    if stop_after_parent:
                        stop = 'parent-exited-with-active-descendant'
                        break
                if time.monotonic() - started >= seconds:
                    stop = 'deadline'
                    break
                time.sleep(.005)
        except BaseException:
            error = traceback.format_exc()
        finally:
            try:
                before_cleanup_active = child.active()
            except BaseException:
                before_cleanup_active = None
                if error is None:
                    error = traceback.format_exc()
            cleanup_started = time.monotonic()
            cleanup = child.cleanup()
            cleanup_seconds = time.monotonic() - cleanup_started
            try:
                after_cleanup_active = child.active()
                if child.created:
                    result_code = child.poll()
                while captured <= cap:
                    previous = observed
                    if not drain() or observed == previous:
                        break
            except BaseException:
                after_cleanup_active = None
                if error is None:
                    error = traceback.format_exc()
            closed = child.close()
            result = {'stop': stop, 'error': error, 'exit_code': result_code,
                      'created': child.created, 'assigned_before_resume': child.assigned,
                      'resumed': child.resumed, 'pid': child.pid, 'job_limits': limits_observed,
                      'last_accounting': last_accounting, 'peak_active_processes': peak_active,
                      'before_cleanup_active': before_cleanup_active,
                      'after_cleanup_active': after_cleanup_active, 'cleanup': cleanup,
                      'cleanup_seconds': cleanup_seconds, 'close_errors': closed,
                      'unclosed_handle_names': sorted(child.handles), 'observed_stdio_bytes': observed,
                      'captured_stdio_bytes': captured, 'elapsed_seconds': time.monotonic() - started,
                      'compiler_or_generated_dsp_executions': 0,
                      'command_layer_overflow_kill_qualified': False}
            save_raw(self.directory / 'stdout.bin', bytes(captures['stdout']))
            save_raw(self.directory / 'stderr.bin', bytes(captures['stderr']))
            save(self.directory / 'result.json', result)
        return result, bytes(captures['stdout']), bytes(captures['stderr'])

    def assert_closed(self, result):
        self.assertIsNone(result['error'])
        self.assertTrue(result['created'])
        self.assertTrue(result['assigned_before_resume'])
        self.assertTrue(result['resumed'])
        self.assertGreater(result['pid'], 0)
        self.assertEqual(result['job_limits'], {'flags': 0x2000 | 0x8 | 0x200,
                         'active_process_limit': self.runner.JOB_PROCESSES,
                         'job_memory_bytes': self.runner.JOB_MEMORY})
        self.assertTrue(result['cleanup']['cleanup_verified'])
        self.assertEqual(result['cleanup']['errors'], [])
        self.assertEqual(result['after_cleanup_active'], 0)
        self.assertEqual(result['close_errors'], [])
        self.assertEqual(result['unclosed_handle_names'], [])

    def test_success_stdout_stderr_and_suspended_assignment(self):
        result, stdout, stderr = self.exercise("import os;os.write(1,b'C083 smoke stdout\\n');os.write(2,b'C083 smoke stderr\\n')")
        self.assert_closed(result)
        self.assertEqual(result['stop'], 'completed')
        self.assertEqual(result['exit_code'], 0)
        self.assertEqual(stdout, b'C083 smoke stdout\n')
        self.assertEqual(stderr, b'C083 smoke stderr\n')
        self.assertFalse(result['cleanup']['tree_termination_requested'])

    def test_nonzero_exit_preserves_both_streams(self):
        result, stdout, stderr = self.exercise("import os,sys;os.write(1,b'nonzero-out');os.write(2,b'nonzero-err');sys.exit(7)")
        self.assert_closed(result)
        self.assertEqual(result['stop'], 'completed')
        self.assertEqual(result['exit_code'], 7)
        self.assertEqual((stdout, stderr), (b'nonzero-out', b'nonzero-err'))

    def test_deadline_terminates_waiting_child(self):
        result, stdout, stderr = self.exercise("import os,time;os.write(1,b'waiting');time.sleep(30)", seconds=1)
        self.assert_closed(result)
        self.assertEqual(result['stop'], 'deadline')
        self.assertTrue(result['cleanup']['tree_termination_requested'])
        self.assertEqual(result['exit_code'], 0xC083)
        self.assertEqual((stdout, stderr), (b'waiting', b''))

    def test_parent_exit_does_not_leave_descendant(self):
        code = ("import json,os,subprocess,sys;"
                "p=subprocess.Popen([sys.executable,'-I','-E','-B','-c','import time;time.sleep(30)'],"
                "close_fds=True,creationflags=0x08000000);"
                "os.write(1,(json.dumps({'descendant_pid':p.pid})+'\\n').encode())")
        result, stdout, stderr = self.exercise(code, stop_after_parent=True)
        self.assert_closed(result)
        self.assertEqual(result['stop'], 'parent-exited-with-active-descendant')
        self.assertEqual(result['exit_code'], 0)
        self.assertGreaterEqual(result['before_cleanup_active'], 1)
        self.assertTrue(result['cleanup']['tree_termination_requested'])
        descendant = json.loads(stdout)['descendant_pid']
        self.assertNotEqual(descendant, result['pid'])
        self.assertIn(descendant, [row['pid'] for row in result['last_accounting']['process_memory']])
        self.assertEqual(stderr, b'')

    def test_bounded_drain_and_nested_file_detector(self):
        result, stdout, stderr = self.exercise("import os,time;os.write(1,b'O'*2048);os.write(2,b'E'*2048);time.sleep(.1)", cap=1024)
        self.assert_closed(result)
        self.assertEqual(result['stop'], 'combined-stdio-overflow')
        self.assertGreater(result['observed_stdio_bytes'], 1024)
        self.assertEqual(result['captured_stdio_bytes'], 1024)
        self.assertEqual(len(stdout) + len(stderr), 1024)
        tree = self.directory / 'owned-nested-stream'
        tree.mkdir()
        payload = tree / 'tiny-tool.stdout.bin'
        with payload.open('xb') as destination:
            destination.truncate(self.runner.STREAM_CAP + 1)
        try:
            observed = self.runner.inventory(tree, nested_streams=True)
            save(self.directory / 'nested-overflow-observation.json', observed)
        finally:
            payload.rename(self.directory / 'retained-oversize-payload.bin')
        restored = self.runner.inventory(tree, nested_streams=True)
        save(self.directory / 'nested-after-retained-rename.json', restored)
        self.assertEqual(observed['nested_stream_overflows'],
                         [{'path': str(payload), 'bytes': self.runner.STREAM_CAP + 1}])
        self.assertEqual(restored['nested_stream_overflows'], [])
        self.assertEqual((self.directory / 'retained-oversize-payload.bin').stat().st_size,
                         self.runner.STREAM_CAP + 1)


if __name__ == '__main__':
    unittest.main()
