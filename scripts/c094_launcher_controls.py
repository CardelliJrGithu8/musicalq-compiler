import argparse
from copy import deepcopy
from hashlib import sha256
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import traceback


P = Path(__file__).resolve().parents[1]
SELF = P / 'scripts/c094_launcher_controls.py'
LAUNCHER = P / 'scripts/c094_native_launcher.py'
H, PD, A = (P / name for name in ('artifacts/development-C094', 'docs/development/C094',
                                 'artifacts/checkpoint-C094-01'))
INPUTS, FREEZE, REVIEW = H / 'INPUTS_01.json', PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md'
OUTPUT = H / 'controls'
INPUTS_SHA256 = 'f485b688c981e41b6d5f64ea69bddde0600564df92d04944bd7cff274c4b44ae'
PLAN = P / 'artifacts/checkpoint-C093-01/offline/NATIVE_PLAN_01.json'
PLAN_SHA256 = '2a5739d5267f4d194ed71d68f8f3fb3a3d3b388d927fd31a88aaa860db1ec5d2'
CAP = 2 * 1024**2


def need(condition, reason):
    if not condition:
        raise ValueError('C094 controls refused: ' + reason)


def raw(path):
    path = Path(path)
    need(path.is_absolute() and path.is_file() and path.stat().st_size <= CAP, 'small fixed physical input')
    for part in (path, *path.parents):
        need(not part.is_symlink() and not getattr(part.lstat(), 'st_file_attributes', 0) & 0x400,
             'no reparse input')
    with path.open('rb') as stream:
        value = stream.read(CAP + 1)
    need(len(value) <= CAP, 'actual bounded input')
    return value


def bound(path):
    return {'path': str(path), 'sha256': sha256(raw(path)).hexdigest()}


def authenticate(review_sha256):
    need(type(review_sha256) is str and re.fullmatch('[0-9a-f]{64}', review_sha256) is not None,
         'explicit accepted review SHA256')
    review, freeze = raw(REVIEW), raw(FREEZE)
    need(sha256(review).hexdigest() == review_sha256 and b'Status: C094_SOURCE_ACCEPTED' in review and
         sha256(freeze).hexdigest().encode() in review, 'accepted exact source freeze')
    frozen = json.loads(freeze)
    need(frozen['expected_launcher_controls'] == 3 and frozen['expected_offline_control_jobs'] == 1 and
         frozen['expected_native_parent_jobs'] == 1, 'three controls in one offline child')
    for path, field in ((SELF, 'controls_sha256'), (LAUNCHER, 'launcher_sha256'), (INPUTS, 'inputs_sha256')):
        need(frozen[field] == frozen['sources'].get(str(path)) == bound(path)['sha256'],
             'actual frozen control dependency ' + field)
    need(bound(INPUTS)['sha256'] == INPUTS_SHA256 and bound(PLAN)['sha256'] == PLAN_SHA256 and
         frozen['sources'].get(str(PLAN)) == PLAN_SHA256, 'fixed admitted intake and held plan')
    plan = json.loads(raw(PLAN))
    need(plan['schema'] == 'C093-held-native-plan-v1' and plan['jobs'][0]['kind'] == 'parser' and
         not A.exists() and not OUTPUT.exists(), 'before native-root creation and fresh control output')
    spec = importlib.util.spec_from_file_location('_c094_launcher_for_controls', LAUNCHER)
    need(spec is not None and spec.loader is not None and Path(spec.origin).resolve() == LAUNCHER,
         'normal fixed launcher definition origin')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module, plan, {'inputs': bound(INPUTS), 'source_freeze': bound(FREEZE),
                         'source_review': bound(REVIEW), 'launcher': bound(LAUNCHER),
                         'controls_source': bound(SELF), 'plan': bound(PLAN)}


def check(review_sha256):
    launcher, plan, bindings = authenticate(review_sha256)
    OUTPUT.mkdir()
    records = []
    error_text = None
    try:
        need(launcher.parent_deadline(100.0, 103.0) == 103.0, 'positive finite deadline baseline')
        error = None
        try:
            launcher.parent_deadline(100.0, 102.0)
        except TimeoutError as failure:
            error = str(failure)
        need(error == 'C094 no child time after two-second cleanup reserve', 'exact prelaunch no-time refusal')
        records.append({'label': 'no-child-time', 'cause': error, 'child_factory_calls': 0,
                        'synthetic_monotonic_now': 100.0, 'synthetic_parent_deadline': 102.0})

        job = plan['jobs'][0]
        result = {'exit_code': job['expected_exit_code'], 'timed_out': False, 'output_overflow': False,
                  'cleanup_verified': True, 'errors': [], 'stdout': bytes.fromhex(job['expected_stdout_hex']),
                  'stderr': b'', 'launch': {'argv': list(job['argv']), 'cwd': job['cwd'], 'shell': False,
                  'created': True, 'suspended_then_assigned': True, 'resumed': True, 'process_id': 1,
                  'explicit_inherited_handles': 3, 'job_active_process_limit': 1, 'job_kill_on_close': True,
                  'child_seconds': 5.0, 'cleanup_seconds': 2.0}}
        launcher.accept_process(result, job)
        failed_cleanup = deepcopy(result)
        failed_cleanup['cleanup_verified'] = False
        error = None
        try:
            launcher.accept_process(failed_cleanup, job)
        except ValueError as failure:
            error = str(failure)
        expected = 'C094 launcher refused: exact child status and verified cleanup: ' + job['label']
        need(error == expected and result['cleanup_verified'] is True, 'only cleanup flag changed and refused')
        records.append({'label': 'unverified-cleanup', 'cause': error, 'changed_field': 'cleanup_verified',
                        'baseline_value': True, 'changed_value': False, 'modeled_process_metadata_only': True,
                        'process_id_is_synthetic_not_native_evidence': True})

        attempts, process_records = [], []
        stdout = b'held-stdout'
        stderr = b'held-stderr'
        capture_job = deepcopy(job)
        capture_job['stdout_limit_bytes'] = 48
        capture_job['stderr_limit_bytes'] = 1024
        source = deepcopy(result)
        source.update(stdout=stdout, stderr=stderr)
        def write_raw(path, value, limit):
            name = 'stdout' if path == capture_job['captures']['stdout'] else 'stderr'
            attempts.append(name)
            if name == 'stdout':
                raise OSError('modeled stdout write failure')
            need(value == stderr and limit == 1024, 'stderr attempt after stdout failure')
            return {'modeled_retention_only': name, 'sha256': sha256(value).hexdigest()}
        def write_metadata(path, value):
            attempts.append('process')
            need(path == capture_job['captures']['process'], 'process attempt after both streams')
            process_records.append(value)
            return {'modeled_process_record_only': True}
        failure_report = None
        try:
            launcher.retain_capture(source, capture_job, write_raw, write_metadata)
        except launcher.NativeCampaignError as failure:
            failure_report = failure.report
        need(attempts == ['stdout', 'stderr', 'process'] and len(process_records) == 1 and
             type(failure_report) is dict and failure_report['process_binding'] == {'modeled_process_record_only': True},
             'retention failure still independently attempts other stream and process')
        capture = process_records[0]
        need(capture['streams']['stdout']['available'] is True and
             capture['streams']['stdout']['observed_bytes'] == len(stdout) and
             capture['streams']['stdout']['sha256'] == sha256(stdout).hexdigest() and
             capture['streams']['stderr']['binding'] == {'modeled_retention_only': 'stderr',
                                                        'sha256': sha256(stderr).hexdigest()} and
             len(failure_report['errors']) == 1 and 'modeled stdout write failure' in failure_report['errors'][0],
             'exact causal failed-write evidence and successful later attempts')
        records.append({'label': 'independent-capture-retention', 'attempt_order': attempts,
                        'cause': failure_report['errors'][0], 'retained_modeled_process_record': capture,
                        'modeled_bindings_are_not_physical_native_capture_files': True})
        need(len(records) == 3, 'exact frozen control inventory')
    except BaseException:
        error_text = traceback.format_exc()
    receipt = {'schema': 'C094-launcher-controls-v1',
               'status': 'C094_LAUNCHER_CONTROLS_PASS' if error_text is None else 'C094_LAUNCHER_CONTROLS_FAILED',
               **bindings, 'controls': len(records), 'records': records, 'action_error': error_text,
               'actual_host_processes': 0, 'generated_DSP_executions': 0, 'project_model_calls': 0,
               'native_capture_files_created': 0, 'modeled_seam_controls_only': True,
               'unchanged_retry_authorized': False, 'execution_authority': False}
    encoded = (json.dumps(receipt, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    need(len(encoded) <= CAP, 'bounded control receipt')
    with (OUTPUT / 'RECEIPT_01.json').open('xb') as output:
        need(output.write(encoded) == len(encoded), 'complete exclusive receipt')
    need(error_text is None, 'control failed with partial receipt retained')
    return receipt


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows controls child')
    report = check(args.source_review_sha256)
    print('C094 three launcher seam controls passed; zero actual host or DSP processes')


if __name__ == '__main__':
    main()
