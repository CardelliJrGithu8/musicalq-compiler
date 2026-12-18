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
SELF, WITNESS, ENGINE, PARENT = (P / 'scripts' / name for name in
    ('c096_validate.py', 'c096_event_witness.py', 'c090_event_semantics.py', 'c095_validate.py'))
H, PD, A, T = (P / name for name in ('artifacts/development-C096', 'docs/development/C096',
                                    'artifacts/checkpoint-C096-01', 'artifacts/temp-C096-01'))
FREEZE, REVIEW, INPUTS = PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md', H / 'INPUTS_01.json'
PARENT_SHA = 'dead62add6bfd51cd8d51e306d603114b75d7c222b262751137a9c70927a898e'
PARENT_REVIEW_SHA = '81f04ddf4956becdfaeccfa8ff358951ae7e5576be95cf46261806cff7085bee'
ENGINE_SHA = 'd03827bcd118f720b3a53b688840c61bb36e704840b1c8fef2dd9c2da0b114fe'
INPUTS_SHA = '3023662c89361712b98d34fbe1e40fc2acee616270b5c6edd34b9e595b7820cf'
REQUIRED_C, REQUIRED_D, CAP, TEMP_CAP = 97784534973, 4294967296, 33554432, 1048576
SEED = {'calls': 3, 'instruction_steps': 5412}
COUNTS = {'qualified_profiles': 6, 'fresh_baseline_reports': 7, 'fresh_baseline_calls': 22,
          'fresh_baseline_frames': 635, 'fresh_control_calls': 12, 'fresh_calls': 34,
          'retained_qualifying_calls': 2, 'retained_qualifying_frames': 127,
          'qualified_baseline_calls': 24, 'qualified_baseline_frames': 762,
          'qualifying_calls': 36, 'cumulative_actual_calls': 37}
LIMITS = {'calls': 512, 'steps_per_call': 500000, 'steps_per_campaign': 5000000, 'events_per_call': 32768}
CASE_IDS = ['event-64', 'event-63', 'late-index-64', 'capacity-65']


def need(ok, reason):
    if not ok:
        raise ValueError('C096 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            digest.update(block)
    return digest.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata preallocation bound')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'actual metadata bound')
    return json.loads(raw)


def save(path, value, cap=2 * 1024**2):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:cap])
    if len(raw) > cap:
        with Path(str(path) + '.overflow.json').open('xb') as output:
            output.write((json.dumps({'complete_bytes': len(raw), 'complete_sha256': hashlib.sha256(raw).hexdigest(),
                          'retained_prefix_bytes': cap, 'admission': False}) + '\n').encode())
        raise ValueError('C096 evidence cap exceeded; prefix and full digest retained')


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         os.name == 'nt' and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'exact independently accepted integrated definition')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C096_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text,
         'current integrated source acceptance')
    for name, path in (('runner', SELF), ('witness', WITNESS), ('engine', ENGINE), ('inputs', INPUTS)):
        need(frozen[name + '_sha256'] == frozen['sources'].get(str(path)) == sha(path),
             'exact current source ' + name)
    need(sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and
         sha(ENGINE) == ENGINE_SHA and sha(INPUTS) == INPUTS_SHA, 'fixed held parent/engine/intake')
    parent = load(PARENT, '_c095_metadata_for_c096')
    inherited = parent.admission(PARENT_REVIEW_SHA)
    need(all(frozen['sources'].get(path) == digest for path, digest in inherited['frozen']['sources'].items()) and
         frozen['tools'] == inherited['frozen']['tools'] and len(frozen['tools']) == 9,
         'all968 inherited source expectations/nine tools retained')
    need(frozen['expected_counts'] == COUNTS and frozen['prior_actual_budget'] == SEED and
         frozen['limits'] == LIMITS and frozen['remaining_percentage_floor'] is None and
         frozen['selected_exports'] == ['aud_process_events'] and
         frozen['finite_machine_interpretation_authorized'] is True and
         all(frozen[name] is False for name in ('generated_DSP_execution_authorized',
             'fresh_compiler_linker_disassembler_runs_authorized', 'old_campaign_replay_authorized',
             'unchanged_retry_authorized')), 'exact finite additive scope and budgets')
    inputs = read(INPUTS)
    need(inputs['schema'] == 'C096-inputs-v1' and inputs['status'] == 'C096_ADDITIVE_WITNESS_INPUTS_READY' and
         inputs['parent_commit'] == '47838d5d0412acfe7c149ef97144d76ec4c7b571' and
         inputs['prior_actual_budget'] == SEED and inputs['required_free_c_bytes'] == REQUIRED_C and
         inputs['required_free_d_bytes'] == REQUIRED_D and inputs['output_cap_bytes'] == CAP and
         inputs['temporary_cap_bytes'] == TEMP_CAP, 'fixed intake/checkpoint and resource holds')
    return {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs,
            **{name: inherited[name] for name in ('q', 'job_api', 'helper')}}


def source_check(context, full=True):
    parent, inherited, frozen, inputs = (context[name] for name in ('parent', 'inherited', 'frozen', 'inputs'))
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == INPUTS_SHA, 'unchanged current authority')
    old = parent.source_check(inherited, full=full)
    aliases = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and re.fullmatch('[0-9a-f]{64}', digest) is not None and
             path.casefold() not in aliases, 'unambiguous source closure')
        aliases.add(path.casefold())
        if path not in inherited['frozen']['sources']:
            context['job_api'].ordinary(path)
            need(sha(path) == digest, 'current source or retained C095 evidence ' + path)
    for record in parent.bindings({key: value for key, value in inputs.items() if key != 'closed_trees'}):
        context['q'].authenticated(record)
        need(frozen['sources'].get(record['path']) == record['sha256'], 'direct consumed evidence pin')
    closed = None
    if full:
        closed = context['q'].closed_trees(context['job_api'], inputs['closed_trees'], tuple(P / name for name in
            ('artifacts/development-C095', 'docs/development/C095', 'artifacts/checkpoint-C095-01',
             'artifacts/temp-C095-01')))
        need(closed == {'files_hashed': 50, 'bytes_hashed': 1590430}, 'complete failed C095 seal')
    return {'inherited': old, 'current_sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'closed_C095': closed, 'full_history': full, 'freeze_sha256': frozen['_freeze_sha256'],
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
        need(False, 'resource ancestry bound')
    errors = list(old['errors'])
    planning = [P / 'MusicalQLang_Codex_Claude_Compiler_Master_Prompt.md', P / 'ROADMAP.md']
    planning += [P / 'docs/planning/supplement-20261022' / name for name in
                 ('MERGE_NOTES.md', 'SUPPLEMENT_REVIEW_02.md', 'history/MASTER_1_1.md', 'history/ROADMAP_THROUGH_C094.md')]
    for path in planning:
        api.ordinary(path)
    planning_bytes = sum(path.stat().st_size for path in planning)
    if old['output_total_bytes'] + planning_bytes > old['output_cap_bytes']:
        errors.append('retained C095 output plus conservatively charged planning exceeds its existing pool')
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C096 free disk below inherited holds plus32MiB output/1MiB temp')
    if total > CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C096 combined output or temporary pool exceeds cap')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C096 nested per-file evidence overflow')
    return {'observed_at': int(time.time()), 'inherited_C095': old, 'output': output, 'temporary': temporary,
            'operational_sources': operational, 'output_total_bytes': total, 'output_cap_bytes': CAP,
            'temporary_cap_bytes': TEMP_CAP, 'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
            'retained_C095_planning_charge_bytes': planning_bytes,
            'retained_C095_combined_output_bytes': old['output_total_bytes'] + planning_bytes,
            'new_build_capacity_bytes': 0, 'errors': errors, 'disk_and_file_caps_are_polled_observations': True}


def retained(context):
    inputs = context['inputs']
    roles = inputs['roles']
    review = Path(roles['c095_retained_review']['path']).read_text(encoding='utf-8')
    need('Status: C095_RETAINED_SUCCESS_CASES_ACCEPTED' in review, 'independent exact retained-case acceptance')
    failed = read(roles['c095_failure']['path'])
    need(failed['active_machine_observations']['aggregate_calls'] == SEED['calls'] and
         failed['active_machine_observations']['aggregate_steps'] == SEED['instruction_steps'] and
         len(failed['active_call_records']) == 3 and failed['positive'] == failed['negative'] == [],
         'all failed-attempt work remains charged; no full-profile credit')
    cases = []
    for expected in inputs['retained_cases']:
        record = failed['active_call_records'][expected['record_index']]
        digest = hashlib.sha256(json.dumps(record, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()).hexdigest()
        need(digest == expected['complete_record_sha256'] and record['case_label'] == expected['case_id'] and
             record['function'] == 'aud_process_events' and record['status'] == expected['status'] == 0 and
             record['returned'] is True and record['exception'] is None and
             record['local_steps'] == expected['instruction_steps'] and
             record['arguments']['r9'] == expected['successful_frames'] and expected['calls'] == 1,
             'same complete accepted retained call subrecord')
        cases.append(expected)
    need([row['case_id'] for row in cases] == CASE_IDS[:2] and
         sum(row['instruction_steps'] for row in cases) == 5086 and
         sum(row['successful_frames'] for row in cases) == 127, 'exact two-case qualifying prefix')
    return {'status': 'C096_RETAINED_TWO_CASE_JOIN_ACCEPTED', 'profile': 'incoming', 'optimization': 0,
            'cases': cases, 'failure': roles['c095_failure'], 'review': roles['c095_retained_review'],
            'prior_actual_budget': dict(SEED), 'qualifying_calls': 2, 'successful_frames': 127,
            'fresh_modeled_calls': 0, 'runtime_DSP_evidence': False}


def plans(context):
    for role in context['inherited']['inputs']['event_objects']:
        key = role['profile'], role['optimization']
        if key == ('incoming', 0):
            for case in CASE_IDS[2:]:
                yield role, case, [case], 1, 0
        else:
            yield role, None, CASE_IDS, 4, 127


def produce(context, usage_path):
    need(not (A / 'semantics').exists(), 'fresh modeled output namespace')
    root = A / 'semantics'
    root.mkdir()
    parent, old_inputs = context['parent'], context['inherited']['inputs']
    usage, windows = context['job_api'].Usage(usage_path), context['job_api'].Windows()
    source_check(context)
    engine = load(ENGINE, '_c090_unchanged_vm_for_c096')
    witness = load(WITNESS, '_c096_literal_witness')
    need(engine.LIMITS == LIMITS and list(witness.CASE_IDS) == CASE_IDS, 'unchanged limits and selected case order')
    structures = {(row['profile'], row['optimization']): row['report'] for row in old_inputs['structural_reports']}
    canonical = {row['profile']: row['source']['sha256'] for row in old_inputs['canonical_sources']}
    need(len(structures) == 6 and len(old_inputs['retained_controls']) == 12, 'six profiles/twelve held mutants')
    joined = retained(context)
    save(root / 'RETAINED_JOIN_01.json', joined)
    budget = dict(SEED)
    positive, negative, accepted = [], [], []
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
        for role, selected, case_ids, calls, frames in plans(context):
            key = role['profile'], role['optimization']
            stem = key[0] + '-O' + str(key[1]) + ('-' + selected if selected else '')
            active, machine = {'phase': 'baseline', 'label': stem}, None
            gate(stem)
            raw, listing = parent.physical(role['object']), parent.physical(role['listing']).decode()
            certificate = json.loads(parent.physical(structures[key]))
            parent.report_binding(certificate, role)
            prior = dict(budget)
            machine, structural, modules = engine.construct(raw, listing, *key, certificate, prior)
            machine.case_labels = tuple(case_ids)
            result = witness.run(machine, *key, only_case=selected)
            observed = parent.observations(machine, prior)
            need(result['status'] == 'C096_LITERAL_64_EVENT_WITNESS_PASS' and
                 result['source_sha256'] == canonical[key[0]] and result['only_case'] == selected and
                 result['interpreted_calls'] == observed['local_calls'] == calls and
                 result['interpreted_steps'] == observed['local_steps'] and result['successful_frames'] == frames and
                 [case['id'] for case in result['cases']] == case_ids, 'exact fresh witness cases/work/frames')
            path = root / (stem + '-positive.json')
            save(path, {'status': 'C096_FRESH_BASELINE_PASS', 'profile': key[0], 'optimization': key[1],
                 'object': role['object'], 'listing': role['listing'], 'structural_report': structures[key],
                 'prior_budget': prior, 'observations': observed, 'witness': result,
                 'runtime_DSP_evidence': False, 'generated_DSP_executions': 0})
            positive.append(bound(path))
            budget = {'calls': machine.call_count, 'instruction_steps': machine.instruction_steps}
        old_receipt = read(old_inputs['roles']['c090_receipt']['path'])
        old_root = Path(old_inputs['roles']['c090_receipt']['path']).parent
        for control in old_inputs['retained_controls']:
            key = control['profile'], control['optimization']
            stem = key[0] + '-O' + str(key[1]) + '-' + control['label']
            active, machine = {'phase': 'control', 'label': stem}, None
            gate(stem)
            for name in ('object', 'listing', 'structural_report', 'old_diagnostic'):
                path = Path(control[name]['path'])
                need(path.parent == old_root and old_receipt['artifacts'].get(path.name) == control[name]['sha256'],
                     'same held C090 mutant artifact')
            raw, listing = parent.physical(control['object']), parent.physical(control['listing']).decode()
            certificate = json.loads(parent.physical(control['structural_report']))
            parent.report_binding(certificate, control)
            prior = dict(budget)
            machine, structural, modules = engine.construct(raw, listing, *key, certificate, prior)
            machine.case_labels = (control['case_id'],)
            try:
                witness.run(machine, *key, only_case=control['case_id'])
            except witness.WitnessMismatch as refused:
                observed = parent.observations(machine, prior)
                value = {'status': 'C096_NEW_CONTROL_REFUSED', 'control': control, 'prior_budget': prior,
                         'observations': observed, 'actual_stage': refused.stage, 'actual_reason': refused.reason,
                         'case_label': refused.case_label, 'discriminator': refused.discriminator,
                         'witness_report': refused.report, 'runtime_DSP_evidence': False,
                         'generated_DSP_executions': 0, 'semantic_control_credit': False}
                path = root / (stem + '.json')
                save(path, value, 512 * 1024)
                need(observed['local_calls'] == refused.interpreted_calls == 1 and
                     observed['local_steps'] == refused.interpreted_steps, 'actual refused work conserved')
                parent.discriminate(control, refused.stage, refused.reason, refused.case_label, refused.discriminator)
                negative.append(bound(path))
                accepted.append({'retained_refusal': bound(path), 'label': control['label'],
                    'source_reason_validated': True, 'discriminator_kind': control['discriminator_kind'],
                    'observations': observed})
                budget = {'calls': machine.call_count, 'instruction_steps': machine.instruction_steps}
            else:
                raise ValueError('C096 changed object unexpectedly passed')
        need(len(positive) == 7 and len(negative) == 12 and budget['calls'] == 37 and
             SEED['instruction_steps'] < budget['instruction_steps'] <= LIMITS['steps_per_campaign'],
             'exact finite producing inventory')
    except BaseException:
        error = traceback.format_exc()
        partial = parent.observations(machine, machine.starting_budget) if machine is not None else None
        save(root / 'FAILURE_WORK_01.json', {'action_error': error, 'active': active, 'prior_actual_budget': SEED,
             'last_completed_budget': budget, 'active_machine_observations': partial,
             'runtime_DSP_evidence': False, 'unchanged_retry_authorized': False}, 64 * 1024)
        save(root / 'FAILED_01.json', {'action_error': error, 'active': active, 'prior_actual_budget': SEED,
             'last_completed_budget': budget, 'active_machine_observations': partial,
             'active_call_records': machine.case_records if machine else None,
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
        raise RuntimeError('C096 modeled campaign failed; evidence retained, no unchanged retry')
    save(root / 'RECEIPT_01.json', {'status': 'C096_64_FRAME_MODELED_SEMANTICS_PASS', **COUNTS,
         'prior_actual_budget': SEED, 'aggregate_actual_steps': budget['instruction_steps'],
         'fresh_instruction_steps': budget['instruction_steps'] - SEED['instruction_steps'],
         'retained_join': bound(root / 'RETAINED_JOIN_01.json'), 'positive': positive, 'negative': negative,
         'accepted_controls': accepted, 'source_freeze_sha256': context['frozen']['_freeze_sha256'],
         'source_review_sha256': context['frozen']['_review_sha256'], 'inputs': bound(INPUTS),
         'witness': bound(WITNESS), 'engine': bound(ENGINE),
         'postcheck': bound(H / 'MODEL_CHILD_POSTCHECK_01.json'), 'runtime_DSP_evidence': False,
         'generated_DSP_executions': 0, 'selected_exports': ['aud_process_events'],
         'all_export_semantic_admission': False,
         'artifacts': {path.relative_to(root).as_posix(): sha(path) for path in root.rglob('*') if path.is_file()}})
    print('C096 additive selected machine campaign complete; no native DSP execution')


def inspect(context):
    root = A / 'semantics'
    receipt = root / 'RECEIPT_01.json'
    result = read(receipt)
    need(result['status'] == 'C096_64_FRAME_MODELED_SEMANTICS_PASS' and
         all(type(result.get(name)) is int and result[name] == count for name, count in COUNTS.items()) and
         result['prior_actual_budget'] == SEED and result['runtime_DSP_evidence'] is False and
         result['generated_DSP_executions'] == 0 and result['source_freeze_sha256'] == context['frozen']['_freeze_sha256'] and
         result['source_review_sha256'] == context['frozen']['_review_sha256'] and
         result['inputs'] == bound(INPUTS) and result['witness'] == bound(WITNESS) and result['engine'] == bound(ENGINE),
         'same successful finite model receipt')
    actual = {path.relative_to(root).as_posix(): sha(path) for path in root.rglob('*') if path.is_file() and path != receipt}
    need(actual == result['artifacts'], 'exact modeled artifact namespace')
    for binding in result['positive'] + result['negative'] + [result['retained_join']]:
        need(bound(binding['path']) == binding, 'same actual report binding')
    joined = retained(context)
    need(read(result['retained_join']['path']) == joined, 'same independently accepted old two-case join')
    need(len(result['positive']) == 7 and len(result['negative']) == len(result['accepted_controls']) == 12,
         'complete fresh report inventories')
    calls, steps, frames = SEED['calls'], SEED['instruction_steps'], 0
    baseline_calls = 0
    coverage = {('incoming', 0): set(CASE_IDS[:2])}
    for binding, (role, selected, case_ids, expected_calls, expected_frames) in zip(result['positive'], plans(context)):
        report = read(binding['path'])
        observed, witness = report['observations'], report['witness']
        key = role['profile'], role['optimization']
        need(report['status'] == 'C096_FRESH_BASELINE_PASS' and
             (report['profile'], report['optimization']) == key and report['object'] == role['object'] and
             report['listing'] == role['listing'] and report['prior_budget'] == {'calls': calls, 'instruction_steps': steps} and
             witness['status'] == 'C096_LITERAL_64_EVENT_WITNESS_PASS' and witness['only_case'] == selected and
             observed['local_calls'] == witness['interpreted_calls'] == expected_calls and
             observed['local_steps'] == witness['interpreted_steps'] and witness['successful_frames'] == expected_frames and
             [case['id'] for case in witness['cases']] == case_ids, 'actual selected baseline cases and conserved work')
        seen = coverage.setdefault(key, set())
        need(not seen.intersection(case_ids), 'no replay of accepted cases or duplicated qualification')
        seen.update(case_ids)
        calls += observed['local_calls']
        baseline_calls += observed['local_calls']
        steps += observed['local_steps']
        frames += witness['successful_frames']
        need(observed['aggregate_calls'] == calls and observed['aggregate_steps'] == steps,
             'actual cumulative baseline work')
    need(len(coverage) == 6 and all(cases == set(CASE_IDS) for cases in coverage.values()) and
         baseline_calls == 22 and frames == 635, 'complete six finite case sets and fresh baseline totals')
    for binding, accepted, control in zip(result['negative'], result['accepted_controls'],
                                          context['inherited']['inputs']['retained_controls']):
        report = read(binding['path'])
        observed = report['observations']
        need(report['control'] == control and report['prior_budget'] == {'calls': calls, 'instruction_steps': steps} and
             accepted['retained_refusal'] == binding and accepted['source_reason_validated'] is True and
             accepted['observations'] == observed and observed['local_calls'] == 1 and
             report['semantic_control_credit'] is False, 'retained pre-admission refusal and separate numeric acceptance')
        context['parent'].discriminate(control, report['actual_stage'], report['actual_reason'],
                                      report['case_label'], report['discriminator'])
        calls += observed['local_calls']
        steps += observed['local_steps']
        need(observed['aggregate_calls'] == calls and observed['aggregate_steps'] == steps,
             'actual cumulative mutant work')
    need(calls == 37 and calls - SEED['calls'] == 34 and steps == result['aggregate_actual_steps'] and
         0 < steps <= LIMITS['steps_per_campaign'] and result['fresh_instruction_steps'] == steps - SEED['instruction_steps'] and
         baseline_calls + joined['qualifying_calls'] == 24 and frames + joined['successful_frames'] == 762 and
         baseline_calls + joined['qualifying_calls'] + len(result['negative']) == 36,
         'distinct actual/fresh/qualifying work and successful frames')
    return {'receipt': bound(receipt), **COUNTS, 'aggregate_actual_steps': steps,
            'fresh_instruction_steps': steps - SEED['instruction_steps'], 'artifacts': len(actual),
            'runtime_DSP_evidence': False, 'generated_DSP_executions': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--model-child', action='store_true')
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute usage path before attempt')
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
         'planned_counts': COUNTS, 'prior_actual_budget': SEED, 'generated_DSP_executions': 0,
         'unchanged_retry_authorized': False})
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
        architecture = context['inherited']['inherited']['parent'].architecture()
        need(not A.exists() and not T.exists(), 'fresh C096 output/temp roots')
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
        outcome = {'status': 'C096_64_FRAME_MODELED_TESTS_PASS', 'semantics': inspect(context),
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
        raise RuntimeError('C096 failed; retained work forbids unchanged retry')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C096 finite machine gate passed; native coverage remains18 profiles/0 complete cells')


if __name__ == '__main__':
    main()
