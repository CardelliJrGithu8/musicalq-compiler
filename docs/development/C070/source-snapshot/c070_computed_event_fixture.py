"""Independent Computed raw-u32 expectations in unchanged C058 host wire.

This builder imports no compiler, Plan, emitter, reference, auditor or previous
fixture. C066 supplies only a source pattern for wire/storage and finite request
construction; its Incoming verdict is not imported. Computed's source captures
next=true, so every positive report has flags3. Root alone constructs the
reviewed package; no host/image executes here. Raw floating tokens are copied
as integers without conversion.
"""
from hashlib import sha256
from pathlib import Path
import json
import struct


SOURCE_SHA256 = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
ORACLE_SHA256 = '1b9fa87fddc8f5f75186c7ba1a46eb9af9c8430911c460e42922dced2200f927'
IN_MAGIC, OUT_MAGIC, CHECK_MAGIC = b'C058IN\0\0', b'C058OUT\0', b'C058CHK\0'
LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
MAGIC, FINGERPRINT, RATE = 0x41554401, 0x00BFE2DB, 0x473B8000
PUBLIC_BYTES, BACKING_BYTES = 44, 48
CONTROLS = (0x3F800000, 0x40000000)
MODES = (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
ARRAYS = (('state', 14), ('audio', 20), ('events', 26), ('query', 14))
FIELDS = ('id', 'op', 'reset_state', 'state_mode', 'buffer_mode', 'event_mode',
          'arg0', 'arg1', 'arg2', 'event_count', 'caller_mxcsr', 'reserved0', 'reserved1')
BASE = {'state': 0x200004, 'audio': 0x300004, 'events': 0x400004, 'query': 0x500004}
TIMELINE = ((0, 0, 0x80000000), (0, 0, 0x7F812345), (0, 1, 0xFFC54321),
            (1, 1, 1), (2, 0, 0x7FC12345), (3, 0, 0x40000000), (3, 1, 0xFF812345))
OUTPUTS = (0, 0, 0, 0)
PARAMETERS = ((0x7F812345, 0xFFC54321), (0x7F812345, 1),
              (0x7FC12345, 1), (0x40000000, 0xFF812345))
REPORTS = ((3, 0x7F812345, 0xFFC54321, 0), (3, 0x7F812345, 1, 0),
           (3, 0x7FC12345, 1, 0), (3, 0x40000000, 0xFF812345, 0))
PARTITIONS = (0, 1, 0, 2, 1, 0)
RAW_QUIET = (0, 1, 2, 0x80000000, 0xFFFFFFFF)
FIRST_FLAGS = (3, 3, 3, 3, 3)
RAW_CONTROLS = (CONTROLS, (0x80000000, 0), (0x7F800000, 0xFF800000),
                (0xFFFFFFFF, 0x7FC12345), (1, 0x007FFFFF))
OLD_REPORT = (0x12345678, 0x87654321, 0x80000000, 0x13579BDF)
EXPECTED_CALLS, REQUESTED_FRAMES, SUCCESSFUL_FRAMES, DECLARED_EVENTS = 64, 62, 35, 50
EXPECTED_STATUSES = {'0': 49, '1': 3, '2': 1, '3': 2, '4': 9}
EXPECTED_OPS = {'0': 1, '1': 4, '2': 1, '3': 8, '4': 12, '5': 4,
                '6': 1, '7': 1, '8': 1, '9': 31}


def need(ok, reason):
    if not ok:
        raise ValueError('C070 independent Computed fixture: '+reason)


def _guarded(count):
    return [LEFT]+[POISON]*(count-2)+[RIGHT]


def _flatten(data):
    return [word for name, _ in ARRAYS for word in data[name]]


def _placed(pointer):
    # This finite wire uses only these low fixed interiors, NULL or +1.
    return pointer >= 65536 and pointer % 4 == 0


def _overlap(pointer, size, other, other_size):
    return pointer < other+other_size and other < pointer+size


def _storage(data, pointer, count):
    for name, size in ARRAYS:
        offset = pointer-BASE[name]
        if offset >= 0 and offset % 4 == 0 and offset//4+count <= size-2:
            return data[name], 1+offset//4
    raise ValueError('C070 model access outside bounded wire interiors')


def _put(data, pointer, words):
    array, at = _storage(data, pointer, len(words))
    array[at:at+len(words)] = words


def _prepared(state):
    return (state[0] == MAGIC and state[3] == FINGERPRINT
            and 1 <= state[1] <= 4096 and 0x45FA0000 <= state[2] <= 0x483B8000)


def _seed(quiet=0, controls=CONTROLS, report=(0, 0, 0, 0)):
    return [MAGIC, 18, RATE, FINGERPRINT, quiet, *controls, *report, POISON]


def _tick(state, incoming, frame, applied):
    # Literal source root3 is computed next=true, independent of incoming quiet.
    report = [3, *state[5:7], 0]
    state[4] = 1
    state[7:11] = report
    return {'frame': frame, 'incoming_quiet': incoming, 'audio': 0, 'state': [1],
            'parameters': state[5:7], 'report': report[:],
            'applied_events': [list(event) for event in applied],
            'declared_steps': ([['parameter', index, word] for _, index, word in applied]
                               +[['compute_next', 1]]
                               +[['capture', index, word] for index, word in enumerate(report)]
                               +[['commit_quiet', 1], ['audio', 0]])}


def _model_call(item, data):
    op, a, b, c = (item[name] for name in ('op', 'arg0', 'arg1', 'arg2'))
    sm, bm, em = (item[name] for name in ('state_mode', 'buffer_mode', 'event_mode'))
    sp = 0 if sm == 1 else BASE['state']+(sm == 2)
    normal = BASE['audio' if op in (4, 9) else 'query']
    bp = (0 if bm == 1 else normal+1 if bm == 2 else BASE['state'] if bm == 3
          else BASE['events'] if bm == 4 else normal)
    ep = (0 if em == 1 else BASE['events']+1 if em == 2 else BASE['state'] if em == 3
          else BASE['audio'] if em == 4 else BASE['query'] if em == 5 else BASE['events'])
    state, traces, imported = data['state'][1:-1], [], None
    if op in (0, 7, 8):
        if op == 7:
            if a != 24:
                return 1, traces, imported
            if not _placed(bp):
                return 3, traces, imported
            words = [1, 16, 1, 0, 1, 0]
        else:
            if not _placed(bp) or a < (48 if op == 0 else 20):
                return 1, traces, imported
            words = ([1, 48, PUBLIC_BYTES, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000]
                     if op == 0 else [1, 20, 12, 4, 4096])
        _put(data, bp, words)
        return 0, traces, imported
    if op == 1:
        if not _placed(sp) or a < PUBLIC_BYTES or not 1 <= b <= 4096 or not 0x45FA0000 <= c <= 0x483B8000:
            return 1, traces, imported
        state[:11] = [MAGIC, b, c, FINGERPRINT, 0, *CONTROLS, 0, 0, 0, 0]
    elif op == 5:
        if a != 16:
            return 1, traces, imported
        if not _placed(sp):
            return 3, traces, imported
        if not _prepared(state):
            return 1, traces, imported
        if not _placed(bp) or _overlap(bp, 16, sp, PUBLIC_BYTES):
            return 3, traces, imported
        _put(data, bp, state[7:11])
        return 0, traces, imported
    else:
        if not _placed(sp) or not _prepared(state):
            return 1, traces, imported
        if op == 2:
            state[4], state[7:11] = 0, [0]*4
        elif op == 6:
            state[0] = 0
        elif op == 3:
            if b >= 2:
                return 2, traces, imported
            state[5+b] = c
        else:
            need(op in (4, 9), 'finite declared operation')
            if a > 4096 or a > state[1]:
                return 2, traces, imported
            events = []
            if op == 9:
                count = item['event_count']
                if count > 4096:
                    return 4, traces, imported
                if count:
                    if (not a or not _placed(ep) or _overlap(ep, count*12, sp, PUBLIC_BYTES)
                            or _overlap(ep, count*12, bp, a*4)):
                        return 4, traces, imported
                    source, at = _storage(data, ep, count*3)
                    events = [source[at+3*i:at+3*i+3] for i in range(count)]
                    previous = 0
                    for frame, index, _ in events:
                        if frame >= a or frame < previous or index >= 2:
                            return 4, traces, imported
                        previous = frame
            if not a:
                return 0, traces, imported
            if not _placed(bp) or _overlap(bp, a*4, sp, PUBLIC_BYTES):
                return 3, traces, imported
            incoming = int(state[4] != 0)
            imported = {'raw_public_word': state[4], 'canonical_private_word': incoming}
            cursor = 0
            for frame in range(a):
                begin = cursor
                while cursor < len(events) and events[cursor][0] == frame:
                    _, index, word = events[cursor]
                    state[5+index] = word
                    cursor += 1
                trace = _tick(state, incoming, frame, events[begin:cursor])
                _put(data, bp+4*frame, [0])
                traces.append(trace)
                incoming = 1
    data['state'][1:-1] = state
    return 0, traces, imported


def _model_records(records):
    expected, carried = [], None
    for item in records:
        data = {name: list(item['data'][name]) for name, _ in ARRAYS}
        if not item['reset_state']:
            need(carried is not None, 'first request resets state backing')
            data['state'] = carried[:]
        before = _flatten(data)
        status, traces, imported = _model_call(item, data)
        after = _flatten(data)
        carried = data['state'][:]
        header = [item['id'], item['op'], status, item['caller_mxcsr'], item['caller_mxcsr'],
                  item['reset_state'], item['state_mode'], item['buffer_mode'], item['event_mode'],
                  item['arg0'], item['arg1'], item['arg2'], item['event_count'], 0, 0, 0]
        words = header+before+after
        need(len(words) == 164, 'exact C058 response record')
        need(data['state'][12] == POISON, 'word44 backing slack remains poisoned')
        if status or (item['op'] in (4, 9) and item['arg0'] == 0):
            need(before == after and not traces and imported is None, 'zero/refusal preserves all arrays without import')
        for name, _ in ARRAYS:
            need(data[name][0] == LEFT and data[name][-1] == RIGHT, 'expected outer guards remain exact')
        expected.append({'id': item['id'], 'status': status, 'words': words,
                         'model_frame_traces': traces, 'model_public_bool_import': imported})
    return expected


def _literal(traces, offset):
    for index, frame in enumerate(traces, offset):
        need((frame['incoming_quiet'], frame['audio'], frame['state'],
              tuple(frame['parameters']), tuple(frame['report']))
             == (int(index != 0), OUTPUTS[index], [1], PARAMETERS[index], REPORTS[index]),
             'frozen C068 literal frame '+str(index))


def construct():
    records, labels, groups = [], [], {}

    def add(label, op, args=(0, 0, 0), events=(), count=None,
            sm=0, bm=0, em=0, mode=MODES[0], seed=None):
        data = {name: _guarded(size) for name, size in ARRAYS}
        if seed is not None:
            need(len(seed) == 12 and seed[11] == POISON, 'explicit 48-byte backing with44-byte payload')
            data['state'][1:-1] = list(seed)
        flat = [word for event in events for word in event]
        need(len(flat) <= 24, 'at most eight physically stored event records')
        data['events'][1:1+len(flat)] = flat
        item = dict(zip(FIELDS, [len(records)+1, op, int(not records or seed is not None), sm, bm, em,
                                 *args, len(events) if count is None else count, mode, 0, 0]))
        item['data'] = data
        need(item['event_count'] <= 8 or item['event_count'] == 4097, 'host event-count domain')
        need(op not in (4, 9) or 0 <= args[0] <= 18, 'host frame bound')
        need(mode in MODES and 0 <= sm <= 2 and 0 <= bm <= 4 and 0 <= em <= 5, 'fixed host selectors/modes')
        need(all(type(value) is int and 0 <= value <= 0xFFFFFFFF
                 for value in [item[name] for name in FIELDS]+_flatten(data)), 'all wire words are exact u32')
        records.append(item)
        labels.append(label)
        return len(records)-1

    def prepare(label):
        return add(label, 1, (PUBLIC_BYTES, 18, RATE))

    add('query Computed44 descriptor', 0, (48, 0, 0))
    add('query event ABI', 8, (20, 0, 0))
    add('query completion info', 7, (24, 0, 0))
    prepare('prepare whole Computed timeline')
    groups['whole'] = add('whole four-frame seven-event Computed timeline', 9, (4, 0, 0), TIMELINE)
    add('read whole computed completion', 5, (16, 0, 0))
    prepare('prepare mixed Computed partitions')
    offset, partitions = 0, []
    for index, length in enumerate(PARTITIONS):
        events = [(f-offset, p, word) for f, p, word in TIMELINE if offset <= f < offset+length]
        partitions.append((add('partition '+str(index), 9, (length, 0, 0), events), offset))
        offset += length
    groups['partitions'] = partitions
    prepare('prepare ordinary setter timeline')
    ordinary = []
    for frame in range(4):
        for at, index, word in TIMELINE:
            if at == frame:
                add('setter before frame '+str(frame)+' parameter '+str(index)+' word '+hex(word), 3, (0, index, word))
        ordinary.append(add('ordinary Computed frame '+str(frame), 4, (1, 0, 0)))
    groups['ordinary'] = ordinary
    add('read ordinary computed completion', 5, (16, 0, 0))
    mode_calls = []
    for mode in MODES[1:]:
        mode_calls.append(add('whole Computed caller mode '+hex(mode), 9, (4, 0, 0),
                              TIMELINE, mode=mode, seed=_seed()))
    groups['caller_modes'] = mode_calls
    bool_rows = []
    for index, (quiet, controls) in enumerate(zip(RAW_QUIET, RAW_CONTROLS)):
        mode = MODES[index % len(MODES)]
        seeded = _seed(quiet, controls, OLD_REPORT)
        zero = add('raw Bool '+hex(quiet)+' zero preserves payload', 9,
                   bm=1, em=1, mode=mode, seed=seeded)
        rejection = add('raw Bool '+hex(quiet)+' invalid tail preserves payload', 9, (3, 0, 0),
                        ((0, 0, 0x7F812345), (3, 1, 0xFFC54321)), mode=mode)
        event = add('raw Bool '+hex(quiet)+' direct empty-event first frame', 9, (1, 0, 0), mode=mode)
        normal = add('raw Bool '+hex(quiet)+' independently seeded ordinary first frame', 4,
                     (1, 0, 0), mode=mode, seed=seeded)
        bool_rows.append({'quiet': quiet, 'zero': zero, 'rejection': rejection,
                          'events': event, 'ordinary': normal, 'controls': list(controls)})
    groups['raw_bool'] = bool_rows
    add('invalid descending final event', 9, (3, 0, 0), ((1, 0, 0x7F812345), (0, 1, 0xFFC54321)))
    add('invalid final parameter index', 9, (3, 0, 0), ((0, 0, 0x7F812345), (2, 2, 0xFFC54321)))
    add('count4097 sentinel refuses before list', 9, (1, 0, 0), count=4097)
    add('event output aliases44-byte state after empty preflight', 9, (1, 0, 0), bm=3, em=1)
    add('event list aliases44-byte state', 9, (1, 0, 0), ((0, 0, 0x7F812345),), em=3)
    add('ordinary output aliases44-byte state', 4, (1, 0, 0), bm=3)
    add('setter third parameter index', 3, (0, 2, 0x7F812345))
    add('event call null state', 9, (1, 0, 0), sm=1)
    groups['reset'] = add('reset restores false and clears report while retaining tokens', 2)
    add('read cleared computed completion', 5, (16, 0, 0))
    groups['post_reset'] = add('first positive Computed frame after reset', 4, (1, 0, 0))
    groups['release'] = add('release invalidates only magic with a nonzero old report', 6)
    add('ordinary call after release', 4, (1, 0, 0))
    add('completion read after release', 5, (16, 0, 0))
    add('reprepare released44-byte instance at capacity one', 1, (PUBLIC_BYTES, 1, RATE), mode=MODES[-1])
    need(len(records) == EXPECTED_CALLS and len(set(labels)) == len(labels), 'declared unique64 requests')
    expected = _model_records(records)
    _literal(expected[groups['whole']]['model_frame_traces'], 0)
    partition_audio = []
    for index, offset in partitions:
        traces = expected[index]['model_frame_traces']
        _literal(traces, offset)
        partition_audio += [frame['audio'] for frame in traces]
        boundary = offset+len(traces)
        need(expected[index]['words'][98:102] == ([0]*4 if not boundary else list(REPORTS[boundary-1])),
             'partition preserves last successful report including zeros')
    need(tuple(partition_audio) == OUTPUTS, 'partition concatenated literal audio')
    for frame, index in enumerate(ordinary):
        _literal(expected[index]['model_frame_traces'], frame)
    for index in mode_calls:
        _literal(expected[index]['model_frame_traces'], 0)
    whole_state = expected[groups['whole']]['words'][90:104]
    need(expected[partitions[-1][0]]['words'][90:104] == whole_state
         and expected[ordinary[-1]]['words'][90:104] == whole_state,
         'whole/partition/setter complete public backing equivalence')
    for index, row in enumerate(bool_rows):
        zero, rejected = expected[row['zero']], expected[row['rejection']]
        direct, normal = expected[row['events']], expected[row['ordinary']]
        seeded = _seed(row['quiet'], row['controls'], OLD_REPORT)
        need(zero['status'] == 0 and rejected['status'] == 4
             and zero['words'][91:103] == rejected['words'][91:103] == seeded,
             'raw Bool zero/invalid-tail exact old payload preservation')
        for record in (direct, normal):
            traces = record['model_frame_traces']
            need([frame['report'][0] for frame in traces] == [FIRST_FLAGS[index]]
                 and all(frame['parameters'] == row['controls'] for frame in traces)
                 and record['model_public_bool_import'] == {'raw_public_word': row['quiet'],
                                                            'canonical_private_word': int(row['quiet'] != 0)},
                 'raw Bool expected full-word import and flags/current raw controls')
            need(record['words'][95:102] == [1, *row['controls'], FIRST_FLAGS[index], *row['controls'], 0]
                 and record['words'][105:123] == [0]+[POISON]*17,
                 'raw Bool first flags observable in final wire report and one bounded audio word')
        need(direct['words'][90:124] == normal['words'][90:124],
             'independently seeded ordinary/empty-event complete backing/audio equivalence')
    reset = expected[groups['reset']]['words']
    need(reset[95] == 0 and reset[98:102] == [0]*4 and reset[96:98] == list(RAW_CONTROLS[-1])
         and reset[102] == POISON, 'reset false/cleared report/current tokens/slack literal')
    resumed = expected[groups['post_reset']]
    need(resumed['status'] == 0 and resumed['words'][21] == 0
         and resumed['words'][95:102] == [1, *RAW_CONTROLS[-1], 3, *RAW_CONTROLS[-1], 0]
         and resumed['words'][105:123] == [0]+[POISON]*17,
         'reset-following first positive frame publishes computed true, not incoming false')
    need(len(resumed['model_frame_traces']) == 1
         and resumed['model_frame_traces'][0]['incoming_quiet'] == 0,
         'post-reset incoming false is an explicit wrong-root discriminator')
    released = expected[groups['release']]['words']
    need(released[90:104] == [LEFT, 0]+resumed['words'][92:104],
         'release changes only magic and preserves the nonzero published completion')
    # Counterfactual source-root check, not a replay or a claimed mutant result.
    need(1 | (0 << 1) == 1 and FIRST_FLAGS[0] == 3,
         'first quiet0 incoming-root flag1 differs from computed-root flag3')
    requested = sum(record['arg0'] for record in records if record['op'] in (4, 9))
    events = sum(record['event_count'] for record in records if record['op'] == 9 and record['event_count'] != 4097)
    successful = sum(len(record['model_frame_traces']) for record in expected)
    statuses, operations = {}, {}
    for item, wanted in zip(records, expected):
        key = str(wanted['status']); statuses[key] = statuses.get(key, 0)+1
        key = str(item['op']); operations[key] = operations.get(key, 0)+1
    need((requested, successful, events) == (REQUESTED_FRAMES, SUCCESSFUL_FRAMES, DECLARED_EVENTS),
         'source-declared62/35/50 totals')
    need(statuses == EXPECTED_STATUSES and operations == EXPECTED_OPS, 'source-declared status/operation counts')
    raw = encode_input(records)
    return {'schema': 'C058-event-fixture-v1', 'wire_schema': 'C058-wire-v1', 'profile_id': 0,
            'semantic_profile': 'C070-ComputedBody-raw-u32-computed-true-completion',
            'source_sha256': SOURCE_SHA256, 'independent_C068_oracle_sha256': ORACLE_SHA256,
            'fingerprint': FINGERPRINT, 'public_state_bytes': PUBLIC_BYTES, 'backing_state_bytes': BACKING_BYTES,
            'input_records': records, 'expected_records': expected, 'case_labels': labels, 'groups': groups,
            'expected_calls': len(records), 'requested_frames': requested, 'expected_frames': successful,
            'declared_events_excluding_sentinel': events,
            'expected_check_words': [1, 0, len(records), 87, 164, requested, events, 1023],
            'input_sha256': sha256(raw).hexdigest(), 'input_bytes': len(raw),
            'expected_stdout_bytes': 24+656*len(records), 'statuses': statuses,
            'operation_counts': operations, 'caller_modes': list(MODES),
            'native_execution': False, 'runtime_evidence': False, 'model_only': True,
            'computed_completion_root': 3, 'positive_report_flags': 3,
            'normalization_and_capture_after_commit_are_not_wire_discriminators': True,
            'limits': 'Finite raw-u32 wire expectations; no image admission, host execution or full Legacy18 authority.'}


def encode_input(records):
    need(1 <= len(records) <= 64, 'input request bound')
    raw = struct.pack('<8s4I', IN_MAGIC, 1, 0, len(records), 87)
    for item in records:
        words = [item[name] for name in FIELDS]+_flatten(item['data'])
        need(len(words) == 87, 'exact input record words')
        raw += struct.pack('<87I', *words)
    return raw


def expected_stdout(fixture):
    return struct.pack('<8s4I', OUT_MAGIC, 1, 0, fixture['expected_calls'], 164)+b''.join(
        struct.pack('<164I', *record['words']) for record in fixture['expected_records'])


def build(destination):
    """Create one fresh exclusive modeled package; preserve partial failures."""
    fixture = construct()
    raw, output = encode_input(fixture['input_records']), expected_stdout(fixture)
    check = struct.pack('<8s8I', CHECK_MAGIC, *fixture['expected_check_words'])
    need(len(raw) == 22296 and len(output) == 42008 and len(check) == 40, 'declared package extents')
    directory = Path(destination).absolute()
    directory.mkdir(parents=True, exist_ok=False)
    payloads = {'cases.json': (json.dumps(fixture, indent=2)+'\n').encode('utf-8'),
                'computed-events.bin': raw, 'expected-stdout.bin': output, 'expected-check.bin': check}
    paths, hashes = {}, {}
    for name, data in payloads.items():
        path = directory/name
        with path.open('xb') as target:
            target.write(data)
        paths[name], hashes[name] = str(path), sha256(data).hexdigest()
    return {'schema': 'C070-computed-fixture-package-v1', 'directory': str(directory),
            'paths': paths, 'sha256': hashes, 'calls': EXPECTED_CALLS,
            'requested_frames': REQUESTED_FRAMES, 'successful_frames': SUCCESSFUL_FRAMES,
            'declared_events_excluding_sentinel': DECLARED_EVENTS,
            'input_bytes': len(raw), 'stdout_bytes': len(output), 'check_bytes': len(check),
            'expected_check_words': fixture['expected_check_words'], 'statuses': fixture['statuses'],
            'operation_counts': fixture['operation_counts'],
            'native_execution': False, 'runtime_evidence': False}


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination', type=Path)
    args = parser.parse_args()
    print(json.dumps(build(args.destination), indent=2))
