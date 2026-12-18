"""Independent finite raw-u32 ComputedBody witness; never executes native code.

The caller supplies a separately decoded instruction interpreter.  Expected
source semantics below are literal integer words, not Plan/emitter results.
This module imports neither the auditor nor a compiler/reference model.
Derived from the pinned C065 finite request/trace harness; Computed literals
are independently source-bound. Normalization and ordering remain trace-only
obligations for this constant-true graph, not invented final-word differences.
"""
from hashlib import sha256
import json


MAGIC = 0x41554401
FINGERPRINT = 0x00BFE2DB
SOURCE_SHA256 = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
POISON = 0xA5A5A5A5
MASK64 = (1 << 64)-1
ADDRESS_LIMIT = 1 << 47
FP_MODE = 0x9FC0
CALLER_MODES = (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
RAW_QUIET = (0, 1, 2, 0x80000000, 0xFFFFFFFF)
FIRST_FLAGS = (3, 3, 3, 3, 3)
DEFAULT_PARAMS = (0x3F800000, 0x40000000)
TIMELINE = ((0, 0, 0x80000000), (0, 0, 0x7F812345),
            (0, 1, 0xFFC54321), (1, 1, 0x00000001),
            (2, 0, 0x7FC12345), (3, 0, 0x40000000),
            (3, 1, 0xFF812345))
PARAMETERS = ((0x7F812345, 0xFFC54321), (0x7F812345, 1),
              (0x7FC12345, 1), (0x40000000, 0xFF812345))
REPORTS = ((3, 0x7F812345, 0xFFC54321, 0),
           (3, 0x7F812345, 1, 0), (3, 0x7FC12345, 1, 0),
           (3, 0x40000000, 0xFF812345, 0))
PARTITIONS = (0, 1, 0, 2, 1, 0)
TOKEN_PAIRS = (DEFAULT_PARAMS, (0x80000000, 0),
               (0x7F812345, 0xFFC54321), (1, 0x007FFFFF),
               (0x7F800000, 0xFF800000), (0xFFFFFFFF, 0x7FC12345),
               (0xFF812345, 0x3F800000))


def need(condition, label):
    if not condition:
        raise ValueError('finite Computed witness: '+label)


def run(machine):
    """Check bounded decoded-machine observations, returning retained evidence.

    All frames here are interpreted requests.  No native host/image is loaded,
    and neither a modeled 4096-event boundary nor coverage grants execution
    authority or a 64/4096-frame host qualification.
    """
    S, O, Q, R, E = (machine.STATE, machine.OUTPUT, machine.QUERY,
                     machine.REPORT, machine.EVENTS)
    context = machine.STACK-56  # 120-64 == 152-96, private extent 48 bytes.
    assertions = ordered_frames = publications = 0
    cases, literal_frames, bool_observations = [], [], []

    def check(ok, label):
        nonlocal assertions
        need(ok, label)
        assertions += 1

    def state():
        return machine.words(S, 12)

    def compact(events):
        return [(e[2], e[3], e[4]) for e in events]

    def external(events):
        return [e for e in events if e[0] == 'write' and e[6] not in ('stack', 'caller')]

    def private_writes(events):
        return [e for e in events if e[0] == 'write' and context <= e[2] < context+48]

    def invoke(label, name, expected, *args, no_reads=False,
               no_event_reads=False, writes=None, **kwargs):
        before = machine.external_bytes()
        result = machine.call(name, *args, **kwargs)
        check(result == expected, label+' status')
        seen = external(machine.events)
        if expected:
            check(not seen and machine.external_bytes() == before,
                  label+' rejected call has no external write or changed byte')
            check(not machine.frame_marks and not machine.mode_events
                  and not private_writes(machine.events) and not machine.normalization_events,
                  label+' rejected before private import/body/FP')
        if no_reads:
            check(not [e for e in machine.events if e[0] == 'read'
                       and e[6] not in ('stack', 'caller')],
                  label+' invalid placement precedes external dereference')
        if no_event_reads:
            check(not [e for e in machine.events if e[0] == 'read' and e[6] == 'events'],
                  label+' event count rejected before list dereference')
        if writes is not None:
            check(compact(seen) == writes, label+' exact external write sequence')
        if name == 'aud_process_events':
            caller = [e for e in machine.events if e[0] == 'read' and e[6] == 'caller']
            check(compact(caller) == [(machine.STACK+40, 8, kwargs.get('event_pointer', 0) & MASK64),
                                      (machine.STACK+48, 4, kwargs.get('event_count', 0) & 0xFFFFFFFF)],
                  label+' exactly two declared incoming caller slots')
        check(machine.raw(S+44, 4) == POISON, label+' protected public backing slack word')
        cases.append({'label': label, 'function': name, 'status': result,
                      'caller_mxcsr': machine.entry_mxcsr,
                      'interpreted_frames': len(machine.frame_marks),
                      'external_stores': len(seen),
                      'trace_sha256': sha256(json.dumps(machine.events, separators=(',', ':')).encode()).hexdigest()})
        return result

    def prepare(capacity=18, rate=0x473B8000):
        expected = [MAGIC, capacity, rate, FINGERPRINT, 0, *DEFAULT_PARAMS, 0, 0, 0, 0]
        invoke('prepare '+str(capacity)+' '+hex(rate), 'aud_prepare', 0, S, 44,
               r9=capacity, xmm2=rate,
               writes=[(S+4*i, 4, word) for i, word in enumerate(expected)])
        check(state() == expected+[POISON], 'prepared exact 44-byte public state and untouched slack')

    def setter(index, word):
        previous = state()
        invoke('raw setter '+str(index)+' '+hex(word), 'aud_set_param', 0, S, index,
               xmm2=word, writes=[(S+20+4*index, 4, word)])
        previous[5+index] = word
        check(state() == previous, 'setter only replaces selected raw parameter; report remains old')

    def process(label, length, events=None, pointer=None, retain_literal=False,
                retain_bool=False, literal_offset=None):
        nonlocal ordered_frames, publications
        check(type(length) is int and 0 <= length <= 18, label+' finite frame inventory')
        is_event = events is not None
        events = list(events or [])
        pointer = E if pointer is None else pointer
        if is_event and events:
            machine.put_words(pointer, [v for row in events for v in row])
        previous = state()
        machine.put_words(O, [POISON]*64)
        name = 'aud_process_events' if is_event else 'aud_process'
        kwargs = {'event_pointer': pointer, 'event_count': len(events)} if is_event else {}
        invoke(label, name, 0, S, 0, O, length, **kwargs)
        trace = machine.events
        check(len(machine.frame_marks) == length and len(machine.frame_steps) == length,
              label+' exactly requested DAG evaluations')
        if length == 0:
            check(not external(trace) and not machine.mode_events and not private_writes(trace)
                  and not machine.normalization_events, label+' zero skips import/body/FP/publication')
            check(state() == previous and machine.words(O, 64) == [POISON]*64,
                  label+' zero preserves raw Bool/parameters/report/audio')
            return state(), []

        raw_quiet = previous[4]
        incoming = int(raw_quiet != 0)
        first_frame = machine.frame_marks[0]
        imports = [e for e in trace[:first_frame] if e[0] == 'read' and e[2] == S+16]
        import_writes = [e for e in trace[:first_frame] if e[0] == 'write' and e[2] == context]
        check(compact(imports) == [(S+16, 4, raw_quiet)]
              and compact(import_writes) == [(context, 4, incoming)],
              label+' one full public raw Bool read and canonical private import')
        norm = machine.normalization_events
        check(len(norm) == 1 and norm[0][0] == 'setne' and norm[0][3] == (raw_quiet & 255)
              and norm[0][4] == incoming and norm[0][5] == (raw_quiet == 0),
              label+' full-word nonzero predicate sets one canonical byte')
        check(len(machine.mode_events) == 3
              and [e[0] for e in machine.mode_events] == ['save', 'load', 'load']
              and [e[3] for e in machine.mode_events] == [machine.entry_mxcsr, FP_MODE, machine.entry_mxcsr],
              label+' save/configure/restore complete caller MXCSR')
        save_step = machine.mode_events[0][1]
        check(imports[0][5] < norm[0][2] < import_writes[0][5] < save_step,
              label+' complete Bool import before caller-mode save')
        if is_event:
            prefix = [e for e in trace if e[0] == 'read'
                      and pointer <= e[2] < pointer+12*len(events) and e[5] < save_step]
            wanted = [item for i, row in enumerate(events) for item in
                      ((pointer+12*i, 4, row[0]), (pointer+12*i+4, 4, row[1]))]
            check(compact(prefix) == wanted, label+' whole-list offset/index preflight without payload reads')
            check(not prefix or prefix[-1][5] < imports[0][5],
                  label+' complete preflight before private Bool import')

        params, expected_public, event_cursor = list(previous[5:7]), [], 0
        preceding_output = -1
        observed = []
        payload_reads = {}
        for clock, event in enumerate(trace):
            if event[0] == 'read' and pointer <= event[2] < pointer+12*len(events) and (event[2]-pointer) % 12 == 8:
                payload_reads.setdefault(event[2], []).append((clock, event))
        for frame_index, start in enumerate(machine.frame_marks):
            applied = []
            while event_cursor < len(events) and events[event_cursor][0] == frame_index:
                _, index, word = events[event_cursor]
                params[index] = word
                applied.append((S+20+4*index, 4, word))
                payload = payload_reads.get(pointer+12*event_cursor+8, [])
                check(len(payload) == 1 and preceding_output < payload[0][0] < start
                      and payload[0][1][3:5] == (4, word),
                      label+' each raw payload read once before its tick')
                event_cursor += 1
            before_frame = [e for e in trace[preceding_output+1:start]
                            if e[0] == 'write' and e[6] == 'state']
            check(compact(before_frame) == applied,
                  label+' equal-frame events apply in written order before evaluation')
            expected_public += applied
            end = next((i for i in range(start, len(trace)) if trace[i][0] == 'write'
                        and trace[i][2] == O+4*frame_index), None)
            check(end is not None, label+' requested output address reached')
            body = trace[start:end+1]
            reads = [e for e in body if e[0] == 'read' and e[6] == 'state']
            check(compact(reads) == [(S+20, 4, params[0]), (S+24, 4, params[1])],
                  label+' both current raw parameter reads on every tick')
            scratch = [e for e in body if e[0] == 'write' and context+4 <= e[2] < context+24]
            dag_words = [incoming, *params, 1, 0]
            check(compact(scratch) == [(context+4+4*i, 4, word) for i, word in enumerate(dag_words)],
                  label+' all five independent source DAG words')
            report = [3, *params, 0]
            captures = [(i, e) for i, e in enumerate(body)
                        if e[0] == 'write' and context+32 <= e[2] < context+48]
            commits = [(i, e) for i, e in enumerate(body) if e[0] == 'write' and e[2] == context]
            observed_flags = captures[0][1][4] if captures else None
            check(observed_flags == 3, label+' computed completion flags expected 3 observed '+str(observed_flags))
            check(compact([e for _, e in captures]) == [(context+32+4*i, 4, word) for i, word in enumerate(report)],
                  label+' flags/current raw controls/reserved captured exactly')
            check(compact([e for _, e in commits]) == [(context, 4, 1)], label+' quiet deferred commit is true')
            check(max(i for i, _ in captures) < commits[0][0] < len(body)-1,
                  label+' computed completion capture before quiet commit before audio')
            check(body[-1][3:5] == (4, 0) and all(e[7] == FP_MODE for e in body),
                  label+' positive-zero audio and complete configured FP scope')
            if literal_offset is not None:
                absolute = literal_offset+frame_index
                check(tuple(params) == PARAMETERS[absolute] and tuple(report) == REPORTS[absolute],
                      label+' frozen literal parameter/report row '+str(absolute))
            row = {'frame': frame_index, 'frame_step': machine.frame_steps[frame_index],
                   'audio_word': body[-1][4], 'audio_site': body[-1][1], 'audio_step': body[-1][5],
                   'incoming_quiet_word': scratch[0][4], 'committed_quiet_word': commits[0][1][4],
                   'parameter_words': [e[4] for e in reads], 'dag_words': [e[4] for e in scratch],
                   'dag_sites': [e[1] for e in scratch], 'report_words': [e[4] for _, e in captures],
                   'capture_sites': [e[1] for _, e in captures], 'quiet_commit_site': commits[0][1][1]}
            observed.append(row)
            incoming = 1
            preceding_output = end
            ordered_frames += 1
        check(event_cursor == len(events), label+' every preflighted event consumed')
        expected_public += [(S+16, 4, 1)]+[(S+28+4*i, 4, word) for i, word in enumerate(report)]
        writes = external(trace)
        check(compact([e for e in writes if e[6] == 'state']) == expected_public,
              label+' exact public event writes then quiet then report publication')
        check(compact([e for e in writes if e[6] == 'output']) == [(O+4*i, 4, 0) for i in range(length)]
              and all(e[6] in ('state', 'output') for e in writes),
              label+' exact audio extent and no other external writes')
        publication = [e for e in writes if e[6] == 'state' and e[2] not in (S+20, S+24)]
        check(trace[preceding_output][5] < machine.mode_events[-1][1] < publication[0][5]
              and all(e[7] == machine.entry_mxcsr for e in publication),
              label+' final audio then caller FP restore then state/report publication')
        check(state() == previous[:4]+[1]+params+report+[POISON], label+' all public words including slack')
        check(machine.words(O, 64) == [0]*length+[POISON]*(64-length), label+' audio bounds preserve poisoned tail')
        if retain_literal:
            literal_frames.extend(observed)
        if retain_bool:
            bool_observations.append({'function': name, 'raw_public_quiet': imports[0][4],
                                      'canonical_private_quiet': import_writes[0][4],
                                      'first_flags': observed[0]['report_words'][0],
                                      'final_public_quiet': state()[4],
                                      'normalization_events': [list(e) for e in norm],
                                      'public_read_site': imports[0][1], 'private_import_site': import_writes[0][1]})
        publications += 1
        return state(), [row['audio_word'] for row in observed]

    # Literal positives precede optional boundary requests so semantic controls
    # fail causally and promptly, before any later coverage-only obligation.
    descriptor = [1, 48, 44, 4, 2, 0, 1, 4096, 0, 0, 8000, 192000]
    invoke('query complete Computed descriptor', 'aud_query', 0, Q, 48,
           writes=[(Q+4*i, 4, word) for i, word in enumerate(descriptor)])
    invoke('query event descriptor', 'aud_query_events', 0, Q, 20,
           writes=[(Q+4*i, 4, word) for i, word in enumerate([1, 20, 12, 4, 4096])])
    invoke('query completion info', 'aud_completion_info_v1', 0, R, 24,
           writes=[(R+4*i, 4, word) for i, word in enumerate([1, 16, 1, 0, 1, 0])])
    prepare()
    whole, whole_audio = process('four literal frames and seven raw events', 4, TIMELINE,
                                retain_literal=True, literal_offset=0)
    check(len(literal_frames) == 4 and whole_audio == [0]*4
          and whole[4:11] == [1, *PARAMETERS[-1], *REPORTS[-1]], 'authoritative complete literal result')
    invoke('read published completion', 'aud_completion_read_v1', 0, S, R, 16,
           writes=[(R+4*i, 4, word) for i, word in enumerate(REPORTS[-1])])
    check(machine.words(R, 4) == list(REPORTS[-1]), 'read returns actual final four report words')
    for lengths in ((1, 1, 1, 1), PARTITIONS):
        prepare()
        offset, audio = 0, []
        for index, length in enumerate(lengths):
            rebased = [(f-offset, p, w) for f, p, w in TIMELINE if offset <= f < offset+length]
            _, current = process('partition '+str(lengths)+' '+str(index), length, rebased, literal_offset=offset)
            audio += current
            offset += length
            check(state()[7:11] == ([0]*4 if offset == 0 else list(REPORTS[offset-1])),
                  'zero/positive partition retains the last successful report')
        check(offset == 4 and audio == whole_audio and state() == whole, 'partition equals complete literal call')
    prepare()
    audio = []
    for frame in range(4):
        for f, p, word in TIMELINE:
            if f == frame:
                setter(p, word)
        _, current = process('ordinary setters for literal frame '+str(frame), 1, literal_offset=frame)
        audio += current
    check(audio == whole_audio and state() == whole, 'ordinary setter sequence equals direct event timeline')

    for is_event in (False, True):
        for raw_quiet, flags in zip(RAW_QUIET, FIRST_FLAGS):
            prepare()
            custom = state()
            custom[4] = raw_quiet
            custom[7:11] = [0x12345678, 0x87654321, 0x80000000, 0x13579BDF]
            machine.put_words(S, custom)
            process('raw Bool zero '+str(is_event)+' '+hex(raw_quiet), 0, [] if is_event else None)
            process('raw Bool positive '+str(is_event)+' '+hex(raw_quiet), 2,
                    [] if is_event else None, retain_bool=True)
            check(bool_observations[-1]['first_flags'] == flags and state()[7] == 3,
                  'raw Bool canonical first flags and committed second flags')
    for tokens in TOKEN_PAIRS:
        results = []
        for is_event in (False, True):
            prepare()
            for index, word in enumerate(tokens):
                setter(index, word)
            results.append(process('raw tokens '+str(is_event)+' '+str(tokens), 2, [] if is_event else None))
            check(state()[7:11] == [3, *tokens, 0], 'raw tokens copied without numeric conversion')
        check(results[0] == results[1], 'ordinary and empty-event raw-token equivalence')
    for mode in CALLER_MODES:
        machine.entry_mxcsr = mode
        prepare()
        process('literal caller mode '+hex(mode), 4, TIMELINE, literal_offset=0)
        process('zero caller mode '+hex(mode), 0, [])
    machine.entry_mxcsr = 0x1F80

    invalid = [
        ('query null', 'aud_query', 1, (0, 48), {}),
        ('query short', 'aud_query', 1, (Q, 47), {}),
        ('query unaligned', 'aud_query', 1, (Q+1, 48), {}),
        ('event query null', 'aud_query_events', 1, (0, 20), {}),
        ('event query short', 'aud_query_events', 1, (Q, 19), {}),
        ('event query unaligned', 'aud_query_events', 1, (Q+1, 20), {}),
        ('info short', 'aud_completion_info_v1', 1, (R, 23), {}),
        ('info null', 'aud_completion_info_v1', 3, (0, 24), {}),
        ('info unaligned', 'aud_completion_info_v1', 3, (R+1, 24), {}),
        ('prepare short', 'aud_prepare', 1, (S, 43), {'r9': 18, 'xmm2': 0x473B8000}),
        ('prepare capacity zero', 'aud_prepare', 1, (S, 44), {'r9': 0, 'xmm2': 0x473B8000}),
        ('prepare capacity overflow', 'aud_prepare', 1, (S, 44), {'r9': 4097, 'xmm2': 0x473B8000}),
        ('prepare rate below', 'aud_prepare', 1, (S, 44), {'r9': 18, 'xmm2': 0x45F9FFFF}),
        ('prepare rate above', 'aud_prepare', 1, (S, 44), {'r9': 18, 'xmm2': 0x483B8001}),
    ]
    for label, name, status, args, kwargs in invalid:
        invoke(label, name, status, *args, no_reads=True, **kwargs)
    for pointer in (0, S+1, ADDRESS_LIMIT-40, MASK64-15):
        for name, args, kwargs, status in (
            ('aud_prepare', (pointer, 44), {'r9': 18, 'xmm2': 0x473B8000}, 1),
            ('aud_reset', (pointer,), {}, 1), ('aud_release', (pointer,), {}, 1),
            ('aud_set_param', (pointer, 0), {}, 1), ('aud_process', (pointer, 0, O, 0), {}, 1),
            ('aud_process_events', (pointer, 0, O, 0), {'event_pointer': 0, 'event_count': 0}, 1),
            ('aud_completion_read_v1', (pointer, R, 16), {}, 3)):
            invoke('state placement '+hex(pointer)+' '+name, name, status, *args, no_reads=True, **kwargs)
    prepare()
    for name, kwargs in (('aud_process', {}),
                         ('aud_process_events', {'event_pointer': MASK64, 'event_count': 0})):
        previous = state()
        invoke('zero ignores unused pointers '+name, name, 0, S, 0, 0, 0, writes=[], **kwargs)
        check(state() == previous and not machine.mode_events and not private_writes(machine.events)
              and not machine.normalization_events and not machine.frame_marks, 'direct zero remains completely inert')
    for label, name, status, args, kwargs in [
        ('ordinary capacity', 'aud_process', 2, (S, 0, O, 19), {}),
        ('ordinary hard frame limit', 'aud_process', 2, (S, 0, O, 4097), {}),
        ('ordinary null output', 'aud_process', 3, (S, 0, 0, 1), {}),
        ('ordinary unaligned output', 'aud_process', 3, (S, 0, O+1, 1), {}),
        ('ordinary state output alias', 'aud_process', 3, (S, 0, S+16, 1), {}),
        ('setter third index', 'aud_set_param', 2, (S, 2), {}),
        ('reader wrong size', 'aud_completion_read_v1', 1, (S, R, 15), {}),
        ('reader null output', 'aud_completion_read_v1', 3, (S, 0, 16), {}),
        ('reader state alias', 'aud_completion_read_v1', 3, (S, S, 16), {}),
        ('events capacity', 'aud_process_events', 2, (S, 0, O, 19), {'event_pointer': E, 'event_count': 0}),
        ('events hard frame limit', 'aud_process_events', 2, (S, 0, O, 4097), {'event_pointer': E, 'event_count': 0}),
        ('zero with event', 'aud_process_events', 4, (S, 0, O, 0), {'event_pointer': E, 'event_count': 1}),
        ('event count overflow', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': E, 'event_count': 4097}),
        ('event null list', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': 0, 'event_count': 1}),
        ('event unaligned list', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': E+1, 'event_count': 1}),
        ('event state list alias', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': S, 'event_count': 1}),
        ('event output list alias', 'aud_process_events', 4, (S, 0, E, 1), {'event_pointer': E, 'event_count': 1}),
        ('event list extent crosses limit', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': ADDRESS_LIMIT-8, 'event_count': 1}),
        ('event wrapping list', 'aud_process_events', 4, (S, 0, O, 1), {'event_pointer': MASK64-7, 'event_count': 1}),
        ('event unaligned output', 'aud_process_events', 3, (S, 0, O+1, 1), {'event_pointer': E, 'event_count': 0}),
        ('event state output alias', 'aud_process_events', 3, (S, 0, S+16, 1), {'event_pointer': 0, 'event_count': 0}),
    ]:
        invoke(label, name, status, *args, no_event_reads=(label == 'event count overflow'), **kwargs)
    for label, events in (
        ('invalid tail offset', [(0, 0, 0x7F812345), (3, 1, 0xFFC54321)]),
        ('invalid tail descending', [(1, 0, 0x7F812345), (0, 1, 0xFFC54321)]),
        ('invalid tail parameter', [(0, 0, 0x7F812345), (2, 2, 0xFFC54321)]),
        ('invalid tail huge parameter', [(0, 0, 0x7F812345), (2, 0xFFFFFFFF, 0xFFC54321)])):
        machine.put_words(E, [v for row in events for v in row])
        previous = state()
        previous[4] = 0x80000000
        previous[7:11] = [0x12345678, 0x87654321, 0x80000000, 0x13579BDF]
        machine.put_words(S, previous)
        invoke(label, 'aud_process_events', 4, S, 0, O, 3, event_pointer=E, event_count=len(events))
        check(state() == previous, label+' preserves noncanonical raw quiet and prior report')
        check(not [e for e in machine.events if e[0] == 'read' and E <= e[2] < E+24
                   and (e[2]-E) % 12 == 8], label+' preflight refuses before any payload read')
    for index, word in ((0, 0), (1, 0), (1, 4097), (2, 0x7FC12345), (3, 0)):
        prepare()
        damaged = state()
        damaged[index] = word
        machine.put_words(S, damaged)
        for name, args, kwargs in (
            ('aud_reset', (S,), {}), ('aud_release', (S,), {}), ('aud_set_param', (S, 0), {}),
            ('aud_process', (S, 0, O, 1), {}),
            ('aud_process_events', (S, 0, O, 1), {'event_pointer': E, 'event_count': 0}),
            ('aud_completion_read_v1', (S, R, 16), {})):
            invoke('invalid header '+str(index)+' '+hex(word)+' '+name, name, 1, *args, **kwargs)

    prepare()
    process('readonly QUERY event storage', 1, [(0, 0, 0x7F812345)], pointer=Q)
    edge = ADDRESS_LIMIT-12
    machine.map('event extent ends exactly at user limit', edge, 12, False)
    prepare()
    process('readonly exact-limit event storage', 1, [(0, 1, 0xFFC54321)], pointer=edge)
    prepare(1)
    maximal = [(0, index & 1, 0x7F812345 if index & 1 == 0 else 0xFFC54321) for index in range(4096)]
    process('4096 same-frame raw events with one interpreted frame', 1, maximal)
    check(state()[5:11] == [0x7F812345, 0xFFC54321, 3, 0x7F812345, 0xFFC54321, 0],
          'inclusive event-count bound retains last written raw controls')
    for capacity, rate in ((1, 0x45FA0000), (4096, 0x483B8000)):
        prepare(capacity, rate)
        process('inclusive preparation boundary '+str(capacity), 0, [])
    prepare()
    process('before lifecycle reset', 4, TIMELINE, literal_offset=0)
    previous = state()
    invoke('reset clears quiet and report', 'aud_reset', 0, S,
           writes=[(S+16, 4, 0)]+[(S+28+4*i, 4, 0) for i in range(4)])
    check(state() == previous[:4]+[0]+previous[5:7]+[0]*4+[POISON], 'reset preserves parameter tokens and backing slack')
    process('after lifecycle reset first flags three', 1, [])
    check(state()[7] == 3, 'reset still observes computed-true completion')
    previous = state()
    invoke('release invalidates magic only', 'aud_release', 0, S, writes=[(S, 4, 0)])
    check(state() == [0]+previous[1:], 'release preserves all payload words including report')
    invoke('released read refuses', 'aud_completion_read_v1', 1, S, R, 16)
    prepare()

    check(len(bool_observations) == 10, 'two process APIs times five raw Bool literals retained')
    return {'schema': 1, 'source_sha256': SOURCE_SHA256,
            'scope': 'finite decoded Computed raw-u32/Bool observations; no native execution',
            'case_count': len(cases), 'assertion_count': assertions,
            'raw_instruction_steps': machine.instruction_steps,
            'unique_instruction_sites': len(machine.visited),
            'read_sites': sorted(machine.read_sites), 'write_sites': sorted(machine.write_sites),
            'capture_before_commit_frames': ordered_frames, 'ordered_publication_calls': publications,
            'caller_modes': list(CALLER_MODES), 'literal_timeline_frames': 4, 'literal_timeline_events': 7,
            'max_positive_frames': 4, 'max_positive_event_count': 4096,
            'public_bytes': 44, 'protected_backing_bytes': 48,
            'raw_bool_nonzero_import': True, 'five_DAG_words': True,
            'computed_completion_root': 3, 'constant_first_flags': 3,
            'normalization_and_order_are_trace_obligations': True,
            'whole_list_preflight_before_import_or_write': True,
            'zero_and_rejection_preserve_raw_bool': True,
            'exact_two_caller_slots': True, 'readonly_event_memory': True,
            'ordinary_setter_and_partition_equivalence': True,
            'native_execution': False, 'runtime_evidence': False,
            'full_legacy18_cell_authority': False,
            'literal_machine_frames': literal_frames, 'raw_bool_observations': bool_observations,
            'cases': cases}
