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
SELF, WITNESS, ENGINE = (P / 'scripts' / name for name in
                         ('c095_validate.py', 'c095_event_witness.py', 'c090_event_semantics.py'))
PARENT = P / 'scripts/c094_validate_03.py'
H, PD, A, T = (P / name for name in ('artifacts/development-C095', 'docs/development/C095',
                                    'artifacts/checkpoint-C095-01', 'artifacts/temp-C095-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = '1c4e1fb3eecf36218c23fc4745f817a7c2d5de79aac00e9eed768a963b009b21'
PARENT_REVIEW_SHA = 'e0ef2946bc72a608775d09c4e78865ad85a4b5b05ee61bd0fe5d50143d8f13b8'
ENGINE_SHA = 'd03827bcd118f720b3a53b688840c61bb36e704840b1c8fef2dd9c2da0b114fe'
INPUTS_SHA = '722703699a466579981922b6aa41c78383bd870bf2489d6471ecc9099fec7025'
REQUIRED_C, REQUIRED_D, CAP, TEMP_CAP = 97749931965, 4294967296, 33554432, 1048576
COUNTS = {'positive_profiles': 6, 'baseline_calls': 24, 'baseline_successful_frames': 762,
          'negative_controls': 12, 'control_probe_calls': 12, 'total_calls': 36}
LIMITS = {'calls': 512, 'steps_per_call': 500000, 'steps_per_campaign': 5000000, 'events_per_call': 32768}
CASE_IDS = ['event-64', 'event-63', 'late-index-64', 'capacity-65']


def need(ok, reason):
    if not ok:
        raise ValueError('C095 validation refused: ' + reason)


def sha(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            value.update(block)
    return value.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'bounded metadata before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'bounded actual metadata')
    return json.loads(raw)


def save(path, value, cap=2 * 1024**2):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:cap])
    if len(raw) > cap:
        with Path(str(path) + '.overflow.json').open('xb') as output:
            output.write((json.dumps({'complete_bytes': len(raw), 'complete_sha256': hashlib.sha256(raw).hexdigest(),
                          'retained_prefix_bytes': cap, 'admission': False}) + '\n').encode())
        raise ValueError('C095 serialized evidence exceeded cap; prefix and full digest retained')


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def bindings(value):
    if isinstance(value, dict):
        if 'path' in value and 'sha256' in value:
            yield value
        for item in value.values():
            yield from bindings(item)
    elif isinstance(value, list):
        for item in value:
            yield from bindings(item)


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independent integrated source acceptance')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C095_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'accepted current integrated freeze')
    for name, path in (('runner', SELF), ('witness', WITNESS), ('engine', ENGINE), ('inputs', INPUTS)):
        need(frozen[name + '_sha256'] == frozen['sources'].get(str(path)) == sha(path),
             'fixed current definition ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(ENGINE) == ENGINE_SHA and sha(INPUTS) == INPUTS_SHA, 'exact held parent/VM/input manifest')
    parent = load(PARENT, '_c094_definitions_for_c095')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9,
         'all763 predecessor source expectations/nine tools preserved')
    need(all(type(frozen.get('expected_' + name)) is int and frozen['expected_' + name] == count
             for name, count in COUNTS.items()) and frozen['limits'] == LIMITS and
         frozen['selected_exports'] == ['aud_process_events'] and frozen['remaining_percentage_floor'] is None and
         frozen['finite_machine_interpretation_authorized'] is True and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'fresh_compiler_linker_disassembler_runs_authorized', 'old_campaign_replay_authorized',
             'unchanged_retry_authorized')), 'exact new finite modeled scope and unchanged budgets')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C095-inputs-v1' and inputs['status'] == 'C095_64_FRAME_SEMANTIC_INPUTS_READY' and
         inputs['parent_commit'] == '552fe2af9a0ca9c5f0cb97ea2dad853572bb5e55' and
         inputs['required_free_c_bytes'] == REQUIRED_C and inputs['required_free_d_bytes'] == REQUIRED_D and
         inputs['output_cap_bytes'] == CAP and inputs['temporary_cap_bytes'] == TEMP_CAP,
         'same admitted input and additional resource holds')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context, full=True):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    old = parent.source_check(inherited) if full else None
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and re.fullmatch('[0-9a-f]{64}', digest) is not None and
             path.casefold() not in aliases, 'unambiguous added source closure')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'fresh current source or conserved evidence ' + path)
    for record in bindings({key: value for key, value in inputs.items() if key != 'closed_trees'}):
        context['q'].authenticated(record)
        need(frozen['sources'].get(record['path']) == record['sha256'], 'direct consumed input source pin')
    closed = None
    if full:
        closed = context['q'].closed_trees(context['job_api'], inputs['closed_trees'],
            tuple(P / name for name in ('artifacts/development-C094', 'docs/development/C094',
                                       'artifacts/checkpoint-C094-01', 'artifacts/temp-C094-01')))
        need(closed == {'files_hashed': 201, 'bytes_hashed': 11358978}, 'complete closed C094 seal')
    checkpoint, post = (read(inputs['roles'][name]['path']) for name in ('c094_checkpoint', 'c094_checkpoint_postcheck'))
    need(checkpoint['commit'] == post['commit'] == inputs['parent_commit'] and post['status'] == 'PASS' and
         checkpoint['initial_architecture_failure_preserved'] is True and
         checkpoint['usage_intake_failure_preserved'] is True, 'accepted C094 checkpoint and both retained failures')
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'closed_C094': closed, 'full_history': full, 'freeze_sha256': frozen['_freeze_sha256'],
            'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    api = context['job_api']
    output = [api.inventory(root, True) for root in (H, PD, A)]
    temporary = api.inventory(T)
    operational = []
    for path in (SELF, WITNESS):
        api.ordinary(path)
        operational.append({'path': str(path), 'bytes': path.stat().st_size})
    total = sum(row['bytes'] for row in output + operational)
    actual = old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'unique bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'bounded resource ancestry exhausted')
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C095 free disk below inherited holds plus32MiB output/1MiB temp')
    if total > CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C095 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C095 observed nested per-file cap overflow')
    return {'observed_at': int(time.time()), 'inherited_C094': old, 'output': output, 'temporary': temporary,
            'operational_sources': operational, 'output_total_bytes': total, 'output_cap_bytes': CAP,
            'temporary_cap_bytes': TEMP_CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'new_build_capacity_bytes': 0, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def physical(binding):
    path = Path(binding['path'])
    need(path.is_absolute() and sha(path) == binding['sha256'], 'exact retained input identity')
    return path.read_bytes()


def report_binding(report, role):
    need(report.get('status') in ('C088_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS',
         'C089_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS') and report.get('structural_only') is True and
         report.get('machine_semantic_admission') is False and report['function_count'] == 10 and
         report['object_sha256'] == role['object']['sha256'] and
         report['listing_sha256'] == role['listing']['sha256'] and
         (report['profile'], report['optimization']) == (role['profile'], role['optimization']),
         'same complete retained raw structural certificate')


def observations(machine, budget):
    return {'aggregate_calls': machine.call_count, 'aggregate_steps': machine.instruction_steps,
            'local_calls': machine.call_count - budget['calls'],
            'local_steps': machine.instruction_steps - budget['instruction_steps'], 'instruction_work_exact': True}


def discriminate(control, stage, reason, case_label, value):
    expected_reason = {'incoming-first-root': 'incoming first completion root',
                       'computed-first-root': 'computed first completion root',
                       'latched-previous-ack': 'latched incoming acknowledgement captures',
                       'late-invalid-index': 'late-invalid transactional refusal'}[control['label']]
    need(stage == 'semantic' and reason == expected_reason and case_label == control['case_id'] and
         value['kind'] == control['discriminator_kind'], 'exact typed new control discriminator')
    if control['discriminator_kind'] == 'first-completion-root':
        expected = 1 if control['profile'] == 'incoming' else 3
        need(value.get('frame') == 0 and value.get('field') == 'flags' and
             value.get('expected') == expected and value.get('actual') == (3 if expected == 1 else 1),
             'actual opposite canonical first-root flag')
    elif control['discriminator_kind'] == 'previous-acknowledgement':
        need(type(value.get('frame')) is int and 0 <= value['frame'] < 64 and
             value.get('field') in ('on', 'off') and value.get('actual') == value.get('current_parameter') and
             value.get('actual') != value.get('expected'), 'actual Latched current-versus-prior word')
    else:
        need(value.get('expected_status') == 4 and value.get('actual_status') == 0 and
             value.get('first_external_write') is not None and value.get('before_sha256') != value.get('after_sha256'),
             'late final invalid event accepted with an actual external store')


def produce(context, usage_path):
    need(not (A / 'semantics').exists(), 'fresh modeled output namespace')
    root = A / 'semantics'
    root.mkdir()
    frozen, inputs, api = context['frozen'], context['inputs'], context['job_api']
    usage, windows = api.Usage(usage_path), api.Windows()
    source_check(context)
    engine = load(ENGINE, '_c090_unchanged_vm_for_c095')
    witness = load(WITNESS, '_c095_independent_literal_witness')
    need(engine.LIMITS == LIMITS and list(witness.CASE_IDS) == CASE_IDS, 'unchanged VM limits and exact new case order')
    structures = {(row['profile'], row['optimization']): row['report'] for row in inputs['structural_reports']}
    roles = inputs['event_objects']
    need(len(roles) == len(structures) == 6 and len(inputs['retained_controls']) == 12,
         'six exact profiles and twelve already admitted mutants')
    canonical = {row['profile']: row['source']['sha256'] for row in inputs['canonical_sources']}
    budget = {'calls': 0, 'instruction_steps': 0}
    positive, negative, admitted_controls = [], [], []
    machine, active, error, checks, failures = None, None, None, {}, []
    def gate(label):
        before = usage.check()
        sources = source_check(context, False)
        sample = resources(context, windows)
        after = usage.check()
        save(H / ('gate-' + label + '.json'), {'usage_before': before, 'usage_after': after,
             'sources': sources, 'resources': sample})
        need(not sample['errors'], '; '.join(sample['errors']))
    try:
        for role in roles:
            key = role['profile'], role['optimization']
            stem = role['profile'] + '-O' + str(role['optimization'])
            active, machine = {'phase': 'baseline', 'label': stem}, None
            gate(stem)
            raw, listing = physical(role['object']), physical(role['listing']).decode()
            certificate = json.loads(physical(structures[key]))
            report_binding(certificate, role)
            prior = dict(budget)
            machine, structural, modules = engine.construct(raw, listing, *key, certificate, prior)
            machine.case_labels = tuple(CASE_IDS)
            result = witness.run(machine, *key)
            observed = observations(machine, prior)
            need(result['status'] == 'C095_LITERAL_64_EVENT_WITNESS_PASS' and
                 result['source_sha256'] == canonical[key[0]] and
                 result['interpreted_calls'] == observed['local_calls'] == 4 and
                 result['interpreted_steps'] == observed['local_steps'] and result['successful_frames'] == 127 and
                 len(result['cases']) == 4, 'new literal witness and actual conserved baseline work')
            value = {'status': 'C095_64_FRAME_PROFILE_PASS', 'profile': key[0], 'optimization': key[1],
                     'object': role['object'], 'listing': role['listing'], 'structural_report': structures[key],
                     'prior_budget': prior, 'observations': observed, 'witness': result,
                     'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}
            path = root / (stem + '-positive.json')
            save(path, value)
            positive.append(bound(path))
            budget = {'calls': machine.call_count, 'instruction_steps': machine.instruction_steps}
        old = read(inputs['roles']['c090_receipt']['path'])
        old_root = Path(inputs['roles']['c090_receipt']['path']).parent
        for control in inputs['retained_controls']:
            key = control['profile'], control['optimization']
            stem = control['profile'] + '-O' + str(control['optimization']) + '-' + control['label']
            active, machine = {'phase': 'control', 'label': stem}, None
            gate(stem)
            for name in ('object', 'listing', 'structural_report', 'old_diagnostic'):
                path = Path(control[name]['path'])
                need(path.parent == old_root and old['artifacts'].get(path.name) == control[name]['sha256'],
                     'same complete retained C090 mutant artifact')
            raw, listing = physical(control['object']), physical(control['listing']).decode()
            certificate = json.loads(physical(control['structural_report']))
            report_binding(certificate, control)
            prior = dict(budget)
            machine, structural, modules = engine.construct(raw, listing, *key, certificate, prior)
            machine.case_labels = (control['case_id'],)
            try:
                witness.run(machine, *key, only_case=control['case_id'])
            except witness.WitnessMismatch as refused:
                observed = observations(machine, prior)
                value = {'status': 'C095_NEW_64_FRAME_CONTROL_REFUSED', 'control': control,
                         'observations': observed, 'actual_stage': refused.stage, 'actual_reason': refused.reason,
                         'case_label': refused.case_label, 'discriminator': refused.discriminator,
                         'witness_report': refused.report, 'runtime_DSP_evidence': False,
                         'generated_DSP_executions': 0, 'semantic_control_credit': False}
                path = root / (stem + '.json')
                save(path, value, 512 * 1024)
                need(observed['local_calls'] == refused.interpreted_calls == 1 and
                     observed['local_steps'] == refused.interpreted_steps, 'actual typed control work conserved')
                discriminate(control, refused.stage, refused.reason, refused.case_label, refused.discriminator)
                negative.append(bound(path))
                admitted_controls.append({'retained_refusal': bound(path), 'label': control['label'],
                    'source_reason_validated': True, 'discriminator_kind': control['discriminator_kind'],
                    'observations': observed})
                budget = {'calls': machine.call_count, 'instruction_steps': machine.instruction_steps}
            else:
                raise ValueError('C095 changed object unexpectedly passed new64-frame witness')
        need(len(positive) == 6 and len(negative) == 12 and budget['calls'] == 36 and
             0 < budget['instruction_steps'] <= LIMITS['steps_per_campaign'], 'exact finite producing inventory')
    except BaseException:
        error = traceback.format_exc()
        partial = observations(machine, machine.starting_budget) if machine is not None else None
        save(root / 'FAILURE_WORK_01.json', {'action_error': error, 'active': active,
             'last_completed_budget': budget, 'active_machine_observations': partial,
             'runtime_DSP_evidence': False, 'generated_DSP_executions': 0,
             'unchanged_retry_authorized': False}, 64 * 1024)
        save(root / 'FAILED_01.json', {'action_error': error, 'active': active, 'last_completed_budget': budget,
             'active_machine_observations': partial, 'active_call_records': machine.case_records if machine else None,
             'positive': positive, 'negative': negative, 'runtime_DSP_evidence': False,
             'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
    finally:
        for label, action in (('sources', lambda: source_check(context)), ('usage', usage.check),
                              ('resources', lambda: resources(context, windows, include_git=True))):
            try:
                checks[label] = action()
                if label == 'resources':
                    need(not checks[label]['errors'], '; '.join(checks[label]['errors']))
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'MODEL_CHILD_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        raise RuntimeError('C095 modeled campaign failed; all evidence retained, no unchanged retry')
    save(root / 'RECEIPT_01.json', {'status': 'C095_64_FRAME_MODELED_SEMANTICS_PASS', **COUNTS,
         'aggregate_steps': budget['instruction_steps'], 'positive': positive, 'negative': negative,
         'accepted_controls': admitted_controls,
         'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
         'inputs': bound(INPUTS), 'witness': bound(WITNESS), 'engine': bound(ENGINE),
         'postcheck': bound(H / 'MODEL_CHILD_POSTCHECK_01.json'), 'runtime_DSP_evidence': False,
         'generated_DSP_executions': 0, 'new_control_objects_or_listings_produced': 0,
         'selected_exports': ['aud_process_events'], 'all_export_semantic_admission': False,
         'artifacts': {path.relative_to(root).as_posix(): sha(path) for path in root.rglob('*') if path.is_file()}})
    print('C095 new64-frame selected machine semantics complete; no native DSP execution')


def inspect(context):
    root = A / 'semantics'
    path = root / 'RECEIPT_01.json'
    result = read(path)
    frozen = context['frozen']
    need(result['status'] == 'C095_64_FRAME_MODELED_SEMANTICS_PASS' and
         all(type(result.get(name)) is int and result[name] == expected for name, expected in COUNTS.items()) and
         type(result['aggregate_steps']) is int and 0 < result['aggregate_steps'] <= LIMITS['steps_per_campaign'] and
         result['runtime_DSP_evidence'] is False and result['generated_DSP_executions'] == 0 and
         result['source_freeze_sha256'] == frozen['_freeze_sha256'] and
         result['source_review_sha256'] == frozen['_review_sha256'] and result['inputs'] == bound(INPUTS) and
         result['witness'] == bound(WITNESS) and result['engine'] == bound(ENGINE), 'same successful finite model receipt')
    actual = {item.relative_to(root).as_posix(): sha(item) for item in root.rglob('*') if item.is_file() and item != path}
    need(actual == result['artifacts'], 'exact modeled artifact namespace/hashes')
    for row in result['positive'] + result['negative']:
        need(bound(Path(row['path'])) == row, 'exact fresh modeled report binding')
    need(len(result['positive']) == 6 and len(result['negative']) == len(result['accepted_controls']) == 12,
         'complete actual positive and admitted-control lists')
    expected_roles = [(row['profile'], row['optimization']) for row in context['inputs']['event_objects']]
    cumulative_calls = cumulative_steps = baseline_frames = 0
    for binding, key in zip(result['positive'], expected_roles):
        report = read(binding['path'])
        observed = report['observations']
        need((report['profile'], report['optimization']) == key and
             report['status'] == 'C095_64_FRAME_PROFILE_PASS' and
             report['prior_budget'] == {'calls': cumulative_calls, 'instruction_steps': cumulative_steps} and
             observed['local_calls'] == report['witness']['interpreted_calls'] == 4 and
             observed['local_steps'] == report['witness']['interpreted_steps'] and
             report['witness']['successful_frames'] == 127, 'actual positive roles/work/frames')
        cumulative_calls += observed['local_calls']
        cumulative_steps += observed['local_steps']
        baseline_frames += report['witness']['successful_frames']
        need(observed['aggregate_calls'] == cumulative_calls and observed['aggregate_steps'] == cumulative_steps,
             'actual baseline cumulative work')
    for binding, accepted, control in zip(result['negative'], result['accepted_controls'],
                                           context['inputs']['retained_controls']):
        report = read(binding['path'])
        observed = report['observations']
        need(report['control'] == control and accepted['retained_refusal'] == binding and
             accepted['source_reason_validated'] is True and accepted['observations'] == observed and
             observed['local_calls'] == 1 and report['semantic_control_credit'] is False,
             'immutable pre-admission refusal and separate accepted proof')
        discriminate(control, report['actual_stage'], report['actual_reason'], report['case_label'], report['discriminator'])
        cumulative_calls += observed['local_calls']
        cumulative_steps += observed['local_steps']
        need(observed['aggregate_calls'] == cumulative_calls and observed['aggregate_steps'] == cumulative_steps,
             'actual mutant cumulative work')
    need(cumulative_calls == 36 and cumulative_steps == result['aggregate_steps'] and baseline_frames == 762,
         'derived aggregate modeled accounting')
    return {'receipt': bound(path), **COUNTS, 'aggregate_steps': result['aggregate_steps'],
            'artifacts': len(actual), 'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--model-child', action='store_true')
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute usage context before providers/attempt')
    raw_usage = read(args.usage_context)
    need(type(raw_usage.get('usage')) is dict and
         all(type(raw_usage['usage'].get(name)) is int for name in ('observed_at', 'reset')),
         'actual nested clock/reset schema before attempt')
    context = admission(args.source_review_sha256)
    if args.model_child:
        produce(context, args.usage_context)
        return
    api, helper, frozen = (context[name] for name in ('job_api', 'helper', 'frozen'))
    usage, windows = api.Usage(args.usage_context), api.Windows()
    usage.check()
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'witness': bound(WITNESS),
         'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'usage_context': bound(args.usage_context),
         'planned_fresh_counts': COUNTS, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
    error, checks, failures, outcome = None, {}, [], None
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
        resource_provider('preflight')
        architecture = context['inherited']['parent'].architecture()
        need(not A.exists() and not T.exists(), 'fresh C095 output/temp roots')
        A.mkdir()
        T.mkdir()
        python = str(Path(sys.executable).resolve())
        need(python in frozen['tools'], 'fixed isolated Python executable')
        helper.command(api, windows, usage,
            [python, '-I', '-E', '-B', str(SELF), '--model-child', '--usage-context', str(args.usage_context),
             '--source-review-sha256', frozen['_review_sha256']],
            {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32', 'TEMP': str(T), 'TMP': str(T),
             'PROCESSOR_ARCHITECTURE': 'AMD64'}, A / 'semantics-command',
            {'path': python, 'sha256': frozen['tools'][python]}, source_provider, resource_provider)
        outcome = {'status': 'C095_64_FRAME_MODELED_TESTS_PASS', 'semantics': inspect(context),
                   'source_freeze_sha256': frozen['_freeze_sha256'], 'source_review_sha256': frozen['_review_sha256'],
                   'actual_environment_architecture': architecture, 'inputs': bound(INPUTS),
                   'old_campaign_replays': 0, 'fresh_compiler_linker_disassembler_runs': 0,
                   'host_executions': 0, 'generated_DSP_executions': 0, 'runtime_DSP_evidence': False}
    except BaseException:
        error = traceback.format_exc()
    finally:
        for label, action in (('sources', source_provider), ('usage', usage.check),
                              ('resources', lambda: resource_provider('postflight'))):
            try:
                checks[label] = action()
            except BaseException:
                failures.append({'check': label, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_01.json', {'action_error': error, 'postcheck_errors': failures,
             'host_executions': 0, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
        raise RuntimeError('C095 failed; retained prefixes/work counters forbid unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C095 expanded finite machine semantics passed; native coverage remains18 profiles/0 complete cells')


if __name__ == '__main__':
    main()
