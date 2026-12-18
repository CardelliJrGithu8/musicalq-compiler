"""Focused C059 model controls. No process, native API, linker, or auditor calls.

The retained C056 DLL is only a hashed inert argument in these models. Fake
proof JSON is explicitly local model data; it is never an admission receipt for
that DLL. Raw expected bytes come from the unchanged C058 literal fixture.
"""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import struct
from types import SimpleNamespace
import unittest

import c059_event_launcher as launcher


OBJECT = Path(r'C:\Users\profe\.codex\worktrees\c057-native-completion-events\MusicalQCompiler\artifacts\checkpoint-C057-01\tests\c057-object\wrapper.obj')
INERT_IMAGE = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\artifacts\checkpoint-C056-01\native-ordinary\wrapper.dll')
NOW = 1792907000


class ModelHelper:
    def __init__(self, root, clock):
        self.P = launcher.P
        self.NATIVE = root / 'campaign'
        self.clock = clock
        self.calls = 0
        self.fail_at = set()
        self.fail_guard_at = set()
        self.expire_at = set()
        self.guard_calls = 0

    def guard(self):
        self.guard_calls += 1
        if self.guard_calls in self.fail_guard_at:
            raise OSError('modeled guard refusal')

    def resource(self):
        self.calls += 1
        if self.calls in self.expire_at:
            self.clock[0] = launcher.EXPECTED_RESET
        if self.calls in self.fail_at:
            raise OSError('modeled resource refusal')
        return {'resources_eligible': True, 'modeled_only': True, 'snapshot': self.calls}


class ModelTransport:
    CHILD_SECONDS = 5
    CLEANUP_SECONDS = 2

    def __init__(self, raw):
        self.raw = raw
        self.calls = []
        self.pins = None
        self.release_error = False
        self.result_change = None
        self.after_child = None
        self.raise_before_result = False

    @contextmanager
    def locked_inputs(self, pins):
        self.pins = dict(pins)
        yield {'modeled_locks': True}
        if self.release_error:
            raise OSError('modeled lock release failure')

    def run_child(self, argv, cwd, environment, stdout_limit, stderr_limit, deadline):
        self.calls.append({'argv': list(argv), 'cwd': cwd, 'environment': environment,
                           'stdout_limit': stdout_limit, 'stderr_limit': stderr_limit, 'deadline': deadline})
        if self.raise_before_result:
            raise OSError('modeled transport exception without returned capture')
        result = {'stdout': self.raw, 'stderr': b'', 'exit_code': 0, 'errors': [],
            'cleanup_verified': True, 'timed_out': False, 'output_overflow': False,
            'launch': {'created': True, 'resumed': True, 'suspended_then_assigned': True,
                'process_id': 17, 'shell': False, 'explicit_inherited_handles': 3,
                'job_active_process_limit': 1, 'job_kill_on_close': True,
                'child_seconds': 5, 'cleanup_seconds': 2}}
        if self.result_change:
            self.result_change(result)
        if self.after_child:
            self.after_child()
        return result


class C059LauncherControls(unittest.TestCase):
    def setUp(self):
        allowed = launcher.P / 'artifacts/checkpoint-C059-01/offline-controls'
        base = Path(os.environ.get('C059_CONTROL_ARTIFACT_ROOT', str(allowed)))
        self.assertTrue(base.is_relative_to(allowed))
        self.home = base / self._testMethodName
        self.home.mkdir(parents=True, exist_ok=False)  # Retain every model, never delete/retry.
        self.clock = [NOW]
        self.helper = ModelHelper(self.home, self.clock)
        self.context = {'ordinary_usage_allowed': True,
            'usage': {'remaining_percent': 80, 'observed_at': NOW, 'reset': launcher.EXPECTED_RESET}}
        self.fixture = launcher.read(launcher.FIXTURE)
        raw = struct.pack('<8s4I', b'C058OUT\0', 1, 0, 64, 164)
        raw += b''.join(struct.pack('<164I', *row['words']) for row in self.fixture['expected_records'])
        self.transport = ModelTransport(raw)
        self.machine = {'machine_admitted': True, 'finite_event_only': True,
            'native_execution': False, 'runtime_evidence': False, 'object_sha256': launcher.OBJECT_SHA}
        self.linked = {'event_machine_admitted': True, 'finite_event_only': True, 'linked_image': True,
            'native_execution': False, 'runtime_evidence': False, 'full_public_module_authority': False,
            'whole_text_bound': True, 'object_sha256': launcher.OBJECT_SHA,
            'image_sha256': launcher.sha(INERT_IMAGE),
            'machine_source_sha256': launcher.sha(launcher.P / 'scripts/c058_event_machine_audit_02.py')}
        self.machine_path, self.linked_path = self.home / 'model-machine.json', self.home / 'model-linked.json'
        self.qual_path, self.admission_path = self.home / 'model-qualification.json', self.home / 'model-admission.json'
        self.plan_path = self.home / 'plan.json'
        source_files = [Path(launcher.__file__).absolute(), launcher.HELPER, launcher.READER, launcher.TRANSPORT]
        audit_files = [launcher.P / 'scripts/c058_event_machine_audit_02.py',
                       launcher.P / 'scripts/c059_event_linked_audit.py']
        self.qualification = {'status': 'C059_LAUNCHER_OFFLINE_QUALIFIED', 'runtime_evidence': False,
            'native_execution_authorized': False, 'source_hashes': {str(path): launcher.sha(path) for path in source_files},
            'runtime_hashes': {path: launcher.sha(path) for path in launcher.runtime_paths()}}
        self.extra = []
        for key in ('source_review', 'source_acceptance', 'offline_controls', 'data_review'):
            path = self.home / ('model-' + key + '.json')
            self.write(path, {'modeled_only': True, 'native_execution_authorized': False})
            self.extra.append(path)
            self.qualification[key] = {'path': str(path), 'sha256': launcher.sha(path)}
        self.admission = {'status': 'C059_EVENT_IMAGE_ADMITTED', 'runtime_evidence': False,
            'native_execution_authorized': False, 'source_hashes': {str(path): launcher.sha(path) for path in audit_files},
            'profile': {'name': 'latched-events', 'object_path': str(OBJECT), 'object_sha256': launcher.sha(OBJECT),
                'dll_path': str(INERT_IMAGE), 'dll_sha256': launcher.sha(INERT_IMAGE),
                'machine_report_path': str(self.machine_path), 'machine_report_sha256': '',
                'linked_report_path': str(self.linked_path), 'linked_report_sha256': ''}}
        files = source_files + audit_files + [OBJECT, INERT_IMAGE, launcher.HOST, launcher.FIXTURE,
            launcher.INPUT, self.qual_path, self.admission_path, self.machine_path, self.linked_path] + self.extra
        files += [Path(path) for path in launcher.runtime_paths()]
        self.files = files
        self.plan = {'schema': 'C059-event-native-plan-v1', 'expected_reset': launcher.EXPECTED_RESET,
            'runtime_requested': True, 'limits': dict(launcher.CAPS), 'environment': dict(launcher.ENVIRONMENT),
            'helper': str(launcher.HELPER), 'host': str(launcher.HOST), 'input': str(launcher.INPUT),
            'fixture': str(launcher.FIXTURE), 'reader': str(launcher.READER), 'transport': str(launcher.TRANSPORT),
            'qualification': str(self.qual_path), 'admission_receipt': str(self.admission_path),
            'output_root': str(self.helper.NATIVE),
            'profile': {'name': 'latched-events', 'backend': 'native',
                        'argv': [str(launcher.HOST), str(INERT_IMAGE), str(launcher.INPUT)]}}
        self.flush()

    @staticmethod
    def write(path, value):
        # Only these fresh modeled inputs may be revised to exercise bound refusals.
        Path(path).write_text(json.dumps(value, sort_keys=True, indent=2) + '\n', encoding='utf-8')

    def flush(self):
        self.write(self.machine_path, self.machine); self.write(self.linked_path, self.linked)
        self.admission['profile']['machine_report_sha256'] = launcher.sha(self.machine_path)
        self.admission['profile']['linked_report_sha256'] = launcher.sha(self.linked_path)
        self.write(self.qual_path, self.qualification); self.write(self.admission_path, self.admission)
        self.plan['pins'] = {str(path): launcher.sha(path) for path in self.files}
        self.write(self.plan_path, self.plan)

    def acceptance(self):
        return {'status': 'C059_NATIVE_PLAN_ACCEPTED', 'plan_sha256': launcher.sha(self.plan_path),
            'launcher_sha256': launcher.sha(launcher.__file__), 'qualification_sha256': launcher.sha(self.qual_path),
            'native_execution_authorized': False}

    def check(self):
        return launcher.check(self.plan_path, self.context, helpers=self.helper, wall_clock=lambda: self.clock[0])

    def campaign(self, acceptance=None):
        return launcher.run_campaign(self.plan_path, self.context,
            acceptance=self.acceptance() if acceptance is None else acceptance,
            helpers=self.helper, transport=self.transport, wall_clock=lambda: self.clock[0], monotonic=lambda: 100.0)

    def test_check_has_no_output_or_transport_and_model_pass_has_no_native_authority(self):
        checked = self.check()
        self.assertEqual(checked['status'], 'C059_NATIVE_CHECK_ELIGIBLE')
        self.assertFalse(self.helper.NATIVE.exists()); self.assertFalse(self.transport.calls)
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_MODELED_TRANSPORT_PASS')
        self.assertFalse(result['runtime_evidence']); self.assertFalse(result['native_execution_authorized'])
        self.assertEqual((result['native_executions'], result['native_processes_created']), (0, 0))
        self.assertEqual((result['verified_calls'], result['compared_record_words']), (64, 10496))
        self.assertEqual(set(self.transport.pins), set(self.plan['profile']['argv']))
        call = self.transport.calls[0]
        self.assertEqual((call['stdout_limit'], call['stderr_limit'], call['deadline']), (42008, 4096, 105.0))
        self.assertEqual(call['environment'], launcher.ENVIRONMENT)

    def test_wrong_proof_object_and_image_pair_refused_after_rebinding_hashes(self):
        self.machine['object_sha256'] = '0' * 64; self.flush()
        with self.assertRaisesRegex(ValueError, 'machine proof/object pair'):
            self.check()
        self.machine['object_sha256'] = launcher.OBJECT_SHA
        self.linked['image_sha256'] = '0' * 64; self.flush()
        with self.assertRaisesRegex(ValueError, 'linked proof/object/image pair'):
            self.check()
        self.assertFalse(self.transport.calls); self.assertFalse(self.helper.NATIVE.exists())

    def test_missing_source_runtime_and_audit_membership_refused(self):
        source = self.qualification['source_hashes'].pop(str(launcher.READER)); self.flush()
        with self.assertRaisesRegex(ValueError, 'production source closure'):
            self.check()
        self.qualification['source_hashes'][str(launcher.READER)] = source
        runtime = self.qualification['runtime_hashes'].pop(sys_runtime := next(iter(launcher.runtime_paths())))
        self.flush()
        with self.assertRaisesRegex(ValueError, 'runtime closure'):
            self.check()
        self.qualification['runtime_hashes'][sys_runtime] = runtime
        del self.admission['source_hashes'][str(launcher.P / 'scripts/c059_event_linked_audit.py')]
        self.flush()
        with self.assertRaisesRegex(ValueError, 'auditor source membership'):
            self.check()

    def test_plan_acceptance_is_external_and_exact(self):
        review = self.acceptance(); review['plan_sha256'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'external exact plan review'):
            self.campaign(review)
        self.assertFalse(self.transport.calls); self.assertFalse(self.helper.NATIVE.exists())

    def test_finite_bounds_and_normal_three_path_argv_required(self):
        self.plan['limits']['stdout_bytes'] += 1; self.flush()
        with self.assertRaisesRegex(ValueError, 'workload and process bounds'):
            self.check()
        self.plan['limits'] = dict(launcher.CAPS)
        self.plan['profile']['argv'][1] = '--check-input'; self.flush()
        with self.assertRaisesRegex(ValueError, 'actual admitted host/image/input argv'):
            self.check()

    def test_initial_usage_and_resource_denials_create_no_campaign(self):
        for changes in ({'remaining_percent': 59}, {'observed_at': NOW - 301},
                        {'observed_at': NOW + 1}, {'reset': launcher.EXPECTED_RESET + 1}):
            saved = dict(self.context['usage'])
            self.context['usage'].update(changes)
            self.assertFalse(self.check()['eligible'])
            self.context['usage'] = saved
        self.context['usage']['remaining_percent'] = 60
        self.assertTrue(self.check()['eligible'])
        self.context['usage']['remaining_percent'] = 59
        self.assertEqual(self.campaign()['status'], 'C059_NATIVE_DENIED')
        self.context['usage']['remaining_percent'] = 80
        self.helper.fail_at = {self.helper.calls + 1}
        self.assertEqual(self.campaign()['status'], 'C059_NATIVE_DENIED')
        self.assertFalse(self.transport.calls); self.assertFalse(self.helper.NATIVE.exists())

    def test_failed_child_retains_partial_raw_process_and_both_final_snapshots(self):
        def fail(result):
            result.update(stdout=b'partial', stderr=b'failure', exit_code=2, errors=['modeled failure'])
        self.transport.result_change = fail
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual((self.helper.NATIVE / 'stdout.bin').read_bytes(), b'partial')
        self.assertEqual((self.helper.NATIVE / 'stderr.bin').read_bytes(), b'failure')
        self.assertEqual(launcher.read(self.helper.NATIVE / 'process.json')['exit_code'], 2)
        self.assertTrue((self.helper.NATIVE / 'resource-after.json').is_file())
        self.assertTrue((self.helper.NATIVE / 'resource-final.json').is_file())
        self.assertFalse(result['runtime_evidence'])

    def test_transport_exception_retains_error_and_attempts_final_resources(self):
        self.transport.raise_before_result = True
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        record = launcher.read(self.helper.NATIVE / 'transport-error.json')
        self.assertFalse(record['returned_result']); self.assertFalse(record['process_record_saved'])
        self.assertTrue((self.helper.NATIVE / 'resource-final.json').is_file())
        self.assertEqual(result['attempted_processes'], 1)
        self.assertFalse((self.helper.NATIVE / 'stdout.bin').exists())

    def test_aggregate_deadline_refuses_child_creation(self):
        ticks = iter((100.0, 341.0))
        result = launcher.run_campaign(self.plan_path, self.context, acceptance=self.acceptance(),
            helpers=self.helper, transport=self.transport, wall_clock=lambda: NOW,
            monotonic=lambda: next(ticks, 341.0))
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertFalse(self.transport.calls)
        self.assertEqual(result['attempted_processes'], 0)
        self.assertTrue((self.helper.NATIVE / 'resource-final.json').is_file())

    def test_lock_release_failure_keeps_complete_capture_and_process(self):
        self.transport.release_error = True
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual((self.helper.NATIVE / 'stdout.bin').read_bytes(), self.transport.raw)
        self.assertEqual(launcher.read(self.helper.NATIVE / 'process.json')['exit_code'], 0)
        self.assertTrue(launcher.read(self.helper.NATIVE / 'transport-error.json')['process_record_saved'])

    def test_capture_overflow_retains_only_bounded_prefixes(self):
        def overflow(result):
            result['stdout'] = b'x' * 42009; result['stderr'] = b'e' * 4097
        self.transport.result_change = overflow
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual((self.helper.NATIVE / 'stdout.bin').stat().st_size, 42008)
        self.assertEqual((self.helper.NATIVE / 'stderr.bin').stat().st_size, 4096)
        self.assertEqual(launcher.read(self.helper.NATIVE / 'process.json')['stdout_bytes_returned'], 42009)

    def test_cleanup_failure_refuses_matching_words(self):
        self.transport.result_change = lambda result: result.update(cleanup_verified=False)
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual((self.helper.NATIVE / 'stdout.bin').read_bytes(), self.transport.raw)
        self.assertEqual(result['verified_calls'], 0)

    def test_final_resource_failure_refuses_matching_words(self):
        self.helper.fail_at = {4}
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual(self.helper.calls, 4)
        self.assertFalse(launcher.read(self.helper.NATIVE / 'resource-final.json')['eligible'])
        self.assertEqual(result['verified_calls'], 0)

    def test_guard_failure_still_samples_resources_and_denies_matching_words(self):
        self.helper.fail_guard_at = {3, 4}
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertEqual((self.helper.guard_calls, self.helper.calls), (4, 4))
        for filename in ('resource-after.json', 'resource-final.json'):
            record = launcher.read(self.helper.NATIVE / filename)
            self.assertFalse(record['eligible'])
            self.assertTrue(record['resource']['resources_eligible'])
            self.assertTrue(any('modeled guard refusal' in value for value in record['reasons']))

    def test_expiry_after_child_refuses_matching_words(self):
        self.transport.after_child = lambda: self.clock.__setitem__(0, launcher.EXPECTED_RESET)
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertFalse(launcher.read(self.helper.NATIVE / 'resource-after.json')['eligible'])
        self.assertFalse(result['runtime_evidence'])

    def test_expiry_during_final_resource_snapshot_refuses_matching_words(self):
        self.helper.expire_at = {4}
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertTrue(launcher.read(self.helper.NATIVE / 'resource-after.json')['eligible'])
        self.assertFalse(launcher.read(self.helper.NATIVE / 'resource-final.json')['eligible'])

    def test_raw_word_mismatch_and_input_drift_refuse_qualification(self):
        raw = bytearray(self.transport.raw); raw[-5] ^= 1; self.transport.raw = bytes(raw)
        self.transport.after_child = lambda: self.write(self.extra[0], {'modeled_changed_pin': True})
        result = self.campaign()
        self.assertEqual(result['status'], 'C059_EVENT_CAMPAIGN_FAILED')
        self.assertTrue(any('physical pin changed' in value for value in result['errors']))
        self.assertEqual((self.helper.NATIVE / 'stdout.bin').read_bytes(), self.transport.raw)
        self.assertEqual(result['compared_record_words'], 0)


if __name__ == '__main__':
    unittest.main()
