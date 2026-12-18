import argparse
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import sys
import time
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF, LAUNCHER = P / 'scripts/c094_validate.py', P / 'scripts/c094_native_launcher.py'
CONTROLS = P / 'scripts/c094_launcher_controls.py'
PARENT, HELPER = P / 'scripts/c093_validate_02.py', P / 'scripts/c086_bounded_command.py'
H, PD, A, T = (P / name for name in ('artifacts/development-C094', 'docs/development/C094',
                                    'artifacts/checkpoint-C094-01', 'artifacts/temp-C094-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = '2f5d204a055fb502026339e9a73975cb7f0c01de6743b4db047a20fb3eec36ee'
HELPER_SHA = 'e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8'
INPUTS_SHA = 'f485b688c981e41b6d5f64ea69bddde0600564df92d04944bd7cff274c4b44ae'
PLAN_SHA = '2a5739d5267f4d194ed71d68f8f3fb3a3d3b388d927fd31a88aaa860db1ec5d2'
REQUIRED_C, REQUIRED_D = 97715328957, 4 * 1024**3
CAP, TEMP_CAP = 16 * 1024**2, 1024**2
COUNTS = {'parser_processes': 5, 'DSP_processes': 6, 'host_processes': 11,
          'requests': 252, 'requested_frames': 180, 'successful_frames': 60,
          'finite_event_records': 162, 'response_words': 2103984, 'compared_record_words': 2103948}


def need(ok, reason):
    if not ok:
        raise ValueError('C094 validation refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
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


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent source acceptance')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C094_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'accepted exact integrated freeze')
    for name, path in (('runner', SELF), ('launcher', LAUNCHER), ('controls', CONTROLS),
                       ('inputs', INPUTS), ('command_helper', HELPER)):
        need(frozen[name + '_sha256'] == frozen['sources'].get(str(path)) == sha(path),
             'fixed current definition ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(HELPER) == HELPER_SHA and sha(INPUTS) == INPUTS_SHA, 'exact held parent/helper/intake')
    for name, value in COUNTS.items():
        need(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == value,
             'fixed expected finite count ' + name)
    need(frozen['expected_launcher_controls'] == 3 and frozen['expected_offline_control_jobs'] == 1 and
         frozen['expected_native_parent_jobs'] == 1, 'one fresh three-control command plus one native parent')
    need(frozen['host_execution_authorized'] is True and frozen['generated_DSP_execution_authorized'] is True and
         frozen['native_execution_scope'] == 'five_parser_then_six_LLVM_event_DSP_children_once' and
         frozen['remaining_percentage_floor'] is None and
         all(frozen[name] is False for name in ('old_campaign_replay_authorized',
             'fresh_compiler_or_object_emission_authorized', 'new_fixture_production_authorized',
             'unchanged_retry_authorized')), 'exact finite execution authority with no replay')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C094-inputs-v1' and inputs['status'] == 'C094_BOUNDED_NATIVE_INPUTS_READY' and
         inputs['parent_commit'] == '2f419f5d8333082dfa4503a008ceeacaecb1e8ed' and
         inputs['required_free_c_bytes'] == REQUIRED_C and inputs['required_free_d_bytes'] == REQUIRED_D and
         inputs['remaining_percentage_floor'] is None, 'same held intake and resource declaration')
    parent = load(PARENT, '_c093_recovery_for_c094')
    inherited = parent.admission(inputs['roles']['c093_source_review']['sha256'])
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9,
         'unchanged 652-source parent and nine tools')
    plan = read(inputs['roles']['c093_plan']['path'])
    need(sha(inputs['roles']['c093_plan']['path']) == inputs['roles']['c093_plan']['sha256'] == PLAN_SHA and
         inputs['outer_input_pins'] == plan['outer_input_pins'] and len(inputs['outer_input_pins']) == 15 and
         inputs['selected_consumed_pins'] == plan['selected_consumed_pins'] and
         len(inputs['selected_consumed_pins']) == 67 and plan['future_output_root'] == str(A),
         'unchanged exact held plan, fifteen locks and sixty-seven consumed files')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs, 'plan': plan,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    old = parent.source_check(inherited)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) and
             path.casefold() not in aliases, 'unambiguous extended source map')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'fresh current source/proof ' + path)
    for record in inputs['roles'].values():
        context['q'].authenticated(record)
    closed = context['q'].closed_trees(context['job_api'], inputs['closed_trees'],
        tuple(P / name for name in ('artifacts/development-C093', 'docs/development/C093',
                                    'artifacts/checkpoint-C093-01', 'artifacts/temp-C093-01')))
    need(closed == {'files_hashed': 84, 'bytes_hashed': 8901814}, 'complete C093 seal')
    checkpoint, post = (read(inputs['roles'][name]['path']) for name in
                         ('c093_checkpoint', 'c093_checkpoint_postcheck'))
    need(checkpoint['commit'] == post['commit'] == inputs['parent_commit'] and post['status'] == 'PASS' and
         checkpoint['host_executions'] == checkpoint['generated_DSP_executions'] == 0 and
         checkpoint['initial_failed_attempt_preserved'] is True, 'accepted parent checkpoint and failed evidence')
    for role, marker in (('c093_actual_cases', 'C093_ACTUAL_CASE_DATA_ACCEPTED'),
                         ('c093_actual_plan', 'C093_ACTUAL_PLAN_DATA_ACCEPTED')):
        need('Status: ' + marker in Path(inputs['roles'][role]['path']).read_text(encoding='utf-8'),
             'accepted independent retained actual data ' + role)
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'closed_C093': closed, 'inputs': bound(INPUTS), 'freeze_sha256': frozen['_freeze_sha256'],
            'old_campaigns_replayed': False}


def fast_check(context):
    frozen, inherited = context['frozen'], context['inherited']
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'],
         'fresh current authority during native window')
    pins = dict(context['inputs']['selected_consumed_pins'])
    pins.update({path: digest for path, digest in frozen['sources'].items()
                 if path not in inherited['frozen']['sources']})
    for path, digest in pins.items():
        context['job_api'].ordinary(path)
        need(sha(path) == digest, 'fresh selected native admission/source file ' + path)
    return {'selected_consumed_files': 67, 'union_current_files_hashed': len(pins),
            'complete_history_checked_in_enclosing_full_guards': True,
            'same_handle_outer_input_hashes_owned_by_launcher': True,
            'source_freeze_sha256': frozen['_freeze_sha256'], 'plan_sha256': PLAN_SHA}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    api = context['job_api']
    output = [api.inventory(root, True) for root in (H, PD, A)]
    temporary = api.inventory(T)
    operational = []
    for path in (SELF, LAUNCHER, CONTROLS):
        api.ordinary(path)
        operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    errors, actual = list(old['errors']), old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'unique inherited resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry')
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C094 free disk below inherited holds plus new capture/temp capacity')
    if actual['memory']['available_commit_bytes'] < 4 * 1024**3:
        errors.append('C094 available commit below parent Job capacity')
    if total > CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C094 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C094 nested stream exceeds observed per-file cap')
    return {'observed_at': int(time.time()), 'inherited_C093': old, 'output': output,
            'operational_sources': operational, 'output_total_bytes': total, 'temporary': temporary,
            'output_cap_bytes': CAP, 'temporary_cap_bytes': TEMP_CAP, 'required_c_bytes': REQUIRED_C,
            'required_d_bytes': REQUIRED_D, 'new_build_capacity_bytes': 0, 'errors': errors,
            'parent_job_memory_bytes': 4 * 1024**3, 'parent_job_configured_process_limit': 16,
            'inner_job_active_process_limit': 1, 'disk_and_nested_file_caps_are_polled_observations': True}


def plan_recheck(context):
    need(not A.exists(), 'held plan reconstruction before native output creation')
    roles = context['inputs']['roles']
    module = load(Path(roles['c093_plan_source']['path']), '_held_c093_plan_for_c094')
    original_inputs = read(roles['c093_inputs']['path'])
    fixtures = read(roles['c093_fixture_receipt']['path'])
    report = module.admit_plan(context['plan'], original_inputs, fixtures, A)
    need(report['status'] == 'C093_OFFLINE_NATIVE_PLAN_ADMITTED' and report['jobs'] == 11 and
         report['outer_input_locks'] == 15, 'exact retained offline plan reconstruction')
    path = H / 'HELD_PLAN_RECHECK_01.json'
    save(path, {'status': 'C094_PRELAUNCH_HELD_PLAN_RECHECK_PASS', 'plan': roles['c093_plan'],
         'inputs': bound(INPUTS), 'source_freeze_sha256': context['frozen']['_freeze_sha256'],
         'source_review_sha256': context['frozen']['_review_sha256'], 'original_offline_admission': report,
         'C094_finite_execution_authority_separate_from_C093': True})
    return bound(path)


def validate_campaign(context, result):
    need(type(result) is dict and result.get('status') == 'C094_NATIVE_CAMPAIGN_PASS' and
         result['errors'] == [] and result['retention_failures'] == [] and
         result['unreturned_child_work_may_be_unknown'] is False, 'complete retained successful campaign')
    expected = {'host_processes_created_observed': 11, 'DSP_children_created_observed': 6,
                'host_executions': 11, 'generated_DSP_executions': 6,
                'parser_jobs_completed': 5, 'DSP_jobs_completed': 6, 'finite_expected_requests': 252,
                'finite_expected_requested_frames': 180, 'finite_expected_successful_frames': 60,
                'finite_expected_event_records': 162}
    for name, value in expected.items():
        need(type(result.get(name)) is int and result[name] == value, 'actual campaign count ' + name)
    need(result['actual_native_process_evidence'] is True and result['runtime_DSP_evidence'] is True and
         all(result[name] is False for name in ('execution_authority', 'full_public_module_authority',
             'external_alias_safety', 'reader_origin_fields_rewritten')), 'finite runtime and retained authority limits')
    for name, limit in (('execution_seconds', 90), ('DSP_subset_seconds', 45)):
        need(type(result.get(name)) in (int, float) and math.isfinite(result[name]) and
             0 <= result[name] <= limit, 'actual finite elapsed bound ' + name)
    jobs = context['plan']['jobs']
    rows = result['completed_jobs']
    need(type(rows) is list and len(rows) == 11 and
         [(row['label'], row['kind']) for row in rows] == [(job['label'], job['kind']) for job in jobs],
         'exact retained five-parser/six-DSP order')
    observed = {'requests': 0, 'requested_frames': 0, 'finite_event_records': 0,
                'response_words': 0, 'compared_record_words': 0}
    pids = set()
    for row, job in zip(rows, jobs):
        expected_path = A / 'metadata' / ('inspection-' + job['label'] + '.json')
        need(row['inspection'] == bound(expected_path), 'exact actual inspection binding')
        inspection = read(expected_path)
        need(inspection['actual_native_process_evidence'] is True and
             inspection['generated_DSP_executed'] is (job['kind'] == 'dsp') and
             inspection['reader_origin_fields_rewritten'] is False and inspection['execution_authority'] is False,
             'separate actual inspection provenance')
        captured = inspection['actual_process_capture']
        for name in ('stdout', 'stderr', 'process'):
            need(captured[name] == bound(Path(job['captures'][name])), 'same actual raw/process capture ' + name)
        process = read(job['captures']['process'])['process']
        launch = process['launch']
        pid = launch['process_id']
        need(type(pid) is int and pid > 0 and launch['argv'] == job['argv'] and
             launch['explicit_inherited_handles'] == 3 and launch['created'] is True and
             launch['suspended_then_assigned'] is True and launch['resumed'] is True and
             process['exit_code'] == job['expected_exit_code'] and process['cleanup_verified'] is True and
             process['timed_out'] is False and process['output_overflow'] is False and process['errors'] == [],
             'actual fixed process and cleanup evidence')
        pids.add(pid)
        if job['kind'] == 'dsp':
            reader = inspection['reader']
            need(reader['status'] == 'C072_MODELED_RAW_WORDS_MATCH' and reader['native_execution'] is False and
                 reader['runtime_evidence'] is False and reader['modeled_only'] is True and
                 reader['execution_authority'] is False, 'unchanged reader origin and all-word match')
            for name, key in (('requests', 'modeled_calls'), ('requested_frames', 'modeled_requested_frames'),
                              ('finite_event_records', 'modeled_event_records'),
                              ('compared_record_words', 'modeled_compared_record_words')):
                observed[name] += reader[key]
            observed['response_words'] += Path(job['captures']['stdout']).stat().st_size // 4
    need(all(observed[name] == COUNTS[name] for name in observed), 'derived actual count and word totals')
    need(result['outcome_record'] == bound(A / 'metadata/OUTCOME_01.json'), 'retained final outcome')
    return {'status': 'C094_ACTUAL_NATIVE_RECORDS_MATCH', **COUNTS, 'observed_counts': observed,
            'distinct_process_ids_observed': len(pids), 'plan_sha256': PLAN_SHA,
            'actual_native_process_evidence': True, 'runtime_DSP_evidence': True,
            'full_Legacy18_cells_complete': 0}


def native_child(context, usage_path, recheck_sha):
    need(re.fullmatch('[0-9a-f]{64}', recheck_sha or '') is not None and
         sha(H / 'HELD_PLAN_RECHECK_01.json') == recheck_sha, 'exact precreation plan recheck')
    recheck = read(H / 'HELD_PLAN_RECHECK_01.json')
    need(recheck['status'] == 'C094_PRELAUNCH_HELD_PLAN_RECHECK_PASS' and
         recheck['plan'] == context['inputs']['roles']['c093_plan'] and recheck['inputs'] == bound(INPUTS) and
         recheck['source_freeze_sha256'] == context['frozen']['_freeze_sha256'] and
         recheck['source_review_sha256'] == context['frozen']['_review_sha256'], 'same C094 execution authority')
    job_api = context['job_api']
    windows = job_api.Windows()
    usage = job_api.Usage(usage_path)
    roles = context['inputs']['roles']
    modules = {}
    for name in ('launcher', 'transport', 'reader'):
        need(sha(roles[name]['path']) == roles[name]['sha256'], 'fixed real native helper definition ' + name)
        modules[name] = load(Path(roles[name]['path']), '_c094_real_' + name)
    native = load(LAUNCHER, '_c094_native_orchestrator')
    def guard(label, full):
        need(type(label) is str and re.fullmatch('[A-Za-z0-9_-]{1,100}', label), 'unique safe guard label')
        first = usage.check()
        source = source_check(context) if full else fast_check(context)
        sample = resources(context, windows, include_git=full)
        final = usage.check()
        path = H / (('full-' if full else 'gate-') + label + '.json')
        save(path, {'sources': source, 'resources': sample, 'usage_before': first, 'usage_after': final,
             'full_history': full, 'native_plan_sha256': PLAN_SHA})
        need(not sample['errors'], '; '.join(sample['errors']))
        return {'label': label, 'record': bound(path), 'usage_age_seconds': final['age_seconds'],
                'full_history': full, 'resource_errors': []}
    error, failures, checks, result, partial = None, [], {}, None, None
    try:
        result = native.run(context['plan'], modules['launcher'], modules['transport'], modules['reader'],
                            lambda label: guard(label, False), lambda label: guard(label, True))
        verified = validate_campaign(context, result)
    except BaseException as caught:
        error = traceback.format_exc()
        partial = getattr(caught, 'report', None)
    finally:
        for label, action in (('sources', lambda: source_check(context)), ('usage', usage.check),
                              ('resources', lambda: resources(context, windows, include_git=True))):
            try:
                checks[label] = action()
                if label == 'resources':
                    need(not checks[label]['errors'], '; '.join(checks[label]['errors']))
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'NATIVE_CHILD_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks,
             'partial_native_report': partial})
    if error or failures:
        save(H / 'NATIVE_CHILD_FAILED_01.json', {'action_error': error, 'postcheck_errors': failures,
             'partial_native_report': partial,
             'actual_process_counts_must_be_read_from_retained_launch_records': True,
             'unchanged_retry_authorized': False})
        raise RuntimeError('C094 native child failed; partial evidence retained')
    save(A / 'NATIVE_CHILD_RECEIPT_01.json', {'status': 'C094_NATIVE_CHILD_PASS', 'campaign': result,
         'actual_record_validation': verified,
         'inputs': bound(INPUTS), 'plan': roles['c093_plan'],
         'source_freeze_sha256': context['frozen']['_freeze_sha256'],
         'source_review_sha256': context['frozen']['_review_sha256'],
         'plan_recheck_sha256': recheck_sha, 'postcheck': bound(H / 'NATIVE_CHILD_POSTCHECK_01.json'),
         'legacy_command_helper_zero_DSP_field_is_not_transitive_runtime_accounting': True})
    print('C094 native campaign complete: five parser checks, six DSP children; finite evidence only')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--native-child', action='store_true')
    parser.add_argument('--plan-recheck-sha256')
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute usage context before provider/attempt creation')
    context = admission(args.source_review_sha256)
    if args.native_child:
        native_child(context, args.usage_context, args.plan_recheck_sha256)
        return
    need(args.plan_recheck_sha256 is None, 'only native child consumes precreation plan certificate')
    job_api, helper, frozen = (context[name] for name in ('job_api', 'helper', 'frozen'))
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'launcher': bound(LAUNCHER),
         'inputs': bound(INPUTS), 'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW),
         'usage_context': bound(args.usage_context), 'planned_counts': COUNTS, 'unchanged_retry_authorized': False})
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
        windows = job_api.Windows()
        usage = job_api.Usage(args.usage_context)
        usage.check()
        resource_provider('preflight')
        need(not A.exists() and not T.exists(), 'fresh native output/temporary roots')
        T.mkdir()
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'pinned parent Python')
        environment = {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32', 'TEMP': str(T), 'TMP': str(T)}
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(CONTROLS), '--source-review-sha256', frozen['_review_sha256']],
            environment, H / 'controls-command', {'path': python, 'sha256': frozen['tools'][python]},
            source_provider, resource_provider)
        controls_path = H / 'controls/RECEIPT_01.json'
        controls = read(controls_path)
        need(controls['status'] == 'C094_LAUNCHER_CONTROLS_PASS' and type(controls['controls']) is int and
             controls['controls'] == 3 and controls['action_error'] is None and
             [row['label'] for row in controls['records']] ==
             ['no-child-time', 'unverified-cleanup', 'independent-capture-retention'] and
             controls['actual_host_processes'] == controls['generated_DSP_executions'] ==
             controls['project_model_calls'] == 0, 'three fresh offline controls without native processes')
        for name, path in (('inputs', INPUTS), ('source_freeze', FREEZE), ('source_review', REVIEW),
                           ('launcher', LAUNCHER), ('controls_source', CONTROLS)):
            need(controls[name] == bound(path), 'same actual control input/definition ' + name)
        need(controls['plan'] == context['inputs']['roles']['c093_plan'] and
             controls['modeled_seam_controls_only'] is True and controls['execution_authority'] is False and
             controls['native_capture_files_created'] == 0, 'bounded modeled control origin and exact held plan')
        recheck = plan_recheck(context)
        A.mkdir()
        helper.command(job_api, windows, usage,
            [python, '-I', '-E', '-B', str(SELF), '--native-child', '--usage-context', str(args.usage_context),
             '--source-review-sha256', frozen['_review_sha256'], '--plan-recheck-sha256', recheck['sha256']],
            environment,
            A / 'native-command', {'path': python, 'sha256': frozen['tools'][python]},
            source_provider, resource_provider)
        child = read(A / 'NATIVE_CHILD_RECEIPT_01.json')
        need(child['status'] == 'C094_NATIVE_CHILD_PASS' and child['inputs'] == bound(INPUTS) and
             child['source_freeze_sha256'] == frozen['_freeze_sha256'] and
             child['source_review_sha256'] == frozen['_review_sha256'] and
             child['plan_recheck_sha256'] == recheck['sha256'] and
             child['plan'] == context['inputs']['roles']['c093_plan'], 'same successful reviewed native child')
        verified = validate_campaign(context, child['campaign'])
        need(verified == child['actual_record_validation'], 'same derived actual process/word admission')
        outcome = {'status': 'C094_LLVM_EVENT_NATIVE_TESTS_PASS', 'native_child': bound(A / 'NATIVE_CHILD_RECEIPT_01.json'),
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'inputs': bound(INPUTS), 'plan_recheck': recheck,
                   'offline_controls': bound(controls_path), 'actual_record_validation': verified,
                   'campaign': child['campaign'], 'fresh_compiler_or_object_emissions': 0,
                   'new_fixture_productions': 0, 'project_model_calls': 0, 'old_campaign_replays': 0,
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
            actions.append(('resources', lambda: resource_provider('postflight')))
        else:
            failures.append({'check': 'resources', 'error': 'Windows resource provider not initialized'})
        for label, action in actions:
            try:
                checks[label] = action()
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_01.json', {'action_error': error, 'postcheck_errors': failures,
             'actual_process_counts_must_be_read_from_retained_launch_records': True,
             'unchanged_retry_authorized': False})
        raise RuntimeError('C094 failed; partial native evidence retained, no unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C094 LLVM event native validation passed for six finite profiles')


if __name__ == '__main__':
    main()
