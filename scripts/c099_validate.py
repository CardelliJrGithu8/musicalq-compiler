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
SELF, PARENT = P / 'scripts/c099_validate.py', P / 'scripts/c098_validate.py'
H, PD, A, B, T = (P / name for name in ('artifacts/development-C099', 'docs/development/C099',
    'artifacts/checkpoint-C099-01', 'artifacts/build-C099-01', 'artifacts/temp-C099-01'))
FREEZE, REVIEW, INPUTS, BEFORE = (PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md',
    H / 'INPUTS_01.json', H / 'BEFORE_SOURCE_01.json')
PARENT_SHA = '76b3283b64d4dcf1e196d1c7d7d2a51d02a05c8b89f8b716dea6bd233840dbff'
PARENT_REVIEW_SHA = '7b8ad906b218f725cb60761e812d717a31e4b44f2028131e0d08313b3961d679'
BEFORE_SHA = '395d4dc26afa455f98ee97f4d77341b93c575f559cd39e7947768883c3ad53c5'
PARENT_FREEZE_SHA = '8920ba5dc16f4f8a49d5a174d1db7e9377738f068b4779761c7c3d73baac7f7c'
PARENT_CLOSED_SHA = '05a1ff79ce93d53b7490874aa75cb5316dcdbe04bc5c14ff2160fa050f2db012'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
UNIT = P / 'src/processing_tests.rs'
OLD_UNIT_SHA = 'e3e20b4e1963f30db918b2e858f9ad90da824c416e9fd2a0c2efd2441376e088'
METHOD = 'processing::tests::actual_allocations_must_match_the_certified_private_shape'
RECOVERY_LABELS = ['DYNAMIC_ALLOCA', 'EXTRA_FIXED_ALLOCA', 'CONTEXT_COUNT', 'BLOCK_ALIGNMENT']
REQUIRED_C, REQUIRED_D = 102750590909, 4294967296
OUTPUT_CAP, TEMP_CAP, BUILD_CAP = 67108864, 67108864, 268435456


def need(ok, reason):
    if not ok:
        raise ValueError('C099 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            digest.update(block)
    return digest.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata size before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'actual metadata size')
    return json.loads(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'metadata retained prefix exceeded cap')


def authenticated(record, context):
    path = Path(record['path'])
    need(path.is_absolute() and context['frozen']['sources'].get(str(path)) == record['sha256'], 'frozen bound path')
    context['job_api'].ordinary(path)
    need(sha(path) == record['sha256'], 'physical bound identity ' + str(path))
    return path


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and
         sys.flags.dont_write_bytecode and Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha, 'exact source review')
    frozen = read(FREEZE)
    frozen['_freeze_sha256'], frozen['_review_sha256'] = sha(FREEZE), review_sha
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C099_SOURCE_ACCEPTED' in text and frozen['_freeze_sha256'] in text, 'accepted source freeze')
    need(sha(SELF) == frozen['runner_sha256'] == frozen['sources'].get(str(SELF)) and
         sha(INPUTS) == frozen['inputs_sha256'] == frozen['sources'].get(str(INPUTS)) and
         sha(PARENT) == PARENT_SHA == frozen['sources'].get(str(PARENT)) and sha(BEFORE) == BEFORE_SHA,
         'exact current and inherited definitions before import')
    inputs, before = read(INPUTS), read(BEFORE)
    need(inputs['schema'] == 'C099-inputs-v1' and inputs['status'] == 'C099_SOURCE_EPOCH_READY' and
         inputs['before_source'] == bound(BEFORE) and before['parent_commit'] ==
         'f2022bc578a6b915cc285dd343ae515064c4c293' and
         frozen['parent_commit'] == inputs['parent_commit'] == before['parent_commit'] and
         before['parent_freeze']['sha256'] == PARENT_FREEZE_SHA and
         before['parent_source_review']['sha256'] == PARENT_REVIEW_SHA and
         before['parent_closed']['sha256'] == PARENT_CLOSED_SHA, 'closed failed C098 parent authority')
    for record in (before['parent_freeze'], before['parent_source_review'], before['parent_closed']):
        need(sha(record['path']) == record['sha256'], 'parent import authority')
    spec = importlib.util.spec_from_file_location('_c098_metadata_for_c099', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    inherited = parent.admission(PARENT_REVIEW_SHA)
    context = {'parent': parent, 'inherited': inherited, 'frozen': frozen, 'inputs': inputs, 'before': before,
               **{key: inherited[key] for key in ('job_api', 'helper', 'q')}}
    for key in ('historical_aliases', 'current_sources', 'fast_sources', 'source_namespaces',
                'optional_configuration_presence', 'tools', 'resource_policy'):
        need(frozen[key] == inputs[key], 'frozen input field ' + key)
    need(frozen['resource_policy'] == {'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D,
         'output_cap_bytes': OUTPUT_CAP, 'temporary_cap_bytes': TEMP_CAP, 'build_cap_bytes': BUILD_CAP} and
         frozen['expected_reset'] == 1793293898 and frozen['remaining_percentage_floor'] is None and
         frozen['selected_private_method'] == METHOD and frozen['expected_recovery_labels'] == RECOVERY_LABELS and
         frozen['expected_CLI_commands'] == 13 and frozen['expected_retained_negative_controls'] == 23 and
         frozen['expected_unique_negative_controls'] == 25 and frozen['expected_negative_observations'] == 27 and
         all(frozen[key] is False for key in ('generated_DSP_execution_authorized',
             'old_campaign_replay_authorized', 'unchanged_retry_authorized')), 'selective recovery scope')
    need(frozen['command_helper_sha256'] == HELPER_SHA == sha(P / 'scripts/c097_bounded_command.py') and
         inputs['tools'] == inherited['frozen']['tools'] and len(inputs['tools']) == 9 and
         inputs['optional_configuration_presence'] == inherited['frozen']['optional_configuration_presence'],
         'unchanged qualified helper, tool and configuration policy')
    for record in [inputs['environment_definition'], inputs['frontend_rlib'], *inputs['roles'].values()]:
        authenticated(record, context)
    return context


def source_check(context, full=True):
    frozen, old, api = context['frozen'], context['inherited']['frozen'], context['job_api']
    need(sha(FREEZE) == frozen['_freeze_sha256'] and sha(REVIEW) == frozen['_review_sha256'] and
         sha(INPUTS) == frozen['inputs_sha256'] and sha(BEFORE) == BEFORE_SHA, 'unchanged current authority')
    aliases = context['inputs']['historical_aliases']
    need(len(aliases) == 1 and aliases == context['before']['candidate_historical_aliases'], 'single exact test alias')
    alias = aliases[0]
    need(alias['logical_path'] == str(UNIT) and alias['sha256'] == OLD_UNIT_SHA == old['sources'][str(UNIT)] and
         alias['bytes'] == 9875 and Path(alias['physical_path']).stat().st_size == 9875 and
         frozen['current_sources'][str(UNIT)] != OLD_UNIT_SHA, 'separate original and corrected private source')
    expected = dict(frozen['sources'] if full else frozen['fast_sources'])
    need(len(old['sources']) == 1062, 'all original physical expectations')
    for logical, digest in old['sources'].items():
        physical = alias['physical_path'] if logical == str(UNIT) else logical
        need(frozen['sources'].get(physical) == digest, 'every old physical source through exact alias')
        if full:
            expected[physical] = digest
    seen = set()
    for path, digest in expected.items():
        need(Path(path).is_absolute() and path.casefold() not in seen and
             re.fullmatch('[0-9a-f]{64}', digest) is not None, 'unique absolute physical pin')
        seen.add(path.casefold()); api.ordinary(path)
        need(sha(path) == digest, 'physical source ' + path)
    need(set(frozen['source_namespaces']) == set(old['source_namespaces']) and
         sorted(map(len, frozen['source_namespaces'].values())) == [14, 16, 31, 62], 'unchanged four namespace roots/counts')
    for root, names in frozen['source_namespaces'].items():
        need(api.namespace(Path(root)) == names == old['source_namespaces'][root], 'complete source membership ' + root)
        for name in names:
            path = str(Path(root) / name)
            need(frozen['fast_sources'].get(path) == frozen['current_sources'].get(path) == frozen['sources'].get(path),
                 'all current namespace members directly pinned')
            if Path(path).suffix == '.rs':
                text = Path(path).read_text(encoding='utf-8')
                includes = re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', text)
                includes += re.findall(r'#\s*\[\s*path\s*=\s*"([^"\n]+)"\s*\]', text)
                need(all(str((Path(path).parent / value).resolve()) in frozen['fast_sources'] for value in includes),
                     'static Rust source dependency pinned')
    for path, digest in frozen['optional_configuration_presence'].items():
        need((digest is None and not Path(path).exists()) or
             (digest is not None and sha(path) == digest == frozen['fast_sources'].get(path)), 'config presence')
    need(all(frozen['sources'].get(path) == digest == frozen['fast_sources'].get(path)
             for path, digest in frozen['tools'].items()), 'all nine tool identities')
    closed = {}
    if full:
        for name, trees, roots, wanted in [
                ('C098', context['before']['closed_trees'], ('artifacts/development-C098', 'docs/development/C098',
                    'artifacts/checkpoint-C098-01', 'artifacts/temp-C098-01'), (65, 2656490)),
                ('C097', context['inherited']['before']['closed_trees'], ('artifacts/development-C097', 'docs/development/C097',
                    'artifacts/checkpoint-C097-01', 'artifacts/temp-C097-01'), (139, 4410468))]:
            value = context['q'].closed_trees(api, trees, tuple(P / root for root in roots))
            need(value == dict(zip(('files_hashed', 'bytes_hashed'), wanted)), 'complete closed ' + name)
            closed[name] = value
    return {'historical_physical_sources': 1062, 'physical_sources_checked': len(expected),
            'historical_aliases': aliases, 'current_namespace_counts': {k: len(v) for k, v in frozen['source_namespaces'].items()},
            'tools': 9, 'optional_configurations': 23, 'closed_parents': closed, 'full_history': full,
            'freeze_sha256': frozen['_freeze_sha256'], 'old_campaign_replays': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    api = context['job_api']
    output = [api.inventory(path, True) for path in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    total = sum(row['bytes'] for row in output) + SELF.stat().st_size
    actual = old
    for depth in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [key for key in actual if key.startswith('inherited_C')]
        need(len(keys) == 1, 'single bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'resource ancestry bound')
    errors = list(old['errors'])
    if actual['free_c_bytes'] < REQUIRED_C or actual['free_d_bytes'] < REQUIRED_D:
        errors.append('C099 free disk below all old holds plus256MiB build/64MiB output/64MiB temp')
    if total > OUTPUT_CAP or build['bytes'] > BUILD_CAP or temporary['bytes'] > TEMP_CAP:
        errors.append('C099 output/build/temp cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('C099 nested capture exceeds observed2MiB file bound')
    return {'observed_at': int(time.time()), 'inherited_C098': old, 'output': output, 'build': build,
            'temporary': temporary, 'operational_source_bytes': SELF.stat().st_size, 'output_total_bytes': total,
            'output_cap_bytes': OUTPUT_CAP, 'build_cap_bytes': BUILD_CAP, 'temporary_cap_bytes': TEMP_CAP,
            'required_c_bytes': REQUIRED_C, 'required_d_bytes': REQUIRED_D, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def markers(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'marker stream size before allocation')
    with Path(path).open('rb') as source:
        raw = source.read(2 * 1024**2 + 1)
    need(len(raw) <= 2 * 1024**2, 'retained raw marker stream cap')
    rows = {}
    for line in raw.splitlines():
        match = re.search(rb'C098_([A-Z_]+)=(.*)$', line)
        if match:
            rows.setdefault(match[1].decode(), []).append(json.loads(match[2]))
    return raw, rows


def retained_results(context):
    roles, parent = context['inputs']['roles'], context['parent']
    compiled, literal = read(roles['build_receipt']['path']), read(roles['literal_review']['path'])
    need(compiled['status'] == 'C098_BUILD_PASS' and compiled['source_freeze_sha256'] == PARENT_FREEZE_SHA and
         compiled['runner_sha256'] == PARENT_SHA and compiled['command_helper_sha256'] == HELPER_SHA and
         compiled['compiler_artifact_count'] == 42 and len(compiled['artifact_files']) == 84, 'retained build authority')
    need('Status: C098_ACTUAL_BUILD_AND_PARTIAL_TEST_DATA_ACCEPTED' in Path(roles['partial_review']['path']).read_text() and
         literal['status'] == 'C098_PARTIAL_LITERAL_DATA_ACCEPTED_TEST_PHASE_FAILED' and
         literal['integration_methods_passed'] == 3 and literal['private_methods_passed'] == 6 and
         literal['private_methods_failed'] == 1 and literal['test_phase_passed'] is False and
         sorted(literal['unreached_controls']) == ['BLOCK_ALIGNMENT', 'CONTEXT_COUNT'], 'accepted partial outcomes, not phase pass')
    need(all(literal[key] == roles[key] for key in ('integration_stdout', 'private_stdout', 'private_stderr')),
         'literal partial review joins exact retained streams')
    integration, rows = markers(roles['integration_stdout']['path'])
    private, old = markers(roles['private_stdout']['path'])
    need(re.findall(rb'^test result: ok\. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;', integration, re.M) and
         re.findall(rb'^test result: FAILED\. 6 passed; 1 failed; 0 ignored; 0 measured; 51 filtered out;', private, re.M),
         'retained actual integration/private summaries')
    wanted = {'PROCESSING_' + name for name in ('INCOMING', 'COMPUTED', 'LATCHED', 'DYADIC')} | {'REQUEST_REJECTION'}
    need(set(rows) == wanted and all(len(v) == (3 if k == 'REQUEST_REJECTION' else 1) for k, v in rows.items()),
         'exact retained integration markers')
    labels = [name for name in parent.CONTROL_LABELS if name not in ('CONTEXT_COUNT', 'BLOCK_ALIGNMENT')]
    need(set(old) == {'CONTROL_' + name for name in labels} | {'ACYCLIC_HELPER'} and
         all(len(value) == 1 for value in old.values()), 'exact retained23 controls and finite positive')
    for name in ('INCOMING', 'COMPUTED', 'LATCHED', 'DYADIC'):
        parent.report(rows['PROCESSING_' + name][0], 'permitted', name.lower(), {'frames': 4096, 'events': 4096})
    for value, request in zip(rows['REQUEST_REJECTION'],
            [{'frames': 4097, 'events': 0}, {'frames': 1, 'events': 4097}, {'frames': 0, 'events': 1}]):
        parent.report(value, 'violation', 'request.aud', request)
    violations = {'BODY_ALLOCATOR', 'TRANSITIVE_ALLOCATOR', 'VIOLATION_DOMINATES_UNKNOWN'}
    for label in labels:
        parent.report(old['CONTROL_' + label][0], 'violation' if label in violations else 'unknown',
                      'changed-ir.aud', {'frames': 64, 'events': 64})
    parent.report(old['ACYCLIC_HELPER'][0], 'permitted', 'changed-ir.aud', {'frames': 64, 'events': 64})
    before = read(roles['test_postcheck']['path'])
    need(before['action_error'] and before['errors'] == [] and before['receipt'] is None and
         read(roles['test_failure']['path'])['action_error'] == before['action_error'], 'preserved failed phase and passing postchecks')
    return {'compiled': compiled, 'integration_markers': rows, 'private_markers': old,
            'retained_integration_methods': 3, 'retained_private_methods': 6, 'retained_negative_controls': 23,
            'retained_finite_helper_positive': 1, 'old_test_phase_passed': False,
            'build_receipt': roles['build_receipt'], 'partial_review': roles['partial_review'],
            'literal_review': roles['literal_review'], 'integration_stdout': roles['integration_stdout'],
            'private_stdout': roles['private_stdout'], 'private_stderr': roles['private_stderr'],
            'retained_command_controls': parent.retained_controls(context['inherited'])}


def environment(context):
    value = read(context['inputs']['environment_definition']['path'])
    env = dict(value['environment'])
    env.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P),
               MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'test/library'))
    need(env['CARGO_BUILD_JOBS'] == '1' and env['CARGO_INCREMENTAL'] == '0' and
         env['RUSTFLAGS'] == '-C target-cpu=x86-64 -C no-vectorize-loops -C no-vectorize-slp' and
         env['PROCESSOR_ARCHITECTURE'] == 'AMD64' and len({key.upper() for key in env}) == len(env) and
         not any(key in env for key in ('RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'CARGO_ENCODED_RUSTFLAGS',
             'RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTDOCFLAGS')) and
         all(type(k) is str and type(v) is str and '\0' not in k + v for k, v in env.items()), 'explicit held child environment')
    return env


def compile_argv(context, env):
    rlib = authenticated(context['inputs']['frontend_rlib'], context)
    rustc, linker = env['RUSTC'], env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER']
    need(rustc in context['frozen']['tools'] and linker in context['frozen']['tools'], 'pinned rustc and explicit linker')
    return [rustc, '--crate-name', 'musicalqcompiler', '--edition=2021', '--test', str(P / 'src/lib.rs'), '--emit=link',
            '-C', 'opt-level=0', '-C', 'debuginfo=2', '-C', 'debug-assertions=yes', '-C', 'overflow-checks=yes',
            '-C', 'target-cpu=x86-64', '-C', 'no-vectorize-loops', '-C', 'no-vectorize-slp',
            '-C', 'metadata=c099_allocation_selector_01', '-C', 'linker=' + linker,
            '-L', 'dependency=' + str(rlib.parent), '--extern', 'musicalqlang=' + str(rlib),
            '-o', str(B / 'c099_processing_tests.exe')]


def build(context, invoke, env):
    need(not any(path.exists() for path in (A, B, T)), 'fresh recovery build/output/temp roots')
    for path in (A, B, T):
        path.mkdir()
    root = A / 'build'; root.mkdir()
    prior = retained_results(context)
    argv = compile_argv(context, env)
    need(argv == context['frozen']['rustc_argv'], 'exact reconstructed frozen direct-rustc command')
    raw, result = invoke(argv, env, root / 'rustc', {'path': argv[0], 'sha256': context['frozen']['tools'][argv[0]]})
    image = B / 'c099_processing_tests.exe'
    context['job_api'].ordinary(image)
    files = {str(path): {'sha256': sha(path), 'bytes': path.stat().st_size}
             for path in sorted(B.rglob('*')) if path.is_file()}
    need(str(image) in files and len(files) <= 8 and all(Path(path).suffix in ('.exe', '.pdb') for path in files),
         'bounded actual direct-rustc executable/debug inventory')
    save(root / 'ARTIFACTS_01.json', files)
    return {'status': 'C099_SELECTIVE_LIBTEST_BUILD_PASS', 'inputs': bound(INPUTS), 'source_freeze_sha256': sha(FREEZE),
            'runner_sha256': sha(SELF), 'command_helper_sha256': HELPER_SHA, 'rustc_result': bound(root / 'rustc.result.json'),
            'rustc_argv': argv, 'argv_is_reconstructed_not_retained_Cargo_internal_invocation': True,
            'frontend_rlib': context['inputs']['frontend_rlib'], 'artifact_files': files, 'test_executable': bound(image),
            'retained_build_receipt': prior['build_receipt'], 'Cargo_commands': 0, 'test_harness_executions': 0,
            'generated_DSP_executions': 0, 'old_campaign_replays': 0}


def test(context, invoke, env):
    prior = retained_results(context)
    build_receipt_path = A / 'build/RECEIPT_01.json'
    compiled = read(build_receipt_path)
    post = read(H / 'BUILD_POSTCHECK_01.json')
    need(compiled['status'] == 'C099_SELECTIVE_LIBTEST_BUILD_PASS' and compiled['source_freeze_sha256'] == sha(FREEZE) and
         compiled['runner_sha256'] == sha(SELF) and compiled['frontend_rlib'] == context['inputs']['frontend_rlib'] and
         compiled['inputs'] == bound(INPUTS) and compiled['command_helper_sha256'] == HELPER_SHA and
         compiled['rustc_argv'] == context['frozen']['rustc_argv'], 'same admitted recovery build')
    need(post['action_error'] is None and post['errors'] == [] and post['receipt'] == bound(build_receipt_path) and
         post['source_freeze'] == bound(FREEZE), 'clean independent build postchecks bound to actual receipt')
    for path, record in compiled['artifact_files'].items():
        need(Path(path).is_relative_to(B) and sha(path) == record['sha256'] and Path(path).stat().st_size == record['bytes'],
             'unchanged recovery build artifact')
    image = compiled['test_executable']
    need(compiled['artifact_files'][image['path']]['sha256'] == image['sha256'], 'selected actual corrected lib-test')
    root = A / 'test'; root.mkdir()
    raw, result = invoke([image['path'], '--exact', METHOD, '--test-threads=1', '--nocapture'], env, root / 'allocation', image)
    need(re.findall(rb'^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 57 filtered out;', raw, re.M) and
         Path(str(root / 'allocation') + '.stderr').read_bytes() == b'', 'only corrected method passed')
    unused, rows = markers(root / 'allocation.stdout')
    need(set(rows) == {'CONTROL_' + name for name in RECOVERY_LABELS} and all(len(value) == 1 for value in rows.values()),
         'exact four allocation reports, no other methods replayed')
    for label in RECOVERY_LABELS:
        value = context['parent'].report(rows['CONTROL_' + label][0], 'unknown', 'changed-ir.aud', {'frames': 64, 'events': 64})
        cause = ('dynamic/unsupported allocation extent or arithmetic overflow' if label == 'DYNAMIC_ALLOCA' else
                 'allocation does not match certified context/block type, count, extent and alignment')
        need(any(cause in diagnostic['message'] for diagnostic in value['diagnostics']), 'specific allocation cause ' + label)
    for label in RECOVERY_LABELS[:2]:
        need(rows['CONTROL_' + label] == prior['private_markers']['CONTROL_' + label], 'repeated partial report unchanged')
    cli = prior['compiled']['audioc']
    authenticated(cli, context)
    checks = context['parent'].cli_checks(context['inherited'], invoke, env, cli, root)
    merged = dict(prior['private_markers']); merged.update(rows)
    need(len([key for key in merged if key.startswith('CONTROL_')]) == 25, 'combined distinct25 controls')
    return {'status': 'C099_SELECTIVE_PROCESSING_RECOVERY_PASS', 'inputs': bound(INPUTS),
            'source_freeze_sha256': sha(FREEZE), 'runner_sha256': sha(SELF), 'command_helper_sha256': HELPER_SHA,
            'build_receipt': bound(build_receipt_path), 'build_postcheck': bound(H / 'BUILD_POSTCHECK_01.json'), 'retained_results': prior,
            'retained_command_controls': prior['retained_command_controls'], 'fresh_allocation_method': METHOD,
            'fresh_private_methods': 1, 'retained_private_methods': 6, 'combined_private_methods': 7,
            'retained_integration_methods': 3, 'integration_replays': 0, 'other_private_method_replays': 0,
            'passing_methods_across_qualified_runs': 10, 'fresh_commands_across_build_and_test': 15,
            'total_primary_commands_including_C098': 18,
            'fresh_negative_control_observations': 4, 'retained_negative_control_observations': 23,
            'total_negative_control_observations': 27, 'unique_negative_controls': 25,
            'repeated_control_labels': RECOVERY_LABELS[:2], 'newly_reached_control_labels': RECOVERY_LABELS[2:],
            'violation_controls': 3, 'unknown_controls': 22, 'fresh_library_json_markers': rows,
            'negative_observation_counts': {'violation': 3, 'unknown': 24},
            'combined_private_json_markers': merged, 'CLI_checks': checks, 'CLI_command_count': 13,
            'fresh_test_harness_commands': 1, 'fresh_command_control_executions': 0,
            'old_C098_test_phase_passed': False, 'generated_DSP_executions': 0, 'old_model_campaigns_replayed': 0}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', required=True, choices=('build', 'test'))
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    api = context['job_api']; windows, usage = api.Windows(), api.Usage(args.usage_context)
    usage.check()
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {'phase': args.phase, 'runner': bound(SELF), 'source_freeze': bound(FREEZE),
         'source_review': bound(REVIEW), 'inputs': bound(INPUTS), 'usage_context': bound(args.usage_context),
         'unchanged_retry_authorized': False, 'generated_DSP_execution_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, env, stem, executable, **kwargs):
        return context['helper'].command(api, windows, usage, argv, env, stem, executable,
            lambda: source_check(context, full=False), resource_provider, **kwargs)
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        outcome = build(context, invoke, env) if args.phase == 'build' else test(context, invoke, env)
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {'action_error': error, 'completed_outcome': outcome,
             'phase': args.phase, 'generated_DSP_executions': 0, 'unchanged_retry_authorized': False})
    finally:
        for label, action in [('source', lambda: source_check(context)),
                              ('resources', lambda: resource_provider('postcheck')), ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(receipt) if receipt.exists() else None, 'source_freeze': bound(FREEZE),
             'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'phase passed with independent full postchecks')
    print('C099 ' + args.phase + ' PASS; selective compiler validation only; zero generated DSP executions')


if __name__ == '__main__':
    main()
