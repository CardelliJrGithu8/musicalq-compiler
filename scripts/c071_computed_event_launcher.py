"""C071 single-image Computed event launcher. CHECK is default; RUN is explicit.

No project module, Win32 API, image, or transport is loaded on import. Source and
runtime pins precede lazy helper/reader imports. Injected dependencies always
produce modeled evidence, even when their returned launch counters say otherwise.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import ntpath
from pathlib import Path
import sys
import time

P = Path(__file__).absolute().parent.parent
HELPER = P / 'artifacts/development-C071/c071_context_02.py'
POLICY = P / 'scripts/c062_usage_policy.py'
POLICY_SHA = '07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'
MACHINE_SOURCE = P / 'docs/development/C069/source-snapshot/c069_computed_event_audit.py'
MACHINE_SOURCE_SHA = 'fa99f870d92b91a00af358d0154b1c7812491a81abe96bb9a02bc8710635ac7f'
LINKED_SOURCE = P / 'docs/development/C070/source-snapshot/c070_computed_event_linked_audit.py'
LINKED_SOURCE_SHA = '90edd7408908f351499a88685fae1e3a916b7b7e02eaa99c0726e5ab9dd2ae87'
READER = P / 'scripts/c058_event_reader.py'
TRANSPORT = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts\c051_windows_job.py')
HOST = P / 'artifacts/build-C058-03/host.exe'
DLL = P / 'artifacts/checkpoint-C070-01/image/wrapper.dll'
DLL_SHA = '96471d1949ece756fcac15d2cd57e40720b4671f5ecba6f3d6b2c93a6914d7da'
OBJECT = P / 'artifacts/checkpoint-C069-01/positive/original.obj'
FIXTURE = P / 'artifacts/checkpoint-C070-01/cases/cases.json'
INPUT = FIXTURE.with_name('computed-events.bin')
HOST_SHA = '7a420ff580146bb7484b53771897dcf158ea6fd02594b46688e0322a476cfa7e'
TRANSPORT_SHA = '69821991acd62f05d4f610fa4afa9087ec10deee5403bf79af381e5ec45208e9'
READER_SHA = 'c68c65b60743d066ade30c7a71e5e5c769acf6672a7faf4a114d89eb6bbf7063'
FIXTURE_SHA = '7a2815bf6a3d57d4d6d5e15c9ade4682f2629c251c58d6c4616049ca4f1eecd7'
INPUT_SHA = '3a1b323e8358b5d80c70b3a6f4ebb4767eaa6e05d993d6000c9c2a62895bb5b3'
OBJECT_SHA = 'ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
SOURCE_SHA = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
PUBLIC_LAYOUT = {'bytes':44,'quiet_offset':16,'parameter_offset':20,'report_offset':28,
                 'fingerprint':12575451,'protected_backing_bytes':48}
PRIVATE_CONTEXT = {'bytes':48,'saved_mode_offset':24,'mode_offset':28,'report_offset':32,
                   'ordinary_frame':120,'ordinary_context_offset':64,'event_frame':152,'event_context_offset':96}
EXPECTED_RESET = 1793135604
ENVIRONMENT = {'PATH': r'C:\Windows\System32', 'SystemRoot': r'C:\Windows'}
CAPS = {'processes': 1, 'calls': 64, 'requested_frames': 62,
        'expected_successful_frames': 35, 'stdout_bytes': 42008,
        'stderr_bytes': 4096, 'child_seconds': 5, 'cleanup_seconds': 2,
        'aggregate_seconds': 240}


def need(condition, message):
    if not condition:
        raise ValueError('C071 event launcher refused: ' + message)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def canonical(path):
    need(type(path) is str and ntpath.isabs(path) and not any(c in path for c in '\0"\r\n')
         and '..' not in Path(path).parts, 'absolute plain path')
    return ntpath.normcase(ntpath.normpath(path))


def save(path, value):
    with Path(path).open('x', encoding='utf-8', newline='\n') as stream:
        json.dump(value, stream, indent=2, sort_keys=True)
        stream.write('\n')


def read(path):
    return json.loads(Path(path).read_bytes())


def runtime_paths():
    python = Path(sys.executable)
    # The qualification's core-runtime role is exactly these four identities.
    # Root's full frozen/plan pin map also retains the broader Python closure.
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
        need(target.is_file() and not target.is_symlink(), 'regular pinned file ' + path)
        need(sha(target) == digest, 'physical pin changed ' + path)
        normalized[name] = digest
    return normalized


def _module(name, path):
    need(sys.dont_write_bytecode, 'Python -B required before lazy project imports')
    spec = importlib.util.spec_from_file_location(name, path)
    need(spec is not None and spec.loader is not None and spec.origin is not None
         and Path(spec.origin).resolve() == Path(path).resolve(), 'module file origin')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    need(Path(module.__file__).resolve() == Path(path).resolve(), 'loaded module origin')
    return module


def usage_gate(context, now):
    need(sha(POLICY) == POLICY_SHA, 'current shared usage policy physical pin')
    policy = _module('c071_frozen_usage_policy', POLICY)
    result = policy.assess(context, now=now, expected_reset=EXPECTED_RESET)
    need(result.get('policy_id') == 'explicituser20261019no_percent_floor'
         and result.get('remaining_percentage_minimum') is None
         and result.get('grants_execution_authority') is False, 'shared no-floor policy identity')
    return result


def _load_plan(plan_path):
    path = Path(plan_path)
    canonical(str(path))
    raw = path.read_bytes()
    need(len(raw) <= 1024 * 1024, 'bounded plan bytes')
    return json.loads(raw), hashlib.sha256(raw).hexdigest()


def prepare(plan, context, *, helpers=None, wall_clock=time.time):
    """File-only admission. No input locks, process creation, or image loading."""
    need(type(plan) is dict and plan.get('schema') == 'C071-computed-event-native-plan-v1', 'plan schema')
    need(plan.get('limits') == CAPS and plan.get('environment') == ENVIRONMENT,
         'exact reviewed workload and process bounds')
    need(plan.get('expected_reset') == EXPECTED_RESET and plan.get('runtime_requested') is True,
         'explicit fixed-window native plan')
    pins = verify_pins(plan.get('pins'))

    def role(name, fixed=None, digest=None):
        path = plan.get(name)
        key = canonical(path)
        need(key in pins, 'pinned role ' + name)
        need(fixed is None or key == canonical(str(fixed)), 'exact role origin ' + name)
        need(digest is None or pins[key] == digest, 'exact role digest ' + name)
        return path

    def bound(record, label):
        need(type(record) is dict and set(record) == {'path', 'sha256'}, 'bound ' + label)
        need(pins.get(canonical(record['path'])) == record['sha256'], 'identity ' + label)
        return record['path']

    helper_path = role('helper', HELPER)
    policy_path = role('usage_policy', POLICY, POLICY_SHA)
    role('host', HOST, HOST_SHA); role('input', INPUT, INPUT_SHA)
    fixture_path = role('fixture', FIXTURE, FIXTURE_SHA)
    reader_path = role('reader', READER, READER_SHA)
    role('transport', TRANSPORT, TRANSPORT_SHA)
    own = canonical(str(Path(__file__).absolute()))
    need(own in pins, 'executed launcher pinned')
    qualification_path = role('qualification')
    qualification = read(qualification_path)
    need(qualification.get('status') == 'C071_LAUNCHER_OFFLINE_QUALIFIED'
         and qualification.get('runtime_evidence') is False
         and qualification.get('native_execution_authorized') is False, 'offline qualification only')
    sources, runtime = qualification.get('source_hashes'), qualification.get('runtime_hashes')
    need(type(sources) is dict and sources and type(runtime) is dict
         and len(runtime) == len(runtime_paths())
         and {canonical(path) for path in runtime} == {canonical(path) for path in runtime_paths()},
         'complete source and exact four-file core interpreter/runtime role')
    source_pins = {canonical(path): digest for path, digest in sources.items()}
    need(len(source_pins) == len(sources) and all(pins.get(key) == digest for key, digest in source_pins.items())
         and {own, canonical(helper_path), canonical(reader_path), canonical(str(TRANSPORT)), canonical(policy_path)}
         <= set(source_pins),
         'qualified production source closure')
    need(all(pins.get(canonical(path)) == digest for path, digest in runtime.items()),
         'qualified interpreter/runtime identities')
    for name in ('source_review', 'source_acceptance', 'offline_controls', 'data_review'):
        bound(qualification.get(name), 'launcher ' + name)
    admission = read(role('admission_receipt'))
    need(admission.get('status') == 'C071_COMPUTED_EVENT_IMAGE_ADMITTED'
         and admission.get('runtime_evidence') is False
         and admission.get('native_execution_authorized') is False, 'offline event image admission')
    audit_sources = admission.get('source_hashes')
    need(type(audit_sources) is dict and audit_sources
         and all(pins.get(canonical(path)) == digest for path, digest in audit_sources.items()),
         'offline audit source closure')
    audit_pins = {canonical(path): digest for path, digest in audit_sources.items()}
    machine_source = MACHINE_SOURCE
    need(len(audit_pins) == len(audit_sources)
         and {canonical(str(machine_source)), canonical(str(LINKED_SOURCE))}
         <= set(audit_pins)
         and audit_pins[canonical(str(machine_source))] == MACHINE_SOURCE_SHA
         and audit_pins[canonical(str(LINKED_SOURCE))] == LINKED_SOURCE_SHA,
         'exact Computed event machine and linked auditor source membership')
    admitted = admission.get('profile')
    need(type(admitted) is dict and admitted.get('name') == 'computed-events', 'one admitted event image')
    admitted_paths = {}
    for name in ('object', 'dll', 'machine_report', 'linked_report'):
        admitted_paths[name] = bound({'path': admitted.get(name + '_path'),
                                      'sha256': admitted.get(name + '_sha256')}, 'admitted ' + name)
    need(admitted['object_sha256'] == OBJECT_SHA
         and canonical(admitted_paths['object']) == canonical(str(OBJECT)), 'exact original C069 Computed event object')
    need(admitted['dll_sha256'] == DLL_SHA
         and canonical(admitted_paths['dll']) == canonical(str(DLL))
         and Path(admitted_paths['dll']).stat().st_size == 5632, 'exact admitted Computed image')
    machine, linked = read(admitted_paths['machine_report']), read(admitted_paths['linked_report'])
    need(machine.get('machine_admitted') is True and machine.get('finite_event_only') is True
         and machine.get('finite_computed_only') is True and machine.get('finite_raw_word_only') is True
         and machine.get('source_sha256') == SOURCE_SHA
         and machine.get('native_execution') is False and machine.get('runtime_evidence') is False
         and machine.get('linked_image') is False and machine.get('full_public_module_authority') is False
         and machine.get('public_layout') == PUBLIC_LAYOUT and machine.get('private_context') == PRIVATE_CONTEXT
         and machine.get('object_sha256') == admitted['object_sha256'], 'finite event machine proof/object pair')
    need(linked.get('event_machine_admitted') is True and linked.get('finite_event_only') is True
         and linked.get('finite_computed_only') is True and linked.get('finite_raw_word_only') is True
         and linked.get('source_sha256') == SOURCE_SHA
         and linked.get('linked_image') is True and linked.get('native_execution') is False
         and linked.get('runtime_evidence') is False and linked.get('full_public_module_authority') is False
         and linked.get('whole_text_bound') is True
         and linked.get('text_bound_bytes') == 3555 and linked.get('text_fixups') == 0
         and linked.get('public_layout') == PUBLIC_LAYOUT and linked.get('private_context') == PRIVATE_CONTEXT
         and linked.get('machine_source_sha256') == audit_pins[canonical(str(machine_source))]
         and linked.get('object_sha256') == admitted['object_sha256']
         and linked.get('image_sha256') == admitted['dll_sha256'], 'finite linked proof/object/image pair')
    profile = plan.get('profile')
    need(type(profile) is dict and set(profile) == {'name', 'backend', 'argv'}
         and profile['name'] == 'computed-events' and profile['backend'] == 'native'
         and profile['argv'] == [plan['host'], admitted_paths['dll'], plan['input']],
         'one actual admitted host/image/input argv')
    need([Path(path).suffix.lower() for path in profile['argv']] == ['.exe', '.dll', '.bin'],
         'normal host three-path argument roles')
    fixture = read(fixture_path)
    need(fixture.get('expected_calls') == 64 and fixture.get('requested_frames') == 62
         and fixture.get('expected_frames') == 35 and fixture.get('expected_stdout_bytes') == 42008
         and fixture.get('input_bytes') == 22296
         and fixture.get('expected_check_words') == [1,0,64,87,164,62,50,1023]
         and fixture.get('source_sha256') == SOURCE_SHA
         and fixture.get('semantic_profile') == 'C070-ComputedBody-raw-u32-computed-true-completion'
         and (fixture.get('public_state_bytes'),fixture.get('backing_state_bytes'),fixture.get('fingerprint'))
             == (44,48,12575451)
         and fixture.get('input_sha256') == pins[canonical(plan['input'])]
         and fixture.get('native_execution') is False and fixture.get('runtime_evidence') is False,
         'unchanged literal fixture counts and authority')
    # Every physical source/runtime pin is checked before importing any project code.
    c = _module('c071_bound_context', helper_path) if helpers is None else helpers
    reader = _module('c071_bound_reader', reader_path)
    output = Path(c.NATIVE)
    owned = (output == P / 'artifacts/checkpoint-C071-native-01' if helpers is None
             else output.is_relative_to(P / 'artifacts/checkpoint-C071-01/offline-controls'))
    need(canonical(str(c.P)) == canonical(str(P))
         and canonical(plan.get('output_root')) == canonical(str(output))
         and owned, 'separate charged native output root')
    errors, resource = [], None
    try:
        c.guard()
    except BaseException as error:
        errors.append('guard: ' + type(error).__name__ + ': ' + str(error))
    try:
        resource = c.resource()
        need(type(resource) is dict and resource.get('resources_eligible') is True, 'current additive resources')
    except BaseException as error:
        errors.append('resource: ' + type(error).__name__ + ': ' + str(error))
    usage = usage_gate(context, int(wall_clock()))
    errors.extend(usage['reasons'])
    return {'eligible': not errors, 'reasons': errors, 'resource': resource, 'usage': usage,
            'pins': pins, 'fixture': fixture, 'reader': reader, 'helpers': c,
            'qualification_sha256': pins[canonical(qualification_path)],
            'argv': profile['argv'], 'output_root': plan['output_root'],
            'injected_helpers': helpers is not None, 'native_execution_authorized': False}


def check(plan_path, context, *, helpers=None, wall_clock=time.time):
    plan, digest = _load_plan(plan_path)
    gate = prepare(plan, context, helpers=helpers, wall_clock=wall_clock)
    return {'status': 'C071_NATIVE_CHECK_ELIGIBLE' if gate['eligible'] else 'C071_NATIVE_DENIED',
            'eligible': gate['eligible'], 'reasons': gate['reasons'], 'resource': gate['resource'],
            'usage': gate['usage'], 'plan_sha256': digest, 'output_created': False,
            'native_executions': 0, 'runtime_evidence': False, 'native_execution_authorized': False,
            'simulated_helpers': helpers is not None}


def _acceptance(value, plan_sha256, qualification_sha256):
    need(type(value) is dict and value.get('status') == 'C071_NATIVE_PLAN_ACCEPTED'
         and value.get('plan_sha256') == plan_sha256
         and value.get('launcher_sha256') == sha(__file__)
         and value.get('qualification_sha256') == qualification_sha256
         and value.get('native_execution_authorized') is False, 'external exact plan review acceptance')


def _snapshot(c, context, wall_clock):
    errors, resource = [], None
    try:
        c.guard()
    except BaseException as error:
        errors.append('guard: ' + type(error).__name__ + ': ' + str(error))
    try:
        resource = c.resource()  # Real helper samples actual disks and all retained scopes.
        need(type(resource) is dict and resource.get('resources_eligible') is True, 'current additive resources')
    except BaseException as error:
        errors.append('resource: ' + type(error).__name__ + ': ' + str(error))
    usage = None
    try:
        usage = usage_gate(context, int(wall_clock()))
        errors.extend(usage['reasons'])
    except BaseException as error:
        errors.append('usage: ' + type(error).__name__ + ': ' + str(error))
    return {'eligible': not errors, 'reasons': errors, 'resource': resource, 'usage': usage}


def run_campaign(plan_path, context, *, acceptance, helpers=None, transport=None,
                 wall_clock=time.time, monotonic=time.monotonic):
    """One explicit bounded run. Injected dependencies can only yield model results."""
    deadline = monotonic() + CAPS['aggregate_seconds']
    plan, plan_digest = _load_plan(plan_path)
    need((helpers is None) == (transport is None), 'modeled run requires both injected helper and transport')
    initial = prepare(plan, context, helpers=helpers, wall_clock=wall_clock)
    _acceptance(acceptance, plan_digest, initial['qualification_sha256'])
    if not initial['eligible']:
        return {'status': 'C071_NATIVE_DENIED', 'reasons': initial['reasons'], 'resource': initial['resource'],
                'usage': initial['usage'], 'output_created': False, 'native_executions': 0,
                'runtime_evidence': False, 'native_execution_authorized': False}
    native = helpers is None and transport is None
    engine = _module('c071_frozen_transport', TRANSPORT) if transport is None else transport
    need(engine.CHILD_SECONDS == 5 and engine.CLEANUP_SECONDS == 2, 'frozen transport time bounds')
    c, reader, fixture = initial['helpers'], initial['reader'], initial['fixture']
    output = Path(initial['output_root'])
    need(not output.exists() and output.parent.is_dir(), 'unused native output root')
    output.mkdir(exist_ok=False)
    attempted = created = resumed = 0
    errors, protocol = [], None
    process = None
    process_record_saved = False
    try:
        save(output / 'ENTRY.json', {'plan_sha256': plan_digest, 'mode': 'native' if native else 'modeled',
             'usage': context, 'limits': CAPS, 'native_execution_authorized': False})
        save(output / 'resource-initial.json', {key: initial[key] for key in ('eligible', 'reasons', 'resource', 'usage')})
        before = _snapshot(c, context, wall_clock)
        save(output / 'resource-before.json', before)
        need(before['eligible'], 'pre-child gates ' + repr(before['reasons']))
        need(monotonic() < deadline - CAPS['cleanup_seconds'], 'aggregate budget before locks')
        result = None
        try:
            with engine.locked_inputs({path: initial['pins'][canonical(path)] for path in initial['argv']}):
                verify_pins(plan['pins'])
                fresh = usage_gate(context, int(wall_clock()))
                need(fresh['eligible'], 'fresh usage immediately before creation')
                need(monotonic() < deadline - CAPS['cleanup_seconds'], 'aggregate budget before creation')
                attempted += 1
                result = engine.run_child(initial['argv'], str(output), ENVIRONMENT,
                    CAPS['stdout_bytes'], CAPS['stderr_bytes'],
                    min(monotonic() + CAPS['child_seconds'], deadline - CAPS['cleanup_seconds']))
                need(type(result) is dict, 'transport result object')
                launch = result.get('launch', {})
                created += int(launch.get('created') is True)
                resumed += int(launch.get('resumed') is True)
                rawout, rawerr = result.get('stdout'), result.get('stderr')
                need(type(rawout) is bytes and type(rawerr) is bytes, 'raw byte transport capture')
                # Persist raw prefixes and the complete non-stream process record before
                # any outcome validation and before exiting input locks.
                with (output / 'stdout.bin').open('xb') as stream:
                    stream.write(rawout[:CAPS['stdout_bytes']])
                with (output / 'stderr.bin').open('xb') as stream:
                    stream.write(rawerr[:CAPS['stderr_bytes']])
                process = {key: value for key, value in result.items() if key not in ('stdout', 'stderr')}
                process.update({'stdout_bytes_returned': len(rawout), 'stderr_bytes_returned': len(rawerr),
                    'stdout_sha256': sha(output / 'stdout.bin'), 'stderr_sha256': sha(output / 'stderr.bin'),
                    'modeled_dependencies': not native, 'argv': initial['argv']})
                save(output / 'process.json', process)
                process_record_saved = True
        except BaseException as error:
            save(output / 'transport-error.json', {'error': type(error).__name__ + ': ' + str(error),
                'returned_result': result is not None, 'process_record_saved': process_record_saved})
            raise
        need(len(rawout) <= CAPS['stdout_bytes'] and len(rawerr) <= CAPS['stderr_bytes'],
             'bounded returned capture; prefixes retained')
        need(not rawerr, 'empty host stderr')
        need(result.get('errors') == [] and result.get('cleanup_verified') is True
             and result.get('timed_out') is False and result.get('output_overflow') is False
             and type(result.get('exit_code')) is int and result['exit_code'] == 0,
             'successful bounded process and verified cleanup')
        need(launch.get('created') is True and launch.get('resumed') is True
             and launch.get('suspended_then_assigned') is True
             and type(launch.get('process_id')) is int and launch['process_id'] > 0
             and launch.get('child_seconds') == 5 and launch.get('cleanup_seconds') == 2
             and launch.get('job_active_process_limit') == 1 and launch.get('job_kill_on_close') is True
             and launch.get('explicit_inherited_handles') == 3 and launch.get('shell') is False,
             'exact contained launch lifecycle')
        protocol = reader.inspect_stdout(rawout, fixture)
        need(protocol.get('status') == 'C058_ALL_RAW_WORDS_MATCH' and protocol.get('calls') == 64
             and protocol.get('requested_frames') == 62 and protocol.get('successful_frames') == 35
             and protocol.get('compared_record_words') == 10496
             and set(protocol.get('operation_counts', {})) == {str(op) for op in range(10)},
             'all raw words and ten exports observed')
        save(output / 'protocol.json', protocol)
        need(monotonic() <= deadline, 'aggregate deadline after child')
    except BaseException as error:
        errors.append(type(error).__name__ + ': ' + str(error))
    finally:
        # Both snapshots are attempted even when capture, locks, or parsing fail.
        for name in ('resource-after.json', 'resource-final.json'):
            try:
                snapshot = _snapshot(c, context, wall_clock)
                save(output / name, snapshot)
                need(snapshot['eligible'], name + ' ' + repr(snapshot['reasons']))
                verify_pins(plan['pins'])
                need(sha(plan_path) == plan_digest, 'plan unchanged through campaign')
                need(monotonic() <= deadline, 'aggregate deadline including final verification')
            except BaseException as error:
                errors.append(type(error).__name__ + ': ' + str(error))
    passed = not errors and protocol is not None
    outcome = {'status': ('C071_COMPUTED_EVENT_NATIVE_PASS' if native else 'C071_MODELED_TRANSPORT_PASS')
               if passed else 'C071_COMPUTED_EVENT_CAMPAIGN_FAILED',
        'errors': errors, 'plan_sha256': plan_digest, 'attempted_processes': attempted,
        'native_processes_created': created if native else 0, 'native_executions': resumed if native else 0,
        'modeled_dependencies': not native, 'runtime_evidence': native and passed,
        'native_execution_authorized': False, 'partial_results_do_not_qualify': True,
        'verified_calls': 64 if passed else 0, 'verified_successful_frames': 35 if passed else 0,
        'compared_record_words': 10496 if passed else 0}
    save(output / 'OUTCOME.json', outcome)
    return outcome


def main():
    need(sys.flags.ignore_environment == 1 and sys.flags.dont_write_bytecode
         and sys.flags.optimize == 0, 'pinned Python -E -B without optimization')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('plan'); parser.add_argument('plan_sha256')
    parser.add_argument('context'); parser.add_argument('context_sha256'); parser.add_argument('report')
    parser.add_argument('--run', action='store_true')
    parser.add_argument('--acceptance'); parser.add_argument('--acceptance-sha256')
    args = parser.parse_args()
    context_raw = Path(args.context).read_bytes()
    need(hashlib.sha256(context_raw).hexdigest() == args.context_sha256, 'caller bound context bytes')
    context = json.loads(context_raw)
    plan, plan_digest = _load_plan(args.plan)
    need(plan_digest == args.plan_sha256, 'caller bound plan bytes')
    report = Path(args.report)
    canonical(str(report))
    need(report.parent == P / 'artifacts/checkpoint-C071-01', 'report in charged static root')
    if args.run:
        need(args.acceptance is not None and args.acceptance_sha256 is not None, 'external acceptance arguments')
        acceptance_raw = Path(args.acceptance).read_bytes()
        need(hashlib.sha256(acceptance_raw).hexdigest() == args.acceptance_sha256,
             'caller bound external plan acceptance bytes')
        acceptance = json.loads(acceptance_raw)
        need(acceptance.get('plan_sha256') == args.plan_sha256, 'caller and acceptance bind same plan bytes')
        outcome = run_campaign(args.plan, context, acceptance=acceptance)
    else:
        outcome = check(args.plan, context)
    need(outcome.get('plan_sha256', args.plan_sha256) == args.plan_sha256, 'caller plan identity retained')
    save(report, outcome)
    print(json.dumps(outcome, sort_keys=True))


if __name__ == '__main__':
    main()
