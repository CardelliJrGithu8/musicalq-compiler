from hashlib import sha256
import json

MAGIC, RATE, POISON, SLACK = 0x41554401, 0x473B8000, 0xA5A5A5A5, 0xA5A50001
MASK64, FP_MODE, CAPACITY = (1 << 64) - 1, 0x9FC0, 64
SENTINEL = (0x12345678, 0x87654321, 0x80000000, 0x13579BDF)
P = (0x7F812345, 0xFFC54321)
Q = (0x80000000, 0x00000001)
R = (0x7FC0BEEF, 0xFF800000)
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
CASES = (('event-64', 64, 'valid', 0, 0x1FA5), ('event-63', 63, 'valid', 0, 0x9FC0),
         ('late-index-64', 64, 'late-index', 4, 0x7F80), ('capacity-65', 65, 'over-capacity', 2, 0x1F80))
CASE_IDS = tuple(row[0] for row in CASES)
EXPECTED_CALLS, EXPECTED_FRAMES = 4, 127
SEMANTIC_CAUSES = {'incoming': 'incoming first completion root', 'computed': 'computed first completion root',
                   'latched': 'latched incoming acknowledgement captures',
                   'late-invalid': 'late-invalid transactional refusal'}
CONTROL_CASES = {'incoming-first-root': 'event-64', 'computed-first-root': 'event-64',
                 'latched-previous-ack': 'event-64', 'late-invalid-index': 'late-index-64'}


class WitnessMismatch(AssertionError):
    def __init__(self, reason, profile, case_label, calls, steps, report):
        super().__init__('C096 literal event witness: ' + reason)
        self.stage, self.reason = 'semantic', reason
        self.profile, self.case_label = profile, case_label
        self.interpreted_calls, self.interpreted_steps, self.report = calls, steps, report
        self.discriminator = report['discriminator']


def run(machine, profile, optimization, only_case=None):
    if (profile, optimization) not in PRIVATE or machine.profile_name != profile or machine.optimization != optimization:
        raise ValueError('C096 witness fixed profile and optimization')
    if only_case is not None and only_case not in CASE_IDS:
        raise ValueError('C096 witness unknown selected case')
    S, O, D, E, K = machine.STATE, machine.OUTPUT, machine.QUERY, machine.EVENTS, machine.STACK
    if (S, O, D, E, K) != (0x200000, 0x300000, 0x400000, 0x600000, 0x800008):
        raise ValueError('C096 witness unchanged C090 arenas')
    spec = PROFILES[profile]
    state_count, size = spec['states'], spec['bytes']
    parameter, public_report = 16 + 4 * state_count, size - 16
    depth, offset = PRIVATE[profile, optimization]
    context = K - depth + offset
    private_report = context + (32 if state_count == 1 else 40)
    if machine.public_layout != {'bytes': size, 'parameter_offset': parameter, 'report_offset': public_report,
                                 'fingerprint': spec['fingerprint']}:
        raise ValueError('C096 witness independently fixed public layout')
    expected_private = {'context_base': context, 'context_bytes': 48 if state_count == 1 else 56,
                        'frame_depth': depth, 'context_offset': offset,
                        'state_offsets': [4 * i for i in range(state_count)],
                        'saved_mode_offset': 24 if state_count == 1 else 32,
                        'mode_offset': 28 if state_count == 1 else 36,
                        'report_offset': 32 if state_count == 1 else 40}
    if machine.private_layout != expected_private:
        raise ValueError('C096 witness independently fixed physical context')
    starts = machine.call_count, machine.instruction_steps
    visited_before = set(machine.visited)
    cases, frames, assertions, label, regions = [], 0, 0, 'constructor', []
    evidence_cap = 2 * 1024**2 if only_case is None else 512 * 1024
    guards = {base + position: 0xC0901001 + 2 * index + side
              for index, (base, length) in enumerate(((S, 48), (O, 256), (D, 48), (E, 128)))
              for side, position in enumerate((-4, length))}

    def inside(address, width, base, length):
        return base <= address and address + width <= base + length

    def overlaps(address, width, base, length):
        return address < base + length and base < address + width

    def counters():
        return machine.call_count - starts[0], machine.instruction_steps - starts[1]

    def failure_report(reason, discriminator=None):
        calls, steps = counters()
        value = {'profile': profile, 'optimization': optimization, 'source_sha256': spec['source_sha256'],
                 'case_label': label, 'only_case': only_case, 'reason': reason, 'discriminator': discriminator,
                 'interpreted_calls': calls, 'interpreted_steps': steps, 'cases': cases,
                 'public_words': machine.words(S, 12), 'native_execution': False, 'runtime_evidence': False}
        if len(json.dumps(value, separators=(',', ':'), allow_nan=False).encode()) > evidence_cap:
            raise RuntimeError('C096 witness failure evidence cap')
        return value

    def checked(condition, reason, discriminator=None):
        nonlocal assertions
        if not condition:
            calls, steps = counters()
            raise WitnessMismatch(reason, profile, label, calls, steps, failure_report(reason, discriminator))
        assertions += 1

    def initial():
        return [MAGIC, CAPACITY, RATE, spec['fingerprint']] + [0] * state_count + \
               list(spec['defaults']) + list(SENTINEL) + ([SLACK] if state_count == 1 else [])

    def seed(event_rows):
        machine.put_words(S, initial())
        for base, count in ((O, 64), (D, 12), (E, 32)):
            machine.put_words(base, [POISON] * count)
        machine.put_words(E, [word for row in event_rows for word in row])
        for address, value in guards.items():
            machine.put_words(address, [value])

    def external(events):
        return [event for event in events if not inside(event[2], event[3], K - 4096, 4160)]

    def byte_writes(events, base, length):
        result = {}
        for event in events:
            if event[0] == 'write':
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

    def ownership(events, length, event_pointer, event_count):
        for kind, site, address, width, value, step, region, mode in events:
            checked(type(width) is int and width in (1, 4, 8, 16), 'finite memory access width')
            if inside(address, width, K - 4096, 4160):
                local = inside(address, width, K - depth, depth)
                caller = kind == 'read' and (inside(address, width, K + 40, 8) or inside(address, width, K + 48, 4))
                checked(local or caller, 'physical private-frame or declared caller-slot ownership')
                if caller:
                    base, raw = (K + 40, event_pointer) if address < K + 48 else (K + 48, event_count)
                    checked(value == (raw >> (8 * (address - base))) & ((1 << (8 * width)) - 1),
                            'caller argument raw bytes')
                continue
            if kind == 'read':
                allowed = inside(address, width, S, size) or inside(address, width, E, 12 * min(event_count, 7))
                allowed = allowed or any(inside(address, width, base, count) for base, count in machine.readonly_ranges)
            else:
                allowed = kind == 'write' and (inside(address, width, S + 16, size - 16) or
                                               inside(address, width, O, 4 * min(length, 64)))
            checked(allowed, 'physical external access excludes guards, slack and unowned memory')
            checked(not (kind == 'write' and overlaps(address, width, E, 128)), 'event storage is readonly')

    for case, length, variant, expected, caller in CASES:
        if only_case is not None and case != only_case:
            continue
        label = case
        last = 62 if case == 'event-63' else 63
        event_rows = [(0, 0, 0x7FC01111), (0, 0, P[0]), (0, 1, P[1]),
                      (1, 0, Q[0]), (1, 1, Q[1]), (last, 0, R[0]), (last, 1, R[1])]
        if variant == 'late-index':
            event_rows[-1] = (63, 2, R[1])
        seed(event_rows)
        event_image = machine.words(E, 32)
        event_pointer, event_count, output_pointer = (MASK64, 4097, 0) if variant == 'over-capacity' else (E, 7, O)
        args = (S, MASK64, output_pointer, length)
        before = machine.external_bytes()
        if type(before) is not bytes:
            raise TypeError('C096 requires actual external bytes')
        call_start = machine.call_count, machine.instruction_steps
        try:
            returned = machine.call('aud_process_events', *args, event_pointer=event_pointer,
                                    event_count=event_count, caller_mxcsr=caller)
        except BaseException as error:
            events = list(machine.events)
            cases.append({'id': case, 'function': 'aud_process_events', 'args': list(args),
                          'event_rows': [list(row) for row in event_rows], 'event_pointer': event_pointer,
                          'event_count': event_count, 'caller_mxcsr': caller, 'returned': False,
                          'interpreted_calls': machine.call_count - call_start[0],
                          'interpreted_steps': machine.instruction_steps - call_start[1], 'accesses': encoded(events),
                          'mode_events': list(machine.mode_events), 'normalization_events': list(machine.normalization_events),
                          'state_after': machine.words(S, 12), 'output_after': machine.words(O, 64),
                          'query_after': machine.words(D, 12), 'event_image_after': machine.words(E, 32),
                          'before_sha256': sha256(before).hexdigest(),
                          'after_sha256': sha256(machine.external_bytes()).hexdigest(),
                          'exception': {'type': type(error).__name__, 'reason': str(error)}})
            error.interpreted_calls, error.interpreted_steps = counters()
            error.witness_case_label = case
            try:
                error.witness_report = failure_report('interpreter or prerequisite failure')
            except Exception as retention_error:
                error.witness_report_retention_error = {'type': type(retention_error).__name__, 'reason': str(retention_error)}
            raise
        events = list(machine.events)
        after = machine.external_bytes()
        item = {'id': case, 'function': 'aud_process_events', 'args': list(args),
                'event_rows': [list(row) for row in event_rows], 'event_pointer': event_pointer,
                'event_count': event_count, 'status': returned, 'caller_mxcsr': caller,
                'returned_mxcsr': machine.mxcsr, 'returned': True,
                'interpreted_calls': machine.call_count - call_start[0],
                'interpreted_steps': machine.instruction_steps - call_start[1],
                'accesses': encoded(events), 'mode_events': list(machine.mode_events),
                'normalization_events': list(machine.normalization_events),
                'state_after': machine.words(S, 12), 'output_after': machine.words(O, 64),
                'query_after': machine.words(D, 12), 'event_image_after': machine.words(E, 32),
                'before_sha256': sha256(before).hexdigest(), 'after_sha256': sha256(after).hexdigest(),
                'trace_sha256': sha256(json.dumps(events, separators=(',', ':')).encode()).hexdigest()}
        cases.append(item)
        stores = [event for event in external(events) if event[0] == 'write']
        body = [(index, event) for index, event in enumerate(events) if event[0] == 'write' and
                (overlaps(event[2], event[3], context, 4 * state_count) or
                 overlaps(event[2], event[3], private_report, 16) or
                 overlaps(event[2], event[3], context + expected_private['saved_mode_offset'], 8))]
        source_body_ranges = ((S + 16, size - 16), (context, 4 * state_count),
                              (private_report, 16), (context + expected_private['saved_mode_offset'], 8))
        source_body_accesses = [(index, event) for index, event in enumerate(events)
                                if event[0] in ('read', 'write') and any(
                                    overlaps(event[2], event[3], base, count) for base, count in source_body_ranges)]
        unchanged = not stores and before == after
        if variant == 'late-index':
            checked(returned == 4 and unchanged, SEMANTIC_CAUSES['late-invalid'],
                    {'kind': 'late-invalid-transaction', 'expected_status': 4, 'actual_status': returned,
                     'first_external_write': list(stores[0]) if stores else None,
                     'before_sha256': sha256(before).hexdigest(), 'after_sha256': sha256(after).hexdigest()})
            checked(not machine.mode_events and not body and not source_body_accesses, 'late-invalid before private state and FP')
        else:
            checked(type(returned) is int and returned == expected, 'exact API status')
            if expected:
                checked(unchanged and not body and not machine.mode_events and not source_body_accesses,
                        'rejected request preserves external bytes and floating-point environment')
        checked(machine.mxcsr == caller, 'complete caller MXCSR restoration')
        checked(all(machine.raw(address, 4) == value for address, value in guards.items()), 'eight arena guards')
        checked(machine.words(E, 32) == event_image, 'complete readonly event image')
        if state_count == 1:
            checked(machine.raw(S + 44, 4) == SLACK, 'protected public backing slack')
        ownership(events, length, event_pointer, event_count)
        if expected:
            list_reads = [event for event in events if event[0] == 'read' and overlaps(event[2], event[3], E, 128)]
            if expected == 2:
                checked(not list_reads, 'capacity gate precedes event dereference')
            checked(not [event for event in list_reads if any(overlaps(event[2], event[3], E + 12 * index + 8, 4)
                    for index in range(7))], 'refusal reads no event payload')
            checked(machine.words(S, 12) == initial() and machine.words(O, 64) == [POISON] * 64 and
                    machine.words(D, 12) == [POISON] * 12, 'complete literal refusal images')
            continue
        parameters = [P] + [Q] * (length - 2) + [R]
        if profile == 'latched':
            wanted = [(3, *(parameters[frame - 1] if frame else (0, 0)), 0) for frame in range(length)]
        else:
            wanted = [(1 if profile == 'incoming' and frame == 0 else 3, *parameters[frame], 0)
                      for frame in range(length)]
        captures = [(index, event) for index, event in enumerate(events)
                    if event[0] == 'write' and overlaps(event[2], event[3], private_report, 16)]
        audio = [(index, event) for index, event in enumerate(events)
                 if event[0] == 'write' and overlaps(event[2], event[3], O, length * 4)]
        actual = [tuple(event[4] for _, event in captures[index:index + 4]) for index in range(0, len(captures), 4)]
        item['observed_private_captures'] = [list(row) for row in actual]
        checked(len(captures) == 4 * length and all(event[2] == private_report + 4 * (index % 4) and event[3] == 4
                for index, (_, event) in enumerate(captures)), 'private report capture shape')
        if profile != 'latched':
            reason = SEMANTIC_CAUSES[profile] if actual[0][0] in (1, 3) else 'canonical completion flags'
            checked(actual[0][0] == wanted[0][0], reason,
                    {'kind': 'first-completion-root', 'frame': 0, 'field': 'flags',
                     'expected': wanted[0][0], 'actual': actual[0][0]})
        else:
            for frame in range(length):
                for field in (1, 2):
                    checked(actual[frame][field] == wanted[frame][field], SEMANTIC_CAUSES['latched'],
                            {'kind': 'previous-acknowledgement', 'frame': frame,
                             'field': ('on', 'off')[field - 1], 'expected': wanted[frame][field],
                             'actual': actual[frame][field], 'current_parameter': parameters[frame][field - 1]})
        checked(actual == wanted, 'complete source-derived private report sequence')
        checked(len(audio) == length and all(event[2] == O + 4 * index and event[3] == 4 and event[4] == 0
                for index, (_, event) in enumerate(audio)), 'one exact positive-zero audio word per frame')
        parameter_stores = [(index, event) for index, event in enumerate(events) if event[0] == 'write' and
                            overlaps(event[2], event[3], S + parameter, 8)]
        checked([(event[2], event[3], event[4]) for _, event in parameter_stores] ==
                [(S + parameter + 4 * index, 4, raw) for _, index, raw in event_rows],
                'ordered duplicate-event parameter writes')
        preflight = {E + 12 * index + field for index in range(7) for field in (0, 4)}
        seen, preflight_end = set(), None
        for index, event in enumerate(events):
            if event[0] == 'read' and event[3] == 4 and event[2] in preflight:
                seen.add(event[2])
                if seen == preflight and preflight_end is None:
                    preflight_end = index
        payload_bases = {E + 12 * index + 8 for index in range(7)}
        payload_reads = [(index, event) for index, event in enumerate(events) if event[0] == 'read' and
                         any(overlaps(event[2], event[3], base, 4) for base in payload_bases)]
        checked(all(event[2] in payload_bases and event[3] == 4 for _, event in payload_reads),
                'event payload reads use exact four-byte word bases')
        checked(preflight_end is not None and all(index > preflight_end for index, _ in parameter_stores + payload_reads),
                'complete offset/index preflight precedes payload and parameter mutation')
        checked(all(event[1] > events[preflight_end][5] for event in machine.mode_events) and
                all(index > preflight_end for index, _ in body),
                'complete preflight precedes private state and FP effects')
        checked({event[2] for _, event in payload_reads} == payload_bases, 'every ordered event payload is actually read')
        checked(all(event[7] == caller for _, event in parameter_stores + payload_reads),
                'event application and payload reads use restored caller mode')
        item['frames'], item['observed_commit_writes'] = [], []
        for frame in range(length):
            cap = captures[4 * frame:4 * frame + 4]
            start, end = cap[0][0], cap[-1][0]
            audio_index, audio_event = audio[frame]
            previous_audio = audio[frame - 1][0] if frame else -1
            checked(previous_audio < start <= end < audio_index, 'private capture precedes deferred commit and audio')
            early = byte_writes(events[previous_audio + 1:start], context, 4 * state_count)
            checked(not early if frame else not any(early.values()), 'no ordinary state commit before capture')
            commit = byte_writes(events[end + 1:audio_index], context, 4 * state_count)
            committed = parameters[frame] if state_count == 2 else (1,)
            expected_bytes = b''.join(word.to_bytes(4, 'little') for word in committed)
            commits = [(index, event) for index, event in enumerate(events) if start <= index < audio_index and
                       event[0] == 'write' and overlaps(event[2], event[3], context, 4 * state_count)]
            item['observed_commit_writes'].append([list(event) for _, event in commits])
            checked([(event[2], event[3], event[4]) for _, event in commits] ==
                    [(context + 4 * slot, 4, word) for slot, word in enumerate(committed)] and
                    all(index > end for index, _ in commits) and commit == dict(enumerate(expected_bytes)),
                    'exact ordered deferred ordinary state commits after capture')
            checked(all(event[7] == FP_MODE for _, event in cap + commits) and audio_event[7] == FP_MODE,
                    'configured body frame mode')
            applied = sum(index < start for index, _ in parameter_stores)
            checked(applied == (3 if frame == 0 else 7 if frame == length - 1 else 5),
                    'event boundary parameter writes precede the correct frame')
            item['frames'].append({'frame': frame, 'parameters': list(parameters[frame]), 'capture': list(actual[frame]),
                                   'capture_steps': [event[5] for _, event in cap], 'committed_state': list(committed),
                                   'audio_site': audio_event[1], 'audio_step': audio_event[5]})
        public_writes = [(index, event) for index, event in enumerate(events) if event[0] == 'write' and
                         (overlaps(event[2], event[3], S + 16, 4 * state_count) or
                          overlaps(event[2], event[3], S + public_report, 16))]
        checked(public_writes and all(index > audio[-1][0] for index, _ in public_writes),
                'public ordinary state and final report publish after final audio')
        restores = [event for event in machine.mode_events if event[0] == 'load' and event[3] == caller]
        checked(restores and all(event[7] == caller and event[5] > restores[-1][1] for _, event in public_writes),
                'final public state and report publish in caller mode after the last restore')
        final = initial()
        final[4:4 + state_count] = list(R) if state_count == 2 else [1]
        final[parameter // 4:parameter // 4 + 2] = R
        final[public_report // 4:public_report // 4 + 4] = wanted[-1]
        checked(machine.words(S, 12) == final, 'complete literal final public image')
        checked(machine.words(O, 64) == [0] * length + [POISON] * (64 - length) and
                machine.words(D, 12) == [POISON] * 12, 'requested audio only; query and output tail preserved')
        frames += len(audio)
    calls, steps = counters()
    checked(calls == (1 if only_case is not None else EXPECTED_CALLS), 'exact selected finite request count')
    expected_frames = EXPECTED_FRAMES if only_case is None else 64 if only_case == 'event-64' else 63 if only_case == 'event-63' else 0
    checked(frames == expected_frames, 'exact observed successful frame count')
    result = {'status': 'C096_LITERAL_64_EVENT_WITNESS_PASS', 'profile': profile, 'optimization': optimization,
              'source_sha256': spec['source_sha256'], 'only_case': only_case, 'interpreted_calls': calls,
              'interpreted_steps': steps, 'successful_frames': frames, 'assertions': assertions, 'cases': cases,
              'trace_region_names': regions, 'visited_sites': sorted(set(machine.visited) - visited_before),
              'selected_exports': ['aud_process_events'], 'all_ten_API_authority': False,
              'native_execution': False, 'runtime_evidence': False, 'linked_image_admission': False,
              'generated_DSP_executions': 0, 'full_legacy18_cell_authority': False}
    if len(json.dumps(result, separators=(',', ':'), allow_nan=False).encode()) > evidence_cap:
        raise RuntimeError('C096 witness success evidence cap')
    return result
