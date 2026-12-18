import ast
import hashlib
import json
import os
from pathlib import Path

P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
PD = P / 'docs/development/C106'
SELF, RUNNER = PD / 'freeze_sources_01.py', PD / 'c106_validate_candidate.py'
DESTINATION = PD / 'SOURCE_FREEZE_01.json'
RUNNER_SHA = 'c3673b15b96925da33fd5592a3409db5d79d7a662c0650965e5270d1bf444687'
CLOSURE = P / 'artifacts/development-C105/CLOSED_01.json'
CLOSURE_SHA = '01fb89f180082b5cf55cdade2a44b263eceed441467dd17e354a62ae564fedca'
DATA_REVIEW = P / 'artifacts/development-C105/ACTUAL_ADMISSION_DATA_REVIEW_01.md'
DATA_REVIEW_SHA = '9ca5e1730abdefb7f2485bec4bdf17ebbc72ac2e822f781e43e90206bc9801bc'
CAP = 2 * 1024**2


def need(value, reason):
    if not value:
        raise ValueError('C106 data-only freeze refused: ' + reason)


def pairs(rows):
    result = {}
    for key, value in rows:
        need(key not in result, 'duplicate metadata key')
        result[key] = value
    return result


def decode(data):
    return json.loads(data, object_pairs_hook=pairs,
        parse_constant=lambda value: need(False, 'nonfinite metadata token ' + value))


def ordinary(path):
    need(path.is_absolute(), 'absolute selected metadata path')
    for part in (path, *path.parents):
        need(not part.lstat().st_file_attributes & 0x400, 'ordinary non-reparse selected input')


def identity(row):
    return row.st_dev, row.st_ino, row.st_size, row.st_mtime_ns


def raw(path):
    ordinary(path)
    before = path.stat()
    need(path.is_file() and before.st_size <= CAP, 'bounded small metadata input')
    with path.open('rb') as stream:
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened metadata identity')
        data = stream.read(CAP + 1)
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened metadata after read')
    need(len(data) == before.st_size <= CAP and identity(path.stat()) == identity(before), 'same bounded metadata after read')
    return data


def binding(path, expected=None):
    data = raw(path)
    digest = hashlib.sha256(data).hexdigest()
    need(expected is None or digest == expected, 'actual selected physical hash ' + str(path))
    return {'path': str(path), 'sha256': digest}


def large_binding(path, expected, cap):
    ordinary(path)
    before = path.stat()
    need(path.is_file() and 0 < before.st_size <= cap <= 512 * 1024**2, 'named bounded library/tool input')
    digest, extent = hashlib.sha256(), 0
    with path.open('rb') as stream:
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened library/tool identity')
        while True:
            block = stream.read(min(1024**2, cap - extent + 1))
            if not block:
                break
            extent += len(block)
            need(extent <= cap, 'bounded streaming named input')
            digest.update(block)
        need(identity(os.fstat(stream.fileno())) == identity(before), 'same opened library/tool after hash')
    need(extent == before.st_size and identity(path.stat()) == identity(before) and digest.hexdigest() == expected,
         'stable exact physical named library/tool pin')
    return {'path': str(path), 'sha256': digest.hexdigest()}


def constants(source):
    result = {}
    selected = {'EXPECTED_COUNTERS', 'READER_CONTROL_EXPECTATIONS', 'FIXED_INPUTS', 'HARNESS_SHA', 'HARNESS_REVIEW_SHA', 'HELPER_SHA'}
    for node in ast.parse(source).body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name) and node.targets[0].id in selected:
            need(node.targets[0].id not in result, 'single literal assignment')
            result[node.targets[0].id] = ast.literal_eval(node.value)
    need(set(result) == selected, 'complete selected literal AST metadata')
    return result


def walk_error(error):
    raise error


def closed_trees():
    closure_record = binding(CLOSURE, CLOSURE_SHA)
    closed = decode(raw(CLOSURE))
    need(closed['schema'] == 'C105-selected-structural-admission-closure-v1' and
         closed['status'] == 'C105_STRUCTURAL_ADMISSION_EVIDENCE_CLOSED', 'actual accepted C105 closure status')
    trees = closed['root_members_before_this_record']
    root_names = ('artifacts/development-C105', 'docs/development/C105', 'artifacts/checkpoint-C105-01', 'artifacts/temp-C105-01')
    need(set(trees) == {str(P / name) for name in root_names}, 'four actual closed roots')
    own = trees[str(CLOSURE.parent)]
    need(CLOSURE.name not in own['files'], 'sole closure self-exclusion')
    own['files'][CLOSURE.name] = {'bytes': len(raw(CLOSURE)), 'sha256': CLOSURE_SHA}
    own['file_count'] += 1
    own['bytes'] += own['files'][CLOSURE.name]['bytes']
    files = total = 0
    for root_name, tree in trees.items():
        root = Path(root_name)
        ordinary(root)
        actual_files, actual_directories = {}, []
        for folder, names, leaves in os.walk(root, followlinks=False, onerror=walk_error):
            for name in names:
                path = Path(folder) / name
                ordinary(path)
                actual_directories.append(path.relative_to(root).as_posix())
            for name in leaves:
                path = Path(folder) / name
                ordinary(path)
                data = raw(path)
                actual_files[path.relative_to(root).as_posix()] = {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
        need(actual_files == tree['files'] and sorted(actual_directories) == tree['directories'] and
             len(actual_files) == tree['file_count'] and sum(row['bytes'] for row in actual_files.values()) == tree['bytes'],
             'actual physical closed C105 membership/content ' + root_name)
        files += len(actual_files)
        total += tree['bytes']
    need((files, total) == (107, 2179354), 'inclusive actual C105 population')
    return {'record': closure_record, 'schema': closed['schema'], 'status': closed['status'],
            'trees': trees, 'files': files, 'bytes': total}


def main():
    need(os.name == 'nt' and Path(__file__).resolve() == SELF and not DESTINATION.exists(), 'fixed exclusive data-only freeze output')
    runner = binding(RUNNER, RUNNER_SHA)
    literals = constants(raw(RUNNER))
    parent_freeze_path = P / 'docs/development/C105/SOURCE_FREEZE_01.json'
    parent_freeze = decode(raw(parent_freeze_path))
    parent_runner = binding(P / 'scripts/c105_validate.py', parent_freeze['runner_sha256'])
    parent_review = binding(P / 'docs/development/C105/SOURCE_REVIEW_01.md', '4a40375148d30083b23267d6d0f44cfb6c7e062a250f7fd22ee122fa97109be3')
    need('Status: C105_OPERATIONAL_SOURCE_ACCEPTED' in raw(Path(parent_review['path'])).decode('utf-8') and
         binding(parent_freeze_path)['sha256'] in raw(Path(parent_review['path'])).decode('utf-8'), 'actual accepted C105 frozen source join')
    receipt = binding(P / 'artifacts/checkpoint-C105-01/RECEIPT_01.json', 'cb18ef1f4cb8599e221e07d4ecdf286f27c959c245bf8258c49f37469b960325')
    post = binding(P / 'artifacts/development-C105/POSTCHECK_01.json', '2c869ec3cd392f8657dae3a2cd77e7f11b0a21d2e08405f50abeb0e3aa576f4b')
    actual_receipt, actual_post = decode(raw(Path(receipt['path']))), decode(raw(Path(post['path'])))
    need(actual_receipt['status'] == 'C105_INTERNAL_LLVM_STRUCTURAL_ADMISSION_PASS' and actual_post['action_error'] is None and
         actual_post['errors'] == [] and actual_post['receipt'] == receipt, 'real successful C105 receipt and clean postcheck')
    data_review = binding(DATA_REVIEW, DATA_REVIEW_SHA)
    review_text = raw(DATA_REVIEW).decode('utf-8')
    need('Status: C105_ACTUAL_ADMISSION_DATA_ACCEPTED' in review_text and receipt['sha256'] in review_text and post['sha256'] in review_text,
         'actual independently accepted C105 data join')
    c104_build_path = P / 'artifacts/checkpoint-C104-01/build/RECEIPT_01.json'
    c104_invocation_path = P / 'artifacts/checkpoint-C104-01/build/harness.invocation.json'
    c104_build, c104_invocation = decode(raw(c104_build_path)), decode(raw(c104_invocation_path))
    need(c104_build['status'] == 'C104_EMISSION_HARNESS_BUILD_PASS' and c104_build['compile_command'] == c104_invocation['argv'],
         'actual C104 build invocation and receipt agree')
    environment = dict(parent_freeze['environment'])
    environment.update(TEMP=str(P / 'artifacts/temp-C106-01'), TMP=str(P / 'artifacts/temp-C106-01'),
        CARGO_TARGET_DIR=str(P / 'artifacts/build-C106-01'), CARGO_MANIFEST_DIR=str(P),
        MUSICALQ_TEST_ARTIFACT_ROOT=str(P / 'artifacts/checkpoint-C106-01'))
    replacements = {str(P / 'docs/development/C104/internal_llvm_emission_01.rs'): str(PD / 'workload_correctness_01.rs'),
        'c104_internal_llvm_emission': 'c106_workload_correctness', 'metadata=c104_internal_llvm_emission_01': 'metadata=c106_workload_correctness_01',
        str(P / 'artifacts/build-C104-01/c104_internal_llvm_emission.exe'): str(P / 'artifacts/build-C106-01/c106_workload_correctness.exe')}
    command = [replacements.get(value, value) for value in c104_invocation['argv']]
    need(sum(before != after for before, after in zip(c104_invocation['argv'], command)) == 4 and 'panic=unwind' in command,
         'exact four static C104 argv substitutions')
    libraries = {}
    for name in ('compiler_rlib', 'frontend_rlib'):
        row = c104_build['dependencies'][name]
        libraries[name] = large_binding(Path(row['path']), row['sha256'], 64 * 1024**2)
    tools = parent_freeze['tools']
    need(len(tools) == 9 and command[0] in tools and environment['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER'] in tools,
         'nine existing named tool pins')
    for path, wanted in tools.items():
        large_binding(Path(path), wanted, 512 * 1024**2)
    roles = {'parent_runner': parent_runner, 'parent_review': parent_review,
        'helper': binding(P / 'scripts/c097_bounded_command.py', literals['HELPER_SHA']),
        'harness': binding(PD / 'workload_correctness_01.rs', literals['HARNESS_SHA']),
        'harness_review': binding(P / 'artifacts/development-C105/C106_SOURCE_DATA_REVIEW_01.md', literals['HARNESS_REVIEW_SHA']),
        'c105_receipt': receipt, 'c105_postcheck': post}
    inputs = {name: binding(P / relative, wanted) for name, (relative, wanted) in literals['FIXED_INPUTS'].items()}
    closed = closed_trees()
    additional = {}
    def add(path):
        row = binding(path)
        additional[row['path']] = row['sha256']
    for row in [runner, *roles.values(), *inputs.values(), data_review, closed['record']]:
        additional[row['path']] = row['sha256']
    for path in (parent_freeze_path, c104_build_path, c104_invocation_path,
                 P / 'artifacts/checkpoint-C105-01/BASELINE_01.json',
                 P / 'docs/development/C102/INDEPENDENT_SOURCE_DATA_REVIEW_01.md',
                 P / 'docs/development/C103/RESULTS_01.md', P / 'docs/development/C104/RESULTS_01.md'):
        add(path)
    for folder, names, leaves in os.walk(PD, followlinks=False, onerror=walk_error):
        for name in sorted(names + leaves):
            path = Path(folder) / name
            ordinary(path)
            if name in leaves and path not in (DESTINATION, PD / 'SOURCE_REVIEW_01.md'):
                add(path)
    frozen = {'schema': 'C106-operational-source-freeze-v1', 'status': 'SOURCE_FROZEN_NOT_EXECUTED', 'execution_authorized': False,
        'runner': runner, **roles, 'inputs': inputs, 'libraries': libraries, 'tools': tools,
        'c105_data_reviews': [{'record': data_review, 'accepted_status': 'C105_ACTUAL_ADMISSION_DATA_ACCEPTED'}],
        'closed_C105': closed, 'expected_commands': {'build': 1, 'correctness': 1}, 'expected_counters': literals['EXPECTED_COUNTERS'],
        'reader_control_expectations': literals['READER_CONTROL_EXPECTATIONS'], 'expected_reader_baselines': 1, 'expected_reader_controls': 3,
        'expected_reset': 1793382055, 'remaining_percentage_floor': None, 'required_c_bytes': 81695043485,
        'required_d_bytes': 4294967296, 'build_cap_bytes': 64 * 1024**2, 'output_cap_bytes': 16 * 1024**2,
        'temporary_cap_bytes': 16 * 1024**2, 'environment': environment, 'compile_command': command,
        'execution_command': [str(P / 'artifacts/build-C106-01/c106_workload_correctness.exe')],
        'generated_DSP_execution_authorized': False, 'old_campaign_replay_authorized': False,
        'unchanged_retry_authorized': False, 'compiler_or_frontend_rebuild_authorized': False, 'additional_sources': additional,
        'producer': binding(SELF), 'preparation_scope': 'stdlib AST literals and named physical metadata only; no project definitions imported or called'}
    need(all(path not in additional for path in (str(DESTINATION), str(PD / 'SOURCE_REVIEW_01.md'))), 'noncircular authority self-exclusions')
    need(not any((P / name).exists() for name in ('artifacts/build-C106-01', 'artifacts/checkpoint-C106-01', 'artifacts/temp-C106-01')),
         'no producing roots before source-only freeze')
    data = (json.dumps(frozen, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')
    need(len(data) <= CAP, 'bounded complete freeze')
    with DESTINATION.open('xb') as stream:
        stream.write(data)
    print(json.dumps({'freeze': str(DESTINATION), 'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest(),
        'additional_sources': len(additional), 'inputs': len(inputs), 'libraries': len(libraries), 'tools': len(tools),
        'closed_C105_files': closed['files'], 'closed_C105_bytes': closed['bytes'], 'reader_baselines': 1,
        'reader_controls': 3, 'external_commands': 0, 'project_function_calls': 0, 'generated_DSP_executions': 0,
        'counter_scope': 'inside generator; calling Python metadata process excluded'}, sort_keys=True))


if __name__ == '__main__':
    main()
