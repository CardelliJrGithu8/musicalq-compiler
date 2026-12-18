from pathlib import Path
from hashlib import sha256
import json
import ntpath
import re
import struct


PROFILES = ('incoming', 'computed', 'latched')
OPTIMIZATIONS = (0, 3)
SUMMARY_WORDS = [1, 1, 42, 4180, 8349, 30, 27, 1023, 3, 5]
STATUS_COUNTS = [24, 6, 2, 2, 8]
OP_COUNTS = [1, 4, 2, 3, 1, 6, 1, 1, 3, 20]
ENVIRONMENT = {'SystemRoot': r'C:\Windows', 'PATH': r'C:\Windows\System32'}
CAPS = {'parser_jobs': 5, 'dsp_jobs': 6, 'jobs': 11, 'child_seconds': 5,
        'cleanup_seconds': 2, 'aggregate_seconds': 90, 'dsp_aggregate_seconds': 45,
        'parser_stdout_bytes': 48, 'dsp_stdout_bytes': 2097152,
        'stderr_bytes': 1024, 'outer_input_locks': 15, 'transport_input_lock_limit': 16}
HOST_IDENTITIES = {
    'host': ('artifacts/build-C072-01/host.exe', '7514305f8772caea0757b961a56f72383e49fb0f7ad0c861f45f9e90df472330', 9728),
    'host_static': ('artifacts/checkpoint-C072-01/host-static.json', '990546e93edef8632ec9f40be9b3aa15562ab19217e843bba0e5f46b6b8184ba', 1203),
    'host_build_receipt': ('artifacts/checkpoint-C072-01/BUILD_RECEIPT_01.json', '12ee50711a89c7091e6975033effc983c34d31329959113af6616834b9a0d392', 79117),
    'host_declaration': ('artifacts/checkpoint-C072-01/DECLARATION_01.json', '4d3b7cb167d906942e7a231f4dcdb39500f5d1c89baf25a0e3d8a801a932b922', 310618),
    'host_build_verification': ('artifacts/development-C072/BUILD_VERIFICATION_01.json', 'b2f22eb60b75376187df2cdeb1d7e7544daba1a8c8369f53f238e57e4e2ae476', 72743),
    'host_source_acceptance': ('docs/development/C072/SOURCE_ACCEPTANCE_02.json', 'd8461d0335de4b4d92697f9951ff971e43275a23cf1a41498975b39759dee1d6', 3176),
    'host_source': ('tests/native/c072_public_host.c', 'e1677a50715533b7acb0dee5f9653e1751696c95551bc38674f837c4c5bd029d', 15296),
    'host_header': ('tests/native/c072_public_host.h', '13109a9aa78bbb12055eb16bd408dec32585a71577bfc27de1f47ac6e06257eb', 3377),
    'wire': ('scripts/c072_public_cases.py', '2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0', 15447),
    'reader': ('scripts/c072_public_reader.py', '177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28', 10601),
    'launcher': ('artifacts/development-C078/c078_bounded_launcher_01.py', '487b82bd6a2c7e5ede015cf6f730fb052d57cc9f3b03d32d121f5e27b4751c3c', 10889),
    'transport': (r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts\c051_windows_job.py', '69821991acd62f05d4f610fa4afa9087ec10deee5403bf79af381e5ec45208e9', 21721)}


def need(condition, reason):
    if not condition:
        raise ValueError('C093 native plan refused: ' + reason)


def _root():
    return Path(__file__).resolve().parents[1]


def _path(value):
    need(type(value) is str and ntpath.isabs(value), 'absolute path')
    drive, tail = ntpath.splitdrive(value)
    need(re.fullmatch('[A-Za-z]:', drive) is not None and tail.startswith('\\'), 'local drive path')
    parts = tail[1:].split('\\')
    need(parts and all(part and part not in ('.', '..') and part == part.rstrip('. ')
                       and not any(ord(c) < 32 or c in '<>:"/|?*' for c in part)
                       and re.fullmatch(r'(?i)(CON|PRN|AUX|NUL|COM[0-9\u00b9\u00b2\u00b3]|LPT[0-9\u00b9\u00b2\u00b3])(?:\..*)?', part) is None
                       for part in parts), 'ordinary path components')
    need(ntpath.normpath(value) == value, 'canonical path spelling')
    return Path(value)


def _binding(value):
    need(type(value) is dict and set(value) == {'path', 'sha256'}, 'path/SHA256 binding')
    _path(value['path'])
    need(type(value['sha256']) is str and re.fullmatch('[0-9a-f]{64}', value['sha256']) is not None,
         'lowercase SHA256')
    return dict(value)


def _read(binding, cache, maximum=2097152):
    binding = _binding(binding)
    path, digest = binding['path'], binding['sha256']
    folded = ntpath.normcase(path)
    if folded in cache:
        previous, raw = cache[folded]
        need(previous == binding and len(raw) <= maximum, 'unique physical binding and bound')
        return raw
    physical = _path(path)
    for ancestor in (physical, *physical.parents):
        info = ancestor.lstat()
        need(not ancestor.is_symlink() and not getattr(info, 'st_file_attributes', 0) & 0x400,
             'no reparse input path')
    need(physical.is_file() and 0 < physical.stat().st_size <= maximum, 'bounded regular input')
    with physical.open('rb') as stream:
        raw = stream.read(maximum + 1)
    need(0 < len(raw) <= maximum and sha256(raw).hexdigest() == digest, 'physical input SHA256/extent')
    cache[folded] = (binding, raw)
    return raw


def _json(binding, cache, maximum=2097152):
    return json.loads(_read(binding, cache, maximum))


def _raw_binding(path):
    value = str(path)
    _path(value)
    with Path(value).open('rb') as stream:
        raw = stream.read(2097153)
    need(0 < len(raw) <= 2097152, 'own metadata byte bound')
    return {'path': value, 'sha256': sha256(raw).hexdigest()}


def _artifact_map(value):
    need(type(value) is dict, 'artifact map')
    out, aliases = {}, set()
    for name, digest in value.items():
        need(type(name) is str and not ntpath.isabs(name), 'relative artifact name')
        normalized = name.replace('\\', '/')
        need(all(part and part not in ('.', '..') for part in normalized.split('/'))
             and normalized.casefold() not in aliases, 'artifact names/aliases')
        need(type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest) is not None, 'artifact SHA256')
        aliases.add(normalized.casefold())
        out[normalized] = digest
    return out


def _host(roles, cache):
    root = _root()
    for name, (relative, digest, size) in HOST_IDENTITIES.items():
        path = Path(relative) if ntpath.isabs(relative) else root / relative
        need(roles[name] == {'path': str(path), 'sha256': digest}, 'fixed retained host role ' + name)
        need(len(_read(roles[name], cache)) == size, 'fixed retained extent ' + name)
    static = _json(roles['host_static'], cache)
    built = _json(roles['host_build_receipt'], cache)
    declaration = _json(roles['host_declaration'], cache)
    verification = _json(roles['host_build_verification'], cache)
    acceptance = _json(roles['host_source_acceptance'], cache)
    host_sha = roles['host']['sha256']
    need(static['status'] == 'C072_HOST_EXE_STATIC_ADMITTED' and static['host_sha256'] == host_sha
         and static['image_file_bytes'] == 9728 and static['image_virtual_bytes'] == 2408448
         and static['virtual_image_cap_bytes'] == 3145728
         and static['no_crt'] is True and static['nx_dynamicbase'] is True, 'retained host static admission')
    need(static['imports'] == ['CloseHandle', 'CreateFileW', 'ExitProcess', 'FreeLibrary', 'GetCommandLineW',
         'GetFileSizeEx', 'GetProcAddress', 'GetStdHandle', 'LoadLibraryExW', 'ReadFile', 'WriteFile'],
         'retained host import inventory')
    need(built['status'] == 'C072_MODELED_AND_HOST_BUILD_PASS' and built['host_sha256'] == host_sha
         and built['host_static_sha256'] == roles['host_static']['sha256']
         and built['source_pins'] == 1253 and built['new_host_builds'] == 1
         and built['host_processes'] == built['generated_dsp_executions'] == built['generated_dsp_links'] == 0,
         'retained build receipt')
    artifacts = _artifact_map(built['artifacts'])
    need(artifacts['DECLARATION_01.json'] == roles['host_declaration']['sha256']
         and artifacts['host-static.json'] == roles['host_static']['sha256'], 'build artifact joins')
    need(acceptance['status'] == 'C072_OFFLINE_SOURCE_ACCEPTED'
         and acceptance['physical_pins_verified'] == 1253
         and acceptance['freeze_sha256'] == '0fb0dd0a30a6943ce5aeacae4626f30910fd7e9ada59018f5b84db9cfe99767c'
         and declaration['source_acceptance_sha256'] == roles['host_source_acceptance']['sha256']
         and type(declaration['sources']) is dict and len(declaration['sources']) == 1253,
         'original source acceptance/declaration')
    for name in ('host_source', 'host_header', 'wire', 'reader', 'transport'):
        need(declaration['sources'].get(roles[name]['path']) == roles[name]['sha256'],
             'selected historical source join ' + name)
    need(verification['status'] == 'C072_RETAINED_BUILD_DATA_VERIFIED'
         and verification['host_sha256'] == host_sha and verification['source_pins'] == 1253
         and verification['host_processes'] == verification['generated_dsp_executions'] == 0
         and verification['models_replayed'] is False, 'retained build verification')
    return {'roles': {name: dict(roles[name]) for name in HOST_IDENTITIES},
            'historical_declared_source_pins': 1253, 'historical_map_preserved_by_declaration_hash': True,
            'all_historical_sources_freshly_rehashed': False, 'fresh_host_builds': 0,
            'fresh_host_static_audits': 0}


def _profile_bindings(rows, value_name):
    need(type(rows) is list and len(rows) == 3, 'three canonical source rows')
    out = {}
    for row in rows:
        need(type(row) is dict and set(row) == {'profile', value_name}
             and row['profile'] in PROFILES and row['profile'] not in out, 'unique canonical source role')
        out[row['profile']] = _binding(row[value_name])
    need(set(out) == set(PROFILES), 'complete canonical source roles')
    return out


def _images(inputs, roles, sources, cache):
    previous = _json(roles['c092_inputs'], cache)
    child = _json(roles['c092_child_receipt'], cache)
    outer = _json(roles['c092_receipt'], cache)
    need(previous['schema'] == 'C092-inputs-v1'
         and previous['canonical_sources'] == inputs['canonical_sources']
         and previous['event_objects'] == inputs['event_objects'], 'C092 canonical/object input join')
    need(outer['status'] == 'C092_LLVM_EVENT_LINKED_IMAGE_TESTS_PASS'
         and child['status'] == 'C092_LLVM_EVENT_LINKED_IMAGE_ADMISSION_PASS'
         and child['positive_profiles'] == 6 and child['image_controls'] == 60
         and child['exported_functions'] == 60 and child['runtime_entries'] == 36
         and child['literal_fixups'] == 17 and child['whole_text_bound_bytes'] == 19963,
         'accepted C092 image campaign')
    need(outer['inputs'] == child['inputs'] == roles['c092_inputs']
         and outer['source_freeze_sha256'] == child['source_freeze_sha256'] == roles['c092_source_freeze']['sha256']
         and outer['source_review_sha256'] == roles['c092_source_review']['sha256']
         and outer['admission']['receipt'] == roles['c092_child_receipt'], 'C092 receipt/source acceptance joins')
    for record in (outer, child):
        need(record['linked_image_admission'] is True
             and all(record[key] is False for key in ('full_public_module_authority', 'external_alias_safety',
                   'native_runner_authority', 'runtime_DSP_evidence'))
             and record['generated_DSP_executions'] == record['host_executions'] == record['old_campaign_replays'] == 0,
             'retained image authority limits')
    artifacts = _artifact_map(child['artifacts'])
    object_rows = inputs['event_objects']
    need(type(object_rows) is list and len(object_rows) == 6, 'six original object roles')
    objects = {}
    for row in object_rows:
        key = (row['profile'], row['optimization'])
        need(type(row['optimization']) is int
             and key in {(p, o) for p in PROFILES for o in OPTIMIZATIONS} and key not in objects,
             'unique original object role')
        objects[key] = _binding(row['object'])
        _read(objects[key], cache)
    rows, selected = inputs['linked_images'], {}
    need(type(rows) is list and len(rows) == 6, 'six linked images')
    for row in rows:
        need(type(row) is dict and set(row) == {'profile', 'optimization', 'image', 'positive_report'},
             'linked image role shape')
        key = (row['profile'], row['optimization'])
        need(type(row['optimization']) is int and key in objects and key not in selected, 'unique linked image role')
        image, report_binding = _binding(row['image']), _binding(row['positive_report'])
        image_raw, report = _read(image, cache), _json(report_binding, cache)
        need(report['status'] == 'C092_LLVM_EVENT_IMAGE_ADMITTED'
             and (report['profile'], report['optimization']) == key
             and report['image_sha256'] == image['sha256'] and report['image_bytes'] == len(image_raw)
             and report['source'] == sources[key[0]] and report['object_sha256'] == objects[key]['sha256']
             and report['whole_text_bound'] is True and report['linked_image_admission'] is True,
             'image/source/original object admission join')
        need(all(report[name] is False for name in ('full_public_module_authority', 'external_alias_safety',
                   'native_runner_authority', 'runtime_DSP_evidence'))
             and report['fresh_model_calls'] == report['old_campaign_replays']
             == report['generated_DSP_executions'] == report['host_executions'] == 0,
             'per-image finite offline scope')
        name = Path(report_binding['path']).relative_to(Path(roles['c092_child_receipt']['path']).parent).as_posix()
        need(artifacts.get(name) == report_binding['sha256'], 'C092 child-bound positive report')
        selected[key] = {'profile': key[0], 'optimization': key[1], 'image': image,
                         'positive_report': report_binding, 'object': objects[key], 'source': sources[key[0]]}
    return [selected[(profile, optimization)] for profile in PROFILES for optimization in OPTIMIZATIONS]


def _stream_counts(input_raw, expected_raw):
    need(len(input_raw) == 702264 and struct.unpack_from('<8s4I', input_raw)
         == (b'C072IN\0\0', 1, 1, 42, 4180), 'exact C072 input wire')
    need(len(expected_raw) == 1402656 and struct.unpack_from('<8s4I', expected_raw)
         == (b'C072OUT\0', 1, 1, 42, 8349), 'exact C072 expected wire')
    requested = finite_events = successful = opmask = bankmask = largest = 0
    statuses, operations, modes = [0] * 5, [0] * 10, set()
    for index in range(42):
        metadata = struct.unpack_from('<14I', input_raw, 24 + index * 16720)
        ident, op, reset, sm, bm, em, arg0, arg1, arg2, count, mxcsr, reserved0, reserved1, bank = metadata
        result = struct.unpack_from('<17I', expected_raw, 24 + index * 33396)
        need(ident == index + 1 and 0 <= op < 10 and bank in (0, 1) and reserved0 == reserved1 == 0,
             'fixture input record identity')
        status = result[2]
        need(0 <= status < 5 and result == (ident, op, status, mxcsr, mxcsr, reset, sm, bm, em,
             arg0, arg1, arg2, count, 0, 0, 0, bank), 'fixture expected metadata/MXCSR echo')
        statuses[status] += 1
        operations[op] += 1
        modes.add(mxcsr)
        opmask |= 1 << op
        bankmask |= 1 << bank
        if op in (4, 9):
            requested += arg0
            largest = max(largest, arg0)
            if status == 0:
                successful += arg0
        if op == 9 and count != 4097:
            finite_events += count
    summary = [1, 1, 42, 4180, 8349, requested, finite_events, opmask, bankmask, largest]
    need(summary == SUMMARY_WORDS and successful == 10 and statuses == STATUS_COUNTS
         and operations == OP_COUNTS and modes == {0x1F80, 0x1FA5, 0x7F80, 0x9FC0},
         'derived finite fixture counts/all modes')
    return {'calls': 42, 'requested_frames': requested, 'successful_frames': successful,
            'finite_event_records': finite_events, 'response_words': 350664,
            'status_counts': statuses, 'operation_counts': operations}


def _profiles(receipt, cache):
    need(type(receipt) is dict and receipt.get('schema') == 'C093-literal-event-fixtures-v1'
         and receipt.get('status') == 'C093_LITERAL_EVENT_FIXTURES_PASS'
         and type(receipt.get('profiles')) is dict
         and set(receipt['profiles']) == set(PROFILES), 'fixture receipt profile roles')
    out = {}
    for profile in PROFILES:
        row = receipt['profiles'][profile]
        need(type(row) is dict and row['profile'] == profile, 'fixture profile row')
        bindings = {name: _binding(row[name]) for name in ('input', 'expected', 'fixture', 'check_summary', 'wire_inspection')}
        base = _root() / 'artifacts/checkpoint-C093-01/offline/fixtures' / profile
        for name, filename in (('input', 'input.bin'), ('expected', 'expected.bin'), ('fixture', 'fixture.json'),
                               ('check_summary', 'check-summary.bin'), ('wire_inspection', 'wire-inspection.json')):
            need(bindings[name]['path'] == str(base / filename), 'fixed produced fixture role path')
        input_raw = _read(bindings['input'], cache)
        expected_raw = _read(bindings['expected'], cache)
        counts = _stream_counts(input_raw, expected_raw)
        need(all(type(row[name]) is int and row[name] == value for name, value in counts.items()
                 if name not in ('status_counts', 'operation_counts')), 'receipt counts from actual raw records')
        need(row['input_bytes'] == len(input_raw) and row['expected_bytes'] == len(expected_raw)
             and row['status_counts'] == {str(i): n for i, n in enumerate(STATUS_COUNTS)}
             and row['operation_counts'] == {str(i): n for i, n in enumerate(OP_COUNTS)},
             'receipt raw extents/status and operation totals')
        need(_read(bindings['check_summary'], cache) == struct.pack('<8s10I', b'C072CHK\0', *SUMMARY_WORDS),
             'literal forty-eight byte parser summary')
        inspection = _json(bindings['wire_inspection'], cache)
        need(inspection['status'] == 'C072_MODELED_RAW_WORDS_MATCH'
             and inspection['input_sha256'] == bindings['input']['sha256']
             and inspection['stdout_sha256'] == bindings['expected']['sha256']
             and inspection['modeled_calls'] == 42 and inspection['modeled_requested_frames'] == 30
             and inspection['modeled_event_records'] == 27 and inspection['modeled_compared_record_words'] == 350658
             and inspection['modeled_only'] is True and inspection['native_execution'] is False
             and inspection['runtime_evidence'] is False and inspection['execution_authority'] is False,
             'selected full-word reader inspection/origin limits')
        fixture = _json(bindings['fixture'], cache)
        need(fixture['schema'] == 'C093-source-literal-event-fixture-v1'
             and fixture['status'] == 'C093_SOURCE_LITERAL_EVENT_FIXTURE'
             and fixture['profile'] == profile and len(fixture['records']) == 42
             and len(fixture['labels']) == 42 and len(fixture['literal_effects']) == 42,
             'independent source literal fixture identity/counts')
        out[profile] = {**bindings, **counts}
    return out


def _mutants(receipt, profiles, cache):
    rows = receipt['malformed_inputs']
    need(type(rows) is list and len(rows) == 2, 'two malformed parser inputs')
    source = profiles['incoming']['input']
    source_raw = _read(source, cache)
    out = {}
    for row in rows:
        label = row['label']
        need(label in ('late-reserved0', 'extra-eof') and label not in out
             and row['source_input'] == source and row['expected_parser_exit'] == 2,
             'fixed malformed parser role')
        binding = _binding(row['input'])
        need(binding['path'] == str(_root() / 'artifacts/checkpoint-C093-01/offline/fixtures/malformed-inputs'
                                    / (label + '.bin')), 'fixed produced malformed input path')
        raw = _read(binding, cache)
        expected = bytearray(source_raw)
        if label == 'late-reserved0':
            offset = 24 + 41 * 16720 + 11 * 4
            need(struct.unpack_from('<I', expected, offset)[0] == 0, 'late reserved word is originally zero')
            struct.pack_into('<I', expected, offset, 1)
            mutation = {'offset': offset, 'u32_before': 0, 'u32_after': 1}
            need(row.get('patches') == [mutation] and 'append_hex' not in row, 'late reserved compact recipe')
        else:
            expected.append(0)
            mutation = {'append_hex': '00'}
            need(row.get('append_hex') == '00' and 'patches' not in row, 'extra EOF compact recipe')
        need(raw == bytes(expected) and row['input_bytes'] == len(raw), 'only the fixed malformed raw change')
        out[label] = {'label': label, 'input': binding, 'source_input': source,
                      'mutation': mutation, 'input_bytes': len(raw), 'expected_parser_exit': 2}
    return [out[label] for label in ('late-reserved0', 'extra-eof')]


def _captures(root, phase, label):
    return {name: str(root / phase / (label + suffix)) for name, suffix in
            (('stdout', '.stdout.bin'), ('stderr', '.stderr.bin'), ('process', '.process.json'))}


def build_plan(inputs, fixture_receipt, output_root):
    root, cache = _root(), {}
    need(type(inputs) is dict and inputs['schema'] == 'C093-inputs-v1'
         and inputs['status'] == 'C093_RETAINED_HOST_FIXTURE_PLAN_INPUTS_READY'
         and inputs['parent_commit'] == '276b97349341c5d90d4f317140926bd5775c8e1c', 'fixed offline C093 inputs')
    need(inputs['expected_requests_per_profile'] == 42 and inputs['expected_requested_frames_per_profile'] == 30
         and inputs['expected_successful_frames_per_profile'] == 10
         and inputs['expected_finite_event_records_per_profile'] == 27
         and inputs['expected_status_counts_per_profile'] == STATUS_COUNTS
         and inputs['expected_op_counts_per_profile'] == OP_COUNTS, 'input literal count prospectus')
    need(inputs['generated_DSP_executions'] == 0 and all(inputs[name] is False for name in
         ('host_execution_authorized', 'old_campaign_replay_authorized', 'native_plan_execution_authorized')),
         'offline input authority')
    future = _path(str(output_root))
    need(future == root / 'artifacts/checkpoint-C094-01' and not future.exists(), 'fixed absent future capture root')
    input_binding = _raw_binding(root / 'artifacts/development-C093/INPUTS_01.json')
    need(_json(input_binding, cache) == inputs, 'actual C093 input bytes')
    roles = inputs['roles']
    need(type(roles) is dict and set(HOST_IDENTITIES) <= set(roles), 'selected host/source roles')
    for binding in roles.values():
        _read(binding, cache)
    host = _host(roles, cache)
    sources = _profile_bindings(inputs['canonical_sources'], 'source')
    for binding in sources.values():
        _read(binding, cache)
    images = _images(inputs, roles, sources, cache)
    profiles = _profiles(fixture_receipt, cache)
    fixture_binding = _raw_binding(root / 'artifacts/checkpoint-C093-01/offline/fixtures/RECEIPT_01.json')
    need(_json(fixture_binding, cache) == fixture_receipt and fixture_receipt['inputs'] == input_binding,
         'actual written fixture receipt/input binding')
    need(fixture_receipt['host_executions'] == fixture_receipt['generated_DSP_executions']
         == fixture_receipt['fresh_model_calls'] == fixture_receipt['old_campaign_replays'] == 0
         and fixture_receipt['runtime_evidence'] is False and fixture_receipt['execution_authority'] is False
         and fixture_receipt['source_literal_oracle'] is True
         and fixture_receipt['reader_checks_are_wire_validation_only'] is True, 'fixture source-only origin limits')
    freeze_binding = _raw_binding(root / 'docs/development/C093/SOURCE_FREEZE_01.json')
    freeze = _json(freeze_binding, cache)
    producer_binding = _raw_binding(Path(__file__).resolve())
    cases_binding = _raw_binding(root / 'scripts/c093_event_cases.py')
    need(fixture_receipt['source_freeze_sha256'] == freeze_binding['sha256']
         and fixture_receipt['cases_sha256'] == cases_binding['sha256']
         and freeze['sources'].get(producer_binding['path']) == producer_binding['sha256']
         and freeze['sources'].get(cases_binding['path']) == cases_binding['sha256'], 'current frozen producer definitions')
    _read(producer_binding, cache)
    _read(cases_binding, cache)
    mutants = _mutants(fixture_receipt, profiles, cache)
    locked, aliases = {}, set()
    def lock(binding):
        value = _binding(binding)
        key = ntpath.normcase(value['path'])
        need(key not in aliases, 'fifteen distinct outer input paths')
        aliases.add(key)
        locked[value['path']] = value['sha256']
    lock(roles['host'])
    for image in images:
        lock(image['image'])
    for profile in PROFILES:
        lock(profiles[profile]['input'])
        lock(profiles[profile]['expected'])
    for mutant in mutants:
        lock(mutant['input'])
    need(len(locked) == 15, 'exact outer lock count')
    jobs = []
    summary_hex = struct.pack('<8s10I', b'C072CHK\0', *SUMMARY_WORDS).hex()
    host_path = roles['host']['path']
    cwd = str(future)
    for profile in PROFILES:
        label, row = 'check-' + profile, profiles[profile]
        jobs.append({'ordinal': len(jobs) + 1, 'kind': 'parser', 'label': label, 'profile': profile,
                     'argv': [host_path, '--check-input', row['input']['path']], 'cwd': cwd,
                     'input': row['input'], 'expected_exit_code': 0, 'expected_stdout_hex': summary_hex,
                     'expected_stdout_bytes': 48, 'expected_stderr_hex': '', 'stdout_limit_bytes': 48,
                     'stderr_limit_bytes': 1024, 'captures': _captures(future, 'parser', label)})
    for row in mutants:
        label = 'check-' + row['label']
        jobs.append({'ordinal': len(jobs) + 1, 'kind': 'parser', 'label': label,
                     'argv': [host_path, '--check-input', row['input']['path']], 'cwd': cwd,
                     'input': row['input'], 'expected_exit_code': 2, 'expected_stdout_hex': '',
                     'expected_stdout_bytes': 0, 'expected_stderr_hex': '', 'stdout_limit_bytes': 48,
                     'stderr_limit_bytes': 1024, 'captures': _captures(future, 'parser', label)})
    for image in images:
        profile, optimization = image['profile'], image['optimization']
        label, row = profile + '-O' + str(optimization), profiles[profile]
        jobs.append({'ordinal': len(jobs) + 1, 'kind': 'dsp', 'label': label, 'profile': profile,
                     'optimization': optimization, 'argv': [host_path, image['image']['path'], row['input']['path']],
                     'cwd': cwd, 'input': row['input'], 'expected': row['expected'], 'image': image['image'],
                     'positive_report': image['positive_report'], 'source': image['source'],
                     'expected_exit_code': 0, 'expected_stdout_bytes': 1402656, 'expected_stderr_hex': '',
                     'stdout_limit_bytes': 2097152, 'stderr_limit_bytes': 1024,
                     'reader': 'inspect_stdout(actual,input,expected_raw=expected)',
                     'captures': _captures(future, 'dsp', label)})
    need(len(jobs) == 11 and [row['kind'] for row in jobs] == ['parser'] * 5 + ['dsp'] * 6,
         'five parser outcomes precede every DSP job')
    selected_pins = {binding['path']: binding['sha256'] for binding, _ in cache.values()}
    return {'schema': 'C093-held-native-plan-v1', 'status': 'C093_OFFLINE_NATIVE_PLAN_PREPARED',
            'producer': producer_binding, 'inputs': input_binding, 'source_freeze': freeze_binding,
            'fixture_receipt': fixture_binding,
            'fixture_receipt_canonical_sha256': sha256(json.dumps(fixture_receipt, sort_keys=True,
                separators=(',', ':'), allow_nan=False).encode('utf-8')).hexdigest(),
            'retained_host': host, 'linked_images': images, 'profiles': profiles, 'malformed_inputs': mutants,
            'future_output_root': str(future), 'future_output_root_absent_at_construction': True,
            'environment': dict(ENVIRONMENT), 'caps': dict(CAPS), 'jobs': jobs, 'outer_input_pins': locked,
            'selected_consumed_pins': selected_pins,
            'execution_rules': {'all_five_parser_results_durable_and_accepted_before_DSP': True,
                'outer_fifteen_locks_held_through_fresh_admission_capture_comparison_and_final_checks': True,
                'same_handle_SHA256_required': True, 'initial_and_final_history_checks_outside_execution_window': True,
                'capture_comparison_intermediate_gates_inside_execution_window': True,
                'child_deadline': 'min(monotonic_now+5,aggregate_deadline-2,DSP_deadline-2_if_DSP)',
                'refuse_before_child_creation_if_no_reserved_time': True,
                'fresh_usage_resource_source_and_locked_input_admission_before_execution': True,
                'retain_both_raw_streams_and_process_record_before_result_assertions': True,
                'cleanup_required_after_every_child_including_startup_failure': True,
                'no_C078_CAPS_or_transport_global_mutation': True},
            'prospective_totals': {'parser_jobs': 5, 'DSP_jobs': 6, 'requests': 252,
                'requested_frames': 180, 'successful_frames': 60, 'finite_input_event_records': 162,
                'fixture_pair_bytes': 6314760, 'actual_DSP_stdout_bytes': 8415936,
                'fixture_pairs_and_six_actual_streams_bytes': 14730696,
                'six_stderr_allowance_bytes': 6144, 'future_metadata_allowance_bytes': 1048576,
                'parser_stream_caps_included_in_metadata_bytes': 5360,
                'remaining_metadata_after_parser_stream_caps_bytes': 1043216,
                'sizing_total_bytes': 15785416, 'prospective_16MiB_headroom_bytes': 991800},
            'future_resource_admission': {'required': True, 'new_capture_pool_admitted_by_C093': False,
                'existing_fixture_bytes_must_not_be_charged_twice': True, 'capture_metadata_bytes_must_be_charged': True,
                'prospective_native_pool_bytes': 16777216, 'capacity_reservation_created': False},
            'actual_C093_host_executions': 0, 'actual_C093_generated_DSP_executions': 0,
            'native_plan_execution_authorized': False, 'host_execution_authorized': False,
            'generated_DSP_execution_authorized': False, 'native_execution': False, 'runtime_evidence': False,
            'native_runner_authority': False, 'future_scope_admission_required': True,
            'full_public_module_authority': False, 'external_alias_safety': False,
            'remaining_percentage_floor': None}


def admit_plan(plan, inputs, fixture_receipt, output_root):
    need(type(plan) is dict, 'plan dictionary')
    expected = build_plan(inputs, fixture_receipt, output_root)
    need(json.dumps(plan, sort_keys=True, separators=(',', ':'), allow_nan=False)
         == json.dumps(expected, sort_keys=True, separators=(',', ':'), allow_nan=False),
         'exact reconstructed held plan/all fields')
    return {'schema': 'C093-offline-plan-inspection-v1', 'status': 'C093_OFFLINE_NATIVE_PLAN_ADMITTED',
            'plan_canonical_sha256': sha256(json.dumps(plan, sort_keys=True, separators=(',', ':'),
                allow_nan=False).encode('utf-8')).hexdigest(),
            'jobs': 11, 'parser_jobs': 5, 'DSP_jobs': 6, 'outer_input_locks': 15,
            'selected_consumed_files_rehashed': len(plan['selected_consumed_pins']),
            'all_historical_1253_sources_freshly_rehashed': False,
            'native_plan_execution_authorized': False, 'host_execution_authorized': False,
            'generated_DSP_execution_authorized': False, 'runtime_evidence': False,
            'future_scope_admission_required': True}
