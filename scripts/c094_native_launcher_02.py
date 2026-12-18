from pathlib import Path
from hashlib import sha256
import json
import math
import re
import time
import traceback


PLAN_SHA256 = '2a5739d5267f4d194ed71d68f8f3fb3a3d3b388d927fd31a88aaa860db1ec5d2'
ENVIRONMENT = {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32'}
METADATA_CAP = 1048576
FAILURE_RESERVE = 16384
CAPS = {'parser_jobs': 5, 'dsp_jobs': 6, 'jobs': 11, 'child_seconds': 5,
        'cleanup_seconds': 2, 'aggregate_seconds': 90, 'dsp_aggregate_seconds': 45,
        'parser_stdout_bytes': 48, 'dsp_stdout_bytes': 2097152, 'stderr_bytes': 1024,
        'outer_input_locks': 15, 'transport_input_lock_limit': 16}


class NativeCampaignError(RuntimeError):
    def __init__(self, report):
        super().__init__('C094 native campaign failed; retained evidence forbids unchanged retry')
        self.report = report


def need(condition, reason):
    if not condition:
        raise ValueError('C094 launcher refused: ' + reason)


def _ordinary(path):
    path = Path(path)
    need(path.is_absolute() and not any(c in str(path) for c in '\0"\r\n'), 'ordinary absolute path')
    for item in (path, *path.parents):
        if item.exists():
            info = item.lstat()
            need(not item.is_symlink() and not getattr(info, 'st_file_attributes', 0) & 0x400,
                 'no reparse path')
    return path


def _read(path, maximum=2097152):
    path = _ordinary(path)
    need(path.is_file() and path.stat().st_size <= maximum, 'bounded regular file')
    with path.open('rb') as stream:
        raw = stream.read(maximum + 1)
    need(len(raw) <= maximum, 'actual read bound')
    return raw


def _bound(path):
    return {'path': str(path), 'sha256': sha256(_read(path)).hexdigest()}


def parent_deadline(now, aggregate_deadline, dsp_deadline=None):
    values = [now, aggregate_deadline] + ([] if dsp_deadline is None else [dsp_deadline])
    need(all(type(v) in (int, float) and math.isfinite(v) for v in values), 'finite monotonic times')
    end = aggregate_deadline if dsp_deadline is None else min(aggregate_deadline, dsp_deadline)
    if now >= end - 2:
        raise TimeoutError('C094 no child time after two-second cleanup reserve')
    return end


def retain_capture(result, job, write_raw, write_metadata, *, adapter_error=None):
    errors, streams = [], {}
    available = type(result) is dict
    for name, limit in (('stdout', job['stdout_limit_bytes']), ('stderr', job['stderr_limit_bytes'])):
        value = result.get(name) if available else None
        valid = type(value) is bytes
        raw = value[:limit] if valid else b''
        streams[name] = {'available': valid, 'observed_bytes': len(value) if valid else None,
                         'retained_bytes': len(raw), 'sha256': sha256(raw).hexdigest()}
        if not valid or len(value) > limit:
            errors.append(name + ' capture unavailable or outside cap')
        try:
            streams[name]['binding'] = write_raw(job['captures'][name], raw, limit)
        except BaseException as error:
            errors.append(name + ' retention: ' + type(error).__name__ + ': ' + str(error)[:512])
    process = {k: v for k, v in result.items() if k not in ('stdout', 'stderr')} if available else {}
    record = {'schema': 'C094-actual-child-capture-v1', 'label': job['label'], 'kind': job['kind'],
              'result_available': available, 'streams': streams, 'process': process,
              'retention_errors': list(errors), 'adapter_error': adapter_error,
              'reader_origin_fields_rewritten': False}
    try:
        process_binding = write_metadata(job['captures']['process'], record)
    except BaseException as error:
        errors.append('process retention: ' + type(error).__name__ + ': ' + str(error)[:512])
        process_binding = None
    if errors:
        raise NativeCampaignError({'label': job['label'], 'capture': record,
                                   'process_binding': process_binding, 'errors': errors})
    return {'label': job['label'], 'stdout': streams['stdout']['binding'],
            'stderr': streams['stderr']['binding'], 'process': process_binding}


def accept_process(result, job):
    need(type(result) is dict and type(result.get('exit_code')) is int
         and result['exit_code'] == job['expected_exit_code']
         and result.get('timed_out') is False and result.get('output_overflow') is False
         and result.get('cleanup_verified') is True and result.get('errors') == [],
         'exact child status and verified cleanup: ' + job['label'])
    launch = result.get('launch')
    need(type(launch) is dict and launch.get('argv') == job['argv'] and launch.get('cwd') == job['cwd']
         and launch.get('shell') is False and launch.get('created') is True
         and launch.get('suspended_then_assigned') is True and launch.get('resumed') is True
         and type(launch.get('process_id')) is int and launch['process_id'] > 0
         and type(launch.get('explicit_inherited_handles')) is int and launch['explicit_inherited_handles'] == 3
         and type(launch.get('child_seconds')) in (int, float) and launch['child_seconds'] == 5
         and type(launch.get('cleanup_seconds')) in (int, float) and launch['cleanup_seconds'] == 2
         and launch.get('job_active_process_limit') == 1 and launch.get('job_kill_on_close') is True,
         'actual contained child launch: ' + job['label'])
    need(type(result.get('stdout')) is bytes and type(result.get('stderr')) is bytes
         and result['stderr'] == b'' and len(result['stdout']) == job['expected_stdout_bytes'],
         'exact child stream extents: ' + job['label'])


class _Writer:
    def __init__(self, root, jobs):
        self.root = _ordinary(root)
        retained = self.root / 'metadata/FAILED_01.json'
        need(_bound(retained)['sha256'] == '0306431d3c9dc01224d275ef35ab7737c5cbd4fcce97539fddd5b449e4317f14',
             'exact retained pre-host failed attempt')
        self.metadata_bytes = retained.stat().st_size
        self.failures = []
        self.paths = {path for job in jobs for path in job['captures'].values()}
        for name in ('parser', 'dsp', 'metadata'):
            directory = _ordinary(self.root / name)
            expected = {retained} if name == 'metadata' else set()
            need(directory.is_dir() and set(directory.iterdir()) == expected,
                 'exact retained namespace before first capture ' + name)
        need(all(not Path(path).exists() for path in self.paths), 'all first-use capture paths absent')

    def _write(self, path, raw, maximum, metadata=False, emergency=False):
        path = _ordinary(path)
        need(path.is_relative_to(self.root) and type(raw) is bytes and len(raw) <= maximum,
             'scoped per-write cap')
        need(str(path) in self.paths or path.parent == self.root / 'metadata', 'declared capture or owned metadata')
        limit = METADATA_CAP if emergency else METADATA_CAP - FAILURE_RESERVE
        if metadata:
            need(self.metadata_bytes + len(raw) <= limit, 'cumulative native metadata cap/reserve')
        try:
            with path.open('xb') as stream:
                written = stream.write(raw)
                need(written == len(raw), 'complete exclusive write')
        except BaseException as error:
            partial = path.stat().st_size if path.exists() else 0
            if metadata:
                self.metadata_bytes += partial
            self.failures.append({'path': str(path), 'available_bytes': partial,
                                  'error': type(error).__name__ + ': ' + str(error)[:512]})
            raise
        if metadata:
            self.metadata_bytes += len(raw)
        return {'path': str(path), 'sha256': sha256(raw).hexdigest()}

    def raw(self, path, raw, limit):
        return self._write(path, raw, limit, Path(path).parent == self.root / 'parser')

    def metadata(self, path, value, emergency=False):
        raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
        return self._write(path, raw, FAILURE_RESERVE if emergency else 65536, True, emergency)

    def record(self, label, value, emergency=False):
        need(re.fullmatch('[A-Za-z0-9_-]+', label) is not None, 'owned metadata label')
        return self.metadata(self.root / 'metadata' / (label + '.json'), value, emergency)


def _proof(callback, label, writer):
    value = callback(label)
    need(type(value) is dict and value.get('label') == label and type(value.get('record')) is dict,
         'compact actual callback journal binding')
    binding = value['record']
    need(set(binding) == {'path', 'sha256'} and binding == _bound(binding['path']), 'actual gate journal hash')
    return writer.record(label, value)


def _authenticate(plan, helper, transport, reader):
    root = Path(__file__).resolve().parents[1]
    path = root / 'artifacts/checkpoint-C093-01/offline/NATIVE_PLAN_01.json'
    raw = _read(path)
    need(sha256(raw).hexdigest() == PLAN_SHA256 and json.loads(raw) == plan, 'exact immutable retained plan')
    need(plan['schema'] == 'C093-held-native-plan-v1' and plan['caps'] == CAPS
         and plan['environment'] == ENVIRONMENT and len(plan['jobs']) == 11
         and [job['kind'] for job in plan['jobs']] == ['parser'] * 5 + ['dsp'] * 6
         and len(plan['outer_input_pins']) == 15, 'fixed five-parser/six-DSP plan')
    for module, name in ((helper, 'launcher'), (transport, 'transport'), (reader, 'reader')):
        binding = plan['retained_host']['roles'][name]
        need(Path(module.__file__).resolve() == Path(binding['path']).resolve()
             and _bound(binding['path']) == binding, 'unchanged normal module origin/hash ' + name)
    need(transport.CHILD_SECONDS == 5 and transport.CLEANUP_SECONDS == 2, 'unchanged transport caps')
    future = _ordinary(root / 'artifacts/checkpoint-C094-01')
    need(plan['future_output_root'] == str(future) and future.is_dir(), 'root-created fixed future capture root')
    return future


def run(plan, helper, transport, reader, gate, full_guard, *, clock=time.monotonic):
    root = _authenticate(plan, helper, transport, reader)
    need(callable(gate) and callable(full_guard) and callable(clock), 'explicit actual gate/full-guard interfaces')
    writer = _Writer(root, plan['jobs'])
    errors, proofs, completed = [], {}, []
    created = dsp_created = 0
    start = end = dsp_start = None
    lock_proof = None
    try:
        with transport.locked_inputs(plan['outer_input_pins']) as outer_locks:
            need(set(outer_locks) == set(plan['outer_input_pins']) and all(
                 outer_locks[path]['sha256'] == digest for path, digest in plan['outer_input_pins'].items()),
                 'all fifteen same-handle locked input hashes')
            lock_proof = writer.record('outer-input-locks', {'pins': outer_locks,
                'same_handles_held_through_full_final_guard': True})
            try:
                proofs['initial_full_guard'] = _proof(full_guard, 'initial-full-guard', writer)
                start = clock()
                need(type(start) in (int, float) and math.isfinite(start), 'finite execution start')
                aggregate = start + 90
                parser_accepted = 0
                for job in plan['jobs']:
                    label = job['label']
                    if job['kind'] == 'dsp':
                        need(parser_accepted == 5, 'all five durably accepted parser outcomes before any DSP')
                        if dsp_start is None:
                            dsp_start = clock()
                    deadline = parent_deadline(clock(), aggregate, None if dsp_start is None else dsp_start + 45)
                    pins = {plan['retained_host']['roles']['host']['path']:
                            plan['retained_host']['roles']['host']['sha256'], job['input']['path']: job['input']['sha256']}
                    if job['kind'] == 'dsp':
                        pins[job['image']['path']] = job['image']['sha256']
                        pins[job['expected']['path']] = job['expected']['sha256']
                    with transport.locked_inputs(pins) as inner_locks:
                        need(set(inner_locks) == set(pins) and all(inner_locks[p]['sha256'] == s for p, s in pins.items()),
                             'fresh same-handle two/four-file child input proof')
                        before = _proof(gate, 'before-' + label, writer)
                        invocation = writer.record('invoke-' + label, {'argv': job['argv'], 'cwd': job['cwd'],
                            'environment': ENVIRONMENT, 'inner_locked_inputs': inner_locks, 'outer_lock_proof': lock_proof,
                            'actual_before_gate': before, 'aggregate_deadline': aggregate,
                            'DSP_deadline': None if dsp_start is None else dsp_start + 45,
                            'shell': False, 'child_seconds': 5, 'cleanup_seconds': 2})
                        deadline = parent_deadline(clock(), aggregate, None if dsp_start is None else dsp_start + 45)
                        result = None
                        call_error = None
                        try:
                            function = helper.run_parser_child if job['kind'] == 'parser' else helper.run_dsp_child
                            result = function(job['argv'], job['cwd'], dict(ENVIRONMENT), deadline, transport, clock=clock)
                        except BaseException:
                            call_error = traceback.format_exc()[-4096:]
                        if type(result) is dict and type(result.get('launch')) is dict and result['launch'].get('created') is True:
                            created += 1
                            dsp_created += int(job['kind'] == 'dsp')
                        try:
                            retained = retain_capture(result, job, writer.raw, writer.metadata, adapter_error=call_error)
                        except BaseException as error:
                            if isinstance(error, NativeCampaignError):
                                writer.record('capture-error-' + label, error.report)
                            raise
                        need(call_error is None, 'child adapter exception retained after stream attempts: ' + str(call_error))
                        after = _proof(gate, 'after-' + label, writer)
                        accept_process(result, job)
                        if job['kind'] == 'parser':
                            need(result['stdout'].hex() == job['expected_stdout_hex'], 'exact parser stdout: ' + label)
                            inspection = {'status': 'C094_ACTUAL_MALFORMED_PARSER_REFUSAL', 'label': label}
                            if job['expected_exit_code'] == 0:
                                inspection = reader.inspect_check(result['stdout'], _read(job['input']['path']))
                                need(inspection['status'] == 'C072_CHECK_SUMMARY_MATCH', 'actual full parser summary')
                        else:
                            inspection = reader.inspect_stdout(result['stdout'], _read(job['input']['path']),
                                                               expected_raw=_read(job['expected']['path']))
                            need(inspection['status'] == 'C072_MODELED_RAW_WORDS_MATCH'
                                 and inspection['modeled_calls'] == 42
                                 and inspection['modeled_compared_record_words'] == 350658
                                 and inspection['native_execution'] is False and inspection['runtime_evidence'] is False,
                                 'all actual response words match independent expected stream/reader origin retained')
                        inspected = writer.record('inspection-' + label, {'actual_process_capture': retained,
                            'invocation': invocation, 'after_gate': after, 'reader': inspection,
                            'actual_native_process_evidence': True, 'generated_DSP_executed': job['kind'] == 'dsp',
                            'reader_origin_fields_rewritten': False, 'execution_authority': False})
                        now = clock()
                        need(now <= aggregate and (dsp_start is None or now <= dsp_start + 45),
                             'capture/comparison/gates inside execution deadlines')
                        completed.append({'label': label, 'kind': job['kind'], 'inspection': inspected})
                        if job['kind'] == 'parser':
                            parser_accepted += 1
                end = clock()
                need(type(end) in (int, float) and math.isfinite(end) and end <= aggregate
                     and dsp_start is not None and end <= dsp_start + 45,
                     'final loop boundary inside aggregate and DSP deadlines')
                need(len(completed) == 11 and parser_accepted == 5 and created == 11 and dsp_created == 6,
                     'exact actual child inventory')
            except BaseException:
                errors.append({'stage': 'execution', 'error': traceback.format_exc()[-4096:]})
                if start is not None:
                    end = clock()
            finally:
                try:
                    proofs['final_full_guard'] = _proof(full_guard, 'final-full-guard', writer)
                except BaseException:
                    errors.append({'stage': 'full-final-guard', 'error': traceback.format_exc()[-4096:]})
    except BaseException:
        errors.append({'stage': 'outer-input-locks', 'error': traceback.format_exc()[-4096:]})
    report = {'schema': 'C094-actual-native-campaign-v1',
              'status': 'C094_NATIVE_CAMPAIGN_PASS' if not errors else 'C094_NATIVE_CAMPAIGN_FAILED',
              'plan_sha256': PLAN_SHA256, 'completed_jobs': completed, 'host_processes_created_observed': created,
              'DSP_children_created_observed': dsp_created,
              'unreturned_child_work_may_be_unknown': any(x['stage'] == 'execution' for x in errors),
              'initial_final_proofs': proofs, 'outer_input_lock_proof': lock_proof,
              'execution_seconds': None if start is None or end is None else end - start,
              'DSP_subset_seconds': None if dsp_start is None or end is None else end - dsp_start,
              'metadata_bytes_before_outcome': writer.metadata_bytes, 'retention_failures': writer.failures,
              'errors': errors, 'unchanged_retry_authorized': False, 'execution_authority': False,
              'full_public_module_authority': False, 'external_alias_safety': False,
              'reader_origin_fields_rewritten': False,
              'outer_job_memory_and_process_limit_are_wrapper_obligations': True}
    if errors:
        envelope = {k: v for k, v in report.items() if k not in ('completed_jobs', 'initial_final_proofs')}
        envelope['completed_labels'] = [job['label'] for job in completed]
        try:
            report['failure_record'] = writer.record('FAILED_02', envelope, True)
        except BaseException as error:
            report['failure_record_error'] = type(error).__name__ + ': ' + str(error)[:512]
        raise NativeCampaignError(report)
    report.update(parser_jobs_completed=5, DSP_jobs_completed=6, finite_expected_requests=252,
                  finite_expected_requested_frames=180, finite_expected_successful_frames=60,
                  finite_expected_event_records=162, actual_native_process_evidence=True,
                  runtime_DSP_evidence=True, host_executions=11, generated_DSP_executions=6)
    try:
        report['outcome_record'] = writer.record('OUTCOME_01', report)
    except BaseException:
        report['status'] = 'C094_NATIVE_CAMPAIGN_FAILED'
        report['errors'].append({'stage': 'outcome-retention', 'error': traceback.format_exc()[-4096:]})
        report['runtime_DSP_evidence'] = False
        try:
            report['failure_record'] = writer.record('FAILED_02', {
                'status': report['status'], 'errors': report['errors'],
                'completed_labels': [job['label'] for job in completed],
                'host_processes_created_observed': created, 'DSP_children_created_observed': dsp_created,
                'retention_failures': writer.failures, 'unchanged_retry_authorized': False}, True)
        except BaseException as error:
            report['failure_record_error'] = type(error).__name__ + ': ' + str(error)[:512]
        raise NativeCampaignError(report)
    return report
