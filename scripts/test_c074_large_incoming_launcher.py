"""Finite modeled C074 boundaries; no builder/auditor/Win32 or real child.

Root supplies one retained fixture. Full expected stdout is read in memory only;
production run_campaign is exercised solely with small failed captures.
"""
from contextlib import contextmanager
import copy
import json
import os
from pathlib import Path
import struct
import unittest

import c074_large_incoming_launcher as L

NOW = L.EXPECTED_RESET - 1000


class ModelHelper:
    def __init__(self, home):
        self.P, self.NATIVE = L.P, home/'campaign'
        self.guard_calls = self.resource_calls = 0
        self.fail_guard_at = self.fail_resource_at = None

    def guard(self):
        self.guard_calls += 1
        if self.guard_calls == self.fail_guard_at:
            raise ValueError('modeled guard refusal')

    def resource(self):
        self.resource_calls += 1
        if self.resource_calls == self.fail_resource_at:
            raise ValueError('modeled resource refusal')
        return {'resources_eligible':True,'modeled_only':True}

    def git(self, *args):
        if args != ('rev-parse','HEAD'):
            raise AssertionError(args)
        return '1'*40


def process_result(**changes):
    value = {'stdout':b'C074-partial', 'stderr':b'', 'exit_code':0, 'errors':[],
        'cleanup_verified':True,'timed_out':False,'output_overflow':False,
        'native_executions':1,'runtime_evidence':True,
        'launch':{'created':True,'resumed':True,'suspended_then_assigned':True,'process_id':123,
            'child_seconds':5,'cleanup_seconds':2,'job_active_process_limit':1,
            'job_kill_on_close':True,'explicit_inherited_handles':3,'shell':False}}
    value.update(changes)
    return value


class ModelTransport:
    CHILD_SECONDS, CLEANUP_SECONDS = 5, 2

    def __init__(self, result, capture_root=None):
        self.result, self.calls, self.active, self.locked = result, 0, False, None
        self.capture_root, self.capture_present_at_unlock = capture_root, None
        self.error_while_locked = None

    @contextmanager
    def locked_inputs(self, values):
        self.locked = dict(values)
        self.active = True
        try:
            yield {path:{'sha256':digest,'bytes':Path(path).stat().st_size,
                         'write_delete_denied':True,'inheritable':False}
                   for path,digest in values.items()}
        except BaseException as error:
            self.error_while_locked = type(error).__name__+': '+str(error)
            raise
        finally:
            if self.capture_root is not None:
                self.capture_present_at_unlock = all((self.capture_root/name).is_file()
                    for name in ('stdout.bin','stderr.bin','process.json'))
            self.active = False

    def run_child(self, argv, cwd, environment, stdout_cap, stderr_cap, deadline):
        if not self.active or stdout_cap != 4207920 or stderr_cap != 4096:
            raise AssertionError('modeled child must be locked and exactly bounded')
        self.calls += 1
        return copy.deepcopy(self.result)


class C074LauncherTests(unittest.TestCase):
    def setUp(self):
        fixture_root = Path(os.environ['C074_FIXTURE_ROOT'])
        self.assertEqual(fixture_root.resolve(), L.FIXTURE.parent.resolve())
        self.home = Path(os.environ['C074_TEST_ARTIFACT_ROOT'])/self._testMethodName
        self.assertTrue(self.home.is_relative_to(L.A/'test-controls'))
        self.home.mkdir()
        self.observations = []
        self.helper = ModelHelper(self.home)
        self.context = {'ordinary_usage_allowed':True,'usage':{
            'remaining_percent':0,'observed_at':NOW,'reset':L.EXPECTED_RESET}}
        self.plan_path = self.home/'plan.json'
        self.make_plan()

    def tearDown(self):
        L.save(self.home/'observations.json',{'method':self._testMethodName,
            'observations':self.observations,'guard_samples':self.helper.guard_calls,
            'resource_samples':self.helper.resource_calls,'modeled_only':True,
            'runtime_evidence':False,'native_executions':0,'large_stream_copies':0})

    def make_plan(self):
        def doc(name, value):
            path = self.home/name
            L.save(path,value)
            return path
        def bound(path):
            return {'path':str(path),'sha256':L.sha(path)}
        freeze = doc('source-freeze.json',{'modeled_only':True})
        accepted = doc('source-acceptance.json',{'status':'C074_OFFLINE_SOURCE_ACCEPTED',
            'freeze_sha256':L.sha(freeze),'modeled_only':True})
        reviews = {name:doc(name+'.json',{'modeled_only':True,'name':name})
                   for name in ('source_review','offline_controls','data_review')}
        sources = {path:L.sha(path) for path in (
            Path(L.__file__),L.HELPER,L.READER,L.TRANSPORT,L.POLICY,L.FIXTURE_SOURCE,L.CONTRACT)}
        qualification = doc('qualification.json',{'status':'C074_LAUNCHER_OFFLINE_QUALIFIED',
            'source_hashes':{str(k):v for k,v in sources.items()},
            'runtime_hashes':{path:L.sha(path) for path in L.runtime_paths()},
            'source_acceptance':bound(accepted),**{key:bound(value) for key,value in reviews.items()},
            'generated_fixture':{key:bound(path) for key,path in (
                ('fixture',L.FIXTURE),('input',L.INPUT),('expected_stdout',L.EXPECTED),('fixture_source',L.FIXTURE_SOURCE))},
            'runtime_evidence':False,'native_execution_authorized':False,'modeled_only':True})
        profile = {'name':'incoming-large'}
        for name,path in (('object',L.OBJECT),('dll',L.DLL),('machine_report',L.MACHINE_REPORT),('linked_report',L.LINKED_REPORT)):
            profile[name+'_path'],profile[name+'_sha256'] = str(path),L.sha(path)
        dependencies = L.read(L.MACHINE_REPORT)['dependencies']
        auditors = {str(path):L.sha(path) for path in (L.MACHINE_SOURCE,L.LEGACY_MACHINE_SOURCE,L.LINKED_SOURCE)}
        admission = doc('admission.json',{'status':'C074_LARGE_INCOMING_IMAGE_ADMITTED',
            'source_hashes':{**dependencies,**auditors},'profile':profile,
            'runtime_evidence':False,'native_execution_authorized':False,'modeled_only':True})
        checkpoint = doc('source-checkpoint.json',{'status':'C074_SOURCE_CHECKPOINTED',
            'primary_head':'1'*40,'parent':L.PARENT_HEAD,
            'source_freeze_sha256':L.sha(freeze),'launcher_sha256':L.sha(L.__file__),
            'source_acceptance_sha256':L.sha(accepted),
            'reviewed_offline_bindings':{name:bound(path) for name,path in (
                ('source_freeze',freeze),('source_acceptance',accepted),
                ('qualification',qualification),('admission',admission))},
            'native_execution_authorized':False,'modeled_only':True})
        paths = [*sources,*L.runtime_paths(),*map(Path,dependencies),*map(Path,auditors),
            L.HOST,L.HOST_STATIC,L.OBJECT,L.DLL,L.MACHINE_REPORT,L.LINKED_REPORT,
            L.FIXTURE,L.INPUT,L.EXPECTED,freeze,accepted,*reviews.values(),qualification,admission,checkpoint]
        self.plan = {'schema':'C074-large-incoming-native-plan-v1','limits':dict(L.CAPS),
            'environment':dict(L.ENVIRONMENT),'expected_reset':L.EXPECTED_RESET,'runtime_requested':True,
            'pins':{str(path):L.sha(path) for path in paths},'output_root':str(self.helper.NATIVE),
            'helper':str(L.HELPER),'usage_policy':str(L.POLICY),'host':str(L.HOST),'host_static':str(L.HOST_STATIC),
            'input':str(L.INPUT),'expected_stdout':str(L.EXPECTED),'fixture':str(L.FIXTURE),
            'fixture_source':str(L.FIXTURE_SOURCE),'reader':str(L.READER),'transport':str(L.TRANSPORT),
            'qualification':str(qualification),'admission_receipt':str(admission),
            'source_checkpoint':bound(checkpoint),'source_checkpoint_head':'1'*40,
            'profile':{'name':'incoming-large','backend':'native','argv':[str(L.HOST),str(L.DLL),str(L.INPUT)]}}
        L.save(self.plan_path,self.plan)
        self.acceptance = {'status':'C074_NATIVE_PLAN_ACCEPTED','plan_sha256':L.sha(self.plan_path),
            'launcher_sha256':L.sha(L.__file__),'qualification_sha256':L.sha(qualification),
            'native_execution_authorized':False,'modeled_only':True}

    def test_default_check_and_cli_never_start_transport(self):
        gate = L.check(self.plan_path,self.context,helpers=self.helper,wall_clock=lambda:NOW)
        self.assertEqual(gate['status'],'C074_NATIVE_CHECK_ELIGIBLE')
        self.assertFalse(gate['runtime_evidence'])
        self.assertFalse(self.helper.NATIVE.exists())
        argv = [str(self.plan_path),L.sha(self.plan_path),str(self.home/'context.json'),'0'*64,
                str(L.A/'modeled-default-check.json')]
        args = L.parse_arguments(argv)
        self.assertIs(args.run,False)
        self.assertIsNone(args.acceptance)
        self.assertTrue(L.parse_arguments(argv+['--run']).run)
        self.observations.append({'status':gate['status'],'default_cli_run':False,'output_created':False})

    def test_early_bounds_roles_and_checkpoint_refusals(self):
        controls = [
            ('stdout-four-MiB',lambda p:p['limits'].update(stdout_bytes=4*1024**2),'exact workload'),
            ('wrong-expected-origin',lambda p:p.update(expected_stdout=str(L.INPUT)),'pinned exact role expected_stdout'),
            ('wrong-fixture-source',lambda p:p.update(fixture_source=str(L.POLICY)),'pinned exact role fixture_source'),
            ('wrong-checkpoint-head',lambda p:p.update(source_checkpoint_head='2'*40),'source checkpoint'),
            ('normal-argv-extra',lambda p:p['profile']['argv'].append('--check-input'),'one normal argv'),
            ('missing-expected-pin',lambda p:p['pins'].pop(str(L.EXPECTED)),'pinned exact role expected_stdout'),
            ('wrong-image-pin',lambda p:p['pins'].update({str(L.DLL):'0'*64}),'regular unchanged physical pin'),
            ('wrong-reset',lambda p:p.update(expected_reset=L.EXPECTED_RESET+1),'exact workload'),
        ]
        for label,mutate,reason in controls:
            with self.subTest(label=label):
                changed = copy.deepcopy(self.plan); mutate(changed)
                with self.assertRaisesRegex(ValueError,reason) as caught:
                    L.prepare(changed,self.context,helpers=self.helper,wall_clock=lambda:NOW)
                self.observations.append({'label':label,'reason':str(caught.exception)})
        self.assertFalse(self.helper.NATIVE.exists())

    def test_usage_denial_and_independent_initial_resource_sampling(self):
        for label,change in (('stale',lambda x:x['usage'].update(observed_at=NOW-301)),
                             ('permission',lambda x:x.update(ordinary_usage_allowed=False))):
            context = copy.deepcopy(self.context); change(context)
            result = L.run_campaign(self.plan_path,context,acceptance=self.acceptance,
                helpers=self.helper,transport=ModelTransport(process_result()),wall_clock=lambda:NOW)
            self.assertEqual(result['status'],'C074_NATIVE_DENIED')
            self.assertEqual(result['plan_sha256'],L.sha(self.plan_path))
            self.assertFalse(self.helper.NATIVE.exists())
            self.observations.append({'label':label,'status':result['status'],'reasons':result['reasons']})
        self.helper.fail_guard_at = self.helper.guard_calls+1
        before = self.helper.resource_calls
        denied = L.check(self.plan_path,self.context,helpers=self.helper,wall_clock=lambda:NOW)
        self.assertFalse(denied['eligible'])
        self.assertEqual(self.helper.resource_calls,before+1)

    def test_small_cleanup_failure_preserves_raw_and_ignores_forged_native_counters(self):
        transport = ModelTransport(process_result(cleanup_verified=False),self.helper.NATIVE)
        result = L.run_campaign(self.plan_path,self.context,acceptance=self.acceptance,
            helpers=self.helper,transport=transport,wall_clock=lambda:NOW)
        self.assertEqual(result['status'],'C074_LARGE_INCOMING_CAMPAIGN_FAILED')
        self.assertEqual(result['native_executions'],0)
        self.assertEqual(result['native_processes_created'],0)
        self.assertFalse(result['runtime_evidence'])
        self.assertEqual((self.helper.NATIVE/'stdout.bin').read_bytes(),b'C074-partial')
        self.assertEqual(L.read(self.helper.NATIVE/'process.json')['stdout_bytes_returned'],12)
        self.assertFalse(transport.active)
        self.assertTrue(transport.capture_present_at_unlock)
        self.assertEqual(set(transport.locked),{str(L.HOST),str(L.DLL),str(L.INPUT),str(L.EXPECTED)})
        self.assertTrue((self.helper.NATIVE/'resource-after.json').is_file())
        self.assertTrue((self.helper.NATIVE/'resource-final.json').is_file())
        self.observations.append(result)

    def test_inspection_is_inside_four_locks_and_finals_are_independent(self):
        transport = ModelTransport(process_result(),self.helper.NATIVE)
        self.helper.fail_guard_at = 3
        self.helper.fail_resource_at = 4
        result = L.run_campaign(self.plan_path,self.context,acceptance=self.acceptance,
            helpers=self.helper,transport=transport,wall_clock=lambda:NOW)
        self.assertEqual(result['status'],'C074_LARGE_INCOMING_CAMPAIGN_FAILED')
        self.assertEqual(self.helper.guard_calls,4)
        self.assertEqual(self.helper.resource_calls,4)
        self.assertFalse(transport.active)
        self.assertTrue(transport.capture_present_at_unlock)
        self.assertEqual(len(transport.locked),4)
        self.assertIn('stdout exact EOF/bound',transport.error_while_locked)
        for name in ('resource-after.json','resource-final.json','transport-error.json','stdout.bin'):
            self.assertTrue((self.helper.NATIVE/name).is_file())
        self.assertTrue(any('modeled guard refusal' in item for item in result['errors']))
        self.assertTrue(any('modeled resource refusal' in item for item in result['errors']))
        self.assertTrue(any('stdout exact EOF/bound' in item for item in result['errors']))
        self.observations.append(result)

    def test_complete_stream_and_consequential_word_controls_in_memory_only(self):
        initial = L.prepare(self.plan,self.context,helpers=self.helper,wall_clock=lambda:NOW)
        raw = L.EXPECTED.read_bytes()
        result = process_result(stdout=raw)
        inspected = L._inspect_output(result,initial)
        self.assertEqual(inspected['compared_total_words'],1051980)
        self.assertEqual(inspected['successful_frames'],12428)
        self.assertFalse(inspected['runtime_evidence'])
        controls = [('first-incoming-flags',4,4191,1,3),
                    ('whole-event-first-audio',11,4212,0,1),
                    ('whole-event-last-audio',11,8307,0,1)]
        for label,case,word,old,new in controls:
            offset = 24+(case-1)*33396+word*4
            self.assertEqual(struct.unpack_from('<I',raw,offset)[0],old)
            changed = bytearray(raw); struct.pack_into('<I',changed,offset,new)
            with self.assertRaisesRegex(ValueError,f'case {case} word {word}') as caught:
                L._inspect_output(process_result(stdout=bytes(changed)),initial)
            self.observations.append({'label':label,'case':case,'word':word,'byte_offset':offset,
                'old':old,'new':new,'reason':str(caught.exception),'changed_stream_persisted':False})
        self.observations.append({'status':inspected['status'],'compared_total_words':1051980,
            'runtime_evidence':False,'large_stream_copies':0})
        self.assertFalse(self.helper.NATIVE.exists())

    def test_unpaired_dependencies_and_acceptance_refuse_before_output(self):
        with self.assertRaisesRegex(ValueError,'paired modeled'):
            L.run_campaign(self.plan_path,self.context,acceptance=self.acceptance,helpers=self.helper)
        wrong = dict(self.acceptance,plan_sha256='0'*64)
        with self.assertRaisesRegex(ValueError,'independent exact plan acceptance'):
            L.run_campaign(self.plan_path,self.context,acceptance=wrong,helpers=self.helper,
                transport=ModelTransport(process_result()),wall_clock=lambda:NOW)
        with self.assertRaisesRegex(ValueError,'injected clocks require modeled'):
            L.run_campaign(self.plan_path,self.context,acceptance=self.acceptance,wall_clock=lambda:NOW)
        self.assertFalse(self.helper.NATIVE.exists())
        self.observations.append({'paired_dependencies_required':True,'exact_acceptance_required':True,
                                  'injected_real_clock_refused':True})


if __name__ == '__main__':
    unittest.main()
