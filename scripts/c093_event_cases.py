import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import traceback

P = Path(__file__).resolve().parent.parent
SELF = P / 'scripts/c093_event_cases.py'
H, PD, A = (P / name for name in ('artifacts/development-C093', 'docs/development/C093', 'artifacts/checkpoint-C093-01'))
INPUTS, FREEZE, OUTPUT = H / 'INPUTS_01.json', PD / 'SOURCE_FREEZE_01.json', A / 'offline/fixtures'
INPUTS_SHA = '6278bc960ea9663c6720e3bcc927556c226493f2a81949a9cadc7e2932cc100c'
WIRE = P / 'scripts/c072_public_cases.py'
READER = P / 'scripts/c072_public_reader.py'
WIRE_SHA = '2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0'
READER_SHA = '177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28'
CAP = 2 * 1024**2
PROFILES = ('incoming', 'computed', 'latched')
SOURCES = {
    'incoming': '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980',
    'computed': 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9',
    'latched': 'd52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411'}
FINGERPRINTS = {'incoming': 12439219, 'computed': 12575451, 'latched': 13207594}
FIELDS = ('id', 'op', 'reset_state', 'state_mode', 'buffer_mode', 'event_mode', 'arg0', 'arg1', 'arg2',
          'event_count', 'caller_mxcsr', 'reserved0', 'reserved1', 'instance')
ARRAYS = (('state0', 14), ('state1', 14), ('audio', 4098), ('events', 26), ('query', 14))
MODES = (0x1f80, 0x1fa5, 0x7f80, 0x9fc0)
P_WORDS, Q_WORDS, R_WORDS, S_WORDS = ((0x7f812345, 0xffc54321), (0x80000000, 1),
                                    (0x7fc0beef, 0xff800000), (1, 0x807fffff))
TIMELINE = ((0, 0, 0x7fc01111), (0, 0, 0x7f812345), (0, 1, 0xffc54321),
            (1, 0, 0x80000000), (1, 1, 1), (3, 0, 0x7fc0beef), (3, 1, 0xff800000))
SUMMARY = [1, 1, 42, 4180, 8349, 30, 27, 1023, 3, 5]
OP_COUNTS, STATUS_COUNTS = [1, 4, 2, 3, 1, 6, 1, 1, 3, 20], [24, 6, 2, 2, 8]
LABELS = (
    'query-48', 'query-events-24-tail', 'completion-info-24', 'query-events-short', 'query-events-misaligned',
    'prepare-whole-bank', 'prepare-mixed-bank', 'read-initial-clear', 'setter-index-two', 'whole-four-seven-events',
    'mixed-first-one', 'mixed-zero', 'mixed-second-one', 'mixed-final-two', 'read-whole-final', 'read-mixed-final',
    'reset-retains-parameters', 'fresh-first-root', 'read-first-root', 'ordinary-carry-one', 'read-ordinary-carry',
    'set-raw-on', 'set-raw-off', 'fresh-zero-null-pointers', 'zero-with-event', 'late-invalid-index',
    'late-invalid-offset', 'late-descending-offset', 'excess-events-before-output', 'overcapacity-before-events',
    'bad-state-before-capacity', 'bad-output-after-events', 'misaligned-events-before-output', 'events-alias-state',
    'events-alias-output', 'output-alias-state', 'rejected-reprepare', 'release-magic-only', 'reset-after-release',
    'zero-after-release', 'reprepare-defaults', 'read-reprepared-clear')
WIRE_CONTROL_EXPECTATIONS = {
    'late-reserved0': {'wire_reason': 'reserved words', 'reader_reason': 'input reserved/FP', 'parser_exit': 2},
    'extra-eof': {'wire_reason': 'input exact EOF', 'reader_reason': 'input count/exact EOF', 'parser_exit': 2},
    'successful-audio-word': {'record_id': 10, 'record_word': 4212, 'from_u32': 0, 'to_u32': 0x80000000,
                              'structural_status': 'C072_STRUCTURAL_WORDS_INSPECTED',
                              'comparison_reason': 'case 10 word 4212: got 80000000, modeled 00000000'}}


class FixtureError(ValueError):
    pass


def need(condition, reason):
    if not condition:
        raise FixtureError('C093 fixture refused: ' + reason)


def ordinary(path):
    path = Path(path)
    need(path.is_absolute(), 'absolute physical path')
    for part in path.parts[1:]:
        need(part not in ('', '.', '..') and part[-1:] not in ('.', ' ') and
             not any(ord(c) < 32 or c in '<>:"/\\|?*' for c in part) and
             part.split('.')[0].upper() not in {'CON', 'PRN', 'AUX', 'NUL',
             *(f'COM{i}' for i in range(1, 10)), *(f'LPT{i}' for i in range(1, 10))}, 'safe Windows component')
    for item in (path, *path.parents):
        if item.exists():
            need(not item.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, 'no reparse path')
    return path


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def sha(path):
    h = hashlib.sha256()
    with ordinary(path).open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            h.update(block)
    return h.hexdigest()


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def read_bytes(path, expected=None):
    path = ordinary(path)
    length = path.stat().st_size
    need(length <= CAP, 'bounded file before allocation')
    with path.open('rb') as source:
        data = source.read(CAP + 1)
    need(len(data) == length <= CAP and (expected is None or digest(data) == expected), 'actual bounded bytes and SHA')
    return data


def unique_keys(pairs):
    data = {}
    for key, value in pairs:
        need(key not in data, 'unique JSON keys')
        data[key] = value
    return data


def read(path, expected=None):
    return json.loads(read_bytes(path, expected), object_pairs_hook=unique_keys)


def dependencies():
    return {str(WIRE): WIRE_SHA, str(READER): READER_SHA}


def normal_module(path, expected, name):
    need(sys.dont_write_bytecode and sha(path) == expected, 'pinned wire definition and -B')
    if name in sys.modules:
        module = sys.modules[name]
        need(Path(module.__file__).resolve() == path, 'wire module origin')
        return module
    spec = importlib.util.spec_from_file_location(name, path)
    need(spec is not None and spec.loader is not None and Path(spec.origin).resolve() == path, 'normal definition origin')
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def runs(values, start=1):
    result = []
    for index, word in enumerate(values, start):
        need(type(word) is int and 0 <= word <= 0xffffffff, 'literal u32')
        if result and result[-1][0] + result[-1][1] == index and result[-1][2] == word:
            result[-1][1] += 1
        else:
            result.append([index, 1, word])
    return result


def construct(profile):
    need(profile in PROFILES, 'one canonical source profile')
    latched = profile == 'latched'
    public_bytes, parameter_word, report_word = (48, 6, 8) if latched else (44, 5, 7)
    default_parameters = (0, 0) if latched else (0x3f800000, 0x40000000)
    state_initial = (0, 0) if latched else (0,)
    fingerprint = FINGERPRINTS[profile]
    def state(ordinary_words, parameters, report, rate=0x473b8000):
        return [0x41554401, 4, rate, fingerprint, *ordinary_words, *parameters, *report]
    initial = state(state_initial, default_parameters, (0, 0, 0, 0))
    first_report = (3, 0, 0, 0) if latched else (1 if profile == 'incoming' else 3, *P_WORDS, 0)
    final_report = (3, *(Q_WORDS if latched else R_WORDS), 0)
    one = state(P_WORDS if latched else (1,), P_WORDS, first_report)
    second = state(Q_WORDS if latched else (1,), Q_WORDS, (3, *(P_WORDS if latched else Q_WORDS), 0))
    whole = state(R_WORDS if latched else (1,), R_WORDS, final_report)
    reset = state(state_initial, R_WORDS, (0, 0, 0, 0))
    ordinary_after = state(P_WORDS if latched else (1,), P_WORDS, (3, *P_WORDS, 0))
    first_events = TIMELINE[:3]
    second_events = ((0, 0, Q_WORDS[0]), (0, 1, Q_WORDS[1]))
    final_events = ((1, 0, R_WORDS[0]), (1, 1, R_WORDS[1]))
    specs = [
        (0, 0, {'reset_state': 1, 'arg0': 48}, ()),
        (8, 1, {'reset_state': 1, 'arg0': 24}, ()),
        (7, 0, {'arg0': 24}, ()),
        (8, 1, {'arg0': 19}, ()),
        (8, 0, {'arg0': 20, 'buffer_mode': 2}, ()),
        (1, 0, {'arg0': public_bytes, 'arg1': 4, 'arg2': 0x473b8000}, ()),
        (1, 1, {'arg0': public_bytes, 'arg1': 4, 'arg2': 0x473b8000}, ()),
        (5, 0, {'arg0': 16}, ()),
        (3, 0, {'arg1': 2, 'arg2': 0x7fc01111}, ()),
        (9, 0, {'arg0': 4}, TIMELINE),
        (9, 1, {'arg0': 1}, first_events),
        (9, 1, {'buffer_mode': 1, 'event_mode': 1}, ()),
        (9, 1, {'arg0': 1}, second_events),
        (9, 1, {'arg0': 2}, final_events),
        (5, 0, {'arg0': 16}, ()),
        (5, 1, {'arg0': 16}, ()),
        (2, 0, {}, ()),
        (9, 0, {'arg0': 1}, first_events),
        (5, 0, {'arg0': 16}, ()),
        (4, 0, {'arg0': 1}, ()),
        (5, 0, {'arg0': 16}, ()),
        (3, 0, {'arg1': 0, 'arg2': S_WORDS[0]}, ()),
        (3, 0, {'arg1': 1, 'arg2': S_WORDS[1]}, ()),
        (9, 0, {'buffer_mode': 1, 'event_mode': 1}, ()),
        (9, 0, {}, ((0, 0, P_WORDS[0]),)),
        (9, 0, {'arg0': 1}, ((0, 0, P_WORDS[0]), (0, 2, P_WORDS[1]))),
        (9, 0, {'arg0': 1}, ((0, 0, P_WORDS[0]), (1, 1, P_WORDS[1]))),
        (9, 0, {'arg0': 2}, ((1, 0, P_WORDS[0]), (0, 1, P_WORDS[1]))),
        (9, 0, {'arg0': 1, 'event_count': 4097, 'event_mode': 1, 'buffer_mode': 1}, ()),
        (9, 0, {'arg0': 5, 'event_count': 4097, 'event_mode': 1, 'buffer_mode': 1}, ()),
        (9, 0, {'arg0': 5, 'event_count': 4097, 'state_mode': 1, 'event_mode': 1, 'buffer_mode': 1}, ()),
        (9, 0, {'arg0': 1, 'event_mode': 1, 'buffer_mode': 1}, ()),
        (9, 0, {'arg0': 1, 'event_mode': 2, 'buffer_mode': 1}, ((0, 0, P_WORDS[0]),)),
        (9, 0, {'arg0': 1, 'event_mode': 3}, ((0, 0, P_WORDS[0]),)),
        (9, 0, {'arg0': 1, 'buffer_mode': 4}, ((0, 0, P_WORDS[0]),)),
        (9, 0, {'arg0': 1, 'event_mode': 1, 'buffer_mode': 3}, ()),
        (1, 0, {'arg0': 0, 'arg1': 4, 'arg2': 0x473b8000}, ()),
        (6, 0, {}, ()),
        (2, 0, {}, ()),
        (9, 0, {'event_mode': 1, 'buffer_mode': 1}, ()),
        (1, 0, {'arg0': public_bytes, 'arg1': 4, 'arg2': 0x47bb8000}, ()),
        (5, 0, {'arg0': 16}, ())]
    statuses = {4: 1, 5: 1, 9: 2, 25: 4, 26: 4, 27: 4, 28: 4, 29: 4, 30: 2, 31: 1,
                32: 3, 33: 4, 34: 4, 35: 4, 36: 3, 37: 1, 39: 1, 40: 1}
    frame_counts = {10: 4, 11: 1, 13: 1, 14: 2, 18: 1, 20: 1}
    effects = [{'status': statuses.get(ident, 0), 'patches': {}, 'successful_frames': frame_counts.get(ident, 0)}
               for ident in range(1, 43)]
    def effect(ident, array, words, start=1):
        effects[ident - 1]['patches'][array] = runs(words, start)
    effect(1, 'query', (1, 48, public_bytes, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000))
    effect(2, 'query', (1, 20, 12, 4, 4096))
    effect(3, 'query', (1, 16, 1, 0, 1, 0))
    effect(6, 'state0', initial)
    effect(7, 'state1', initial)
    effect(8, 'query', (0, 0, 0, 0))
    for ident, array, words, frames in ((10, 'state0', whole, 4), (11, 'state1', one, 1),
                                       (13, 'state1', second, 1), (14, 'state1', whole, 2),
                                       (18, 'state0', one, 1), (20, 'state0', ordinary_after, 1)):
        effect(ident, array, words)
        effect(ident, 'audio', [0] * frames)
    effect(15, 'query', final_report)
    effect(16, 'query', final_report)
    effect(17, 'state0', reset)
    effect(19, 'query', first_report)
    effect(21, 'query', (3, *P_WORDS, 0))
    effect(22, 'state0', (S_WORDS[0],), 1 + parameter_word)
    effect(23, 'state0', (S_WORDS[1],), 2 + parameter_word)
    effect(38, 'state0', (0,))
    effect(41, 'state0', state(state_initial, default_parameters, (0, 0, 0, 0), 0x47bb8000))
    effect(42, 'query', (0, 0, 0, 0))
    records = []
    for ident, (op, bank, changes, events) in enumerate(specs, 1):
        row = dict.fromkeys(FIELDS, 0)
        row.update(id=ident, op=op, instance=bank, caller_mxcsr=MODES[(ident - 1) % 4], event_count=len(events))
        row.update(changes)
        seeds = {'state0': 0x11000000 + ident, 'state1': 0x22000000 + ident, 'audio': 0xa5000000 + ident,
                 'events': 0xb6000000 + ident, 'query': 0xc7000000 + ident}
        row['patches'] = {name: [[1, size - 2, seeds[name]]] for name, size in ARRAYS}
        if events:
            words = [seeds['events']] * 24
            words[:len(events) * 3] = [word for triple in events for word in triple]
            row['patches']['events'] = runs(words)
        records.append(row)
    need(len(records) == len(effects) == len(LABELS) == 42, 'exact frozen request inventory')
    actual_ops = [sum(row['op'] == op for row in records) for op in range(10)]
    actual_statuses = [sum(item['status'] == value for item in effects) for value in range(5)]
    need(actual_ops == OP_COUNTS and actual_statuses == STATUS_COUNTS and
         sum(item['successful_frames'] for item in effects) == 10 and
         all(not item['patches'] for item in effects if item['status']), 'literal counters and refusal effects')
    return {'schema': 'C093-source-literal-event-fixture-v1', 'status': 'C093_SOURCE_LITERAL_EVENT_FIXTURE',
            'profile': profile, 'records': records, 'labels': list(LABELS), 'literal_effects': effects,
            'layout': {'public_bytes': public_bytes, 'protected_backing_bytes': 48, 'fingerprint': fingerprint,
                       'parameter_offset': parameter_word * 4, 'report_offset': report_word * 4,
                       'initial_state': list(state_initial), 'initial_parameters': list(default_parameters)},
            'tokens': {'P': list(P_WORDS), 'Q': list(Q_WORDS), 'R': list(R_WORDS), 'S': list(S_WORDS)},
            'timeline': [list(item) for item in TIMELINE], 'summary_words': list(SUMMARY),
            'status_counts': {str(i): value for i, value in enumerate(STATUS_COUNTS)},
            'operation_counts': {str(i): value for i, value in enumerate(OP_COUNTS)},
            'source_literal_oracle': True, 'host_executions': 0, 'generated_DSP_executions': 0,
            'fresh_model_calls': 0, 'runtime_evidence': False, 'execution_authority': False}


def expected_stream(fixture, wire):
    workspace = {name: [0x13579bdf] + [0xa5a5a5a5] * (size - 2) + [0x2468ace0] for name, size in ARRAYS}
    output = bytearray(struct.pack('<8s4I', b'C072OUT\0', 1, 1, 42, 8349))
    endpoints = {}
    for row, effect, label in zip(fixture['records'], fixture['literal_effects'], fixture['labels']):
        words = wire.record_words(row)
        need(len(words) == 4180, 'wire record shape')
        at, arrays = 14, {}
        for name, size in ARRAYS:
            arrays[name] = words[at:at + size]
            at += size
        selected = 'state' + str(row['instance'])
        if row['reset_state']:
            workspace[selected] = list(arrays[selected])
        for name in ('audio', 'events', 'query'):
            workspace[name] = list(arrays[name])
        before = [word for name, _ in ARRAYS for word in workspace[name]]
        for name, patches in effect['patches'].items():
            need(name in workspace, 'literal effect array')
            last = 1
            for start, count, value in patches:
                need(type(start) is int and type(count) is int and 1 <= last <= start and count > 0 and
                     start + count <= len(workspace[name]) - 1 and type(value) is int and 0 <= value <= 0xffffffff,
                     'literal effect interior extent')
                workspace[name][start:start + count] = [value] * count
                last = start + count
        after = [word for name, _ in ARRAYS for word in workspace[name]]
        prefix = [row['id'], row['op'], effect['status'], row['caller_mxcsr'], row['caller_mxcsr'],
                  row['reset_state'], row['state_mode'], row['buffer_mode'], row['event_mode'], row['arg0'],
                  row['arg1'], row['arg2'], row['event_count'], 0, 0, 0, row['instance']]
        output.extend(struct.pack('<8349I', *(prefix + before + after)))
        if row['id'] in (6, 7, 10, 11, 12, 13, 14, 17, 18, 20, 23, 24, 25, 26, 27, 28, 38, 39, 40, 41):
            endpoints[str(row['id'])] = {'label': label, 'state0': workspace['state0'][1:13],
                                          'state1': workspace['state1'][1:13], 'status': effect['status']}
    used = fixture['layout']['public_bytes'] // 4
    need(endpoints['10']['state0'][:used] == endpoints['14']['state1'][:used], 'whole and mixed literal public endpoints')
    need(len(output) == 1402656, 'expected exact wire extent')
    return bytes(output), endpoints


def write(path, raw):
    path = ordinary(path)
    need(path.is_relative_to(OUTPUT), 'only current fixture output writes')
    path.parent.mkdir(parents=True, exist_ok=True)
    ordinary(path.parent)
    with path.open('xb') as destination:
        destination.write(raw)


def save(path, value):
    raw = (json.dumps(value, sort_keys=True, indent=2) + '\n').encode()
    need(len(raw) <= CAP, 'small fixture metadata')
    write(path, raw)


def malformed_checks(input_raw, summary, wire, reader):
    source_input = bound(OUTPUT / 'incoming/input.bin')
    offset = 24 + 41 * 4180 * 4 + 11 * 4
    need(struct.unpack_from('<I', input_raw, offset)[0] == 0, 'late reserved field anchor')
    reserved = bytearray(input_raw)
    struct.pack_into('<I', reserved, offset, 1)
    definitions = [('late-reserved0', bytes(reserved), {'patches': [{'offset': offset, 'u32_before': 0, 'u32_after': 1}]}),
                   ('extra-eof', input_raw + b'\0', {'append_hex': '00'})]
    records = []
    for label, raw, recipe in definitions:
        expected = WIRE_CONTROL_EXPECTATIONS[label]
        errors = {}
        for name, call, reason in (('wire', lambda: wire.parse_input(raw), expected['wire_reason']),
                                   ('reader', lambda: reader.inspect_check(summary, raw), expected['reader_reason'])):
            try:
                call()
            except ValueError as error:
                errors[name] = str(error)
            need(name in errors and reason in errors[name], 'intended malformed-wire cause: ' + label + '/' + name)
        path = OUTPUT / 'malformed-inputs' / (label + '.bin')
        write(path, raw)
        records.append({'label': label, 'input': bound(path), 'source_input': source_input, **recipe,
                        'input_bytes': len(raw), 'expected_parser_exit': 2, 'wire_reason': expected['wire_reason'],
                        'reader_reason': expected['reader_reason'], 'actual_wire_validation_errors': errors})
    return records


def output_word_control(input_raw, expected, reader):
    specification = WIRE_CONTROL_EXPECTATIONS['successful-audio-word']
    at = 24 + 9 * 8349 * 4 + 4212 * 4
    need(struct.unpack_from('<I', expected, at)[0] == 0, 'successful audio raw-word anchor')
    changed = bytearray(expected)
    struct.pack_into('<I', changed, at, 0x80000000)
    changed = bytes(changed)
    structural = reader.inspect_stdout(changed, input_raw)
    need(structural['status'] == specification['structural_status'], 'changed audio is structurally legal')
    error_text = None
    try:
        reader.inspect_stdout(changed, input_raw, expected)
    except ValueError as error:
        error_text = str(error)
    need(error_text == specification['comparison_reason'], 'successful audio word expected-comparison cause')
    return {'label': 'successful-audio-word', 'profile': 'incoming', **specification, 'byte_offset': at,
            'original_sha256': digest(expected), 'changed_sha256': digest(changed), 'bytes': len(changed),
            'structural_status': structural['status'], 'comparison_error': error_text,
            'changed_expected_raw_retained': False, 'raw_changed_word_count': 1,
            'scope': 'reader comparison causality only, no DSP execution or semantic validation'}


def build(output, inputs_path):
    need(Path(output) == OUTPUT and Path(inputs_path) == INPUTS and not OUTPUT.exists(), 'fixed absent fixture output and intake')
    frozen = read(FREEZE)
    need(frozen['cases_sha256'] == frozen['sources'].get(str(SELF)) == sha(SELF) and
         frozen['sources'].get(str(INPUTS)) == sha(INPUTS) == INPUTS_SHA and
         all(frozen['sources'].get(path) == expected == sha(path) for path, expected in dependencies().items()) and
         frozen['wire_control_expectations'] == WIRE_CONTROL_EXPECTATIONS, 'frozen source/wire/intake/control identity')
    inputs = read(INPUTS, INPUTS_SHA)
    need(inputs['schema'] == 'C093-inputs-v1' and inputs['status'] == 'C093_RETAINED_HOST_FIXTURE_PLAN_INPUTS_READY' and
         inputs['expected_requests_per_profile'] == 42 and
         inputs['expected_profiles'] == 3 and inputs['expected_status_counts_per_profile'] == STATUS_COUNTS and
         inputs['expected_op_counts_per_profile'] == OP_COUNTS and
         inputs['expected_requested_frames_per_profile'] == 30 and inputs['expected_successful_frames_per_profile'] == 10 and
         inputs['expected_finite_event_records_per_profile'] == 27 and inputs['expected_optimization_consumers_per_profile'] == 2 and
         inputs['host_execution_authorized'] is False and inputs['native_plan_execution_authorized'] is False and
         inputs['generated_DSP_executions'] == 0, 'source-only exact finite fixture scope')
    for name, path, expected in (('wire', WIRE, WIRE_SHA), ('reader', READER, READER_SHA)):
        need(inputs['roles'][name] == {'path': str(path), 'sha256': expected}, 'exact wire dependency role')
    canonical = {row['profile']: row['source'] for row in inputs['canonical_sources']}
    need(set(canonical) == set(PROFILES) and len(inputs['canonical_sources']) == 3, 'canonical source membership')
    for profile, record in canonical.items():
        need(record['path'] == str(P / 'docs/development/C035/fixtures' / (profile + '.aud')) and
             record['sha256'] == SOURCES[profile] == frozen['sources'].get(record['path']), 'canonical source role')
        read_bytes(record['path'], record['sha256'])
    wire = normal_module(WIRE, WIRE_SHA, '_c072_wire_for_c093')
    reader = normal_module(READER, READER_SHA, '_c072_reader_for_c093')
    need(wire.FIELDS == FIELDS and wire.ARRAYS == ARRAYS and (wire.INPUT_WORDS, wire.OUTPUT_WORDS) == (4180, 8349), 'held wire shape')
    OUTPUT.mkdir(parents=True)
    profiles = {}
    incoming = None
    try:
        for profile in PROFILES:
            fixture = construct(profile)
            fixture['source'] = canonical[profile]
            raw = wire.encode_input(fixture['records'])
            parsed_input = wire.parse_input(raw)
            summary = wire.check_summary(raw)
            need(parsed_input['summary_words'] == SUMMARY and len(raw) == 702264 and
                 summary == struct.pack('<8s10I', b'C072CHK\0', *SUMMARY), 'literal complete input summary and byte extents')
            check = reader.inspect_check(summary, raw)
            need(check['status'] == 'C072_CHECK_SUMMARY_MATCH', 'independent valid summary wire check')
            expected, endpoints = expected_stream(fixture, wire)
            wire_inspection = reader.inspect_stdout(expected, raw, expected)
            need(wire_inspection['status'] == 'C072_MODELED_RAW_WORDS_MATCH' and
                 wire_inspection['modeled_calls'] == 42 and wire_inspection['modeled_statuses'] == fixture['status_counts'] and
                 wire_inspection['modeled_operation_counts'] == fixture['operation_counts'], 'all expected words obey held wire contract')
            fixture['literal_endpoints'] = endpoints
            fixture['wire_summary_check'] = check
            root = OUTPUT / profile
            for name, data in (('input.bin', raw), ('expected.bin', expected), ('check-summary.bin', summary)):
                write(root / name, data)
            save(root / 'fixture.json', fixture)
            save(root / 'wire-inspection.json', wire_inspection)
            profiles[profile] = {'profile': profile, 'input': bound(root / 'input.bin'), 'expected': bound(root / 'expected.bin'),
                                 'fixture': bound(root / 'fixture.json'), 'check_summary': bound(root / 'check-summary.bin'),
                                 'wire_inspection': bound(root / 'wire-inspection.json'), 'calls': 42, 'requested_frames': 30,
                                 'successful_frames': 10, 'finite_event_records': 27, 'response_words': 350664,
                                 'input_bytes': len(raw), 'expected_bytes': len(expected), 'status_counts': fixture['status_counts'],
                                 'operation_counts': fixture['operation_counts']}
            if profile == 'incoming':
                incoming = (raw, summary, expected)
        need(incoming is not None, 'canonical incoming reader-control source')
        raw, summary, expected = incoming
        malformed = malformed_checks(raw, summary, wire, reader)
        save(OUTPUT / 'MALFORMED_CHECKS_01.json', malformed)
        word_control = output_word_control(raw, expected, reader)
        save(OUTPUT / 'WORD_CONTROL_01.json', word_control)
        artifacts = {path.relative_to(OUTPUT).as_posix(): sha(path) for path in OUTPUT.rglob('*') if path.is_file()}
        receipt = {'schema': 'C093-literal-event-fixtures-v1', 'status': 'C093_LITERAL_EVENT_FIXTURES_PASS',
                   'inputs': {'path': str(INPUTS), 'sha256': INPUTS_SHA}, 'source_freeze_sha256': sha(FREEZE),
                   'cases_sha256': sha(SELF), 'dependencies': dependencies(), 'profiles': profiles, 'malformed_inputs': malformed,
                   'expected_word_control': bound(OUTPUT / 'WORD_CONTROL_01.json'), 'wire_control_expectations': WIRE_CONTROL_EXPECTATIONS,
                   'fixture_profiles': 3, 'records_per_profile': 42, 'expected_requests': 126, 'expected_requested_frames': 90,
                   'expected_successful_frames': 30, 'expected_event_records': 81, 'expected_response_words': 1051992,
                   'shared_optimization_consumers': 2, 'valid_summary_checks': 3, 'malformed_wire_checks': 2,
                   'expected_word_controls': 1, 'host_executions': 0, 'generated_DSP_executions': 0, 'fresh_model_calls': 0,
                   'old_campaign_replays': 0, 'runtime_evidence': False, 'execution_authority': False,
                   'source_literal_oracle': True, 'reader_checks_are_wire_validation_only': True, 'artifacts': artifacts}
        save(OUTPUT / 'RECEIPT_01.json', receipt)
        return receipt
    except BaseException:
        save(OUTPUT / 'FAILED_01.json', {'error': traceback.format_exc(), 'unchanged_retry_authorized': False,
             'host_executions': 0, 'generated_DSP_executions': 0, 'fresh_model_calls': 0})
        raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode and os.name == 'nt' and
         Path(__file__).resolve() == SELF, 'isolated fixed Windows source-only producer')
    build(args.output, args.inputs)
    print('C093 three literal event fixtures and wire controls passed; zero host, model or DSP executions')


if __name__ == '__main__':
    main()
