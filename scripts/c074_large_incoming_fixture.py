"""Independent finite Incoming u32 oracle in the unchanged C072 public wire.

Definitions only at import. Only the pinned C072 syntax encoder is imported,
lazily; no compiler, Plan, emitter, auditor, witness or old oracle is imported.
Root alone builds the retained files. This module never loads generated code.
"""
from hashlib import sha256
import importlib
import importlib.util
import json
from pathlib import Path
import struct
import sys


ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
ENCODER_PATH = ROOT / 'scripts/c072_public_cases.py'
ENCODER_SHA256 = '2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0'
SOURCE_SHA256 = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
CONTRACT_SHA256 = 'c142367f2043da0293469c24e30d27636f71a01a652b1676c85335c203322b95'
SCHEMA = 'C074-large-incoming-fixture-v1'
PROFILE = 'C074-IncomingBody-raw-u32-large-dual-bank'
IN_MAGIC, OUT_MAGIC, CHECK_MAGIC = b'C072IN\0\0', b'C072OUT\0', b'C072CHK\0'
INPUT_WORDS, OUTPUT_WORDS = 4180, 8349
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
MAGIC, FINGERPRINT, RATE = 0x41554401, 0x00BDCEB3, 0x473B8000
SLACK = (0xA5A50001, 0xA5A50002)
DEFAULT_PARAMS = (0x3F800000, 0x40000000)
OLD_REPORT = (0x12345678, 0x87654321, 0x80000000, 0x13579BDF)
MODES = (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
RAW_QUIET = (0, 1, 2, 0x80000000, 0xFFFFFFFF)
FIRST_FLAGS = (1, 3, 3, 3, 3)
TIMELINE = ((0, 0, 0x80000000), (0, 0, 0x7F812345), (63, 1, 0xFFC54321),
            (64, 0, 1), (2047, 1, 0x7FC12345), (2048, 0, 0xFF812345),
            (4095, 1, 0x7F800000), (4095, 1, 0xFF800000))
QUERY = (1, 48, 44, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000)
EVENT_QUERY, INFO = (1, 20, 12, 4, 4096), (1, 16, 1, 0, 1, 0)
FIELDS = ('id', 'op', 'reset_state', 'state_mode', 'buffer_mode', 'event_mode',
          'arg0', 'arg1', 'arg2', 'event_count', 'caller_mxcsr', 'reserved0', 'reserved1', 'instance')
ARRAYS = (('state0', 14), ('state1', 14), ('audio', 4098), ('events', 26), ('query', 14))
EXPECTED_CALLS, REQUESTED_FRAMES, SUCCESSFUL_FRAMES, DECLARED_EVENTS = 126, 37135, 12428, 72
INPUT_BYTES, EXPECTED_STDOUT_BYTES = 2106744, 4207920
CHECK_WORDS = (1, 1, 126, 4180, 8349, 37135, 72, 1023, 3, 4096)
STATUSES = {'0': 115, '1': 1, '2': 2, '4': 8}
OPS = {'0': 1, '1': 15, '2': 2, '3': 2, '4': 10, '5': 1, '6': 1, '7': 1, '8': 1, '9': 92}
PUBLIC_LAYOUT = {'bytes': 44, 'protected_backing_bytes': 48, 'quiet_offset': 16,
                 'parameter_offset': 20, 'report_offset': 28, 'fingerprint': FINGERPRINT,
                 'bank_stride_bytes': 56}


def need(ok, reason):
    if not ok:
        raise ValueError('C074 independent Incoming fixture: ' + reason)


def _u32(value):
    need(type(value) is int and 0 <= value <= 0xFFFFFFFF, 'exact u32')
    return value


def _encoder():
    need(sys.dont_write_bytecode, 'Python -B required for immutable encoder')
    need(sha256(ENCODER_PATH.read_bytes()).hexdigest() == ENCODER_SHA256,
         'physical canonical C072 encoder pin')
    name, previous = ENCODER_PATH.stem, list(sys.path)
    try:
        sys.path.insert(0, str(ENCODER_PATH.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve() == ENCODER_PATH.resolve(), 'cached encoder origin')
        spec = importlib.util.find_spec(name)
        need(spec is not None and spec.origin is not None
             and Path(spec.origin).resolve() == ENCODER_PATH.resolve(), 'normal encoder origin')
        module = importlib.import_module(name)
        need(Path(module.__file__).resolve() == ENCODER_PATH.resolve(), 'loaded encoder origin')
        return module
    finally:
        sys.path[:] = previous


def encode_input(records):
    """Reuse syntax only, after physical SHA and normal-import origin checks."""
    return _encoder().encode_input(records)


def _runs(values):
    runs = []
    for index, word in enumerate(values, 1):
        _u32(word)
        if runs and runs[-1][0] + runs[-1][1] == index and runs[-1][2] == word:
            runs[-1][1] += 1
        else:
            runs.append([index, 1, word])
    return runs


def _seed(bank, capacity=4096, quiet=0, report=(0, 0, 0, 0)):
    return [MAGIC, capacity, RATE, FINGERPRINT, quiet, *DEFAULT_PARAMS, *report, SLACK[bank]]


def _arrays(patches):
    need(type(patches) is dict and set(patches) <= {name for name, _ in ARRAYS}, 'patch array names')
    result = {}
    for name, size in ARRAYS:
        words, last = [LEFT] + [POISON] * (size - 2) + [RIGHT], 1
        need(type(patches.get(name, [])) is list, 'patch runs')
        for run in patches.get(name, []):
            need(type(run) is list and len(run) == 3, 'patch run triple')
            first, count, word = map(_u32, run)
            need(count > 0 and last <= first and first + count <= size - 1, 'bounded disjoint interior patch')
            words[first:first + count] = [word] * count
            last = first + count
        result[name] = words
    return result


def _flatten(arrays):
    return [word for name, _ in ARRAYS for word in arrays[name]]


def _records(records):
    need(type(records) is list and len(records) == EXPECTED_CALLS, 'fixed 126-record domain')
    seen = set()
    for number, row in enumerate(records, 1):
        need(type(row) is dict and set(row) == set(FIELDS) | {'patches'}, 'canonical record keys')
        for name in FIELDS:
            _u32(row[name])
        need(row['id'] == number and row['op'] <= 9 and row['instance'] <= 1, 'ordered id/op/bank')
        need(row['reset_state'] in (0, 1), 'reset flag')
        need(row['instance'] in seen or row['reset_state'] == 1, 'per-bank first selected reset')
        seen.add(row['instance'])
        need(all(row[name] == 0 for name in ('state_mode', 'buffer_mode', 'event_mode', 'reserved0', 'reserved1')),
             'supported dedicated-buffer selector domain')
        need(row['caller_mxcsr'] in MODES and row['event_count'] <= 8, 'caller mode/event bound')
        need(row['op'] == 9 or row['event_count'] == 0, 'unused event count')
        if row['op'] in (0, 4, 5, 7, 8, 9):
            need(row['arg1'] == row['arg2'] == 0, 'unused process/query arguments')
        if row['op'] in (4, 9):
            need(row['arg0'] <= 4096, 'supported host frame bound')
        if row['op'] in (2, 6):
            need(row['arg0'] == row['arg1'] == row['arg2'] == 0, 'unused lifecycle arguments')
        if row['op'] == 3:
            need(row['arg0'] == 0, 'unused setter argument')
        _arrays(row['patches'])


def construct():
    """Construct the frozen compact matrix, without calling any semantic model."""
    records, labels, outcomes = [], {}, []
    groups = {'visible_first': 4, 'reset_after_visible': 5, 'peer_seed': 3,
              'whole': 11, 'ordinary4096': 13, 'chunks': [], 'chunk_zero': [],
              'raw_quiet': [], 'late_rejections': [], 'lifecycle': [], 'exports': [123, 124, 125, 126]}

    def add(label, op, bank=0, *, frames=0, capacity=None, events=(), mode=0x1F80,
            seed=None, initial=False, index=0, value=0, size=0, status=0):
        ident = len(records) + 1
        row = dict.fromkeys(FIELDS, 0)
        row.update(id=ident, op=op, instance=bank, caller_mxcsr=mode,
                   reset_state=int(seed is not None or initial), event_count=len(events))
        patches = {name: [[1, 12, 0xA0740000 + 256 * other + ident]]
                   for other, name in enumerate(('state0', 'state1'))}
        if initial:
            patches['state' + str(bank)] = [[12, 1, SLACK[bank]]]
        if seed is not None:
            patches['state' + str(bank)] = _runs(seed)
        if events:
            patches['events'] = _runs([word for triple in events for word in triple])
        if op == 1:
            row.update(arg0=44, arg1=capacity, arg2=RATE)
        elif op == 3:
            row.update(arg1=index, arg2=value)
        elif op in (4, 9):
            row['arg0'] = frames
        elif op in (0, 5, 7, 8):
            row['arg0'] = size
        row['patches'] = patches
        records.append(row)
        labels[str(ident)] = label
        outcomes.append(status)
        return ident

    add('prepare A64 first selected backing', 1, capacity=64, initial=True)
    add('prepare B64 first selected backing', 1, 1, capacity=64, initial=True)
    add('seed B quiet1 visible inert zero', 9, 1, seed=_seed(1, 64, 1))
    add('visible A one-frame duplicate prefix', 9, frames=1, events=TIMELINE[:2])
    add('reset A after visible prefix preserves on', 2)
    add('event64 A first three timeline events', 9, frames=64, events=TIMELINE[:3], mode=MODES[0])
    add('ordinary64 B incoming true', 4, 1, frames=64, mode=MODES[1])
    add('prepared64 A ordinary65 refused', 4, frames=65, status=2)
    add('prepared64 B empty-event65 refused', 9, 1, frames=65, status=2)
    add('prepare A4096 before whole', 1, capacity=4096)
    add('whole4096 A eight-event timeline', 9, frames=4096, events=TIMELINE, mode=MODES[2])
    add('prepare B4096 before ordinary', 1, 1, capacity=4096)
    add('ordinary4096 B', 4, 1, frames=4096, mode=MODES[3])
    add('prepare B4096 before chunks', 1, 1, capacity=4096)
    for chunk in range(64):
        start = 64 * chunk
        local = tuple((frame - start, index, word) for frame, index, word in TIMELINE
                      if start <= frame < start + 64)
        groups['chunks'].append(add('chunk64 B ' + str(chunk), 9, 1, frames=64,
                                    events=local, mode=MODES[chunk % 4]))
        if chunk in (0, 31, 63):
            groups['chunk_zero'].append(add('inert B zero after chunk ' + str(chunk), 9, 1,
                                           mode=MODES[chunk % 4]))
    for index, (raw, flags) in enumerate(zip(RAW_QUIET, FIRST_FLAGS)):
        bank = index % 2
        first = add('prepare raw-quiet group ' + str(index), 1, bank, capacity=4096)
        zero = add('seed raw quiet inert zero ' + hex(raw), 9, bank,
                   seed=_seed(bank, quiet=raw, report=OLD_REPORT))
        positive = add('raw quiet one-frame report ' + hex(raw), 9, bank, frames=1)
        groups['raw_quiet'].append({'bank': bank, 'raw_quiet': raw, 'first_flags': flags,
                                     'prepare': first, 'zero': zero, 'positive': positive})
    for bank in (0, 1):
        group = {'bank': bank, 'prepare': add('prepare late-tail bank ' + str(bank), 1, bank, capacity=4096)}
        for name, last in (('offset', (4096, 1, 0xFF800000)),
                           ('descending', (4094, 1, 0xFF800000)),
                           ('index', (4095, 2, 0xFF800000))):
            group[name] = add('late-invalid ' + name + ' bank ' + str(bank), 9, bank, frames=4096,
                              events=TIMELINE[:7] + (last,), status=4,
                              seed=_seed(bank, quiet=0x80000000, report=OLD_REPORT))
        group['zero_event'] = add('zero with active event bank ' + str(bank), 9, bank,
                                  events=((0, 0, 0x80000000),), status=4)
        groups['late_rejections'].append(group)
    begin = len(records) + 1
    add('lifecycle prepare A', 1, capacity=4096)
    add('lifecycle prepare B', 1, 1, capacity=4096)
    add('lifecycle set A on', 3, index=0, value=0x7F812345)
    add('lifecycle set B off', 3, 1, index=1, value=0xFFC54321)
    add('lifecycle A first event report', 9, frames=1, events=((0, 1, 1),))
    add('lifecycle B first ordinary report', 4, 1, frames=1)
    add('lifecycle reset A', 2)
    add('lifecycle B remains true', 4, 1, frames=1)
    add('lifecycle A event zero', 9)
    add('lifecycle release B', 6, 1)
    add('lifecycle A after peer release', 4, frames=1)
    add('lifecycle released B refuses', 4, 1, frames=1, status=1)
    add('lifecycle A remains valid', 4, frames=1)
    add('lifecycle reprepare B', 1, 1, capacity=4096)
    add('lifecycle A ordinary zero', 4)
    add('lifecycle B reprepared first report', 4, 1, frames=1)
    groups['lifecycle'] = list(range(begin, len(records) + 1))
    add('query Incoming public44 descriptor A', 0, size=48)
    add('query event ABI B', 8, 1, size=20)
    add('query completion info A', 7, size=24)
    add('read current completion B', 5, 1, size=16)
    _records(records)
    requested = sum(row['arg0'] for row in records if row['op'] in (4, 9))
    success = sum(row['arg0'] for row, status in zip(records, outcomes) if row['op'] in (4, 9) and status == 0)
    events = sum(row['event_count'] for row in records if row['op'] == 9)
    statuses = {str(value): outcomes.count(value) for value in set(outcomes)}
    ops = {str(op): sum(row['op'] == op for row in records) for op in range(10)}
    need((requested, success, events) == (37135, 12428, 72) and statuses == STATUSES and ops == OPS,
         'independent source-declared count inventory')
    need(groups['chunks'][0] == 15 and groups['chunks'][-1] == 80
         and groups['chunk_zero'] == [16, 48, 81] and groups['lifecycle'] == list(range(107, 123)),
         'fixed ordered group boundaries')
    return {'schema': SCHEMA, 'semantic_profile': PROFILE, 'source_sha256': SOURCE_SHA256,
            'literal_contract_sha256': CONTRACT_SHA256, 'encoder_sha256': ENCODER_SHA256,
            'public_layout': dict(PUBLIC_LAYOUT), 'expected_calls': EXPECTED_CALLS,
            'requested_frames': REQUESTED_FRAMES, 'expected_frames': SUCCESSFUL_FRAMES,
            'events': DECLARED_EVENTS, 'expected_check_words': list(CHECK_WORDS),
            'input_bytes': INPUT_BYTES, 'expected_stdout_bytes': EXPECTED_STDOUT_BYTES,
            'expected_statuses': dict(STATUSES), 'expected_ops': dict(OPS),
            'expected_status_by_id': outcomes, 'records': records, 'labels': labels, 'groups': groups,
            'chunk_ids': list(groups['chunks']), 'zero_chunk_ids': list(groups['chunk_zero']),
            'model_only': True, 'native_execution': False, 'runtime_evidence': False,
            'execution_authority': False,
            'scope': 'finite raw-u32 endpoint oracle; no hidden read/store/order or native origin claim'}


def _metadata(fixture):
    need(type(fixture) is dict and fixture.get('schema') == SCHEMA
         and fixture.get('semantic_profile') == PROFILE, 'supported fixture schema/profile')
    identity = {'source_sha256': SOURCE_SHA256, 'literal_contract_sha256': CONTRACT_SHA256,
                'encoder_sha256': ENCODER_SHA256, 'public_layout': PUBLIC_LAYOUT,
                'expected_calls': EXPECTED_CALLS, 'requested_frames': REQUESTED_FRAMES,
                'expected_frames': SUCCESSFUL_FRAMES, 'events': DECLARED_EVENTS,
                'expected_check_words': list(CHECK_WORDS), 'input_bytes': INPUT_BYTES,
                'expected_stdout_bytes': EXPECTED_STDOUT_BYTES,
                'expected_statuses': STATUSES, 'expected_ops': OPS}
    for key, value in identity.items():
        need(fixture.get(key) == value and type(fixture.get(key)) is type(value), 'supported fixture metadata ' + key)
    need(fixture.get('model_only') is True and all(fixture.get(key) is False
         for key in ('native_execution', 'runtime_evidence', 'execution_authority')), 'model-only authority')
    need(type(fixture.get('expected_status_by_id')) is list
         and len(fixture['expected_status_by_id']) == EXPECTED_CALLS
         and all(type(value) is int and value in (0, 1, 2, 4) for value in fixture['expected_status_by_id']),
         'literal expected status inventory')
    _records(fixture.get('records'))


def _prepared(state):
    return state[0] == MAGIC and state[3] == FINGERPRINT and 1 <= state[1] <= 4096 and 0x45FA0000 <= state[2] <= 0x483B8000


def _effect(row, workspace):
    """Independent source/ABI meanings for only the declared normal selectors."""
    op, a, b, c = (row[name] for name in ('op', 'arg0', 'arg1', 'arg2'))
    selected = 'state' + str(row['instance'])
    state = workspace[selected][1:13]
    if op in (0, 7, 8):
        words = QUERY if op == 0 else INFO if op == 7 else EVENT_QUERY
        if (op == 7 and a != 24) or (op != 7 and a < len(words) * 4):
            return 1
        workspace['query'][1:1 + len(words)] = words
        return 0
    if op == 1:
        if a < 44 or not 1 <= b <= 4096 or not 0x45FA0000 <= c <= 0x483B8000:
            return 1
        state[:11] = [MAGIC, b, c, FINGERPRINT, 0, *DEFAULT_PARAMS, 0, 0, 0, 0]
    else:
        if not _prepared(state):
            return 1
        if op == 2:
            state[4], state[7:11] = 0, [0, 0, 0, 0]
        elif op == 3:
            if b >= 2:
                return 2
            state[5 + b] = c
        elif op == 5:
            if a != 16:
                return 1
            workspace['query'][1:5] = state[7:11]
            return 0
        elif op == 6:
            state[0] = 0
        else:
            need(op in (4, 9), 'declared normal operation')
            if a > state[1]:
                return 2
            triples = []
            if op == 9 and row['event_count']:
                if not a:
                    return 4
                values = workspace['events'][1:1 + row['event_count'] * 3]
                triples = [values[index:index + 3] for index in range(0, len(values), 3)]
                previous = 0
                # Complete list admission precedes any parameter/state/audio update.
                for frame, parameter, _ in triples:
                    if frame >= a or frame < previous or parameter >= 2:
                        return 4
                    previous = frame
            if not a:
                return 0
            incoming, cursor, parameters = int(state[4] != 0), 0, list(state[5:7])
            for frame in range(a):
                while cursor < len(triples) and triples[cursor][0] == frame:
                    _, parameter, word = triples[cursor]
                    parameters[parameter] = word
                    cursor += 1
                report = [1 + 2 * incoming, *parameters, 0]
                incoming = 1
                workspace['audio'][frame + 1] = 0
            state[4], state[5:7], state[7:11] = 1, parameters, report
    workspace[selected][1:13] = state
    return 0


def expected_stdout(fixture):
    """All expected metadata/array words; no old semantic module is consulted."""
    _metadata(fixture)
    workspace = _arrays({})
    output = bytearray(struct.pack('<8s4I', OUT_MAGIC, 1, 1, EXPECTED_CALLS, OUTPUT_WORDS))
    statuses, successful = [], 0
    for row, wanted in zip(fixture['records'], fixture['expected_status_by_id']):
        request = _arrays(row['patches'])
        selected, peer = 'state' + str(row['instance']), 'state' + str(1 - row['instance'])
        if row['reset_state']:
            workspace[selected] = list(request[selected])
        for name in ('audio', 'events', 'query'):
            workspace[name] = list(request[name])
        before, peer_before = _flatten(workspace), list(workspace[peer])
        status = _effect(row, workspace)
        after = _flatten(workspace)
        need(status == wanted, 'source-declared status at id ' + str(row['id']))
        need(workspace[peer] == peer_before, 'source model never changes peer bank')
        if status or (row['op'] in (4, 9) and row['arg0'] == 0):
            need(after == before, 'zero/refused request preserves every before-call word')
        statuses.append(status)
        if row['op'] in (4, 9) and status == 0:
            successful += row['arg0']
        metadata = [row['id'], row['op'], status, row['caller_mxcsr'], row['caller_mxcsr'],
                    row['reset_state'], row['state_mode'], row['buffer_mode'], row['event_mode'],
                    row['arg0'], row['arg1'], row['arg2'], row['event_count'], 0, 0, 0, row['instance']]
        output.extend(struct.pack('<8349I', *(metadata + before + after)))
    need(len(output) == EXPECTED_STDOUT_BYTES and successful == SUCCESSFUL_FRAMES
         and {str(value): statuses.count(value) for value in set(statuses)} == STATUSES,
         'complete independent expected stream inventory')
    return bytes(output)


def _raw_inventory(input_raw, output_raw):
    """Recount actual encoded metadata, independently of construct's counters."""
    need(len(input_raw) == INPUT_BYTES and len(output_raw) == EXPECTED_STDOUT_BYTES, 'raw inventory extents')
    need(struct.unpack_from('<8s4I', input_raw) == (IN_MAGIC, 1, 1, 126, INPUT_WORDS)
         and struct.unpack_from('<8s4I', output_raw) == (OUT_MAGIC, 1, 1, 126, OUTPUT_WORDS),
         'raw inventory header identities')
    requested = successful = events = op_mask = bank_mask = largest = 0
    statuses, ops = {}, {}
    for index in range(EXPECTED_CALLS):
        row = struct.unpack_from('<14I', input_raw, 24 + index * INPUT_WORDS * 4)
        answer = struct.unpack_from('<17I', output_raw, 24 + index * OUTPUT_WORDS * 4)
        ident, op, _, _, _, _, count, _, _, amount, _, _, _, bank = row
        status = answer[2]
        need(ident == index + 1 and answer[0] == ident and answer[1] == op
             and answer[16] == bank and status in (0, 1, 2, 4), 'raw inventory id/op/bank/status')
        if op in (4, 9):
            requested += count
            largest = max(largest, count)
            if status == 0:
                successful += count
        if op == 9:
            events += amount
        statuses[str(status)] = statuses.get(str(status), 0) + 1
        ops[str(op)] = ops.get(str(op), 0) + 1
        op_mask |= 1 << op
        bank_mask |= 1 << bank
    check = [1, 1, EXPECTED_CALLS, INPUT_WORDS, OUTPUT_WORDS, requested, events, op_mask, bank_mask, largest]
    need(check == list(CHECK_WORDS) and successful == SUCCESSFUL_FRAMES
         and statuses == STATUSES and ops == OPS, 'actual raw metadata count agreement')
    return {'calls': EXPECTED_CALLS, 'requested_frames': requested, 'successful_frames': successful,
            'events': events, 'expected_check_words': check, 'statuses': statuses, 'ops': ops}


def build(destination):
    """Write one absent package; leave partial evidence in place on any error."""
    destination = Path(destination)
    need(destination.is_absolute() and not destination.exists(), 'exclusive absent destination')
    destination.mkdir()
    fixture = construct()
    input_raw = encode_input(fixture['records'])
    output_raw = expected_stdout(fixture)
    inventory = _raw_inventory(input_raw, output_raw)
    check_raw = struct.pack('<8s10I', CHECK_MAGIC, *CHECK_WORDS)
    need(len(input_raw) == INPUT_BYTES and len(check_raw) == 48, 'built input/check exact extents')
    fixture.update(fixture_source_sha256=sha256(Path(__file__).read_bytes()).hexdigest(),
                   input_sha256=sha256(input_raw).hexdigest(), expected_stdout_sha256=sha256(output_raw).hexdigest(),
                   expected_check_sha256=sha256(check_raw).hexdigest())
    cases_raw = (json.dumps(fixture, indent=2, sort_keys=True, allow_nan=False) + '\n').encode('ascii')
    need(len(cases_raw) <= 1024 * 1024, 'compact cases metadata bound')
    payloads = {'cases.json': cases_raw, 'incoming-large.bin': input_raw,
                'expected-stdout.bin': output_raw, 'expected-check.bin': check_raw}
    files = {}
    for name, raw in payloads.items():
        path = destination / name
        with path.open('xb') as stream:
            stream.write(raw)
        files[name] = {'path': str(path), 'bytes': len(raw), 'sha256': sha256(raw).hexdigest()}
    return {'schema': 'C074-fixture-build-v1', 'cases_path': str(destination / 'cases.json'),
            'input_path': str(destination / 'incoming-large.bin'),
            'expected_stdout_path': str(destination / 'expected-stdout.bin'),
            'expected_check_path': str(destination / 'expected-check.bin'), 'files': files,
            'calls': EXPECTED_CALLS, 'requested_frames': REQUESTED_FRAMES, 'successful_frames': SUCCESSFUL_FRAMES,
            'events': DECLARED_EVENTS, 'expected_check_words': list(CHECK_WORDS),
            'encoded_inventory': inventory,
            'native_execution': False, 'runtime_evidence': False, 'execution_authority': False}
