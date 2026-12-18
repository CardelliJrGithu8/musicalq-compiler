from hashlib import sha256
import json

MAGIC, RATE, POISON, SLACK = 0x41554401, 0x473B8000, 0xA5A5A5A5, 0xA5A50001
LIMIT, MASK64, FP_MODE = 1 << 47, (1 << 64) - 1, 0x9FC0
SENTINEL = (0x12345678, 0x87654321, 0x80000000, 0x13579BDF)
P = (0x7F812345, 0xFFC54321)
Q = (0x80000000, 0x00000001)
R = (0x7FC0BEEF, 0xFF800000)
PARAMETERS = (P, Q, Q, R)
TIMELINE = ((0, 0, 0x7FC01111), (0, 0, P[0]), (0, 1, P[1]),
            (1, 0, Q[0]), (1, 1, Q[1]), (3, 0, R[0]), (3, 1, R[1]))
REPORTS = {
    'incoming': ((1, *P, 0), (3, *Q, 0), (3, *Q, 0), (3, *R, 0)),
    'computed': ((3, *P, 0), (3, *Q, 0), (3, *Q, 0), (3, *R, 0)),
    'latched': ((3, 0, 0, 0), (3, *P, 0), (3, *Q, 0), (3, *Q, 0)),
}
PROFILES = {
    'incoming': {'source_sha256': '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980',
                 'bytes': 44, 'states': 1, 'fingerprint': 12439219, 'defaults': (0x3F800000, 0x40000000)},
    'computed': {'source_sha256': 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9',
                 'bytes': 44, 'states': 1, 'fingerprint': 12575451, 'defaults': (0x3F800000, 0x40000000)},
    'latched': {'source_sha256': 'd52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411',
                'bytes': 48, 'states': 2, 'fingerprint': 13207594, 'defaults': (0, 0)},
}
PRIVATE = {('incoming', 0): (312, 240), ('computed', 0): (312, 240), ('latched', 0): (344, 256),
           ('incoming', 3): (104, 0), ('computed', 3): (104, 0), ('latched', 3): (120, 0)}
SEMANTIC_CAUSES = {'incoming': 'incoming first completion root', 'computed': 'computed first completion root',
                   'latched': 'latched incoming acknowledgement captures',
                   'late-invalid': 'late-invalid transactional refusal'}
QUERY_CASES = (('query-20', 'normal', 20, 0), ('query-24-tail', 'normal', 24, 0),
               ('query-short', 'normal', 19, 1), ('query-zero-size', 'normal', 0, 1),
               ('query-null', 'null', 20, 1), ('query-unaligned', 'unaligned', 20, 1),
               ('query-low', 'low', 20, 1), ('query-end-cross', 'end-cross', 20, 1),
               ('query-wrap', 'wrap', 20, 1))
PROCESS_CASES = (
    ('event-whole', 4, 'whole', 'normal', False, 0, 0x1FA5),
    ('event-one', 1, 'one', 'normal', False, 0, 0x9FC0),
    ('zero-empty', 0, 'empty', 'ignored', False, 0, 0x1FA5),
    ('zero-events', 0, 'one-event', 'normal', False, 4, 0x1F80),
    ('late-offset', 4, 'late-offset', 'normal', False, 4, 0x1F80),
    ('late-descending', 4, 'late-descending', 'normal', False, 4, 0x1F80),
    ('late-index', 4, 'late-index', 'normal', False, 4, 0x1F80),
    ('over-capacity', 5, 'whole', 'normal', False, 2, 0x1F80),
    ('bad-state', 4, 'whole', 'normal', True, 1, 0x1F80),
    ('output-null', 4, 'whole', 'null', False, 3, 0x1F80),
    ('output-unaligned', 4, 'whole', 'unaligned', False, 3, 0x1F80),
    ('output-state-alias', 4, 'whole', 'state', False, 3, 0x1F80),
    ('precedence-events-output', 4, 'late-index', 'null', False, 4, 0x1F80),
    ('precedence-frames-events-output', 5, 'late-index', 'null', False, 2, 0x1F80),
    ('precedence-state-all', 5, 'late-index', 'null', True, 1, 0x1F80),
)
CASE_IDS = tuple(row[0] for row in QUERY_CASES + PROCESS_CASES)
EXPECTED_CALLS, EXPECTED_FRAMES = 24, 5


class WitnessMismatch(AssertionError):
    def __init__(self, reason, profile, case_label, calls, steps, report):
        super().__init__('C090 literal event witness: ' + reason)
        self.stage, self.reason = 'semantic', reason
        self.profile, self.case_label = profile, case_label
        self.interpreted_calls, self.interpreted_steps, self.report = calls, steps, report
        self.discriminator = report['discriminator']


def run(machine, profile, optimization, only_case=None):
    if (profile, optimization) not in PRIVATE or machine.profile_name != profile:
        raise ValueError('C090 witness fixed profile and optimization')
    if only_case is not None and only_case not in CASE_IDS:
        raise ValueError('C090 witness unknown selected case')
    S, O, D, E, K = machine.STATE, machine.OUTPUT, machine.QUERY, machine.EVENTS, machine.STACK
    if (S, O, D, E, K) != (0x200000, 0x300000, 0x400000, 0x600000, 0x800008):
        raise ValueError('C090 witness fixed fresh arenas')
    spec = PROFILES[profile]; depth, offset = PRIVATE[profile, optimization]
    context = K - depth + offset
    state_count, size = spec['states'], spec['bytes']
    parameter, public_report = 16 + 4 * state_count, size - 16
    private_report = context + (32 if state_count == 1 else 40)
    starts = machine.call_count, machine.instruction_steps
    visited_before = set(machine.visited)
    cases, frames, assertions, label = [], 0, 0, 'constructor'
    regions = []
    guards = {base + position: 0xC0901001 + 2 * index + side
              for index, (base, length) in enumerate(((S, 48), (O, 256), (D, 48), (E, 128)))
              for side, position in enumerate((-4, length))}

    def inside(address, width, base, length):
        return base <= address and address + width <= base + length

    def overlaps(address, width, base, length):
        return address < base + length and base < address + width

    def counters():
        return machine.call_count - starts[0], machine.instruction_steps - starts[1]

    def checked(condition, reason, discriminator=None):
        nonlocal assertions
        if not condition:
            calls, steps = counters()
            report = {'profile': profile, 'optimization': optimization, 'case_label': label, 'reason': reason,
                      'interpreted_calls': calls, 'interpreted_steps': steps, 'cases': cases,
                      'public_words': machine.words(S, 12), 'discriminator': discriminator, 'runtime_evidence': False}
            if len(json.dumps(report, separators=(',', ':')).encode()) > 1024 * 1024:
                raise RuntimeError('C090 semantic refusal evidence bound')
            raise WitnessMismatch(reason, profile, label, calls, steps, report)
        assertions += 1

    def initial(bad=False):
        return [0 if bad else MAGIC, 4, RATE, spec['fingerprint']] + [0] * state_count + \
               list(spec['defaults']) + list(SENTINEL) + ([SLACK] if state_count == 1 else [])

    def seed(events=(), bad=False):
        machine.put_words(S, initial(bad))
        for base, count in ((O, 64), (D, 12), (E, 32)):
            machine.put_words(base, [POISON] * count)
        machine.put_words(E, [word for event in events for word in event])
        for address, value in guards.items():
            machine.put_words(address, [value])

    def ext(events):
        return [event for event in events if not inside(event[2], event[3], K - 4096, 4160)]

    def byte_writes(events, base, length):
        result = {}
        for event in events:
            if event[0] != 'write':
                continue
            for index in range(event[3]):
                address = event[2] + index
                if base <= address < base + length:
                    result[address - base] = (event[4] >> (8 * index)) & 255
        return result

    def encoded(events):
        result = []
        for kind, site, address, width, value, step, region, mode in events:
            if region not in regions:
                regions.append(region)
            result.append([kind, site, address, width, value, step, regions.index(region), mode])
        return result

    def ownership(events, name, args, event_pointer, event_count):
        readonly = machine.readonly_ranges
        for event in events:
            kind, site, address, width, value, step, region, mode = event
            checked(type(width) is int and 0 < width <= 16, 'finite memory access width')
            if inside(address, width, K - 4096, 4160):
                frame_depth = depth if name == 'aud_process_events' else 8 if optimization == 0 else 0
                local = inside(address, width, K - frame_depth, frame_depth)
                caller = kind == 'read' and name == 'aud_process_events' and (
                    inside(address, width, K + 40, 8) or inside(address, width, K + 48, 4))
                checked(local or caller, 'physical private-frame or declared caller-slot ownership')
                if caller:
                    base, raw, length = (K + 40, event_pointer & MASK64, 8) if address < K + 48 else (K + 48, event_count, 4)
                    checked(value == (raw >> (8 * (address - base))) & ((1 << (8 * width)) - 1),
                            'caller argument raw bytes')
                continue
            if kind == 'read':
                allowed = name == 'aud_process_events' and (
                    inside(address, width, S, size) or inside(address, width, E, 12 * event_count))
                allowed = allowed or any(inside(address, width, base, length) for base, length in readonly)
            elif name == 'aud_query_events':
                allowed = inside(address, width, args[0], 20)
            else:
                allowed = inside(address, width, S + 16, size - 16) or inside(address, width, O, args[3] * 4)
            checked(allowed, 'physical external access excludes guards, slack and unowned memory')
            checked(not (kind == 'write' and inside(address, width, E, 128)), 'event storage is readonly')

    def invoke(case, name, expected, args, event_pointer=0, event_count=0, caller=0x1F80):
        nonlocal label
        label = case; before = machine.external_bytes()
        returned = machine.call(name, *args, event_pointer=event_pointer, event_count=event_count, caller_mxcsr=caller)
        events = list(machine.events)
        item = {'id': case, 'function': name, 'args': list(args), 'event_pointer': event_pointer,
                'event_count': event_count, 'status': returned, 'caller_mxcsr': caller, 'returned_mxcsr': machine.mxcsr,
                'accesses': encoded(events), 'mode_events': list(machine.mode_events),
                'state_after': machine.words(S, 12), 'output_after': machine.words(O, 64),
                'query_after': machine.words(D, 12), 'trace_sha256': sha256(json.dumps(events, separators=(',', ':')).encode()).hexdigest()}
        cases.append(item)
        stores = [event for event in ext(events) if event[0] == 'write']
        after = machine.external_bytes()
        body = [event for event in events if event[0] == 'write' and
                event[2] < private_report + 16 and private_report < event[2] + event[3]]
        unchanged = not stores and after == before
        inert = returned == expected and unchanged and not machine.mode_events and not body
        if case in ('late-offset', 'late-descending', 'late-index'):
            checked(returned == 4 and unchanged, SEMANTIC_CAUSES['late-invalid'],
                    {'kind': 'late-invalid-transaction', 'expected_status': 4, 'actual_status': returned,
                     'first_external_write': list(stores[0]) if stores else None,
                     'before_sha256': sha256(before).hexdigest(), 'after_sha256': sha256(after).hexdigest()})
            checked(not machine.mode_events and not body, 'late-invalid before private capture and FP')
        else:
            checked(type(returned) is int and returned == expected, 'exact API status')
            if expected:
                checked(inert, 'rejected request preserves external bytes and floating-point environment')
            elif name == 'aud_process_events' and not args[3]:
                checked(unchanged and not body and not machine.mode_events, 'zero request has no private capture or FP phase')
        checked(machine.mxcsr == caller, 'complete caller MXCSR restoration')
        checked(all(machine.raw(address, 4) == value for address, value in guards.items()), 'eight arena guards')
        checked(machine.words(E, 32) == event_image, 'complete readonly event image')
        if state_count == 1:
            checked(machine.raw(S + 44, 4) == SLACK, 'protected public backing slack')
        ownership(events, name, args, event_pointer, event_count)
        if name == 'aud_process_events' and (expected or not args[3]):
            list_reads = [event for event in events if event[0] == 'read' and overlaps(event[2], event[3], E, 128)]
            if expected in (1, 2) or not event_count:
                checked(not list_reads, 'state, frame and empty-list gates precede event dereference')
            checked(not [event for event in list_reads if any(overlaps(event[2], event[3], E + 12 * index + 8, 4)
                    for index in range(event_count))],
                    'refusal and zero paths read no event payload')
        return events, item

    event_image = [POISON] * 32
    for case, destination, capacity, expected in QUERY_CASES:
        if only_case is not None and case != only_case:
            continue
        seed(); event_image = machine.words(E, 32)
        pointer = {'normal': D, 'null': 0, 'unaligned': D + 1, 'low': 0xFFFC,
                   'end-cross': LIMIT - 16, 'wrap': MASK64 - 15}[destination]
        events, item = invoke(case, 'aud_query_events', expected, (pointer, capacity))
        checked(machine.words(S, 12) == initial() and machine.words(O, 64) == [POISON] * 64,
                'query preserves instance and audio')
        checked(not machine.mode_events, 'query has no floating-point mode transition')
        words = [1, 20, 12, 4, 4096] + [POISON] * 7 if not expected else [POISON] * 12
        checked(machine.words(D, 12) == words, 'exact event descriptor and preserved trailing bytes')
        if not expected:
            checked(set(byte_writes(events, D, 20)) == set(range(20)), 'query writes exactly its20-byte descriptor extent')

    for case, length, variant, output, bad, expected, caller in PROCESS_CASES:
        if only_case is not None and case != only_case:
            continue
        event_rows = list(TIMELINE)
        if variant == 'one':
            event_rows = event_rows[:3]
        elif variant == 'one-event':
            event_rows = event_rows[:1]
        elif variant == 'empty':
            event_rows = []
        elif variant == 'late-offset':
            event_rows[-1] = (4, 1, R[1])
        elif variant == 'late-descending':
            event_rows[-1] = (2, 1, R[1])
        elif variant == 'late-index':
            event_rows[-1] = (3, 2, R[1])
        seed(event_rows, bad); event_image = machine.words(E, 32)
        pointer = {'normal': O, 'null': 0, 'unaligned': O + 1, 'state': S + 16, 'ignored': MASK64}[output]
        ep = MASK64 if variant == 'empty' else E
        events, item = invoke(case, 'aud_process_events', expected, (S, MASK64, pointer, length), ep, len(event_rows), caller)
        if expected or not length:
            if not expected:
                checked(machine.words(S, 12) == initial() and machine.words(O, 64) == [POISON] * 64 and
                        not [e for e in ext(events) if e[0] == 'write'] and not machine.mode_events,
                        'zero request ignores unused pointers and preserves poisoned state, report and audio')
            continue
        captures = [(index, event) for index, event in enumerate(events)
                    if event[0] == 'write' and event[2] < private_report + 16 and private_report < event[2] + event[3]]
        audio = [(index, event) for index, event in enumerate(events)
                 if event[0] == 'write' and O <= event[2] < O + 4 * length]
        wanted = REPORTS[profile][:length]
        shape = len(captures) == 4 * length and all(event[2] == private_report + 4 * (index % 4) and event[3] == 4
                for index, (_, event) in enumerate(captures))
        actual = [tuple(event[4] for _, event in captures[index:index + 4]) for index in range(0, len(captures), 4)]
        item['observed_private_captures'] = [list(row) for row in actual]
        checked(shape, 'private report capture shape')
        if profile != 'latched':
            reason = SEMANTIC_CAUSES[profile] if actual[0][0] in (1, 3) else 'canonical completion flags'
            checked(actual[0][0] == wanted[0][0], reason,
                    {'kind': 'first-completion-root', 'frame': 0, 'field': 'flags',
                     'expected': wanted[0][0], 'actual': actual[0][0]})
        else:
            for frame in range(length):
                for field in (1, 2):
                    checked(actual[frame][field] == wanted[frame][field], SEMANTIC_CAUSES[profile],
                            {'kind': 'previous-acknowledgement', 'frame': frame, 'field': ('on', 'off')[field - 1],
                             'expected': wanted[frame][field], 'actual': actual[frame][field],
                             'current_parameter': PARAMETERS[frame][field - 1]})
        checked(actual == list(wanted), 'complete source-derived private report sequence')
        checked(len(audio) == length and all(event[2] == O + 4 * index and event[3] == 4 and event[4] == 0
                for index, (_, event) in enumerate(audio)), 'one exact positive-zero audio word per frame')
        parameter_stores = [(index, event) for index, event in enumerate(events) if event[0] == 'write' and
                            event[2] < S + parameter + 8 and S + parameter < event[2] + event[3]]
        checked([(e[2], e[3], e[4]) for _, e in parameter_stores] ==
                [(S + parameter + 4 * index, 4, raw) for _, index, raw in event_rows], 'ordered duplicate-event parameter writes')
        preflight = {E + 12 * index + field for index in range(len(event_rows)) for field in (0, 4)}
        seen = set(); preflight_end = None
        for index, event in enumerate(events):
            if event[0] == 'read' and event[3] == 4 and event[2] in preflight:
                seen.add(event[2])
                if seen == preflight and preflight_end is None:
                    preflight_end = index
        payload_bases = {E + 12 * index + 8 for index in range(len(event_rows))}
        payload_reads = [(i, e) for i, e in enumerate(events) if e[0] == 'read' and
                         any(overlaps(e[2], e[3], base, 4) for base in payload_bases)]
        checked(all(event[2] in payload_bases and event[3] == 4 for _, event in payload_reads),
                'event payload reads use exact four-byte word bases')
        checked(preflight_end is not None and all(index > preflight_end for index, _ in parameter_stores + payload_reads),
                'complete offset/index preflight precedes payload and parameter mutation')
        checked(all(event[1] > events[preflight_end][5] for event in machine.mode_events) and
                captures[0][0] > preflight_end, 'complete preflight precedes private capture and FP effects')
        checked({e[2] for _, e in payload_reads} == {E + 12 * index + 8 for index in range(len(event_rows))},
                'every ordered event payload is actually read')
        checked(all(event[7] == caller for _, event in parameter_stores + payload_reads),
                'event application and payload reads use restored caller mode')
        frame_rows = []; item['observed_commit_writes'] = []
        for frame in range(length):
            cap = captures[4 * frame:4 * frame + 4]; start, end = cap[0][0], cap[-1][0]
            audio_index, audio_event = audio[frame]
            previous_audio = audio[frame - 1][0] if frame else -1
            checked(previous_audio < start <= end < audio_index, 'private capture precedes deferred commit and audio')
            early = byte_writes(events[previous_audio + 1:start], context, 4 * state_count)
            checked(not early if frame else not any(early.values()), 'no ordinary state commit before capture')
            commit = byte_writes(events[end + 1:audio_index], context, 4 * state_count)
            committed = PARAMETERS[frame] if state_count == 2 else (1,)
            expected_bytes = b''.join(word.to_bytes(4, 'little') for word in committed)
            commit_events = [(index, event) for index, event in enumerate(events) if start <= index < audio_index and
                             event[0] == 'write' and overlaps(event[2], event[3], context, 4 * state_count)]
            item['observed_commit_writes'].append([list(event) for _, event in commit_events])
            checked([(event[2], event[3], event[4]) for _, event in commit_events] ==
                    [(context + 4 * slot, 4, word) for slot, word in enumerate(committed)] and
                    all(index > end for index, _ in commit_events) and commit == dict(enumerate(expected_bytes)),
                    'exact ordered deferred ordinary state commits after capture')
            checked(all(event[7] == FP_MODE for _, event in cap) and audio_event[7] == FP_MODE and
                    all(e[7] == FP_MODE for e in events[end + 1:audio_index] if e[0] == 'write' and
                        e[2] < context + 4 * state_count and context < e[2] + e[3]), 'configured body frame mode')
            applied = sum(1 for index, _ in parameter_stores if index < start)
            checked(applied == (3, 5, 5, 7)[frame], 'event boundary parameter writes precede the correct frame')
            frame_rows.append({'frame': frame, 'parameters': list(PARAMETERS[frame]), 'capture': list(actual[frame]),
                               'capture_steps': [event[5] for _, event in cap], 'committed_state': list(committed),
                               'audio_site': audio_event[1], 'audio_step': audio_event[5]})
        public_writes = [(i, e) for i, e in enumerate(events) if e[0] == 'write' and
                         (e[2] < S + 16 + 4 * state_count and S + 16 < e[2] + e[3] or
                          e[2] < S + public_report + 16 and S + public_report < e[2] + e[3])]
        checked(public_writes and all(index > audio[-1][0] for index, _ in public_writes),
                'public ordinary state and final report publish after final audio')
        restores = [event for event in machine.mode_events if event[0] == 'load' and event[3] == caller]
        checked(restores and all(event[7] == caller and event[5] > restores[-1][1] for _, event in public_writes),
                'final public state and report publish in caller mode after the last restore')
        final = initial(); final[4:4 + state_count] = list(PARAMETERS[length - 1]) if state_count == 2 else [1]
        final[parameter // 4:parameter // 4 + 2] = PARAMETERS[length - 1]
        final[public_report // 4:public_report // 4 + 4] = wanted[-1]
        checked(machine.words(S, 12) == final, 'complete literal final public image')
        checked(machine.words(O, 64) == [0] * length + [POISON] * (64 - length) and
                machine.words(D, 12) == [POISON] * 12, 'requested audio only; query and output tail preserved')
        item['frames'] = frame_rows; frames += len(audio)
    calls, steps = counters()
    checked(calls == (1 if only_case is not None else EXPECTED_CALLS), 'exact selected finite request count')
    checked(frames == (5 if only_case is None else 4 if only_case == 'event-whole' else 1 if only_case == 'event-one' else 0),
            'exact observed successful frame count')
    return {'status': 'C090_LITERAL_EVENT_WITNESS_PASS', 'profile': profile, 'optimization': optimization,
            'source_sha256': spec['source_sha256'], 'only_case': only_case, 'interpreted_calls': calls,
            'interpreted_steps': steps, 'successful_frames': frames, 'assertions': assertions, 'cases': cases,
            'trace_region_names': regions, 'visited_sites': sorted(set(machine.visited) - visited_before),
            'selected_exports': ['aud_query_events', 'aud_process_events'], 'all_ten_API_authority': False,
            'native_execution': False, 'runtime_evidence': False, 'full_legacy18_cell_authority': False}
