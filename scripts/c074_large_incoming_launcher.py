"""C074 bounded Incoming normal-host launcher; default CHECK creates no process.

Definitions import no project code or Win32 APIs. Actual runtime attribution is
owned here, separately from the unchanged C072 modeled/structural comparison.
Injected helpers/transport always produce modeled evidence.
"""
from __future__ import annotations
import argparse
import hashlib
import importlib.util
import json
import ntpath
from pathlib import Path
import struct
import sys
import time

P = Path(__file__).absolute().parent.parent
H, A, PD = (P / name for name in ('artifacts/development-C074',
    'artifacts/checkpoint-C074-01', 'docs/development/C074'))
HELPER = H / 'c074_context_01.py'
POLICY = P / 'scripts/c062_usage_policy.py'
POLICY_SHA = '07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'
READER = P / 'scripts/c072_public_reader.py'
READER_SHA = '177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28'
TRANSPORT = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts\c051_windows_job.py')
TRANSPORT_SHA = '69821991acd62f05d4f610fa4afa9087ec10deee5403bf79af381e5ec45208e9'
HOST = P / 'artifacts/build-C072-01/host.exe'
HOST_SHA = '7514305f8772caea0757b961a56f72383e49fb0f7ad0c861f45f9e90df472330'
HOST_STATIC = P / 'artifacts/checkpoint-C072-01/host-static.json'
HOST_STATIC_SHA = '990546e93edef8632ec9f40be9b3aa15562ab19217e843bba0e5f46b6b8184ba'
OBJECT = P / 'artifacts/checkpoint-C064-02/tests/c064-object/wrapper.obj'
OBJECT_SHA = '3b541d9fa8ffd929101fc8dc5b06bfa5708a21febb2fe94a5f0c4d60317c3275'
DLL = P / 'artifacts/checkpoint-C066-01/image/wrapper.dll'
DLL_SHA = '39900ae3bbdd58d3d9a070e277b929945f3d676532dde4e8021211f48fc09c25'
MACHINE_REPORT = P / 'artifacts/checkpoint-C073-01/positive/audit.json'
LINKED_REPORT = P / 'artifacts/checkpoint-C066-01/image/linked.json'
MACHINE_SOURCE = P / 'scripts/c073_large_incoming_audit.py'
MACHINE_SOURCE_SHA = 'd4c4927f9427d3ed9111126166faccacb1ca1b9f6a19e0dd32ebb9fe624bd812'
LEGACY_MACHINE_SOURCE = P / 'scripts/c065_incoming_event_audit.py'
LEGACY_MACHINE_SOURCE_SHA = '0ff18d9311fba49bb17830706b95112b571432bf9d831cd0b369d434ddbf9084'
LINKED_SOURCE = P / 'scripts/c066_incoming_event_linked_audit.py'
LINKED_SOURCE_SHA = '5e50ccffc40fadd929b1acdaea869edd890e5cb2d1a0aa7fb11bec231b17ede0'
FIXTURE_SOURCE = P / 'scripts/c074_large_incoming_fixture.py'
FIXTURE_SOURCE_SHA = '07624bc68d75448e580476459b656ff096b87c324c370237e5eb76a3f6c7079a'
FIXTURE = A / 'cases/cases.json'
INPUT, EXPECTED = FIXTURE.with_name('incoming-large.bin'), FIXTURE.with_name('expected-stdout.bin')
SOURCE_SHA = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
CONTRACT = PD / 'LITERAL_CONTRACT_01.md'
CONTRACT_SHA = 'c142367f2043da0293469c24e30d27636f71a01a652b1676c85335c203322b95'
PARENT_HEAD = '8dbef94c1f6146ff0fb4ac647c6d3a4ca2cabe32'
EXPECTED_RESET = 1793135604
PUBLIC_LAYOUT = {'bytes':44, 'quiet_offset':16, 'parameter_offset':20, 'report_offset':28,
                 'fingerprint':12439219, 'protected_backing_bytes':48}
PRIVATE_CONTEXT = {'bytes':48, 'saved_mode_offset':24, 'mode_offset':28, 'report_offset':32,
    'ordinary_frame':120, 'ordinary_context_offset':64, 'event_frame':152, 'event_context_offset':96}
ENVIRONMENT = {'PATH': r'C:\Windows\System32', 'SystemRoot': r'C:\Windows'}
CAPS = {'processes':1, 'calls':126, 'requested_frames':37135, 'expected_successful_frames':12428,
        'stdout_bytes':4207920, 'stderr_bytes':4096, 'child_seconds':5,
        'cleanup_seconds':2, 'aggregate_seconds':240}
RECORD_WORDS = 126 * 8349


def need(ok, message):
    if not ok:
        raise ValueError('C074 large Incoming launcher refused: ' + message)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024*1024), b''):
            value.update(block)
    return value.hexdigest()


def canonical(path):
    need(type(path) is str and ntpath.isabs(path) and not any(ord(c) < 32 or c == '"' for c in path)
         and '..' not in Path(path).parts, 'absolute plain path')
    return ntpath.normcase(ntpath.normpath(path))


def read(path):
    return json.loads(Path(path).read_bytes())


def save(path, value):
    with Path(path).open('x', encoding='utf-8', newline='\n') as stream:
        json.dump(value, stream, indent=2, sort_keys=True)
        stream.write('\n')


def runtime_paths():
    python = Path(sys.executable)
    return {str(python), *[str(python.parent / name) for name in
                         ('python313.dll', 'python3.dll', 'vcruntime140.dll')]}


def verify_pins(pins):
    need(type(pins) is dict and 1 <= len(pins) <= 1800, 'bounded complete pin map')
    normalized = {}
    for path, digest in pins.items():
        name = canonical(path)
        need(name not in normalized and type(digest) is str and len(digest) == 64
             and all(c in '0123456789abcdef' for c in digest), 'unique SHA256 identity')
        target = Path(path)
        need(target.is_file() and not target.is_symlink() and sha(target) == digest,
             'regular unchanged physical pin ' + path)
        normalized[name] = digest
    return normalized


def _module(name, path):
    need(sys.dont_write_bytecode, 'Python -B before lazy project imports')
    spec = importlib.util.spec_from_file_location(name, path)
    need(spec is not None and spec.loader is not None and spec.origin is not None
         and Path(spec.origin).resolve() == Path(path).resolve(), 'normal module file origin')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    need(Path(module.__file__).resolve() == Path(path).resolve(), 'loaded module origin')
    return module


def usage_gate(context, now):
    need(sha(POLICY) == POLICY_SHA, 'shared usage-policy pin')
    result = _module('c074_bound_policy', POLICY).assess(context, now=now, expected_reset=EXPECTED_RESET)
    need(result.get('policy_id') == 'explicituser20261019no_percent_floor'
         and result.get('remaining_percentage_minimum') is None
         and result.get('grants_execution_authority') is False, 'shared no-floor policy identity')
    return result


def _load_plan(path):
    canonical(str(Path(path)))
    raw = Path(path).read_bytes()
    need(len(raw) <= 1024**2, 'bounded plan bytes')
    return json.loads(raw), hashlib.sha256(raw).hexdigest()


def prepare(plan, context, *, helpers=None, wall_clock=time.time):
    """File-only admission. No transport import, locks, process or DSP load."""
    need(type(plan) is dict and plan.get('schema') == 'C074-large-incoming-native-plan-v1', 'plan schema')
    need(plan.get('limits') == CAPS and plan.get('environment') == ENVIRONMENT
         and plan.get('expected_reset') == EXPECTED_RESET and plan.get('runtime_requested') is True,
         'exact workload/window/process bounds')
    pins = verify_pins(plan.get('pins'))

    def role(name, fixed=None, digest=None):
        path = plan.get(name)
        key = canonical(path)
        need(key in pins and (fixed is None or key == canonical(str(fixed))), 'pinned exact role ' + name)
        need(digest is None or pins[key] == digest, 'role digest ' + name)
        return path

    def bound(record, label):
        need(type(record) is dict and set(record) == {'path','sha256'}, 'bound ' + label)
        need(pins.get(canonical(record['path'])) == record['sha256'], 'bound identity ' + label)
        return record['path']

    helper_path = role('helper', HELPER)
    role('usage_policy', POLICY, POLICY_SHA)
    role('host', HOST, HOST_SHA)
    role('input', INPUT)
    role('expected_stdout', EXPECTED)
    fixture_path = role('fixture', FIXTURE)
    role('fixture_source', FIXTURE_SOURCE, FIXTURE_SOURCE_SHA)
    need(pins.get(canonical(str(CONTRACT))) == CONTRACT_SHA, 'frozen literal contract')
    reader_path = role('reader', READER, READER_SHA)
    role('transport', TRANSPORT, TRANSPORT_SHA)
    static = read(role('host_static', HOST_STATIC, HOST_STATIC_SHA))
    need(static.get('status') == 'C072_HOST_EXE_STATIC_ADMITTED' and static.get('host_sha256') == HOST_SHA
         and static.get('image_file_bytes') == Path(plan['host']).stat().st_size == 9728
         and static.get('generated_dsp_executions') == 0, 'retained admitted C072 host identity')
    own = canonical(str(Path(__file__).absolute()))
    need(own in pins, 'executed launcher pin')
    qualification_path = role('qualification', PD/'LAUNCHER_QUALIFICATION_01.json' if helpers is None else None)
    qualification = read(qualification_path)
    need(qualification.get('status') == 'C074_LAUNCHER_OFFLINE_QUALIFIED'
         and qualification.get('runtime_evidence') is False
         and qualification.get('native_execution_authorized') is False, 'offline qualification')
    sources, runtime = qualification.get('source_hashes'), qualification.get('runtime_hashes')
    need(type(sources) is dict and sources and type(runtime) is dict
         and {canonical(path) for path in runtime} == {canonical(path) for path in runtime_paths()}
         and len(runtime) == 4, 'source closure and four core-runtime identities')
    source_pins = {canonical(path): digest for path,digest in sources.items()}
    need(len(source_pins) == len(sources) and all(pins.get(path) == digest for path,digest in source_pins.items())
         and {own, canonical(helper_path), canonical(reader_path), canonical(str(TRANSPORT)),
              canonical(str(POLICY)), canonical(str(FIXTURE_SOURCE))} <= set(source_pins)
         and all(pins.get(canonical(path)) == digest for path,digest in runtime.items()), 'qualified source/runtime pins')
    for name in ('source_review','source_acceptance','offline_controls','data_review'):
        bound(qualification.get(name), 'qualification ' + name)
    source_acceptance = read(qualification['source_acceptance']['path'])
    need(source_acceptance.get('status') == 'C074_OFFLINE_SOURCE_ACCEPTED', 'accepted frozen source')
    generated = qualification.get('generated_fixture')
    need(type(generated) is dict and set(generated) == {'fixture','input','expected_stdout','fixture_source'},
         'independent generated fixture roles')
    for name in generated:
        need(canonical(bound(generated[name], 'generated ' + name)) == canonical(plan[name]), 'generated role ' + name)
    admission = read(role('admission_receipt', A/'IMAGE_ADMISSION_01.json' if helpers is None else None))
    need(admission.get('status') == 'C074_LARGE_INCOMING_IMAGE_ADMITTED'
         and admission.get('runtime_evidence') is False
         and admission.get('native_execution_authorized') is False, 'retained image admission')
    audit_sources = admission.get('source_hashes')
    need(type(audit_sources) is dict and audit_sources, 'audit source closure')
    audit_pins = {canonical(path): digest for path,digest in audit_sources.items()}
    need(len(audit_pins) == len(audit_sources)
         and all(pins.get(path) == digest for path,digest in audit_pins.items()), 'audit source pins')
    for path,digest in ((MACHINE_SOURCE,MACHINE_SOURCE_SHA), (LEGACY_MACHINE_SOURCE,LEGACY_MACHINE_SOURCE_SHA),
                        (LINKED_SOURCE,LINKED_SOURCE_SHA)):
        need(audit_pins.get(canonical(str(path))) == digest, 'exact admitted auditor source ' + str(path))
    admitted = admission.get('profile')
    need(type(admitted) is dict and admitted.get('name') == 'incoming-large', 'one Incoming profile')
    paths = {name: bound({'path':admitted.get(name+'_path'), 'sha256':admitted.get(name+'_sha256')}, name)
             for name in ('object','dll','machine_report','linked_report')}
    need(canonical(paths['object']) == canonical(str(OBJECT)) and admitted['object_sha256'] == OBJECT_SHA
         and canonical(paths['dll']) == canonical(str(DLL)) and admitted['dll_sha256'] == DLL_SHA
         and Path(paths['dll']).stat().st_size == 5632
         and canonical(paths['machine_report']) == canonical(str(MACHINE_REPORT))
         and canonical(paths['linked_report']) == canonical(str(LINKED_REPORT)), 'unchanged object/image/proof origins')
    machine, linked = read(paths['machine_report']), read(paths['linked_report'])
    need(all(machine.get(key) is True for key in ('machine_admitted','finite_event_only','finite_incoming_only',
             'finite_large_block_only','finite_two_bank_only','finite_raw_word_only'))
         and all(machine.get(key) is False for key in ('native_execution','runtime_evidence','linked_image',
             'full_public_module_authority','full_legacy18_cell_authority','physical_host_isolation'))
         and machine.get('source_sha256') == SOURCE_SHA and machine.get('object_sha256') == OBJECT_SHA
         and machine.get('state_banks') == [0x200000,0x200038] and machine.get('output_words') == 4096
         and machine.get('public_layout') == PUBLIC_LAYOUT and machine.get('private_context') == PRIVATE_CONTEXT,
         'expanded Incoming machine identity/scope')
    dependencies = machine.get('dependencies')
    need(type(dependencies) is dict and dependencies and all(pins.get(canonical(path)) == digest
         for path,digest in dependencies.items()), 'expanded machine dependency closure')
    prior = machine.get('prerequisite', {})
    need(prior.get('auditor_source_sha256') == LEGACY_MACHINE_SOURCE_SHA
         and prior.get('object_sha256') == OBJECT_SHA and prior.get('exercised_instruction_sites') == 577
         and prior.get('text_size') == 3555 and prior.get('new_coverage') is False, 'separate C065 prerequisite identity')
    need(all(linked.get(key) is True for key in ('event_machine_admitted','finite_event_only','finite_incoming_only',
             'finite_raw_word_only','linked_image','whole_text_bound'))
         and all(linked.get(key) is False for key in ('native_execution','runtime_evidence','full_public_module_authority'))
         and linked.get('source_sha256') == SOURCE_SHA and linked.get('object_sha256') == OBJECT_SHA
         and linked.get('image_sha256') == DLL_SHA and linked.get('machine_source_sha256') == LEGACY_MACHINE_SOURCE_SHA
         and linked.get('text_bound_bytes') == 3555 and linked.get('text_fixups') == 0
         and linked.get('public_layout') == PUBLIC_LAYOUT and linked.get('private_context') == PRIVATE_CONTEXT,
         'retained whole-text C066 image/C065 object binding')
    fixture = read(fixture_path)
    need(fixture.get('schema') == 'C074-large-incoming-fixture-v1'
         and fixture.get('semantic_profile') == 'C074-IncomingBody-raw-u32-large-dual-bank'
         and fixture.get('source_sha256') == SOURCE_SHA and fixture.get('literal_contract_sha256') == CONTRACT_SHA
         and fixture.get('encoder_sha256') == '2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0'
         and fixture.get('fixture_source_sha256') == FIXTURE_SOURCE_SHA
         and fixture.get('expected_calls') == 126 and fixture.get('requested_frames') == 37135
         and fixture.get('expected_frames') == 12428 and fixture.get('events') == 72
         and fixture.get('input_bytes') == Path(plan['input']).stat().st_size == 2106744
         and fixture.get('expected_stdout_bytes') == Path(plan['expected_stdout']).stat().st_size == 4207920
         and fixture.get('expected_check_words') == [1,1,126,4180,8349,37135,72,1023,3,4096]
         and fixture.get('public_layout') == dict(PUBLIC_LAYOUT,bank_stride_bytes=56)
         and fixture.get('input_sha256') == pins[canonical(plan['input'])]
         and fixture.get('expected_stdout_sha256') == pins[canonical(plan['expected_stdout'])]
         and fixture.get('model_only') is True and fixture.get('native_execution') is False
         and fixture.get('runtime_evidence') is False, 'independent literal fixture bytes/counts/origin')
    profile = plan.get('profile')
    need(type(profile) is dict and set(profile) == {'name','backend','argv'}
         and profile['name'] == 'incoming-large' and profile['backend'] == 'native'
         and profile['argv'] == [plan['host'],paths['dll'],plan['input']]
         and [Path(path).suffix.lower() for path in profile['argv']] == ['.exe','.dll','.bin'], 'one normal argv')
    cp_path = bound(plan.get('source_checkpoint'), 'source checkpoint')
    need(helpers is not None or canonical(cp_path) == canonical(str(H/'SOURCE_CHECKPOINT_01.json')),
         'source checkpoint origin')
    checkpoint = read(cp_path)
    freeze_sha = source_acceptance.get('freeze_sha256')
    reviewed = checkpoint.get('reviewed_offline_bindings', {})
    need(type(reviewed) is dict and checkpoint.get('status') == 'C074_SOURCE_CHECKPOINTED'
         and checkpoint.get('parent') == PARENT_HEAD
         and type(checkpoint.get('primary_head')) is str and len(checkpoint['primary_head']) == 40
         and all(c in '0123456789abcdef' for c in checkpoint['primary_head'])
         and checkpoint['primary_head'] == plan.get('source_checkpoint_head')
         and checkpoint.get('source_freeze_sha256') == freeze_sha
         and checkpoint.get('launcher_sha256') == pins[own]
         and checkpoint.get('source_acceptance_sha256') == qualification['source_acceptance']['sha256']
         and checkpoint.get('native_execution_authorized') is False
         and reviewed.get('source_acceptance') == qualification['source_acceptance']
         and reviewed.get('qualification') == {'path':qualification_path,'sha256':pins[canonical(qualification_path)]}
         and reviewed.get('admission') == {'path':plan['admission_receipt'],'sha256':pins[canonical(plan['admission_receipt'])]}
         and type(reviewed.get('source_freeze')) is dict
         and reviewed['source_freeze'].get('sha256') == freeze_sha
         and pins.get(canonical(reviewed['source_freeze']['path'])) == freeze_sha,
         'source checkpoint precedes plan and binds accepted source')
    c = _module('c074_bound_context', helper_path) if helpers is None else helpers
    reader = _module('c074_bound_reader', reader_path)
    output = Path(c.NATIVE)
    owned = output == P/'artifacts/checkpoint-C074-native-01' if helpers is None else output.is_relative_to(A/'test-controls')
    need(canonical(str(c.P)) == canonical(str(P)) and owned
         and canonical(plan.get('output_root')) == canonical(str(output)), 'charged separate output root')
    errors, resource = [], None
    try:
        c.guard()
        need(c.git('rev-parse','HEAD') == checkpoint['primary_head'], 'current source-checkpoint HEAD')
    except BaseException as error:
        errors.append('guard: '+type(error).__name__+': '+str(error))
    try:
        resource = c.resource()
        need(type(resource) is dict and resource.get('resources_eligible') is True, 'actual retained resources')
    except BaseException as error:
        errors.append('resource: '+type(error).__name__+': '+str(error))
    usage = usage_gate(context, int(wall_clock()))
    errors.extend(usage['reasons'])
    return {'eligible':not errors, 'reasons':errors, 'resource':resource, 'usage':usage,
        'pins':pins, 'fixture':fixture, 'reader':reader, 'helpers':c,
        'qualification_sha256':pins[canonical(qualification_path)], 'source_checkpoint_sha256':pins[canonical(cp_path)],
        'argv':profile['argv'], 'expected_path':plan['expected_stdout'], 'output_root':plan['output_root'],
        'injected_helpers':helpers is not None, 'native_execution_authorized':False}


def check(plan_path, context, *, helpers=None, wall_clock=time.time):
    plan, digest = _load_plan(plan_path)
    gate = prepare(plan, context, helpers=helpers, wall_clock=wall_clock)
    return {'status':'C074_NATIVE_CHECK_ELIGIBLE' if gate['eligible'] else 'C074_NATIVE_DENIED',
        'eligible':gate['eligible'], 'reasons':gate['reasons'], 'resource':gate['resource'], 'usage':gate['usage'],
        'plan_sha256':digest, 'source_checkpoint_sha256':gate['source_checkpoint_sha256'],
        'output_created':False, 'native_executions':0, 'runtime_evidence':False,
        'native_execution_authorized':False, 'simulated_helpers':helpers is not None}


def _acceptance(value, plan_sha, qualification_sha):
    need(type(value) is dict and value.get('status') == 'C074_NATIVE_PLAN_ACCEPTED'
         and value.get('plan_sha256') == plan_sha and value.get('launcher_sha256') == sha(__file__)
         and value.get('qualification_sha256') == qualification_sha
         and value.get('native_execution_authorized') is False, 'independent exact plan acceptance')


def _snapshot(c, context, wall_clock):
    errors, resource, usage = [], None, None
    for label, action in (('guard',c.guard), ('resources',c.resource)):
        try:
            value = action()
            if label == 'resources':
                resource = value
                need(type(value) is dict and value.get('resources_eligible') is True, 'actual retained resources')
        except BaseException as error:
            errors.append(label+': '+type(error).__name__+': '+str(error))
    try:
        usage = usage_gate(context, int(wall_clock()))
        errors.extend(usage['reasons'])
    except BaseException as error:
        errors.append('usage: '+type(error).__name__+': '+str(error))
    return {'eligible':not errors, 'reasons':errors, 'resource':resource, 'usage':usage}


def _inspect_output(result, initial):
    rawout, rawerr, launch = result['stdout'], result['stderr'], result.get('launch',{})
    need(len(rawout) <= CAPS['stdout_bytes'] and len(rawerr) <= CAPS['stderr_bytes'], 'returned extent; retained prefixes')
    need(not rawerr and result.get('errors') == [] and result.get('cleanup_verified') is True
         and result.get('timed_out') is False and result.get('output_overflow') is False
         and type(result.get('exit_code')) is int and result['exit_code'] == 0, 'bounded process/cleanup')
    need(launch.get('created') is True and launch.get('resumed') is True
         and launch.get('suspended_then_assigned') is True and type(launch.get('process_id')) is int
         and launch['process_id'] > 0 and launch.get('child_seconds') == 5 and launch.get('cleanup_seconds') == 2
         and launch.get('job_active_process_limit') == 1 and launch.get('job_kill_on_close') is True
         and launch.get('explicit_inherited_handles') == 3 and launch.get('shell') is False, 'contained lifecycle')
    input_raw = Path(initial['argv'][2]).read_bytes()
    expected_raw = Path(initial['expected_path']).read_bytes()
    component = initial['reader'].inspect_stdout(rawout,input_raw,expected_raw)
    need(component.get('status') == 'C072_MODELED_RAW_WORDS_MATCH'
         and component.get('modeled_calls') == 126 and component.get('modeled_requested_frames') == 37135
         and component.get('modeled_event_records') == 72
         and component.get('modeled_compared_record_words') == RECORD_WORDS
         and component.get('modeled_statuses') == {'0':115,'1':1,'2':2,'4':8}
         and set(component.get('modeled_operation_counts',{})) == {str(i) for i in range(10)}
         and component.get('modeled_only') is True and component.get('runtime_evidence') is False,
         'all source-expected words and ten operations')
    successful = sum(struct.unpack_from('<I',rawout,24+i*33396+9*4)[0] for i in range(126)
                     if struct.unpack_from('<I',rawout,24+i*33396+4)[0] in (4,9)
                     and struct.unpack_from('<I',rawout,24+i*33396+8)[0] == 0)
    need(successful == 12428, 'actual successful frame count')
    return {'status':'C074_ALL_SOURCE_EXPECTED_WORDS_MATCH', 'calls':126, 'requested_frames':37135,
        'successful_frames':successful, 'event_records':72, 'compared_record_words':RECORD_WORDS,
        'compared_header_words':6, 'compared_total_words':RECORD_WORDS+6,
        'operation_counts':component['modeled_operation_counts'], 'status_counts':component['modeled_statuses'],
        'reader_component':component, 'fixture_source_sha256':FIXTURE_SOURCE_SHA,
        'input_sha256':sha(initial['argv'][2]), 'expected_stdout_sha256':sha(initial['expected_path']),
        'native_execution':False, 'runtime_evidence':False, 'execution_authority':False}


def run_campaign(plan_path, context, *, acceptance, helpers=None, transport=None,
                 wall_clock=time.time, monotonic=time.monotonic):
    deadline = monotonic()+CAPS['aggregate_seconds']
    need((helpers is None) == (transport is None), 'paired modeled helper/transport injection')
    need(helpers is not None or (wall_clock is time.time and monotonic is time.monotonic), 'injected clocks require modeled dependencies')
    plan, digest = _load_plan(plan_path)
    initial = prepare(plan,context,helpers=helpers,wall_clock=wall_clock)
    _acceptance(acceptance,digest,initial['qualification_sha256'])
    if not initial['eligible']:
        return {'status':'C074_NATIVE_DENIED', 'reasons':initial['reasons'], 'output_created':False,
                'plan_sha256':digest,
                'native_executions':0, 'runtime_evidence':False, 'native_execution_authorized':False}
    native = helpers is None and transport is None
    engine = _module('c074_bound_transport',TRANSPORT) if native else transport
    need(engine.CHILD_SECONDS == 5 and engine.CLEANUP_SECONDS == 2, 'immutable transport time bounds')
    c, output = initial['helpers'], Path(initial['output_root'])
    need(not output.exists() and output.parent.is_dir(), 'unused output root')
    output.mkdir(exist_ok=False)
    errors, protocol, result = [], None, None
    attempted = created = resumed = 0
    process_saved = False
    try:
        save(output/'ENTRY.json', {'plan_sha256':digest, 'mode':'native' if native else 'modeled',
             'usage':context, 'limits':CAPS, 'source_checkpoint_sha256':initial['source_checkpoint_sha256'],
             'native_execution_authorized':False})
        save(output/'resource-initial.json', {key:initial[key] for key in ('eligible','reasons','resource','usage')})
        before = _snapshot(c,context,wall_clock)
        save(output/'resource-before.json',before)
        need(before['eligible'], 'pre-child gates '+repr(before['reasons']))
        need(monotonic() < deadline-CAPS['cleanup_seconds'], 'aggregate budget before locks')
        locked_paths = [*initial['argv'],initial['expected_path']]
        try:
            with engine.locked_inputs({path:initial['pins'][canonical(path)] for path in locked_paths}) as locked:
                save(output/'INPUT_LOCKS.json', {'inputs':locked, 'held_through_inspection':True, 'modeled_dependencies':not native})
                verify_pins(plan['pins'])
                save(output/'command.json', {'argv':initial['argv'], 'cwd':str(output), 'environment':ENVIRONMENT,
                     'plan_sha256':digest, 'limits':CAPS, 'modeled_dependencies':not native})
                fresh = usage_gate(context,int(wall_clock()))
                need(fresh['eligible'], 'fresh usage immediately before creation')
                need(monotonic() < deadline-CAPS['cleanup_seconds'], 'immediate creation budget')
                attempted += 1
                result = engine.run_child(initial['argv'],str(output),ENVIRONMENT,CAPS['stdout_bytes'],CAPS['stderr_bytes'],
                    min(monotonic()+CAPS['child_seconds'],deadline-CAPS['cleanup_seconds']))
                need(type(result) is dict and type(result.get('stdout')) is bytes and type(result.get('stderr')) is bytes,
                     'raw transport capture object')
                launch = result.get('launch',{})
                created += int(launch.get('created') is True)
                resumed += int(launch.get('resumed') is True)
                for name, cap in (('stdout',CAPS['stdout_bytes']),('stderr',CAPS['stderr_bytes'])):
                    with (output/(name+'.bin')).open('xb') as stream:
                        stream.write(result[name][:cap])
                process = {key:value for key,value in result.items() if key not in ('stdout','stderr')}
                process.update(stdout_bytes_returned=len(result['stdout']),stderr_bytes_returned=len(result['stderr']),
                    stdout_sha256=sha(output/'stdout.bin'),stderr_sha256=sha(output/'stderr.bin'),
                    modeled_dependencies=not native,runtime_evidence=False,native_execution_authorized=False,
                    argv=initial['argv'],usage_immediately_before_creation=fresh)
                save(output/'process.json',process)
                process_saved = True
                verify_pins(plan['pins'])
                protocol = _inspect_output(result,initial)
                save(output/'protocol.json',protocol)
        except BaseException as error:
            save(output/'transport-error.json', {'error':type(error).__name__+': '+str(error),
                 'returned_result':result is not None,'process_record_saved':process_saved})
            raise
        need(monotonic() <= deadline, 'aggregate deadline after inspection')
    except BaseException as error:
        errors.append(type(error).__name__+': '+str(error))
    finally:
        # Sampling, pins and deadlines are independent, even after a denial.
        for name in ('resource-after.json','resource-final.json'):
            try:
                snapshot = _snapshot(c,context,wall_clock)
                save(output/name,snapshot)
                if not snapshot['eligible']:
                    errors.append(name+': '+repr(snapshot['reasons']))
            except BaseException as error:
                errors.append(name+': '+type(error).__name__+': '+str(error))
            try:
                verify_pins(plan['pins'])
                need(sha(plan_path) == digest, 'plan unchanged through campaign')
                need(monotonic() <= deadline, 'deadline through final gates')
            except BaseException as error:
                errors.append(name+': '+type(error).__name__+': '+str(error))
    passed = not errors and protocol is not None
    outcome = {'status':('C074_LARGE_INCOMING_NATIVE_PASS' if native else 'C074_MODELED_TRANSPORT_PASS')
               if passed else 'C074_LARGE_INCOMING_CAMPAIGN_FAILED', 'errors':errors,'plan_sha256':digest,
        'source_checkpoint_sha256':initial['source_checkpoint_sha256'],'attempted_processes':attempted,
        'native_processes_created':created if native else 0,'native_executions':resumed if native else 0,
        'modeled_dependencies':not native,'runtime_evidence':native and passed,'native_execution_authorized':False,
        'partial_results_do_not_qualify':True,'verified_calls':126 if passed else 0,
        'verified_successful_frames':12428 if passed else 0,'compared_record_words':RECORD_WORDS if passed else 0,
        'compared_total_words':RECORD_WORDS+6 if passed else 0}
    save(output/'OUTCOME.json',outcome)
    return outcome


def parse_arguments(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('plan','plan_sha256','context','context_sha256','report'):
        parser.add_argument(name)
    parser.add_argument('--run',action='store_true')
    parser.add_argument('--acceptance'); parser.add_argument('--acceptance-sha256')
    return parser.parse_args(argv)


def main():
    need(sys.flags.ignore_environment == 1 and sys.dont_write_bytecode and sys.flags.optimize == 0, 'Python -E -B without optimization')
    args = parse_arguments()
    context_raw = Path(args.context).read_bytes()
    need(hashlib.sha256(context_raw).hexdigest() == args.context_sha256, 'bound context bytes')
    _, digest = _load_plan(args.plan)
    need(digest == args.plan_sha256, 'bound plan bytes')
    report = Path(args.report)
    need(report.parent == A, 'report in charged static root')
    if args.run:
        need(args.acceptance is not None and args.acceptance_sha256 is not None, 'external plan acceptance')
        raw = Path(args.acceptance).read_bytes()
        need(hashlib.sha256(raw).hexdigest() == args.acceptance_sha256, 'bound acceptance bytes')
        outcome = run_campaign(args.plan,json.loads(context_raw),acceptance=json.loads(raw))
    else:
        outcome = check(args.plan,json.loads(context_raw))
    need(outcome.get('plan_sha256') == digest, 'caller plan identity retained')
    save(report,outcome)
    print(json.dumps(outcome,sort_keys=True))


if __name__ == '__main__':
    main()
