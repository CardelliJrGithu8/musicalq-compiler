import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF, PARENT = P / 'scripts/c094_validate_03.py', P / 'scripts/c094_validate_02.py'
H, PD = P / 'artifacts/development-C094/recovery-03', P / 'docs/development/C094/recovery-03'
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_03.json', PD / 'SOURCE_REVIEW_03.md'
PARENT_SHA = '074e22dca090ae9b17848fb4b10c0b2a51ac5683105cefcebc4be9f7b6472d1b'
PARENT_REVIEW_SHA = '3661b40fa7e6c5505b8e1f7c61a345465a1f0b831cd4082391412e1c55386143'


def need(ok, reason):
    if not ok:
        raise ValueError('C094 intake recovery03 refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            value.update(block)
    return value.hexdigest()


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


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows intake recovery')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent intake recovery acceptance')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C094_INTAKE_RECOVERY_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['parent_runner_sha256'] == frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['parent_source_review_sha256'] == PARENT_REVIEW_SHA, 'fixed reviewed successor and parent')
    spec = importlib.util.spec_from_file_location('_c094_recovery02_for_intake03', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9 and
         frozen['parent_source_freeze_sha256'] == inherited['frozen']['_freeze_sha256'] and
         frozen['remaining_percentage_floor'] is None and frozen['additional_capacity_reserved_bytes'] == 0 and
         frozen['host_execution_authorized'] is True and frozen['generated_DSP_execution_authorized'] is True and
         frozen['expected_native_parent_jobs'] == 1 and frozen['expected_parser_children'] == 5 and
         frozen['expected_DSP_children'] == 6 and frozen['unchanged_retry_authorized'] is False and
         frozen['parent_main_replay_authorized'] is False, 'same749 pins/nine tools and first native phase only')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context):
    parent, inherited, frozen = (context[name] for name in ('parent', 'inherited', 'frozen'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'],
         'unchanged intake recovery authority')
    old = parent.source_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and re.fullmatch('[0-9a-f]{64}', digest) is not None and
             path.casefold() not in aliases, 'unambiguous intake source closure')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'fresh intake recovery source/evidence ' + path)
    failed = read(frozen['preserved_intake_failure']['path'])
    exit_record = read(frozen['preserved_root_exit']['path'])
    need('integer actual clock/reset fields' in failed['action_error'] and
         len(failed['postcheck_errors']) == 1 and failed['postcheck_errors'][0]['check'] == 'usage' and
         exit_record['status'] == 'C094_RECOVERY02_INTAKE_FAILED_BEFORE_CHILD' and
         exit_record['children_created'] == 0, 'same preserved zero-child usage-schema failure')
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'freeze_sha256': frozen['_freeze_sha256'], 'preserved_intake_failure': frozen['preserved_intake_failure'],
            'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    parent, inherited = context['parent'], context['inherited']
    old = parent.resources(inherited, windows, job, include_git)
    context['job_api'].ordinary(SELF)
    total = old['output_total_bytes'] + SELF.stat().st_size
    errors = list(old['errors'])
    if total > inherited['parent'].CAP:
        errors.append('C094 all original/recovery output exceeds original16MiB cap')
    return {'observed_at': int(time.time()), 'inherited_C094_recovery02': old,
            'additional_operational_source': {'path': str(SELF), 'bytes': SELF.stat().st_size},
            'output_total_bytes': total, 'output_cap_bytes': inherited['parent'].CAP,
            'required_c_bytes': old['required_c_bytes'], 'required_d_bytes': old['required_d_bytes'],
            'additional_capacity_reserved_bytes': 0, 'errors': errors}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute usage path before providers or attempt')
    record = read(args.usage_context)
    need(type(record) is dict and type(record.get('usage')) is dict and
         all(type(record['usage'].get(name)) is int for name in ('observed_at', 'reset')) and
         record['usage']['reset'] == record.get('expected_reset') == 1793293898 and
         record.get('ordinary_usage_allowed') is True and record.get('remaining_percentage_floor') is None,
         'actual integer clock/reset and ordinary permission before attempt')
    context = admission(args.source_review_sha256)
    parent, inherited, frozen, job_api, helper = (context[name] for name in
        ('parent', 'inherited', 'frozen', 'job_api', 'helper'))
    base, base_context = inherited['parent'], inherited['inherited']
    usage, windows = job_api.Usage(args.usage_context), job_api.Windows()
    usage.check()
    save(H / 'VALIDATE_ATTEMPT_03.json', {'runner': bound(SELF), 'native_child_definition': bound(PARENT),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'usage_context': bound(args.usage_context),
         'planned_target_counts': base.COUNTS, 'parent_main_replayed': False, 'unchanged_retry_authorized': False})
    error, failures, checks, outcome = None, [], {}, None
    source_provider = lambda: source_check(context)
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider()
        usage.check()
        actual_architecture = parent.architecture()
        resource_provider('preflight-03')
        existing = {str(path): sha(path) for path in parent.A.rglob('*') if path.is_file()}
        need(existing == inherited['frozen']['preserved_A_files'] and not list(parent.T.iterdir()),
             'same five-file pre-host failed output and unused temporary root')
        need(not (parent.H / 'NATIVE_CHILD_POSTCHECK_02.json').exists() and
             not (parent.H / 'NATIVE_CHILD_FAILED_02.json').exists() and
             not (parent.A / 'NATIVE_CHILD_RECEIPT_02.json').exists(), 'native phase02 never entered')
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'same pinned isolated Python')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(PARENT), '--native-child', '--usage-context', str(args.usage_context),
             '--source-review-sha256', PARENT_REVIEW_SHA],
            {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32', 'TEMP': str(parent.T),
             'TMP': str(parent.T), 'PROCESSOR_ARCHITECTURE': 'AMD64'}, parent.A / 'native-command-03',
            {'path': python, 'sha256': frozen['tools'][python]}, source_provider, resource_provider)
        child = read(parent.A / 'NATIVE_CHILD_RECEIPT_02.json')
        need(child['status'] == 'C094_RECOVERY_NATIVE_CHILD_PASS' and
             child['source_freeze_sha256'] == inherited['frozen']['_freeze_sha256'] and
             child['source_review_sha256'] == PARENT_REVIEW_SHA and
             child['plan'] == base_context['inputs']['roles']['c093_plan'], 'same reviewed native02 phase')
        verified = base.validate_campaign(base_context, child['campaign'])
        need(verified == child['actual_record_validation'], 'same actual raw-record admission')
        outcome = {'status': 'C094_LLVM_EVENT_NATIVE_INTAKE_RECOVERY_TESTS_PASS',
                   'native_child': bound(parent.A / 'NATIVE_CHILD_RECEIPT_02.json'), 'campaign': child['campaign'],
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'actual_record_validation': verified, 'actual_architecture': actual_architecture,
                   'parent_main_replayed': False, 'offline_control_replays': 0, 'old_campaign_replays': 0,
                   'fresh_compiler_or_object_emissions': 0, 'new_fixture_productions': 0, 'project_model_calls': 0,
                   'additional_capacity_reserved_bytes': 0, 'full_Legacy18_cells_complete': 0,
                   'legacy_command_helper_zero_DSP_field_is_not_transitive_runtime_accounting': True}
    except BaseException:
        error = traceback.format_exc()
    finally:
        for label, action in (('sources', source_provider), ('usage', usage.check),
                              ('resources', lambda: resource_provider('postflight-03'))):
            try:
                checks[label] = action()
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_03.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_03.json', {'action_error': error, 'postcheck_errors': failures,
             'actual_process_counts_must_be_read_from_retained_launch_records': True,
             'unchanged_retry_authorized': False})
        raise RuntimeError('C094 intake recovery03 failed; evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_03.json')
    outcome['artifacts'] = {path.relative_to(parent.A).as_posix(): sha(path)
                            for path in parent.A.rglob('*') if path.is_file()}
    save(parent.A / 'RECEIPT_03.json', outcome)
    print('C094 intake recovery03 passed first actual six-profile LLVM event validation')


if __name__ == '__main__':
    main()
