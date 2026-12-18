"""Focused C063 integration models; no Windows, process, audit or oracle calls.

The accepted C062 DLL is a hashed inert argument. All local proof/review JSON
is explicitly simulated. Returned launch counters never establish execution.
Every modeled input revision and raw campaign remains in its bounded root.
"""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import unittest

import c063_event_numeric_launcher as launcher

OBJECT = Path(r'C:\Users\profe\.codex\worktrees\c060-native-event-arithmetic-r2\MusicalQCompiler\artifacts\checkpoint-C060-02\tests\c060-object\wrapper.obj')
SOURCE_SHA = '0c31d3391e52acb40ed6a2c79ed11cf84fa1377e0122bb4ebaeeba29098ed42e'
NOW = launcher.EXPECTED_RESET-1000
MODEL_INPUTS = (OBJECT,launcher.DLL,launcher.FIXTURE,launcher.INPUT,
                launcher.FIXTURE.with_name('expected-stdout.bin'))


class ModelHelper:
    def __init__(self, home):
        self.P,self.NATIVE = launcher.P,home/'campaign'
        self.guard_calls,self.resource_calls = 0,0
        self.after_resource = None

    def guard(self):
        self.guard_calls += 1

    def resource(self):
        self.resource_calls += 1
        if self.after_resource:
            self.after_resource(self.resource_calls)
        return {'resources_eligible':True,'modeled_only':True,'snapshot':self.resource_calls}


class ModelTransport:
    CHILD_SECONDS,CLEANUP_SECONDS = 5,2

    def __init__(self, raw):
        self.raw,self.calls,self.pins = raw,[],None
        self.after_child = None

    @contextmanager
    def locked_inputs(self, pins):
        self.pins = dict(pins)
        yield {'modeled_locks':True}

    def run_child(self, argv, cwd, environment, stdout_limit, stderr_limit, deadline):
        self.calls.append({'argv':list(argv),'cwd':cwd,'environment':environment,
                           'stdout_limit':stdout_limit,'stderr_limit':stderr_limit,'deadline':deadline})
        # Deliberately claim creation/resumption in a fake result. The tested
        # launcher must still mark both counters zero and runtime evidence false.
        result = {'stdout':self.raw,'stderr':b'','exit_code':0,'errors':[],
                  'cleanup_verified':True,'timed_out':False,'output_overflow':False,
                  'launch':{'created':True,'resumed':True,'suspended_then_assigned':True,
                    'process_id':17,'shell':False,'explicit_inherited_handles':3,
                    'job_active_process_limit':1,'job_kill_on_close':True,
                    'child_seconds':5,'cleanup_seconds':2}}
        if self.after_child:
            self.after_child()
        return result


class C063NumericLauncherControls(unittest.TestCase):
    def setUp(self):
        allowed = (launcher.P/'artifacts/checkpoint-C063-01/offline-controls').resolve()
        base = Path(os.environ.get('C063_CONTROL_ARTIFACT_ROOT',str(allowed))).resolve()
        self.assertTrue(base.is_relative_to(allowed))
        self.home = base/self._testMethodName
        self.home.mkdir(parents=True,exist_ok=False)
        self.clock = [NOW]
        self.helper = ModelHelper(self.home)
        self.context = self.fresh_context()
        self.fixture = launcher.read(launcher.FIXTURE)
        self.raw = launcher.FIXTURE.with_name('expected-stdout.bin').read_bytes()
        self.transport = ModelTransport(self.raw)
        self.version = 0
        self.machine = {'machine_admitted':True,'finite_event_only':True,'finite_numeric_only':True,
            'native_execution':False,'runtime_evidence':False,'object_sha256':launcher.OBJECT_SHA,
            'source_sha256':SOURCE_SHA}
        self.linked = {'event_machine_admitted':True,'finite_event_only':True,'finite_numeric_only':True,
            'linked_image':True,'native_execution':False,'runtime_evidence':False,
            'full_public_module_authority':False,'whole_text_bound':True,
            'object_sha256':launcher.OBJECT_SHA,'image_sha256':launcher.sha(launcher.DLL),
            'machine_source_sha256':launcher.sha(launcher.MACHINE_SOURCE),'source_sha256':SOURCE_SHA}
        self.source_files = [Path(launcher.__file__).absolute(),launcher.HELPER,
                             launcher.READER,launcher.TRANSPORT,launcher.POLICY]
        self.audit_files = [launcher.MACHINE_SOURCE,launcher.LINKED_SOURCE]
        self.qualification = {'status':'C063_LAUNCHER_OFFLINE_QUALIFIED','runtime_evidence':False,
            'native_execution_authorized':False,
            'source_hashes':{str(p):launcher.sha(p) for p in self.source_files},
            'runtime_hashes':{p:launcher.sha(p) for p in launcher.runtime_paths()}}
        self.extra = []
        for name in ('source_review','source_acceptance','offline_controls','data_review'):
            path = self.home/('simulated-'+name+'.json')
            self.write(path,{'modeled_only':True,'native_execution_authorized':False})
            self.extra.append(path)
            self.qualification[name] = {'path':str(path),'sha256':launcher.sha(path)}
        self.admission = {'status':'C063_EVENT_NUMERIC_IMAGE_ADMITTED','runtime_evidence':False,
            'native_execution_authorized':False,
            'source_hashes':{str(p):launcher.sha(p) for p in self.audit_files},
            'profile':{'name':'event-arithmetic','object_path':str(OBJECT),'object_sha256':launcher.sha(OBJECT),
                'dll_path':str(launcher.DLL),'dll_sha256':launcher.sha(launcher.DLL)}}
        self.plan = {'schema':'C063-event-numeric-native-plan-v1','expected_reset':launcher.EXPECTED_RESET,
            'runtime_requested':True,'limits':dict(launcher.CAPS),'environment':dict(launcher.ENVIRONMENT),
            'helper':str(launcher.HELPER),'host':str(launcher.HOST),'fixture':str(launcher.FIXTURE),
            'input':str(launcher.INPUT),'reader':str(launcher.READER),'transport':str(launcher.TRANSPORT),
            'usage_policy':str(launcher.POLICY),'output_root':str(self.helper.NATIVE),
            'profile':{'name':'event-arithmetic','backend':'native',
                       'argv':[str(launcher.HOST),str(launcher.DLL),str(launcher.INPUT)]}}
        self.flush()

    @staticmethod
    def write(path,value):
        with Path(path).open('x',encoding='utf-8',newline='\n') as target:
            target.write(json.dumps(value,sort_keys=True,indent=2)+'\n')

    @staticmethod
    def fresh_context(remaining=42):
        return {'ordinary_usage_allowed':True,'usage':{'remaining_percent':remaining,
                'observed_at':NOW,'reset':launcher.EXPECTED_RESET}}

    def flush(self, pin_overrides=None):
        # Create a new complete simulated input version, never rewriting a
        # previous proof/qualification/plan or using a real admission receipt.
        self.version += 1
        directory = self.home/('inputs-v'+str(self.version).zfill(3))
        directory.mkdir(exist_ok=False)
        self.machine_path,self.linked_path = directory/'machine.json',directory/'linked.json'
        self.qual_path,self.admission_path = directory/'qualification.json',directory/'admission.json'
        self.plan_path = directory/'plan.json'
        self.write(self.machine_path,self.machine)
        self.write(self.linked_path,self.linked)
        self.admission['profile'].update({
            'machine_report_path':str(self.machine_path),'machine_report_sha256':launcher.sha(self.machine_path),
            'linked_report_path':str(self.linked_path),'linked_report_sha256':launcher.sha(self.linked_path)})
        self.write(self.qual_path,self.qualification)
        self.write(self.admission_path,self.admission)
        files = self.source_files+self.audit_files+list(MODEL_INPUTS)+[launcher.HOST,
            self.machine_path,self.linked_path,self.qual_path,self.admission_path]+self.extra
        files += [Path(p) for p in launcher.runtime_paths()]
        self.plan['pins'] = {str(p):launcher.sha(p) for p in files}
        if pin_overrides:
            self.plan['pins'].update(pin_overrides)
        self.plan['qualification'],self.plan['admission_receipt'] = str(self.qual_path),str(self.admission_path)
        self.plan['output_root'] = str(self.helper.NATIVE)
        self.write(self.plan_path,self.plan)

    def acceptance(self):
        return {'status':'C063_NATIVE_PLAN_ACCEPTED','plan_sha256':launcher.sha(self.plan_path),
            'launcher_sha256':launcher.sha(launcher.__file__),'qualification_sha256':launcher.sha(self.qual_path),
            'native_execution_authorized':False}

    def check(self):
        return launcher.check(self.plan_path,self.context,helpers=self.helper,wall_clock=lambda:self.clock[0])

    def campaign(self, acceptance=None):
        return launcher.run_campaign(self.plan_path,self.context,
            acceptance=self.acceptance() if acceptance is None else acceptance,
            helpers=self.helper,transport=self.transport,
            wall_clock=lambda:self.clock[0],monotonic=lambda:100.0)

    def assert_modeled(self,result):
        self.assertEqual(result['status'],'C063_MODELED_TRANSPORT_PASS')
        self.assertFalse(result['runtime_evidence'])
        self.assertFalse(result['native_execution_authorized'])
        self.assertTrue(result['modeled_dependencies'])
        self.assertEqual((result['native_executions'],result['native_processes_created']),(0,0))
        self.assertEqual((result['verified_calls'],result['verified_successful_frames'],result['compared_record_words']),
                         (64,40,10496))

    def test_numeric_check_and_modeled_counts(self):
        checked = self.check()
        self.assertEqual(checked['status'],'C063_NATIVE_CHECK_ELIGIBLE')
        self.assertFalse(self.helper.NATIVE.exists())
        self.assertFalse(self.transport.calls)
        self.assertEqual((self.fixture['requested_frames'],self.fixture['expected_frames']),(57,40))
        result = self.campaign()
        self.assert_modeled(result)
        self.assertEqual(set(self.transport.pins),set(self.plan['profile']['argv']))
        call = self.transport.calls[0]
        self.assertEqual((call['stdout_limit'],call['stderr_limit'],call['deadline']),(42008,4096,105.0))
        self.assertEqual(call['environment'],launcher.ENVIRONMENT)
        protocol = launcher.read(self.helper.NATIVE/'protocol.json')
        self.assertEqual((protocol['requested_frames'],protocol['successful_frames']),(57,40))
        self.assertEqual(protocol['input_sha256'],launcher.sha(launcher.INPUT))

    def test_zero_42_59_100_at_all_live_gates(self):
        for remaining in (0,42,59,100):
            with self.subTest(remaining=remaining):
                self.context = self.fresh_context(remaining)
                self.helper = ModelHelper(self.home)
                self.helper.NATIVE = self.home/('remaining-'+str(remaining))
                self.transport = ModelTransport(self.raw)
                self.flush()
                self.assert_modeled(self.campaign())
                self.assertEqual(self.helper.resource_calls,4)
                for name in ('resource-initial.json','resource-before.json','resource-after.json','resource-final.json'):
                    gate = launcher.read(self.helper.NATIVE/name)['usage']
                    self.assertTrue(gate['eligible'])
                    self.assertEqual(gate['policy_id'],'explicituser20261019no_percent_floor')
                    self.assertEqual(gate['usage']['remaining_percent'],remaining)
                    self.assertIsNone(gate['remaining_percentage_minimum'])
                self.assertEqual(len(self.transport.calls),1)

    def test_numeric_proofs_and_pairs_are_required(self):
        for which in ('machine','linked'):
            proof = getattr(self,which)
            proof['finite_numeric_only'] = False
            self.flush()
            with self.assertRaisesRegex(ValueError,'proof/object'):
                self.check()
            proof['finite_numeric_only'] = True
        self.machine['object_sha256'] = '0'*64
        self.flush()
        with self.assertRaisesRegex(ValueError,'machine proof/object'):
            self.check()
        self.machine['object_sha256'] = launcher.OBJECT_SHA
        self.linked['image_sha256'] = '0'*64
        self.flush()
        with self.assertRaisesRegex(ValueError,'linked proof/object/image'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_current_policy_pin_and_membership(self):
        self.flush({str(launcher.POLICY):'0'*64})
        with self.assertRaisesRegex(ValueError,'physical pin'):
            self.check()
        saved = self.qualification['source_hashes'].pop(str(launcher.POLICY))
        self.flush()
        with self.assertRaisesRegex(ValueError,'production source closure'):
            self.check()
        self.qualification['source_hashes'][str(launcher.POLICY)] = saved
        self.plan['usage_policy'] = str(launcher.READER)
        self.flush()
        with self.assertRaisesRegex(ValueError,'role origin usage_policy'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_new_bounds_and_input_binding(self):
        for field,old_value in (('requested_frames',67),('expected_successful_frames',39)):
            self.plan['limits'][field] = old_value
            self.flush()
            with self.assertRaisesRegex(ValueError,'workload and process bounds'):
                self.check()
            self.plan['limits'] = dict(launcher.CAPS)
        self.flush({str(launcher.INPUT):'7c3f09937e4ad6a8fdd97fe439e078865139ef0ee1a8192156c0bf1a5a040632'})
        with self.assertRaisesRegex(ValueError,'physical pin'):
            self.check()
        self.plan['input'] = str(launcher.FIXTURE)
        self.plan['profile']['argv'][2] = str(launcher.FIXTURE)
        self.flush()
        with self.assertRaisesRegex(ValueError,'role origin input'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_review_and_injection_authority(self):
        before = self.helper.resource_calls,self.helper.guard_calls
        for helper,transport in ((self.helper,None),(None,self.transport)):
            with self.assertRaisesRegex(ValueError,'inject'):
                launcher.run_campaign(self.plan_path,self.context,acceptance=self.acceptance(),
                    helpers=helper,transport=transport,wall_clock=lambda:NOW,monotonic=lambda:100.0)
        self.assertEqual((self.helper.resource_calls,self.helper.guard_calls),before)
        review = self.acceptance()
        review['plan_sha256'] = '0'*64
        with self.assertRaisesRegex(ValueError,'external exact plan review'):
            self.campaign(review)
        self.qualification['runtime_evidence'] = True
        self.flush()
        with self.assertRaisesRegex(ValueError,'offline qualification only'):
            self.check()
        self.assertFalse(self.transport.calls)
        self.assertFalse(self.helper.NATIVE.exists())

    def test_changed_literal_word_preserves_raw(self):
        raw = bytearray(self.raw)
        # Request5 is the first whole call, word105 its first audio sample.
        raw[24+4*656+105*4] ^= 1
        self.transport.raw = bytes(raw)
        result = self.campaign()
        self.assertEqual(result['status'],'C063_EVENT_NUMERIC_CAMPAIGN_FAILED')
        self.assertTrue(any('case 5 word 105' in error for error in result['errors']))
        self.assertEqual((self.helper.NATIVE/'stdout.bin').read_bytes(),self.transport.raw)
        process = launcher.read(self.helper.NATIVE/'process.json')
        self.assertEqual((process['exit_code'],process['stdout_bytes_returned']),(0,42008))
        self.assertTrue(process['modeled_dependencies'])
        self.assertEqual(result['compared_record_words'],0)
        self.assertFalse(result['runtime_evidence'])
        self.assertTrue((self.helper.NATIVE/'resource-after.json').is_file())
        self.assertTrue((self.helper.NATIVE/'resource-final.json').is_file())

    def test_live_permission_and_age_still_apply(self):
        for condition in ('permission-after-child','age-at-final'):
            with self.subTest(condition=condition):
                self.context = self.fresh_context(0)
                self.helper = ModelHelper(self.home)
                self.helper.NATIVE = self.home/condition
                self.transport = ModelTransport(self.raw)
                if condition == 'permission-after-child':
                    self.transport.after_child = lambda:self.context.__setitem__('ordinary_usage_allowed',False)
                else:
                    def stale(number):
                        if number == 4:
                            self.context['usage']['observed_at'] = NOW-301
                    self.helper.after_resource = stale
                self.flush()
                result = self.campaign()
                self.assertEqual(result['status'],'C063_EVENT_NUMERIC_CAMPAIGN_FAILED')
                self.assertEqual((self.helper.NATIVE/'stdout.bin').read_bytes(),self.raw)
                final = launcher.read(self.helper.NATIVE/'resource-final.json')
                self.assertFalse(final['usage']['eligible'])
                self.assertIsNone(final['usage']['remaining_percentage_minimum'])
                self.assertEqual(result['verified_calls'],0)
                self.assertFalse(result['runtime_evidence'])


if __name__ == '__main__':
    unittest.main()
