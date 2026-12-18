"""C059 single-image event launcher. CHECK is the default; RUN is explicit.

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
HELPER = P / 'artifacts/development-C059/c059_context_01.py'
READER = P / 'scripts/c058_event_reader.py'
TRANSPORT = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts\c051_windows_job.py')
HOST = P / 'artifacts/build-C058-03/host.exe'
FIXTURE = P / 'artifacts/checkpoint-C058-03/cases/cases.json'
INPUT = FIXTURE.with_name('latched-events.bin')
HOST_SHA = '7a420ff580146bb7484b53771897dcf158ea6fd02594b46688e0322a476cfa7e'
TRANSPORT_SHA = '69821991acd62f05d4f610fa4afa9087ec10deee5403bf79af381e5ec45208e9'
READER_SHA = 'c68c65b60743d066ade30c7a71e5e5c769acf6672a7faf4a114d89eb6bbf7063'
FIXTURE_SHA = '919866fc48fc7ec83b0dfd72bbc1b09b91394963303174cd832137aa8a8b077c'
INPUT_SHA = '7c3f09937e4ad6a8fdd97fe439e078865139ef0ee1a8192156c0bf1a5a040632'
OBJECT_SHA = '90ade7d802b92a3d6a92bdb220210bd4862f275c1783dc528564312bf2ce8081'
EXPECTED_RESET = 1792907925
ENVIRONMENT = {'PATH': r'C:\Windows\System32', 'SystemRoot': r'C:\Windows'}
CAPS = {'processes': 1, 'calls': 64, 'requested_frames': 67,
        'expected_successful_frames': 39, 'stdout_bytes': 42008,
        'stderr_bytes': 4096, 'child_seconds': 5, 'cleanup_seconds': 2,
        'aggregate_seconds': 240}


def need(condition, message):
    if not condition:
        raise ValueError('C059 event launcher refused: ' + message)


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
    return {str(python), *[str(python.parent / name) for name in
            ('python313.dll', 'python3.dll', 'vcruntime140.dll')],
            *[str(python.parent / 'DLLs' / name) for name in ('_ctypes.pyd', 'libffi-8.dll')]}


def verify_pins(pins):
    need(type(pins) is dict and 1 <= len(pins) <= 512, 'bounded complete pin map')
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
    spec = importlib.util.spec_from_file_location(name, path)
    need(spec is not None and spec.loader is not None, 'module file origin')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    need(Path(module.__file__).resolve() == Path(path).resolve(), 'loaded module origin')
    return module


def usage_gate(context, now):
    need(type(now) is int, 'integer current wall clock')
    usage = context.get('usage')
    reasons = []
    need(type(usage) is dict and all(type(usage.get(key)) is int for key in
         ('remaining_percent', 'observed_at', 'reset')), 'root observed integer usage')
    if context.get('ordinary_usage_allowed') is not True:
        reasons.append('ordinary usage not allowed')
    if not 60 <= usage['remaining_percent'] <= 100:
        reasons.append('usage below60 or invalid')
    if usage['reset'] != EXPECTED_RESET or now >= usage['reset']:
        reasons.append('different or expired usage window')
    if not 0 <= now - usage['observed_at'] <= 300:
        reasons.append('stale or future usage observation')
    return {'eligible': not reasons, 'reasons': reasons, 'checked_at': now,
            'usage_age_seconds': now - usage['observed_at'], 'usage': usage}


def _load_plan(plan_path):
    path = Path(plan_path)
    canonical(str(path))
    raw = path.read_bytes()
    need(len(raw) <= 1024 * 1024, 'bounded plan bytes')
    return json.loads(raw), hashlib.sha256(raw).hexdigest()


def prepare(plan, context, *, helpers=None, wall_clock=time.time):
    """File-only admission. No input locks, process creation, or image loading."""
    need(type(plan) is dict and plan.get('schema') == 'C059-event-native-plan-v1', 'plan schema')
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
    role('host', HOST, HOST_SHA); role('input', INPUT, INPUT_SHA)
    fixture_path = role('fixture', FIXTURE, FIXTURE_SHA)
    reader_path = role('reader', READER, READER_SHA)
    role('transport', TRANSPORT, TRANSPORT_SHA)
    own = canonical(str(Path(__file__).absolute()))
    need(own in pins, 'executed launcher pinned')
    qualification_path = role('qualification')
    qualification = read(qualification_path)
    need(qualification.get('status') == 'C059_LAUNCHER_OFFLINE_QUALIFIED'
         and qualification.get('runtime_evidence') is False
         and qualification.get('native_execution_authorized') is False, 'offline qualification only')
    sources, runtime = qualification.get('source_hashes'), qualification.get('runtime_hashes')
    need(type(sources) is dict and sources and type(runtime) is dict
         and len(runtime) == len(runtime_paths())
         and {canonical(path) for path in runtime} == {canonical(path) for path in runtime_paths()},
         'complete source and exact interpreter/runtime closure')
    source_pins = {canonical(path): digest for path, digest in sources.items()}
    need(len(source_pins) == len(sources) and all(pins.get(key) == digest for key, digest in source_pins.items())
         and {own, canonical(helper_path), canonical(reader_path), canonical(str(TRANSPORT))} <= set(source_pins),
         'qualified production source closure')
    need(all(pins.get(canonical(path)) == digest for path, digest in runtime.items()),
         'qualified interpreter/runtime identities')
    for name in ('source_review', 'source_acceptance', 'offline_controls', 'data_review'):
        bound(qualification.get(name), 'launcher ' + name)
    admission = read(role('admission_receipt'))
    need(admission.get('status') == 'C059_EVENT_IMAGE_ADMITTED'
         and admission.get('runtime_evidence') is False
         and admission.get('native_execution_authorized') is False, 'offline event image admission')
    audit_sources = admission.get('source_hashes')
    need(type(audit_sources) is dict and audit_sources
         and all(pins.get(canonical(path)) == digest for path, digest in audit_sources.items()),
         'offline audit source closure')
    audit_pins = {canonical(path): digest for path, digest in audit_sources.items()}
    machine_source = P / 'scripts/c058_event_machine_audit_02.py'
    need(len(audit_pins) == len(audit_sources)
         and {canonical(str(machine_source)), canonical(str(P / 'scripts/c059_event_linked_audit.py'))}
         <= set(audit_pins), 'event machine and linked auditor source membership')
    admitted = admission.get('profile')
    need(type(admitted) is dict and admitted.get('name') == 'latched-events', 'one admitted event image')
    admitted_paths = {}
    for name in ('object', 'dll', 'machine_report', 'linked_report'):
        admitted_paths[name] = bound({'path': admitted.get(name + '_path'),
                                      'sha256': admitted.get(name + '_sha256')}, 'admitted ' + name)
    need(admitted['object_sha256'] == OBJECT_SHA, 'exact original C057 event object')
    machine, linked = read(admitted_paths['machine_report']), read(admitted_paths['linked_report'])
    need(machine.get('machine_admitted') is True and machine.get('finite_event_only') is True
         and machine.get('native_execution') is False and machine.get('runtime_evidence') is False
         and machine.get('object_sha256') == admitted['object_sha256'], 'finite event machine proof/object pair')
    need(linked.get('event_machine_admitted') is True and linked.get('finite_event_only') is True
         and linked.get('linked_image') is True and linked.get('native_execution') is False
         and linked.get('runtime_evidence') is False and linked.get('full_public_module_authority') is False
         and linked.get('whole_text_bound') is True
         and linked.get('machine_source_sha256') == audit_pins[canonical(str(machine_source))]
         and linked.get('object_sha256') == admitted['object_sha256']
         and linked.get('image_sha256') == admitted['dll_sha256'], 'finite linked proof/object/image pair')
    profile = plan.get('profile')
    need(type(profile) is dict and set(profile) == {'name', 'backend', 'argv'}
         and profile['name'] == 'latched-events' and profile['backend'] == 'native'
         and profile['argv'] == [plan['host'], admitted_paths['dll'], plan['input']],
         'one actual admitted host/image/input argv')
    need([Path(path).suffix.lower() for path in profile['argv']] == ['.exe', '.dll', '.bin'],
         'normal host three-path argument roles')
    fixture = read(fixture_path)
    need(fixture.get('expected_calls') == 64 and fixture.get('requested_frames') == 67
         and fixture.get('expected_frames') == 39 and fixture.get('expected_stdout_bytes') == 42008
         and fixture.get('input_sha256') == pins[canonical(plan['input'])]
         and fixture.get('native_execution') is False and fixture.get('runtime_evidence') is False,
         'unchanged literal fixture counts and authority')
    # Every physical source/runtime pin is checked before importing any project code.
    c = _module('c059_bound_context', helper_path) if helpers is None else helpers
    reader = _module('c059_bound_reader', reader_path)
    output = Path(c.NATIVE)
    owned = (output == P / 'artifacts/checkpoint-C059-native-01' if helpers is None
             else output.is_relative_to(P / 'artifacts/checkpoint-C059-01/offline-controls'))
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
    return {'status': 'C059_NATIVE_CHECK_ELIGIBLE' if gate['eligible'] else 'C059_NATIVE_DENIED',
            'eligible': gate['eligible'], 'reasons': gate['reasons'], 'resource': gate['resource'],
            'usage': gate['usage'], 'plan_sha256': digest, 'output_created': False,
            'native_executions': 0, 'runtime_evidence': False, 'native_execution_authorized': False,
            'simulated_helpers': helpers is not None}


def _acceptance(value, plan_sha256, qualification_sha256):
    need(type(value) is dict and value.get('status') == 'C059_NATIVE_PLAN_ACCEPTED'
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
    usage = usage_gate(context, int(wall_clock()))
    errors.extend(usage['reasons'])
    return {'eligible': not errors, 'reasons': errors, 'resource': resource, 'usage': usage}


def run_campaign(plan_path, context, *, acceptance, helpers=None, transport=None,
                 wall_clock=time.time, monotonic=time.monotonic):
    """One explicit bounded run. Injected dependencies can only yield model results."""
    deadline = monotonic() + CAPS['aggregate_seconds']
    plan, plan_digest = _load_plan(plan_path)
    need(helpers is None or transport is not None, 'injected helpers require injected modeled transport')
    initial = prepare(plan, context, helpers=helpers, wall_clock=wall_clock)
    _acceptance(acceptance, plan_digest, initial['qualification_sha256'])
    if not initial['eligible']:
        return {'status': 'C059_NATIVE_DENIED', 'reasons': initial['reasons'], 'resource': initial['resource'],
                'usage': initial['usage'], 'output_created': False, 'native_executions': 0,
                'runtime_evidence': False, 'native_execution_authorized': False}
    native = helpers is None and transport is None
    engine = _module('c059_frozen_transport', TRANSPORT) if transport is None else transport
    need(engine.CHILD_SECONDS == 5 and engine.CLEANUP_SECONDS == 2, 'frozen transport time bounds')
    c, reader, fixture = initial['helpers'], initial['reader'], initial['fixture']
    output = Path(initial['output_root'])
    need(not output.exists() and output.parent.is_dir(), 'unused native output root')
    output.mkdir(exist_ok=False)
    attempted = created = resumed = 0
    errors, protocol = [], None
    process = None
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
        except BaseException as error:
            save(output / 'transport-error.json', {'error': type(error).__name__ + ': ' + str(error),
                'returned_result': result is not None, 'process_record_saved': process is not None})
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
             and protocol.get('requested_frames') == 67 and protocol.get('successful_frames') == 39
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
    outcome = {'status': ('C059_EVENT_NATIVE_PASS' if native else 'C059_MODELED_TRANSPORT_PASS')
               if passed else 'C059_EVENT_CAMPAIGN_FAILED',
        'errors': errors, 'plan_sha256': plan_digest, 'attempted_processes': attempted,
        'native_processes_created': created if native else 0, 'native_executions': resumed if native else 0,
        'modeled_dependencies': not native, 'runtime_evidence': native and passed,
        'native_execution_authorized': False, 'partial_results_do_not_qualify': True,
        'verified_calls': 64 if passed else 0, 'verified_successful_frames': 39 if passed else 0,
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
    need(report.parent == P / 'artifacts/checkpoint-C059-01', 'report in charged static root')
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
