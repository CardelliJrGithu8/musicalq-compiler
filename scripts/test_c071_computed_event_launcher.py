"""Eight finite C071 integration controls; no real process/Win32 calls.

The C070 image/C069 object/fixture are inert pinned files.  Proof/review records and
all helper/transport results here are explicitly modeled.  The unchanged pure
reader/policy may be loaded by the launcher when root runs these controls; no
fixture builder, compiler, reference, auditor, or native API is imported here.
"""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import struct
import unittest

import c071_computed_event_launcher as launcher


OBJECT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\checkpoint-C069-01\positive\original.obj')
SOURCE_SHA = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
PUBLIC_LAYOUT = {'bytes': 44, 'quiet_offset': 16, 'parameter_offset': 20,
                 'report_offset': 28, 'fingerprint': 12575451, 'protected_backing_bytes': 48}
PRIVATE_CONTEXT = {'bytes': 48, 'saved_mode_offset': 24, 'mode_offset': 28, 'report_offset': 32,
                   'ordinary_frame': 120, 'ordinary_context_offset': 64,
                   'event_frame': 152, 'event_context_offset': 96}
NOW = launcher.EXPECTED_RESET-1000
MODEL_INPUTS = (OBJECT, launcher.DLL, launcher.FIXTURE, launcher.INPUT,
                launcher.FIXTURE.with_name('expected-stdout.bin'))
EXPECTED_MODEL_INVENTORY = {'methods': 8, 'outcomes': 11, 'passed': 5, 'failed': 6,
                            'fake_child_calls': 11, 'protocol_files': 7,
                            'post_final_snapshots': 22, 'all_gate_snapshots': 44,
                            'pre_output_refusals': 21, 'native_executions': 0}


class ModelHelper:
    def __init__(self, home):
        self.P, self.NATIVE = launcher.P, home/'campaign'
        self.guard_calls = self.resource_calls = 0
        self.after_resource = None

    def guard(self):
        self.guard_calls += 1

    def resource(self):
        self.resource_calls += 1
        if self.after_resource:
            self.after_resource(self.resource_calls)
        return {'resources_eligible': True, 'modeled_only': True, 'snapshot': self.resource_calls}


class ModelTransport:
    CHILD_SECONDS, CLEANUP_SECONDS = 5, 2

    def __init__(self, raw):
        self.raw, self.calls, self.pins = raw, [], None
        self.after_child = None
        self.overrides = {}

    @contextmanager
    def locked_inputs(self, pins):
        self.pins = dict(pins)
        yield {'modeled_locks': True}

    def run_child(self, argv, cwd, environment, stdout_limit, stderr_limit, deadline):
        self.calls.append({'argv': list(argv), 'cwd': cwd, 'environment': environment,
                           'stdout_limit': stdout_limit, 'stderr_limit': stderr_limit, 'deadline': deadline})
        # These are intentional counter lies. Injected dependencies may never
        # turn them into native/runtime authority, including on failure.
        result = {'stdout': self.raw, 'stderr': b'', 'exit_code': 0, 'errors': [],
                  'cleanup_verified': True, 'timed_out': False, 'output_overflow': False,
                  'launch': {'created': True, 'resumed': True, 'suspended_then_assigned': True,
                             'process_id': 17, 'shell': False, 'explicit_inherited_handles': 3,
                             'job_active_process_limit': 1, 'job_kill_on_close': True,
                             'child_seconds': 5, 'cleanup_seconds': 2}}
        result.update(self.overrides)
        if self.after_child:
            self.after_child()
        return result


class C071ComputedLauncherControls(unittest.TestCase):
    def setUp(self):
        allowed = (launcher.P/'artifacts/checkpoint-C071-01/offline-controls').resolve()
        base = Path(os.environ.get('C071_CONTROL_ARTIFACT_ROOT', str(allowed))).resolve()
        self.assertTrue(base.is_relative_to(allowed))
        self.home = base/self._testMethodName
        self.home.mkdir(parents=True, exist_ok=False)
        self.clock = [NOW]
        self.helper = ModelHelper(self.home)
        self.context = self.fresh_context()
        self.fixture = launcher.read(launcher.FIXTURE)
        self.raw = launcher.FIXTURE.with_name('expected-stdout.bin').read_bytes()
        self.transport = ModelTransport(self.raw)
        self.version = 0
        self.refusals = []
        self.machine = {'machine_admitted': True, 'finite_event_only': True,
                        'finite_computed_only': True, 'finite_raw_word_only': True,
                        'native_execution': False, 'runtime_evidence': False, 'linked_image': False,
                        'full_public_module_authority': False, 'object_sha256': launcher.OBJECT_SHA,
                        'source_sha256': SOURCE_SHA, 'public_layout': dict(PUBLIC_LAYOUT),
                        'private_context': dict(PRIVATE_CONTEXT)}
        self.linked = {'event_machine_admitted': True, 'finite_event_only': True,
                       'finite_computed_only': True, 'finite_raw_word_only': True,
                       'linked_image': True, 'native_execution': False, 'runtime_evidence': False,
                       'full_public_module_authority': False, 'whole_text_bound': True,
                       'text_bound_bytes': 3555, 'text_fixups': 0,
                       'object_sha256': launcher.OBJECT_SHA, 'image_sha256': launcher.sha(launcher.DLL),
                       'machine_source_sha256': launcher.sha(launcher.MACHINE_SOURCE),
                       'source_sha256': SOURCE_SHA, 'public_layout': dict(PUBLIC_LAYOUT),
                       'private_context': dict(PRIVATE_CONTEXT)}
        self.source_files = [Path(launcher.__file__).absolute(), launcher.HELPER,
                             launcher.READER, launcher.TRANSPORT, launcher.POLICY]
        self.audit_files = [launcher.MACHINE_SOURCE, launcher.LINKED_SOURCE]
        self.qualification = {'status': 'C071_LAUNCHER_OFFLINE_QUALIFIED', 'runtime_evidence': False,
                              'native_execution_authorized': False,
                              'source_hashes': {str(p): launcher.sha(p) for p in self.source_files},
                              'runtime_hashes': {p: launcher.sha(p) for p in launcher.runtime_paths()}}
        self.extra = []
        for name in ('source_review', 'source_acceptance', 'offline_controls', 'data_review'):
            path = self.home/('simulated-'+name+'.json')
            self.write(path, {'modeled_only': True, 'native_execution_authorized': False})
            self.extra.append(path)
            self.qualification[name] = {'path': str(path), 'sha256': launcher.sha(path)}
        self.admission = {'status': 'C071_COMPUTED_EVENT_IMAGE_ADMITTED', 'runtime_evidence': False,
                          'native_execution_authorized': False,
                          'source_hashes': {str(p): launcher.sha(p) for p in self.audit_files},
                          'profile': {'name': 'computed-events', 'object_path': str(OBJECT),
                                      'object_sha256': launcher.sha(OBJECT), 'dll_path': str(launcher.DLL),
                                      'dll_sha256': launcher.sha(launcher.DLL)}}
        self.plan = {'schema': 'C071-computed-event-native-plan-v1', 'expected_reset': launcher.EXPECTED_RESET,
                     'runtime_requested': True, 'limits': dict(launcher.CAPS),
                     'environment': dict(launcher.ENVIRONMENT), 'helper': str(launcher.HELPER),
                     'host': str(launcher.HOST), 'fixture': str(launcher.FIXTURE), 'input': str(launcher.INPUT),
                     'reader': str(launcher.READER), 'transport': str(launcher.TRANSPORT),
                     'usage_policy': str(launcher.POLICY), 'output_root': str(self.helper.NATIVE),
                     'profile': {'name': 'computed-events', 'backend': 'native',
                                 'argv': [str(launcher.HOST), str(launcher.DLL), str(launcher.INPUT)]}}
        self.flush()

    @staticmethod
    def write(path, value):
        with Path(path).open('x', encoding='utf-8', newline='\n') as target:
            target.write(json.dumps(value, sort_keys=True, indent=2)+'\n')

    @staticmethod
    def fresh_context(remaining=42):
        return {'ordinary_usage_allowed': True, 'usage': {'remaining_percent': remaining,
                'observed_at': NOW, 'reset': launcher.EXPECTED_RESET}}

    def tearDown(self):
        if self.refusals:
            self.write(self.home/'pre-output-refusals.json', self.refusals)

    @contextmanager
    def refusal(self, label, pattern=None):
        caught = self.assertRaisesRegex(ValueError, pattern) if pattern else self.assertRaises(ValueError)
        with caught:
            yield
        reason = str(caught.exception)
        self.assertTrue(reason)
        self.refusals.append({'label': label, 'reason': reason, 'refused': True,
                              'plan_path': str(self.plan_path), 'plan_sha256': launcher.sha(self.plan_path),
                              'modeled_only': True})

    def flush(self, pin_overrides=None):
        # Every simulated revision is fresh and retained. Never rewrite a real
        # receipt or silently replace a previous failing modeled input.
        self.version += 1
        directory = self.home/('inputs-v'+str(self.version).zfill(3))
        directory.mkdir(exist_ok=False)
        self.machine_path, self.linked_path = directory/'machine.json', directory/'linked.json'
        self.qual_path, self.admission_path = directory/'qualification.json', directory/'admission.json'
        self.plan_path = directory/'plan.json'
        self.write(self.machine_path, self.machine)
        self.write(self.linked_path, self.linked)
        self.admission['profile'].update({
            'machine_report_path': str(self.machine_path), 'machine_report_sha256': launcher.sha(self.machine_path),
            'linked_report_path': str(self.linked_path), 'linked_report_sha256': launcher.sha(self.linked_path)})
        self.write(self.qual_path, self.qualification)
        self.write(self.admission_path, self.admission)
        files = self.source_files+self.audit_files+list(MODEL_INPUTS)+[launcher.HOST,
                self.machine_path, self.linked_path, self.qual_path, self.admission_path]+self.extra
        files += [Path(p) for p in launcher.runtime_paths()]
        self.plan['pins'] = {str(p): launcher.sha(p) for p in files}
        if pin_overrides:
            self.plan['pins'].update(pin_overrides)
        self.plan['qualification'], self.plan['admission_receipt'] = str(self.qual_path), str(self.admission_path)
        self.plan['output_root'] = str(self.helper.NATIVE)
        self.write(self.plan_path, self.plan)

    def acceptance(self):
        return {'status': 'C071_NATIVE_PLAN_ACCEPTED', 'plan_sha256': launcher.sha(self.plan_path),
                'launcher_sha256': launcher.sha(launcher.__file__),
                'qualification_sha256': launcher.sha(self.qual_path), 'native_execution_authorized': False}

    def check(self):
        return launcher.check(self.plan_path, self.context, helpers=self.helper, wall_clock=lambda: self.clock[0])

    def campaign(self, acceptance=None):
        return launcher.run_campaign(self.plan_path, self.context,
            acceptance=self.acceptance() if acceptance is None else acceptance,
            helpers=self.helper, transport=self.transport,
            wall_clock=lambda: self.clock[0], monotonic=lambda: 100.0)

    def assert_modeled(self, result):
        self.assertEqual(result['status'], 'C071_MODELED_TRANSPORT_PASS')
        self.assertFalse(result['runtime_evidence'])
        self.assertFalse(result['native_execution_authorized'])
        self.assertTrue(result['modeled_dependencies'])
        self.assertEqual((result['native_executions'], result['native_processes_created']), (0, 0))
        self.assertEqual((result['verified_calls'], result['verified_successful_frames'], result['compared_record_words']),
                         (64, 35, 10496))

    def assert_failure_retained(self, result, raw):
        self.assertEqual(result['status'], 'C071_COMPUTED_EVENT_CAMPAIGN_FAILED')
        self.assertFalse(result['runtime_evidence'])
        self.assertFalse(result['native_execution_authorized'])
        self.assertTrue(result['modeled_dependencies'])
        self.assertEqual((result['native_executions'], result['native_processes_created'], result['verified_calls']), (0, 0, 0))
        self.assertEqual((self.helper.NATIVE/'stdout.bin').read_bytes(), raw[:42008])
        process = launcher.read(self.helper.NATIVE/'process.json')
        self.assertEqual(process['stdout_bytes_returned'], len(raw))
        self.assertTrue(process['modeled_dependencies'])
        for name in ('resource-after.json', 'resource-final.json'):
            self.assertTrue((self.helper.NATIVE/name).is_file())
        self.assertEqual(self.helper.resource_calls, 4)

    def test_computed_check_and_modeled_counts(self):
        checked = self.check()
        self.assertEqual(checked['status'], 'C071_NATIVE_CHECK_ELIGIBLE')
        self.assertFalse(self.helper.NATIVE.exists())
        self.assertFalse(self.transport.calls)
        self.assertEqual((self.fixture['requested_frames'], self.fixture['expected_frames'],
                          self.fixture['declared_events_excluding_sentinel']), (62, 35, 50))
        self.assertEqual((self.fixture['public_state_bytes'], self.fixture['backing_state_bytes'],
                          self.fixture['fingerprint']), (44, 48, 12575451))
        self.assert_modeled(self.campaign())
        self.assertEqual(set(self.transport.pins), set(self.plan['profile']['argv']))
        self.assertEqual(len(self.transport.calls), 1)
        call = self.transport.calls[0]
        self.assertEqual((call['stdout_limit'], call['stderr_limit'], call['deadline']), (42008, 4096, 105.0))
        self.assertEqual(call['environment'], launcher.ENVIRONMENT)
        protocol = launcher.read(self.helper.NATIVE/'protocol.json')
        self.assertEqual((protocol['requested_frames'], protocol['successful_frames']), (62, 35))
        self.assertEqual(protocol['input_sha256'], launcher.sha(launcher.INPUT))

    def test_no_percentage_floor_at_all_live_gates(self):
        for remaining in (0, 42, 59, 100):
            with self.subTest(remaining=remaining):
                self.context = self.fresh_context(remaining)
                self.helper = ModelHelper(self.home)
                self.helper.NATIVE = self.home/('remaining-'+str(remaining))
                self.transport = ModelTransport(self.raw)
                self.flush()
                self.assert_modeled(self.campaign())
                self.assertEqual(self.helper.resource_calls, 4)
                for name in ('resource-initial.json', 'resource-before.json', 'resource-after.json', 'resource-final.json'):
                    gate = launcher.read(self.helper.NATIVE/name)['usage']
                    self.assertTrue(gate['eligible'])
                    self.assertEqual(gate['policy_id'], 'explicituser20261019no_percent_floor')
                    self.assertEqual(gate['usage']['remaining_percent'], remaining)
                    self.assertIsNone(gate['remaining_percentage_minimum'])
                self.assertEqual(len(self.transport.calls), 1)

    def test_computed_proof_source_layout_and_pairs(self):
        for which in ('machine', 'linked'):
            proof = getattr(self, which)
            for flag in ('finite_computed_only', 'finite_raw_word_only'):
                proof[flag] = False
                self.flush()
                with self.refusal('proof-'+which+'-'+flag, 'proof/object'):
                    self.check()
                proof[flag] = True
            proof['public_layout']['bytes'] = 48
            self.flush()
            with self.refusal('proof-'+which+'-public48', 'proof/object'):
                self.check()
            proof['public_layout']['bytes'] = 44
        self.machine['source_sha256'] = '0'*64
        self.flush()
        with self.refusal('proof-machine-source', 'machine proof/object'):
            self.check()
        self.machine['source_sha256'] = SOURCE_SHA
        self.machine['object_sha256'] = '0'*64
        self.flush()
        with self.refusal('proof-machine-object', 'machine proof/object'):
            self.check()
        self.machine['object_sha256'] = launcher.OBJECT_SHA
        self.linked['image_sha256'] = '0'*64
        self.flush()
        with self.refusal('proof-linked-image', 'linked proof/object/image'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_current_policy_pin_role_and_qualification(self):
        self.flush({str(launcher.POLICY): '0'*64})
        with self.refusal('policy-physical-pin', 'physical pin'):
            self.check()
        saved = self.qualification['source_hashes'].pop(str(launcher.POLICY))
        self.flush()
        with self.refusal('policy-production-membership', 'production source closure'):
            self.check()
        self.qualification['source_hashes'][str(launcher.POLICY)] = saved
        self.plan['usage_policy'] = str(launcher.READER)
        self.flush()
        with self.refusal('policy-role-origin', 'role origin usage_policy'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_current_bounds_and_input_identity(self):
        for field, stale in (('requested_frames', 61), ('expected_successful_frames', 34)):
            self.plan['limits'][field] = stale
            self.flush()
            with self.refusal('bounds-'+field, 'workload and process bounds'):
                self.check()
            self.plan['limits'] = dict(launcher.CAPS)
        self.flush({str(launcher.INPUT): '5bff3414d8535d301c02f490f3f83d25996bd8108328add55837586cce80ad77'})
        with self.refusal('input-prior-incoming-digest', 'physical pin'):
            self.check()
        self.plan['input'] = str(launcher.FIXTURE)
        self.plan['profile']['argv'][2] = str(launcher.FIXTURE)
        self.flush()
        with self.refusal('input-role-origin', 'role origin input'):
            self.check()
        self.plan['input'] = str(launcher.INPUT)
        self.plan['profile']['argv'][2] = str(launcher.INPUT)
        # Count validation precedes canonicalization and physical reads. These
        # deliberately absent extras cannot be credited as a pin-file refusal.
        extras = {str(self.home/('pin-not-read-'+str(i).zfill(4))): '0'*64
                  for i in range(1801-len(self.plan['pins']))}
        self.flush(extras)
        self.assertEqual(len(self.plan['pins']), 1801)
        self.assertLessEqual(self.plan_path.stat().st_size, 1024*1024)
        with self.refusal('pinmap-overflow', 'bounded complete pin map'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_exact_review_and_paired_injection_authority(self):
        before = self.helper.resource_calls, self.helper.guard_calls
        for helper, transport in ((self.helper, None), (None, self.transport)):
            with self.refusal('injection-helper-only' if helper is not None else 'injection-transport-only', 'inject'):
                launcher.run_campaign(self.plan_path, self.context, acceptance=self.acceptance(),
                    helpers=helper, transport=transport, wall_clock=lambda: NOW, monotonic=lambda: 100.0)
        self.assertEqual((self.helper.resource_calls, self.helper.guard_calls), before)
        accepted = self.acceptance()
        accepted['plan_sha256'] = '0'*64
        with self.refusal('external-plan-digest', 'external exact plan review'):
            self.campaign(accepted)
        self.qualification['runtime_evidence'] = True
        self.flush()
        with self.refusal('qualification-runtime-authority', 'offline qualification only'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_one_frame_computed_first_report_word_is_observable(self):
        # C070 record33 is independently seeded ordinary quiet0; record60 is
        # ordinary immediately after DLL reset. Both must publish computed3,
        # not incoming-false1. Computed wire cannot falsify normalizer omission.
        for index in (32, 59):
            with self.subTest(case=index+1):
                record = self.fixture['input_records'][index]
                self.assertEqual((record['id'], record['op'], record['arg0']), (index+1, 4, 1))
                self.assertEqual(self.fixture['expected_records'][index]['words'][21], 0)
                self.assertEqual(struct.unpack_from('<I', self.raw, 24+index*656+98*4)[0], 3)
                changed = bytearray(self.raw)
                struct.pack_into('<I', changed, 24+index*656+98*4, 1)
                self.helper = ModelHelper(self.home)
                self.helper.NATIVE = self.home/('wrong-root-case-'+str(index+1))
                self.transport = ModelTransport(bytes(changed))
                self.flush()
                result = self.campaign()
                self.assert_failure_retained(result, bytes(changed))
                self.assertTrue(any('case '+str(index+1)+' word 98' in e for e in result['errors']))
                self.assertEqual(result['compared_record_words'], 0)

    def test_stream_cleanup_and_final_policy_failures_retain_evidence(self):
        for condition in ('trailing-byte', 'timeout-cleanup', 'permission-after-child', 'age-at-final'):
            with self.subTest(condition=condition):
                self.context = self.fresh_context(0)
                self.helper = ModelHelper(self.home)
                self.helper.NATIVE = self.home/condition
                self.transport = ModelTransport(self.raw)
                if condition == 'trailing-byte':
                    self.transport.raw += b'\0'
                elif condition == 'timeout-cleanup':
                    self.transport.raw = self.raw[:137]
                    self.transport.overrides = {'timed_out': True, 'cleanup_verified': False,
                                                'exit_code': None, 'errors': ['modeled deadline']}
                elif condition == 'permission-after-child':
                    self.transport.after_child = lambda: self.context.__setitem__('ordinary_usage_allowed', False)
                else:
                    def stale(number):
                        if number == 4:
                            self.context['usage']['observed_at'] = NOW-301
                    self.helper.after_resource = stale
                self.flush()
                result = self.campaign()
                self.assert_failure_retained(result, self.transport.raw)
                self.assertEqual(result['compared_record_words'], 0)
                process = launcher.read(self.helper.NATIVE/'process.json')
                if condition == 'trailing-byte':
                    self.assertEqual(process['stdout_bytes_returned'], 42009)
                    self.assertTrue(any('bounded returned capture' in e for e in result['errors']))
                elif condition == 'timeout-cleanup':
                    self.assertTrue(process['timed_out'])
                    self.assertFalse(process['cleanup_verified'])
                    self.assertEqual(process['errors'], ['modeled deadline'])
                    self.assertTrue(any('verified cleanup' in e for e in result['errors']))
                else:
                    final = launcher.read(self.helper.NATIVE/'resource-final.json')
                    self.assertFalse(final['usage']['eligible'])
                    self.assertIsNone(final['usage']['remaining_percentage_minimum'])


if __name__ == '__main__':
    unittest.main()
