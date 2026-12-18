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
SELF = P / 'scripts/c093_validate_02.py'
PARENT = P / 'scripts/c093_validate.py'
PARENT_SHA = '7d1e952222421155f4b2f1b83ac394c4e8504f088192ea386cbb292756b15cbe'
PARENT_REVIEW_SHA = '3642afc42482bd0bb57c6684666e322e2878934c7cc781c8a4233d1e60246e0e'
H, PD = P / 'artifacts/development-C093/recovery-02', P / 'docs/development/C093/recovery-02'
FREEZE, REVIEW = PD / 'SOURCE_FREEZE_02.json', PD / 'SOURCE_REVIEW_02.md'


def need(ok, reason):
    if not ok:
        raise ValueError('C093 recovery02 refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'small metadata preallocation bound')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'small metadata actual bound')
    return json.loads(raw)


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def save(path, value):
    with Path(path).open('xb') as output:
        output.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows recovery runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent recovery acceptance')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    need('Status: C093_RECOVERY_SOURCE_ACCEPTED' in REVIEW.read_text(encoding='utf-8') and
         frozen['_freeze_sha256'] in REVIEW.read_text(encoding='utf-8') and
         frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['parent_runner_sha256'] == frozen['sources'].get(str(PARENT)) == sha(PARENT) == PARENT_SHA and
         frozen['parent_source_review_sha256'] == PARENT_REVIEW_SHA and
         frozen['remaining_percentage_floor'] is None and frozen['additional_capacity_reserved_bytes'] == 0,
         'same reviewed definitions/holds and separately accepted recovery freeze')
    spec = importlib.util.spec_from_file_location('_c093_original_for_recovery02', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9 and
         frozen['parent_source_freeze_sha256'] == inherited['frozen']['_freeze_sha256'],
         'all 639 original pins/nine tools and original source freeze preserved')
    need(frozen['parent_failed_attempt']['path'] == str(parent.H / 'VALIDATE_FAILED_01.json') and
         frozen['parent_root_exit']['path'] == str(parent.H / 'ROOT_EXIT_01.json') and
         all(frozen[name] is False for name in ('host_execution_authorized',
             'generated_DSP_execution_authorized', 'native_plan_execution_authorized',
             'old_campaign_replay_authorized', 'unchanged_retry_authorized')), 'exact preserved failure/offline authority')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context):
    parent, inherited, frozen = (context[name] for name in ('parent', 'inherited', 'frozen'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'],
         'unchanged recovery authority')
    old = parent.source_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous recovery closure')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'fresh recovery source/evidence ' + path)
    for name in ('parent_failed_attempt', 'parent_root_exit'):
        record = frozen[name]
        need(frozen['sources'].get(record['path']) == record['sha256'] == sha(record['path']),
             'exact conserved failed evidence ' + name)
    failed, exit_record = (read(frozen[name]['path']) for name in ('parent_failed_attempt', 'parent_root_exit'))
    need('absolute path artifacts' in failed['action_error'] and len(failed['postcheck_errors']) == 2 and
         {row['check'] for row in failed['postcheck_errors']} == {'usage', 'resources'} and
         exit_record['status'] == 'C093_OUTER_INTAKE_FAILED_BEFORE_CHILD' and
         exit_record['exit_code'] == 1 and exit_record['offline_children_created'] == 0 and
         failed['generated_DSP_executions'] == failed['host_executions'] == 0,
         'same zero-child argument-placement failure, no prior successful work replay')
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'preserved_failure': frozen['parent_failed_attempt'], 'old_campaigns_replayed': False,
            'freeze_sha256': frozen['_freeze_sha256']}


def resources(context, windows, job=None, include_git=False):
    parent, inherited = context['parent'], context['inherited']
    old = parent.resources(inherited, windows, job, include_git)
    context['job_api'].ordinary(SELF)
    total = old['output_total_bytes'] + SELF.stat().st_size
    errors = list(old['errors'])
    if total > parent.CAP:
        errors.append('C093 original and recovery shared output pool exceeds cap')
    return {'observed_at': int(time.time()), 'inherited_C093': old,
            'additional_operational_source': {'path': str(SELF), 'bytes': SELF.stat().st_size},
            'output_total_bytes': total, 'each_shared_pool_cap_bytes': parent.CAP,
            'required_c_bytes': parent.REQUIRED_C, 'required_d_bytes': parent.REQUIRED_D,
            'additional_capacity_reserved_bytes': 0, 'errors': errors,
            'recovery_journals_already_counted_under_original_H_and_PD': True}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'explicit absolute usage context before any attempt or provider creation')
    context = admission(args.source_review_sha256)
    parent, inherited, frozen, job_api, helper = (context[name] for name in
        ('parent', 'inherited', 'frozen', 'job_api', 'helper'))
    job_api.ordinary(args.usage_context)
    save(H / 'VALIDATE_ATTEMPT_02.json', {'runner': bound(SELF), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'original_producer': bound(PARENT),
         'original_source_review': bound(parent.REVIEW), 'usage_context': bound(args.usage_context),
         'preserved_failed_attempt': frozen['parent_failed_attempt'], 'unchanged_retry_authorized': False,
         'offline_jobs_planned': 1, 'host_executions': 0, 'generated_DSP_executions': 0})
    windows = usage = outcome = None
    error, checks, failures = None, {}, []
    source_provider = lambda: source_check(context)
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    try:
        source_provider()
        windows = job_api.Windows()
        usage = job_api.Usage(args.usage_context)
        usage.check()
        resource_provider('preflight')
        need(not parent.A.exists() and not parent.T.exists() and not parent.FUTURE.exists(),
             'original output/temp/future roots still absent after zero-child failure')
        parent.A.mkdir()
        parent.T.mkdir()
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'same pinned isolated Python')
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(PARENT), '--produce-offline', '--output', str(parent.A / 'offline'),
             '--source-review-sha256', PARENT_REVIEW_SHA],
            {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32',
             'TEMP': str(parent.T), 'TMP': str(parent.T)}, parent.A / 'offline-command-02',
            {'path': python, 'sha256': frozen['tools'][python]}, source_provider, resource_provider)
        admitted = parent.inspect_receipt(inherited)
        outcome = {'status': 'C093_HOST_FIXTURE_PLAN_RECOVERY_TESTS_PASS', **parent.COUNTS,
                   'admission': admitted, 'source_freeze_sha256': frozen['_freeze_sha256'],
                   'source_review_sha256': frozen['_review_sha256'], 'original_source_freeze': bound(parent.FREEZE),
                   'original_source_review': bound(parent.REVIEW), 'inputs': bound(parent.INPUTS),
                   'preserved_failed_attempt': frozen['parent_failed_attempt'],
                   'native_plan_execution_authorized': False, 'runtime_DSP_evidence': False,
                   'additional_capacity_reserved_bytes': 0}
    except BaseException:
        error = traceback.format_exc()
    finally:
        actions = [('sources', source_provider)]
        if usage is not None:
            actions.append(('usage', usage.check))
        else:
            failures.append({'check': 'usage', 'error': 'Actual usage context not initialized'})
        if windows is not None:
            actions.append(('resources', lambda: resource_provider('postflight')))
        else:
            failures.append({'check': 'resources', 'error': 'Windows resource provider not initialized'})
        for name, action in actions:
            try:
                checks[name] = action()
            except BaseException:
                failures.append({'check': name, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_02.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_02.json', {'action_error': error, 'postcheck_errors': failures,
             'unchanged_retry_authorized': False, 'host_executions': 0, 'generated_DSP_executions': 0})
        raise RuntimeError('C093 recovery02 failed; all evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_02.json')
    outcome['artifacts'] = {path.relative_to(parent.A).as_posix(): sha(path)
                            for path in parent.A.rglob('*') if path.is_file()}
    save(parent.A / 'RECEIPT_02.json', outcome)
    print('C093 recovery02 admitted retained host, three literal fixtures and six-image plan offline')


if __name__ == '__main__':
    main()
