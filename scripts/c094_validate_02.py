import argparse
import ctypes
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF = P / 'scripts/c094_validate_02.py'
PARENT = P / 'scripts/c094_validate.py'
LAUNCHER = P / 'scripts/c094_native_launcher_02.py'
H, PD = P / 'artifacts/development-C094/recovery-02', P / 'docs/development/C094/recovery-02'
A, T = P / 'artifacts/checkpoint-C094-01', P / 'artifacts/temp-C094-01'
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_02.json', PD / 'SOURCE_REVIEW_02.md'
PARENT_SHA = 'fefb5e8ead8b5edab57cdadf8574950842e77a307c0cd4ae3870aa4cc00b0dec'
PARENT_REVIEW_SHA = 'd833deeb78e05fd8c6fccd4e212e28b25c740b9407215564b2ea024c1acbcdad'


def need(ok, reason):
    if not ok:
        raise ValueError('C094 recovery02 refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            digest.update(block)
    return digest.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'small metadata preallocation bound')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'small metadata actual bound')
    return json.loads(raw)


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode())


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def architecture():
    need(os.name == 'nt' and ctypes.sizeof(ctypes.c_void_p) == 8, '64-bit Windows Python')
    api = ctypes.WinDLL('kernel32.dll', use_last_error=True, winmode=0x800)
    api.GetNativeSystemInfo.argtypes = [ctypes.c_void_p]
    api.GetNativeSystemInfo.restype = None
    information = ctypes.create_string_buffer(64)
    api.GetNativeSystemInfo(information)
    native = struct.unpack_from('<H', information.raw)[0]
    need(native == 9, 'actual native PROCESSOR_ARCHITECTURE_AMD64')
    return {'GetNativeSystemInfo_processor_architecture': native, 'Python_pointer_bytes': 8,
            'explicit_child_PROCESSOR_ARCHITECTURE': 'AMD64'}


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows recovery runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent recovery source acceptance')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    need('Status: C094_RECOVERY_SOURCE_ACCEPTED' in REVIEW.read_text(encoding='utf-8') and
         frozen['_freeze_sha256'] in REVIEW.read_text(encoding='utf-8') and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['launcher_sha256'] == frozen['sources'].get(str(LAUNCHER)) == sha(LAUNCHER) and
         frozen['parent_runner_sha256'] == frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['parent_source_review_sha256'] == PARENT_REVIEW_SHA,
         'same held definitions and independently accepted additive recovery')
    parent = load(PARENT, '_c094_original_for_recovery02')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9 and
         frozen['parent_source_freeze_sha256'] == inherited['frozen']['_freeze_sha256'],
         'all 709 original source expectations and nine tools preserved')
    need(frozen['remaining_percentage_floor'] is None and frozen['additional_capacity_reserved_bytes'] == 0 and
         frozen['host_execution_authorized'] is True and frozen['generated_DSP_execution_authorized'] is True and
         frozen['native_execution_scope'] == 'first_five_parser_then_six_LLVM_event_DSP_children_once' and
         all(frozen[name] is False for name in ('offline_controls_replay_authorized', 'old_campaign_replay_authorized',
             'fresh_compiler_or_object_emission_authorized', 'new_fixture_production_authorized',
             'unchanged_retry_authorized')), 'exact changed-source first target execution authority')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context, full=True):
    parent, inherited, frozen = (context[name] for name in ('parent', 'inherited', 'frozen'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'],
         'unchanged additive recovery authority')
    old = parent.source_check(inherited) if full else parent.fast_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and re.fullmatch('[0-9a-f]{64}', digest) is not None and
             path.casefold() not in aliases, 'unambiguous additive recovery closure')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'fresh recovery source/evidence ' + path)
    failed = parent.read(frozen['preserved_native_failure']['path'])
    partial = failed['partial_native_report']
    need(partial['host_processes_created_observed'] == partial['DSP_children_created_observed'] == 0 and
         partial['completed_jobs'] == [] and partial['outer_input_lock_proof'] is None and
         partial['unreturned_child_work_may_be_unknown'] is False and
         partial['errors'][0]['stage'] == 'outer-input-locks' and
         'C051 transport requires Windows AMD64' in partial['errors'][0]['error'] and
         failed['postcheck_errors'] == [], 'same retained pre-host architecture failure')
    controls = parent.read(frozen['retained_controls']['path'])
    need(controls['status'] == 'C094_LAUNCHER_CONTROLS_PASS' and controls['action_error'] is None and
         controls['controls'] == 3 and controls['actual_host_processes'] == controls['generated_DSP_executions'] == 0,
         'same already completed offline control evidence reused without replay')
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'preserved_C094_files': len(frozen['preserved_files']),
            'freeze_sha256': frozen['_freeze_sha256'], 'full_history': full,
            'offline_control_replays': 0, 'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    parent, inherited = context['parent'], context['inherited']
    old = parent.resources(inherited, windows, job, include_git)
    operational = []
    for path in (SELF, LAUNCHER):
        context['job_api'].ordinary(path)
        operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = old['output_total_bytes'] + sum(row['bytes'] for row in operational)
    errors = list(old['errors'])
    if total > parent.CAP:
        errors.append('C094 original and recovery combined output exceeds original 16MiB cap')
    return {'observed_at': int(time.time()), 'inherited_C094': old, 'additional_operational_sources': operational,
            'output_total_bytes': total, 'output_cap_bytes': parent.CAP,
            'required_c_bytes': parent.REQUIRED_C, 'required_d_bytes': parent.REQUIRED_D,
            'additional_capacity_reserved_bytes': 0, 'errors': errors,
            'recovery_journals_and_captures_already_counted_in_original_pools': True}


def native_child(context, usage_path):
    parent, inherited, frozen, job_api = (context[name] for name in ('parent', 'inherited', 'frozen', 'job_api'))
    actual_architecture = architecture()
    windows, usage = job_api.Windows(), job_api.Usage(usage_path)
    modules = {name: parent.load(Path(inherited['inputs']['roles'][name]['path']), '_c094_recovery_real_' + name)
               for name in ('launcher', 'transport', 'reader')}
    native = load(LAUNCHER, '_c094_additive_native_orchestrator02')
    def guard(label, full):
        need(type(label) is str and re.fullmatch('[A-Za-z0-9_-]{1,100}', label), 'unique safe guard label')
        first = usage.check()
        source = source_check(context, full)
        sample = resources(context, windows, include_git=full)
        final = usage.check()
        path = H / (('full-' if full else 'gate-') + label + '.json')
        save(path, {'sources': source, 'resources': sample, 'usage_before': first, 'usage_after': final,
             'full_history': full, 'held_plan_sha256': parent.PLAN_SHA})
        need(not sample['errors'], '; '.join(sample['errors']))
        return {'label': label, 'record': bound(path), 'usage_age_seconds': final['age_seconds'],
                'full_history': full, 'resource_errors': []}
    error, failures, checks, result, partial = None, [], {}, None, None
    try:
        result = native.run(inherited['plan'], modules['launcher'], modules['transport'], modules['reader'],
                            lambda label: guard(label, False), lambda label: guard(label, True))
        verified = parent.validate_campaign(inherited, result)
    except BaseException as caught:
        error, partial = traceback.format_exc(), getattr(caught, 'report', None)
    finally:
        for label, action in (('sources', lambda: source_check(context)), ('usage', usage.check),
                              ('resources', lambda: resources(context, windows, include_git=True))):
            try:
                checks[label] = action()
                if label == 'resources':
                    need(not checks[label]['errors'], '; '.join(checks[label]['errors']))
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'NATIVE_CHILD_POSTCHECK_02.json', {'action_error': error, 'errors': failures, 'checks': checks,
             'partial_native_report': partial, 'actual_architecture': actual_architecture})
    if error or failures:
        save(H / 'NATIVE_CHILD_FAILED_02.json', {'action_error': error, 'postcheck_errors': failures,
             'partial_native_report': partial, 'actual_process_counts_must_be_read_from_retained_launch_records': True,
             'unchanged_retry_authorized': False})
        raise RuntimeError('C094 recovery02 native child failed; partial evidence retained')
    save(A / 'NATIVE_CHILD_RECEIPT_02.json', {'status': 'C094_RECOVERY_NATIVE_CHILD_PASS', 'campaign': result,
         'actual_record_validation': verified, 'source_freeze_sha256': frozen['_freeze_sha256'],
         'source_review_sha256': frozen['_review_sha256'], 'plan': inherited['inputs']['roles']['c093_plan'],
         'postcheck': bound(H / 'NATIVE_CHILD_POSTCHECK_02.json'), 'actual_architecture': actual_architecture,
         'legacy_command_helper_zero_DSP_field_is_not_transitive_runtime_accounting': True})
    print('C094 recovery02: five actual parser checks and six finite DSP profiles matched')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--native-child', action='store_true')
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute usage context before provider/attempt creation')
    context = admission(args.source_review_sha256)
    if args.native_child:
        native_child(context, args.usage_context)
        return
    parent, inherited, frozen, job_api, helper = (context[name] for name in
        ('parent', 'inherited', 'frozen', 'job_api', 'helper'))
    save(H / 'VALIDATE_ATTEMPT_02.json', {'runner': bound(SELF), 'launcher': bound(LAUNCHER),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'usage_context': bound(args.usage_context),
         'planned_target_counts': parent.COUNTS, 'offline_control_replays': 0, 'unchanged_retry_authorized': False})
    windows = usage = outcome = None
    error, failures, checks = None, [], {}
    source_provider = lambda: source_check(context)
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider()
        windows, usage = job_api.Windows(), job_api.Usage(args.usage_context)
        usage.check()
        actual_architecture = architecture()
        resource_provider('preflight-02')
        existing = {str(path): sha(path) for path in A.rglob('*') if path.is_file()}
        need(existing == frozen['preserved_A_files'] and not list(T.iterdir()),
             'exact pre-host failed output and empty retained temporary root')
        need(not list((A / 'parser').iterdir()) and not list((A / 'dsp').iterdir()) and
             {str(path) for path in (A / 'metadata').iterdir()} == {str(A / 'metadata/FAILED_01.json')},
             'exact first-use native capture namespaces')
        recheck = parent.read(frozen['retained_plan_recheck']['path'])
        need(recheck['status'] == 'C094_PRELAUNCH_HELD_PLAN_RECHECK_PASS' and
             recheck['plan'] == inherited['inputs']['roles']['c093_plan'] and
             recheck['source_freeze_sha256'] == inherited['frozen']['_freeze_sha256'] and
             recheck['source_review_sha256'] == PARENT_REVIEW_SHA,
             'same precreation held-plan reconstruction, no replay')
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'same pinned isolated Python')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(SELF), '--native-child', '--usage-context', str(args.usage_context),
             '--source-review-sha256', frozen['_review_sha256']],
            {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32', 'TEMP': str(T), 'TMP': str(T),
             'PROCESSOR_ARCHITECTURE': 'AMD64'}, A / 'native-command-02',
            {'path': python, 'sha256': frozen['tools'][python]}, source_provider, resource_provider)
        child = read(A / 'NATIVE_CHILD_RECEIPT_02.json')
        need(child['status'] == 'C094_RECOVERY_NATIVE_CHILD_PASS' and
             child['source_freeze_sha256'] == frozen['_freeze_sha256'] and
             child['source_review_sha256'] == frozen['_review_sha256'] and
             child['plan'] == inherited['inputs']['roles']['c093_plan'], 'same accepted recovery native child')
        verified = parent.validate_campaign(inherited, child['campaign'])
        need(verified == child['actual_record_validation'], 'same actual raw-record admission')
        outcome = {'status': 'C094_LLVM_EVENT_NATIVE_RECOVERY_TESTS_PASS',
                   'native_child': bound(A / 'NATIVE_CHILD_RECEIPT_02.json'), 'campaign': child['campaign'],
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'actual_record_validation': verified, 'actual_architecture': actual_architecture,
                   'offline_controls_reused': frozen['retained_controls'], 'offline_control_replays': 0,
                   'fresh_compiler_or_object_emissions': 0, 'new_fixture_productions': 0, 'project_model_calls': 0,
                   'old_campaign_replays': 0, 'additional_capacity_reserved_bytes': 0,
                   'runtime_scope': 'six_finite_LLVM_event_profiles_only', 'full_Legacy18_cells_complete': 0,
                   'legacy_command_helper_zero_DSP_field_is_not_transitive_runtime_accounting': True}
    except BaseException:
        error = traceback.format_exc()
    finally:
        actions = [('sources', source_provider)]
        if usage is not None:
            actions.append(('usage', usage.check))
        else:
            failures.append({'check': 'usage', 'error': 'Actual usage context not initialized'})
        if windows is not None:
            actions.append(('resources', lambda: resource_provider('postflight-02')))
        else:
            failures.append({'check': 'resources', 'error': 'Windows resource provider not initialized'})
        for label, action in actions:
            try:
                checks[label] = action()
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_02.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_02.json', {'action_error': error, 'postcheck_errors': failures,
             'actual_process_counts_must_be_read_from_retained_launch_records': True,
             'unchanged_retry_authorized': False})
        raise RuntimeError('C094 recovery02 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_02.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_02.json', outcome)
    print('C094 recovery02 passed six finite LLVM event profiles; original failure preserved')


if __name__ == '__main__':
    main()
