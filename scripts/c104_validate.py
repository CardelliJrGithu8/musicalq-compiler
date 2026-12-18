import argparse
import ast
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import sys
import traceback

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF, PARENT = P / 'scripts/c104_validate.py', P / 'scripts/c103_validate.py'
H, PD, A, B, T = (P / x for x in ('artifacts/development-C104', 'docs/development/C104',
    'artifacts/checkpoint-C104-01', 'artifacts/build-C104-01', 'artifacts/temp-C104-01'))
INPUTS, FREEZE, REVIEW = H / 'INPUTS_01.json', PD / 'SOURCE_FREEZE_01.json', PD / 'SOURCE_REVIEW_01.md'
HARNESS, EMISSION, LINK = PD / 'internal_llvm_emission_01.rs', A / 'emission', B / 'link'
PARENT_SHA = '4afa507d67bd9d15778f333bc934d198505ea1a3c6603eda2d48a69c9d2cc55a'
PARENT_FREEZE_SHA = '0fef99ea790894090aa2cee648da21ee6673abfdcaa3d5cd29dc33b645810b98'
PARENT_REVIEW_SHA = 'd67b4c8e0f15223c4d6cc0c5466046ebea9a37947f851763316083d30c0a940f'
CLOSED = P / 'artifacts/development-C103/CLOSED_01.json'
CLOSED_SHA = 'b642cfdfb81da578007d04d16805b6a3fcc629e6d9abcb8dfacae88b81ef1e0c'
HELPER_SHA = '5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9'
HARNESSSHA = 'c5c5097e75a980a11721debacdd6d920a8c6e00579fb17bed5f34e0b2705e2bb'
POLICY = {'required_c_bytes': 103355619261, 'required_d_bytes': 4294967296,
          'build_cap_bytes': 67108864, 'output_cap_bytes': 16777216, 'temporary_cap_bytes': 16777216}
EXPORTS = ['mq_tick_v1', 'mq_process_v1', 'mq_query_v1']
CONTROL_EXPECTATIONS = {
    'descriptor-header': {'byte_offset': 0, 'xor': 1, 'boundary': 'descriptor-header', 'reason': 'exact descriptor header'},
    'embedded-query': {'literal_byte_index': 0, 'xor': 1, 'boundary': 'embedded-query', 'reason': 'exact embedded query bytes'},
}


def need(value, reason):
    if not value:
        raise ValueError('C104 refused: ' + reason)


def sha(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def unique(rows):
    result = {}
    for key, value in rows:
        need(key not in result, 'duplicate JSON key')
        result[key] = value
    return result


def decode(raw):
    return json.loads(raw, object_pairs_hook=unique,
        parse_constant=lambda value: need(False, 'nonfinite JSON constant ' + value))


def read(path):
    need(Path(path).stat().st_size <= 2 * 1024**2, 'metadata bound before allocation')
    return decode(Path(path).read_bytes())


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    with Path(path).open('xb') as output:
        output.write(raw[:2 * 1024**2])
    need(len(raw) <= 2 * 1024**2, 'metadata bounded prefix retained')


def inherited_context():
    need(sha(PARENT) == PARENT_SHA, 'exact parent before normal import')
    spec = importlib.util.spec_from_file_location('_c103_metadata_for_c104', PARENT)
    parent = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parent)
    need(sha(parent.FREEZE) == PARENT_FREEZE_SHA and sha(parent.REVIEW) == PARENT_REVIEW_SHA, 'fixed parent authority')
    old = parent.admission(PARENT_REVIEW_SHA)
    return {'parent': parent, 'inherited': old, **{key: old[key] for key in ('job_api', 'q', 'helper')}}


def closed_record():
    need(sha(CLOSED) == CLOSED_SHA, 'actual C103 closure')
    trees = read(CLOSED)['root_members_before_this_record']
    need(set(trees) == {str(P / x) for x in ('artifacts/development-C103', 'docs/development/C103',
         'artifacts/checkpoint-C103-01', 'artifacts/temp-C103-01')}, 'fixed four closed roots')
    row = trees[str(CLOSED.parent)]
    need(CLOSED.name not in row['files'], 'self-excluding closure record')
    row['files'][CLOSED.name] = {'bytes': CLOSED.stat().st_size, 'sha256': CLOSED_SHA}
    row['file_count'] += 1
    row['bytes'] += CLOSED.stat().st_size
    need(sum(x['file_count'] for x in trees.values()) == 74 and sum(x['bytes'] for x in trees.values()) == 1852783,
         'inclusive actual C103 population')
    return {'record': bound(CLOSED), 'trees': trees, 'files': 74, 'bytes': 1852783}


def make_inputs(context):
    old = context['inherited']['inputs']
    need(sha(HARNESS) == HARNESSSHA, 'reviewed harness')
    return {'schema': 'C104-inputs-v1', 'status': 'C104_INTERNAL_LLVM_INPUTS_READY',
            'parent_runner': bound(PARENT), 'parent_source_freeze': bound(context['parent'].FREEZE),
            'parent_source_review': bound(context['parent'].REVIEW), 'closed_C103': closed_record(),
            'compiler_rlib': old['compiler_rlib'], 'frontend_rlib': old['frontend_rlib'],
            'workload': old['package']['WORKLOAD_01.json'], 'harness': bound(HARNESS),
            'source': bound(P / 'examples/math_voice.aud'), 'resource_policy': POLICY,
            'runtime_admission': False, 'machine_admission': False, 'image_admission': False}


def admission(review_sha):
    need(os.name == 'nt' and sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and
         Path(__file__).resolve() == SELF, 'fixed isolated Windows runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) and sha(REVIEW) == review_sha, 'exact accepted source review')
    frozen = read(FREEZE)
    text = REVIEW.read_text(encoding='utf-8')
    need('Status: C104_SOURCE_ACCEPTED' in text and sha(FREEZE) in text and frozen['runner'] == bound(SELF) and
         frozen['inputs'] == bound(INPUTS), 'current accepted authority before inherited import')
    context = inherited_context()
    inputs = read(INPUTS)
    need(inputs == make_inputs(context) and frozen['parent'] == {key: inputs[key] for key in
         ('parent_runner', 'parent_source_freeze', 'parent_source_review')}, 'compact fixed parent and actual roles')
    need(context_exact(frozen['resource_policy'], POLICY) and context_exact(frozen['expected_commands'], {'build': 1, 'emit': 1, 'artifacts': 7}) and
         context_exact(frozen['control_expectations'], CONTROL_EXPECTATIONS) and type(frozen['expected_controls']) is int and frozen['expected_controls'] == 2 and
         frozen['expected_reset'] == 1793382055 and frozen['remaining_percentage_floor'] is None and
         frozen['tools'] == context['inherited']['frozen']['tools'] and frozen['command_helper_sha256'] == HELPER_SHA and
         all(frozen[key] is False for key in ('unchanged_retry_authorized', 'old_campaign_replay_authorized',
              'reference_host_DSP_benchmark_authorized')), 'finite default construction scope')
    need(frozen['status'] == 'SOURCE_FROZEN_NOT_EXECUTED' and frozen['execution_authorized'] is False,
         'metadata freeze grants no producing permission')
    records = [frozen['runner'], frozen['inputs'], frozen['producer'], frozen['runner_source_review'],
               frozen['harness_source_review'], inputs['harness'], inputs['source'], inputs['workload'],
               inputs['closed_C103']['record'], inputs['compiler_rlib'], inputs['frontend_rlib'],
               *(inputs[key] for key in ('parent_runner', 'parent_source_freeze', 'parent_source_review'))]
    for record in records:
        need(frozen['additional_sources'].get(record['path']) == record['sha256'], 'every consumed role additionally pinned')
    context.update(inputs=inputs, frozen=frozen, source_freeze=bound(FREEZE), source_review=bound(REVIEW))
    return context


def source_check(context, full=True):
    need(context['source_freeze'] == bound(FREEZE) and context['source_review'] == bound(REVIEW) and
         context['frozen']['inputs'] == bound(INPUTS), 'unchanged current authorities')
    old = context['parent'].source_check(context['inherited'], full)
    seen = set()
    for path, digest in context['frozen']['additional_sources'].items():
        need(Path(path).is_absolute() and path.casefold() not in seen and re.fullmatch('[0-9a-f]{64}', digest), 'unique absolute additional source')
        seen.add(path.casefold())
        context['job_api'].ordinary(path)
        need(sha(path) == digest, 'additional physical input ' + path)
    for name in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', HARNESS.read_text(encoding='utf-8')):
        need(str((HARNESS.parent / name).resolve()) in context['frozen']['additional_sources'], 'complete current include closure')
    closed = None
    if full:
        row = context['inputs']['closed_C103']
        closed = context['q'].closed_trees(context['job_api'], row['trees'], tuple(Path(x) for x in row['trees']))
        need(closed == {'files_hashed': 74, 'bytes_hashed': 1852783}, 'exact closed C103 evidence')
    return {'inherited_C103': old, 'additional_sources_checked': len(context['frozen']['additional_sources']),
            'closed_C103': closed, 'full_history': full, 'source_freeze': bound(FREEZE), 'project_semantic_calls': 0}


def resources(context, windows, job=None, include_git=False):
    old = context['parent'].resources(context['inherited'], windows, job, include_git)
    actual = old
    for _ in range(64):
        if 'free_c_bytes' in actual:
            break
        keys = [x for x in actual if x.startswith('inherited_C')]
        need(len(keys) == 1, 'bounded resource ancestry')
        actual = actual[keys[0]]
    else:
        need(False, 'resource ancestry bound')
    api = context['job_api']
    output = [api.inventory(x, True) for x in (H, PD, A)]
    build, temporary = api.inventory(B), api.inventory(T)
    total = sum(x['bytes'] for x in output) + SELF.stat().st_size
    errors = list(old['errors'])
    if actual['free_c_bytes'] < POLICY['required_c_bytes'] or actual['free_d_bytes'] < POLICY['required_d_bytes']:
        errors.append('retained holds plus C104 additional96MiB')
    if total > POLICY['output_cap_bytes'] or build['bytes'] > POLICY['build_cap_bytes'] or temporary['bytes'] > POLICY['temporary_cap_bytes']:
        errors.append('C104 output/build/temp caps')
    if any(x['nested_stream_overflows'] for x in output):
        errors.append('observed nested stream cap')
    return {'inherited_C103': old, 'output': output, 'build': build, 'temporary': temporary,
            'output_total_bytes': total, 'operational_runner_bytes': SELF.stat().st_size, **POLICY, 'errors': errors,
            'disk_and_file_caps_are_polled_observations': True}


def environment(context):
    env = context['parent'].environment(context['inherited'])
    env.update(TEMP=str(T), TMP=str(T), CARGO_TARGET_DIR=str(B), CARGO_MANIFEST_DIR=str(P), MUSICALQ_TEST_ARTIFACT_ROOT=str(A))
    return env


def compile_command(context, env):
    old = context['parent'].compile_command(context['inherited'], env)
    replacements = {str(context['parent'].HARNESS): str(HARNESS), 'c103_program_plan_inspection': 'c104_internal_llvm_emission',
        'metadata=c103_program_plan_inspection_01': 'metadata=c104_internal_llvm_emission_01',
        str(context['parent'].B / 'c103_program_plan_inspection.exe'): str(B / 'c104_internal_llvm_emission.exe')}
    return [replacements.get(x, x) for x in old]


def artifact_commands(env):
    tools = Path(env['MUSICALQ_LLVM_BIN'])
    clang, lld = str(tools / 'clang.exe'), str(tools / 'lld-link.exe')
    ir, obj, dll = str(EMISSION / 'llvm.ll'), str(LINK / 'llvm.obj'), str(LINK / 'llvm.dll')
    common = ['--target=x86_64-pc-windows-msvc', '-march=x86-64', '-ffp-contract=off', '-O3', '-x', 'ir']
    return [('clang-version', [clang, '--version']), ('lld-version', [lld, '--version']),
        ('object', [clang, *common, '-mno-incremental-linker-compatible', '-c', ir, '-o', obj]),
        ('optimized-ir', [clang, *common, '-S', '-emit-llvm', ir, '-o', str(LINK / 'llvm.optimized.ll')]),
        ('objdump', [str(tools / 'llvm-objdump.exe'), '-d', '--disassemble-symbols=mq_tick_v1,mq_process_v1', '--x86-asm-syntax=intel', obj]),
        ('link', [lld, '/dll', '/noentry', '/nodefaultlib', '/machine:x64', *('/export:' + x for x in EXPORTS),
            '/timestamp:0', '/nxcompat', '/dynamicbase', '/out:' + dll, obj]),
        ('readobj', [str(tools / 'llvm-readobj.exe'), '--file-headers', '--coff-exports', '--coff-imports', '--unwind', dll])]


def file_map(context, root):
    result = {}
    context['job_api'].ordinary(root, True)
    for path in sorted(root.iterdir()):
        context['job_api'].ordinary(path)
        need(path.is_file(), 'flat output namespace')
        result[path.name] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    return result


def harness_files(context):
    result = {}
    for path in sorted(B.iterdir()):
        if path == LINK and path.is_dir():
            context['job_api'].ordinary(path, True)
            continue
        context['job_api'].ordinary(path)
        need(path.name in ('c104_internal_llvm_emission.exe', 'c104_internal_llvm_emission.pdb') and path.is_file(), 'one harness outputs')
        result[path.name] = {'sha256': sha(path), 'bytes': path.stat().st_size}
    need('c104_internal_llvm_emission.exe' in result, 'actual harness exists')
    return result


def previous(context, phase, status):
    rp, pp = A / phase / 'RECEIPT_01.json', H / (phase.upper() + '_POSTCHECK_01.json')
    receipt, post = read(rp), read(pp)
    need(receipt['status'] == status and receipt['source_freeze'] == bound(FREEZE) and receipt['inputs'] == bound(INPUTS) and
         receipt['runner'] == bound(SELF) and post['action_error'] is None and post['errors'] == [] and
         post['receipt'] == bound(rp) and post['source_freeze'] == bound(FREEZE), 'clean bound predecessor phase')
    old_context = read(H / (phase.upper() + '_ATTEMPT_01.json'))['usage_context']
    current = read(context['usage_context']['path'])
    need(old_context != context['usage_context'] and current['usage']['observed_at'] >= post['checks']['usage_after']['checked_at'],
         'distinct fresh usage after predecessor clean postcheck')
    return receipt


class PayloadMismatch(ValueError):
    def __init__(self, boundary):
        self.boundary, self.reason = boundary, CONTROL_EXPECTATIONS[boundary]['reason']
        super().__init__(boundary + ': ' + self.reason)


def payload_check(value, boundary):
    if not value:
        raise PayloadMismatch(boundary)


def plan_identity(raw, plan):
    lines = raw.decode('utf-8').splitlines()
    need(lines[0] == f"scalar-tick-v3 MathVoice input=false context_words={plan['context_words']} fp_mode=0x9fc0" and
         lines[1] == 'state_types [' + ', '.join({'f32': 'F32', 'i32': 'I32', 'bool': 'Bool'}[x] for x in plan['state_types']) + ']',
         'actual typed Plan dump header')
    rows = []
    operations = {'Binary': {'Add': 6, 'Sub': 7, 'Mul': 8, 'Div': 9},
        'Compare': dict(zip(('Eq', 'Ne', 'Lt', 'Le', 'Gt', 'Ge'), range(11, 17))),
        'Boolean': {'And': 18, 'Or': 19, 'Eq': 20, 'Ne': 21}, 'IntBinary': {'Add': 25, 'Sub': 26, 'Mul': 27},
        'IntCompare': dict(zip(('Eq', 'Ne', 'Lt', 'Le', 'Gt', 'Ge'), range(28, 34)))}
    unary = {'Constant': 0, 'Parameter': 3, 'State': 4, 'Neg': 5, 'Not': 17, 'IntConstant': 23, 'IntNeg': 24, 'ToF32': 34}
    for index, line in enumerate(lines[2:-1]):
        match = re.fullmatch(r'v(\d+) = (.+) @ (\d+)\.\.(\d+)', line)
        need(match and int(match[1]) == index and 0 <= int(match[3]) <= int(match[4]) <= 692, 'bounded sequential Plan row')
        op = match[2]
        if op in ('Input', 'SampleRate'):
            row = [1 if op == 'Input' else 2, 0, 0, 0]
        else:
            match = re.fullmatch(r'(\w+)\(([^()]*)\)', op)
            need(match is not None, 'known Plan instruction serialization')
            name, args = match[1], match[2].split(', ')
            if name == 'BoolConstant':
                need(args in (['true'], ['false']), 'canonical Bool constant')
                row = [10, int(args[0] == 'true'), 0, 0]
            elif name in unary:
                need(len(args) == 1 and re.fullmatch(r'-?\d+', args[0]), 'integer Plan unary operand')
                row = [unary[name], int(args[0]) & 0xffffffff, 0, 0]
            elif name == 'Select':
                need(len(args) == 3 and all(re.fullmatch(r'\d+', x) for x in args), 'Select indices')
                row = [22, *map(int, args)]
            else:
                need(name in operations and len(args) == 3 and args[0] in operations[name] and
                     all(re.fullmatch(r'\d+', x) for x in args[1:]), 'known Plan binary operands')
                row = [operations[name][args[0]], int(args[1]), int(args[2]), 0]
        rows.extend(row)
    need(len(rows) == plan['value_count'] * 4, 'actual Plan row extent')
    footer = re.fullmatch(r'output v(\d+); commits (.+)', lines[-1])
    need(footer and int(footer[1]) == plan['output'], 'actual Plan footer output')
    writes = ast.literal_eval(footer[2])
    need(type(writes) is list and len(writes) == 16 and all(type(x) is tuple and len(x) == 2 and
         type(x[0]) is type(x[1]) is int and x[0] == n and 0 <= x[1] < plan['value_count'] for n, x in enumerate(writes)), 'actual ordered commit coverage')
    values = [3, 0, plan['value_count'], 16, 17, 16, plan['output'], *rows,
              *({'f32': 0, 'i32': 1, 'bool': 2}[x] for x in plan['state_types']),
              *(int(x, 16) for x in plan['state_initial_words'] + plan['parameter_initial_words']),
              *(x for pair in writes for x in pair)]
    return struct.pack('<' + 'I' * len(values), *values)


def check_payloads(descriptor, ir, dump, report):
    plan = report['plan']
    identity = plan_identity(dump, plan)
    header = [0x3143514d, 64 + len(identity), 1, 0, plan['context_words'], 16, 17, 4096, 1024, 0x9fc0, 0, 1, 1, len(identity), 0, 0]
    payload_check(len(descriptor) >= 64 and list(struct.unpack('<16I', descriptor[:64])) == header, 'descriptor-header')
    need(descriptor[64:] == identity, 'complete version3 descriptor identity/extent')
    literal = ''.join('\\%02X' % byte for byte in descriptor)
    query = ('\n@mq_descriptor_v1 = private constant [%d x i8] c"%s", align 8\ndefine ptr @mq_query_v1() nounwind {\nentry:\n  ret ptr @mq_descriptor_v1\n}\n' % (len(descriptor), literal)).encode()
    payload_check(report['query_ir_bytes'] == len(query) and ir.endswith(query) and ir.count(b'@mq_descriptor_v1 =') == 1,
                  'embedded-query')
    need(len(ir) == report['combined_ir_bytes'] == report['kernel_ir_bytes'] + len(query), 'one-unit kernel/query extent')
    need(sorted(re.findall(rb'^define [^\n@]*@(\w+)\(', ir, re.M)) == sorted(x.encode() for x in EXPORTS), 'exact three source definitions')


def emission_report(raw, files, workload):
    need(len(raw) <= 1024**2 and raw.endswith(b'\n') and raw.count(b'\n') == 1, 'bounded single JSON report')
    value = decode(raw)
    keys = set('schema version status stage error source entry_request language_revision output_directory output_directory_created payload_files kernel_ir_bytes query_ir_bytes combined_ir_bytes default_route intended_exports program plan program_plan_joins counters counter_scope object_produced image_produced artifact_admission runtime_admission'.split())
    need(type(value) is dict and set(value) == keys and value['schema'] == 'musicalqcompiler.internal-llvm-emission' and
         type(value['version']) is int and value['version'] == 1 and value['status'] == 'C104_INTERNAL_LLVM_EMISSION_REPORTED' and
         value['stage'] == 'complete' and value['error'] is None, 'complete actual emission report')
    exact = lambda a, b: context_exact(a, b)
    need(exact(value['source'], {'path': workload['source']['path'], 'embedded': True, 'utf8_bytes': workload['source']['bytes']}) and
         value['entry_request'] == workload['entry'] and value['language_revision'] == workload['language_revision'] and
         value['output_directory'] == 'artifacts/checkpoint-C104-01/emission' and value['output_directory_created'] is True,
         'source and exclusive output identity')
    need(exact(value['default_route'], {'api': 'llvm::emit', 'literals': 'legacy', 'tick_noimplicitfloat': False,
         'interval_divisions': 'legacy', 'query_api': 'module::llvm_query', 'compilation_units': 1}) and value['intended_exports'] == EXPORTS and
         all(value[x] is False for x in ('object_produced', 'image_produced', 'artifact_admission', 'runtime_admission')), 'unbroadened defaults/authority')
    counters = {x: 1 for x in ('frontend_compile_calls', 'plan_lower_calls', 'module_descriptor_calls', 'llvm_emit_calls', 'llvm_query_calls', 'plan_dump_calls')}
    counters.update({x: 0 for x in ('artifact_build_calls', 'tool_commands', 'reference_ticks', 'host_calls', 'generated_dsp_executions', 'benchmark_calls')})
    need(exact(value['counters'], counters) and value['counter_scope'] == 'explicit harness entrypoints; internal verification calls are not separately counted', 'exact explicit entrypoint counts')
    program, plan = value['program'], value['plan']
    need(type(program) is dict and set(program) == set('name has_input node_count parameter_count state_count table_count delay_count delay_write_count completion_present voice_group_count write_count output'.split()) and
         type(plan) is dict and set(plan) == set('name has_input value_count parameter_count state_count table_count completion_present write_count output context_words fp_mode parameter_initial_words state_initial_words state_types'.split()), 'exact Program/Plan report fields')
    for key, expected in {'name': 'MathVoice', 'has_input': False, 'parameter_count': 17, 'state_count': 16, 'table_count': 0, 'completion_present': False, 'write_count': 16}.items():
        need(exact(program[key], expected) and exact(plan[key], expected), 'current Program/Plan ' + key)
    need(exact(program['delay_count'], 0) and exact(program['delay_write_count'], 0) and exact(program['voice_group_count'], 1) and
         type(program['node_count']) is int and 0 < program['node_count'] <= 16384 and exact(plan['value_count'], program['node_count']) and
         type(plan['output']) is int and 0 <= plan['output'] < plan['value_count'] and exact(program['output'], plan['output']) and
         exact(plan['context_words'], 16 + plan['value_count'] + 2) and exact(plan['fp_mode'], 0x9fc0), 'actual value/context/resource bounds')
    need(exact(plan['parameter_initial_words'], workload['source_default_parameter_words']) and exact(plan['state_initial_words'], workload['source_default_persistent_words']) and
         exact(plan['state_types'], workload['expected_plan']['persistent_types']), 'C102 source raw vectors/types')
    joins = dict.fromkeys(('name', 'input', 'value_count', 'parameter_initial_words', 'state_initial_words', 'state_types',
        'ordered_writes', 'output', 'both_completion_none', 'both_table_free', 'program_delay_free'), True)
    need(exact(value['program_plan_joins'], joins), 'actual Program/Plan joins')
    names = ['llvm.descriptor.bin', 'llvm.ll', 'llvm.plan']
    need(exact(value['payload_files'], [{'name': x, 'bytes': files[x]['bytes']} for x in names]) and
         all(type(value[x]) is int and value[x] > 0 for x in ('kernel_ir_bytes', 'query_ir_bytes', 'combined_ir_bytes')), 'actual payload lengths')
    return value


def context_exact(a, b):
    if type(a) is not type(b):
        return False
    if type(b) is dict:
        return a.keys() == b.keys() and all(context_exact(a[k], v) for k, v in b.items())
    if type(b) is list:
        return len(a) == len(b) and all(context_exact(x, y) for x, y in zip(a, b))
    return a == b


def controls(context, report, descriptor, ir, dump):
    root = A / 'emit/controls'; root.mkdir()
    records = []
    for label, expected in CONTROL_EXPECTATIONS.items():
        changed_descriptor, changed_ir = descriptor, ir
        if label == 'descriptor-header':
            changed_descriptor = bytes([descriptor[0] ^ 1]) + descriptor[1:]
            changed = changed_descriptor
        else:
            anchor = re.search(rb'@mq_descriptor_v1 = private constant \[\d+ x i8\] c"', ir)
            need(anchor and ir[anchor.end():anchor.end() + 3] == b'\\4D', 'source-derived first query byte')
            at = anchor.end(); changed_ir = ir[:at] + b'\\4C' + ir[at + 3:]; changed = changed_ir
        path = root / (label + ('.bin' if label == 'descriptor-header' else '.ll'))
        need(len(changed) <= 2 * 1024**2, 'bounded changed payload')
        with path.open('xb') as output:
            output.write(changed)
        verdict = {'label': label, 'changed_payload': bound(path), 'expected': expected, 'actual_boundary': None,
                   'actual_reason': None, 'accepted_control': False, 'error': None, 'extra_SUT_calls': 0}
        try:
            check_payloads(changed_descriptor, changed_ir, dump, report)
        except PayloadMismatch as error:
            verdict.update(actual_boundary=error.boundary, actual_reason=error.reason,
                           accepted_control=error.boundary == expected['boundary'] and error.reason == expected['reason'])
        except BaseException:
            verdict['error'] = traceback.format_exc()
        vp = root / (label + '.verdict.json'); save(vp, verdict)
        need(verdict['accepted_control'] and verdict['error'] is None, 'intended typed payload control')
        records.append({'changed_payload': bound(path), 'verdict': bound(vp)})
    return records


def build(context, invoke, env):
    need(not any(x.exists() for x in (A, B, T)), 'fresh producing roots')
    for x in (A, B, T):
        x.mkdir()
    root = A / 'build'; root.mkdir()
    argv = compile_command(context, env)
    need(argv == context['frozen']['compile_command'], 'frozen one-build argv')
    deps = [context['inputs'][x] for x in ('compiler_rlib', 'frontend_rlib')]
    invoke(argv, root / 'harness', deps)
    return {'status': 'C104_EMISSION_HARNESS_BUILD_PASS', 'harness': bound(B / 'c104_internal_llvm_emission.exe'),
            'artifact_files': harness_files(context), 'compile_command': argv, 'fresh_commands': 1,
            'dependencies': {key: context['inputs'][key] for key in ('compiler_rlib', 'frontend_rlib')}}


def emit(context, invoke, env):
    compiled = previous(context, 'build', 'C104_EMISSION_HARNESS_BUILD_PASS')
    need(compiled['artifact_files'] == harness_files(context) and compiled['harness'] == bound(B / 'c104_internal_llvm_emission.exe') and
         compiled['compile_command'] == context['frozen']['compile_command'] and not EMISSION.exists(), 'unchanged build and fresh emission')
    root = A / 'emit'; root.mkdir()
    raw, _ = invoke([compiled['harness']['path']], root / 'harness', [compiled['harness']])
    files = file_map(context, EMISSION)
    need(set(files) == {'llvm.descriptor.bin', 'llvm.ll', 'llvm.plan', 'REPORT_01.json'} and
         all(x['bytes'] <= 2 * 1024**2 for x in files.values()) and raw == (EMISSION / 'REPORT_01.json').read_bytes() and
         Path(str(root / 'harness') + '.stderr').read_bytes() == b'', 'exact emission namespace and raw report identity')
    report = emission_report(raw, files, read(context['inputs']['workload']['path']))
    descriptor, ir, dump = ((EMISSION / x).read_bytes() for x in ('llvm.descriptor.bin', 'llvm.ll', 'llvm.plan'))
    check_payloads(descriptor, ir, dump, report)
    records = controls(context, report, descriptor, ir, dump)
    return {'status': 'C104_INTERNAL_LLVM_EMISSION_PASS', 'payload_files': files, 'report': bound(EMISSION / 'REPORT_01.json'),
            'controls': records, 'comparator_controls': 2, 'fresh_commands': 1, 'artifact_admission': False}


def artifacts(context, invoke, env):
    emitted = previous(context, 'emit', 'C104_INTERNAL_LLVM_EMISSION_PASS')
    need(emitted['predecessor_receipt'] == bound(A / 'build/RECEIPT_01.json') and
         emitted['predecessor_postcheck'] == bound(H / 'BUILD_POSTCHECK_01.json'), 'preserved accepted build provenance through emission')
    compiled = read(A / 'build/RECEIPT_01.json')
    need(harness_files(context) == compiled['artifact_files'], 'retained compiled harness outputs')
    need(emitted['payload_files'] == file_map(context, EMISSION) and not LINK.exists(), 'unchanged accepted emission and fresh link namespace')
    LINK.mkdir(); root = A / 'artifacts'; root.mkdir()
    jobs = artifact_commands(env)
    need(context_exact([[label, argv] for label, argv in jobs], context['frozen']['artifact_commands']), 'seven frozen artifact commands')
    results, prior_files = [], {}
    for label, argv in jobs:
        need(file_map(context, LINK) == prior_files, 'same generated artifacts before next job')
        if label.endswith('version'):
            consumed = []
        elif label in ('object', 'optimized-ir'):
            consumed = [{'path': str(EMISSION / 'llvm.ll'), 'sha256': emitted['payload_files']['llvm.ll']['sha256']}]
        else:
            name = 'llvm.dll' if label == 'readobj' else 'llvm.obj'
            consumed = [{'path': str(LINK / name), 'sha256': prior_files[name]['sha256']}]
        raw, _ = invoke(argv, root / label, consumed)
        text = raw.decode('utf-8', errors='strict')
        if label.endswith('version'):
            need(text.splitlines() and '22.1.8' in text.splitlines()[0], 'actual pinned LLVM version')
        if label == 'objdump':
            need(not any(x in ('call', 'callq') for line in text.splitlines() for x in line.split()), 'default kernel no-call diagnostic')
        if label == 'readobj':
            names = re.findall(r'Export\s*\{[^}]*?\bName:\s*(\S+)', text, re.S)
            need(sorted(names) == sorted(EXPORTS) and 'Import {' not in text and 'COFF-x86-64' in text,
                 'three static exports and no-import diagnostic')
        files = file_map(context, LINK)
        save(root / (label + '.outputs.json'), files)
        need(set(files) <= {'llvm.obj', 'llvm.optimized.ll', 'llvm.dll', 'llvm.lib', 'llvm.exp'}, 'bounded link output namespace')
        need(all(files.get(name) == row for name, row in prior_files.items()), 'previous artifact bytes immutable through each job')
        required = set() if label.endswith('version') else {'llvm.obj'} if label == 'object' else {'llvm.obj', 'llvm.optimized.ll'}
        if label in ('link', 'readobj'):
            required.add('llvm.dll')
            need(required <= set(files) and set(files) <= required | {'llvm.lib', 'llvm.exp'}, 'exact final static artifact namespace')
        else:
            need(set(files) == required, 'exact intermediate artifact namespace')
        if label.endswith('version') or label in ('objdump', 'readobj'):
            need(files == prior_files, 'read-only tool adds or changes no artifacts')
        need(all(files[name]['bytes'] > 0 for name in required), 'nonempty mandatory artifacts at each production edge')
        results.append({'label': label, 'result': bound(Path(str(root / label) + '.result.json')), 'outputs': bound(root / (label + '.outputs.json'))})
        need(file_map(context, EMISSION) == emitted['payload_files'], 'emission immutable through artifacts')
        prior_files = files
    files = file_map(context, LINK)
    need({'llvm.obj', 'llvm.optimized.ll', 'llvm.dll'} <= set(files) and
         all(files[name]['bytes'] > 0 for name in ('llvm.obj', 'llvm.optimized.ll', 'llvm.dll')) and
         harness_files(context) == compiled['artifact_files'], 'all mandatory static artifacts and unchanged harness')
    return {'status': 'C104_INTERNAL_LLVM_ARTIFACTS_BUILT', 'artifact_files': files, 'commands': results, 'fresh_commands': 7,
            'object_produced': True, 'image_produced': True, 'machine_admission': False, 'image_admission': False, 'artifact_admission': False}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--phase', choices=('build', 'emit', 'artifacts'), required=True)
    parser.add_argument('--source-review-sha256', required=True)
    parser.add_argument('--usage-context', type=Path, required=True)
    args = parser.parse_args()
    need(args.usage_context.is_absolute(), 'absolute actual usage context')
    context = admission(args.source_review_sha256)
    context['usage_context'] = bound(args.usage_context)
    api = context['job_api']; windows = api.Windows()
    usage = context['inherited']['inherited']['parent'].Usage(api, args.usage_context)
    phase = args.phase.upper()
    save(H / (phase + '_ATTEMPT_01.json'), {'phase': args.phase, 'runner': bound(SELF), 'inputs': bound(INPUTS),
        'source_freeze': bound(FREEZE), 'source_review': bound(REVIEW), 'usage_context': context['usage_context'], 'unchanged_retry_authorized': False})
    error, errors, checks, outcome = None, [], {}, None
    def resource_provider(label, job=None):
        sample = resources(context, windows, job, include_git=label is not None)
        if label is not None:
            save(H / (args.phase + '-' + label + '.resources.json'), sample)
            need(not sample['errors'], '; '.join(sample['errors']))
        return sample
    def invoke(argv, stem, dependencies):
        def check():
            actual = source_check(context, False)
            for record in dependencies:
                need(bound(record['path']) == record, 'same actual source/object dependency before job')
            return {'source': actual, 'actual_artifact_inputs': dependencies}
        exe = {'path': argv[0], 'sha256': context['frozen']['tools'][argv[0]]} if argv[0] in context['frozen']['tools'] else bound(B / 'c104_internal_llvm_emission.exe')
        raw, result = context['helper'].command(api, windows, usage, argv, env, stem, exe, check, resource_provider)
        for record in dependencies:
            need(bound(record['path']) == record, 'same actual dependency after job')
        return raw, result
    receipt = A / args.phase / 'RECEIPT_01.json'
    try:
        checks['usage_before'] = usage.check()
        checks['source_before'] = source_check(context)
        resource_provider('preflight')
        env = environment(context)
        need(context_exact(env, context['frozen']['environment']), 'exact explicit phase environment')
        outcome = {'build': build, 'emit': emit, 'artifacts': artifacts}[args.phase](context, invoke, env)
        outcome.update(source_freeze=bound(FREEZE), inputs=bound(INPUTS), runner=bound(SELF), runtime_admission=False,
                       reference_ticks=0, host_calls=0, generated_DSP_executions=0, benchmarks=0)
        if args.phase != 'build':
            predecessor = 'build' if args.phase == 'emit' else 'emit'
            outcome.update(predecessor_receipt=bound(A / predecessor / 'RECEIPT_01.json'),
                           predecessor_postcheck=bound(H / (predecessor.upper() + '_POSTCHECK_01.json')))
        save(receipt, outcome)
    except BaseException:
        error = traceback.format_exc()
        save(H / (phase + '_FAILED_01.json'), {'action_error': error, 'completed_outcome': outcome, 'generated_DSP_executions': 0})
    finally:
        for label, action in [('source', lambda: source_check(context)), ('resources', lambda: resource_provider('postcheck')), ('usage', usage.check)]:
            try:
                checks[label + '_after'] = action()
            except BaseException:
                errors.append({'check': label, 'error': traceback.format_exc()})
        save(H / (phase + '_POSTCHECK_01.json'), {'action_error': error, 'errors': errors, 'checks': checks,
             'receipt': bound(receipt) if receipt.exists() else None, 'source_freeze': bound(FREEZE), 'generated_DSP_executions': 0})
    need(error is None and not errors and outcome is not None, 'phase and independent postchecks passed')
    print('C104 ' + args.phase + ' PASS; static construction only; no generated DSP executed')


if __name__ == '__main__':
    main()
