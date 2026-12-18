"""Independent finite Incoming large-block/two-bank decoded-machine witness.

Definitions only. The caller supplies the reviewed instruction interpreter.
No compiler, Plan, emitter, decoder, auditor or historical oracle is imported.
"""
from hashlib import sha256
import json
import struct


SOURCE_SHA256 = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
CONTRACT_SHA256 = '9445b97157170cd1184c133d676a0190747d01c00ae705ca2415c9aa1cd9cdb0'
MAGIC, FINGERPRINT, RATE = 0x41554401, 0x00BDCEB3, 0x473B8000
POISON, FP_MODE = 0xA5A5A5A5, 0x9FC0
BANKS = (0x200000, 0x200038)
SLACK = (0xA5A50001, 0xA5A50002)
DEFAULT_PARAMS = (0x3F800000, 0x40000000)
CALLER_MODES = (0x1F80, 0x1FA5, 0x7F80, 0x9FC0)
RAW_QUIET = (0, 1, 2, 0x80000000, 0xFFFFFFFF)
FIRST_FLAGS = (1, 3, 3, 3, 3)
TIMELINE = ((0, 0, 0x80000000), (0, 0, 0x7F812345),
            (63, 1, 0xFFC54321), (64, 0, 0x00000001),
            (2047, 1, 0x7FC12345), (2048, 0, 0xFF812345),
            (4095, 1, 0x7F800000), (4095, 1, 0xFF800000))
BOUNDARIES = (0, 1, 62, 63, 64, 2046, 2047, 2048, 4094, 4095)
TRACE_PREFIX = b'MQ-C073-trace-v1\n'
FRAME_PREFIX = b'MQ-C073-semantic-frame-v1\n'
AUDIO_PREFIX = b'MQ-C073-audio-v1\n'


def need(condition, label):
    if not condition:
        raise ValueError('finite large Incoming witness: ' + label)


def timeline_parameters(frame):
    """Source-contract piecewise literals, independent of machine event results."""
    if frame < 63:
        return 0x7F812345, 0x40000000
    if frame == 63:
        return 0x7F812345, 0xFFC54321
    if frame < 2047:
        return 0x00000001, 0xFFC54321
    if frame == 2047:
        return 0x00000001, 0x7FC12345
    if frame < 4095:
        return 0xFF812345, 0x7FC12345
    return 0xFF812345, 0xFF800000


def chunk_report(chunk):
    if chunk == 0:
        return [3, 0x7F812345, 0xFFC54321, 0]
    if chunk < 31:
        return [3, 0x00000001, 0xFFC54321, 0]
    if chunk == 31:
        return [3, 0x00000001, 0x7FC12345, 0]
    if chunk < 63:
        return [3, 0xFF812345, 0x7FC12345, 0]
    return [3, 0xFF812345, 0xFF800000, 0]


def trace_digest(events):
    digest = sha256(TRACE_PREFIX)
    for event in events:
        digest.update(json.dumps(list(event), ensure_ascii=True,
                                 separators=(',', ':'), allow_nan=False).encode('ascii'))
        digest.update(b'\n')
    return digest.hexdigest()


def run(machine):
    """Validate finite interpreted observations; never load or run native code."""
    S, O, Q, R, E, stack = (BANKS, machine.OUTPUT, machine.QUERY,
                            machine.REPORT, machine.EVENTS, machine.STACK)
    context = stack - 56
    call_start, step_start = machine.call_count, machine.instruction_steps
    assertions = frames_checked = publications = peer_checked = 0
    cases, boundaries, raw_bool_rows, chunk_ends, lifecycle = [], [], [], [], []

    def check(condition, label):
        nonlocal assertions
        need(condition, label)
        assertions += 1

    check(tuple(machine.STATE_BANKS) == BANKS and machine.OUTPUT_WORDS == 4096,
          'literal two-bank/output geometry')
    check((O, Q, R, E, stack) == (0x300000, 0x400000, 0x500000, 0x600000, 0x800008),
          'literal independent virtual arena bases')
    arenas = ((S[0], 48), (S[1], 48), (O, 16384), (Q, 48), (R, 24), (E, 49152))
    guarded = [(begin-4, begin+size+4) for begin, size in arenas]
    check(all(0 <= first < last < (1 << 47) for first, last in guarded)
          and all(last <= other_first or other_last <= first
                  for index, (first, last) in enumerate(guarded)
                  for other_first, other_last in guarded[index+1:]),
          'all complete guarded intervals are disjoint')
    guards = {address: 0xC0731001+2*index+side
              for index, (begin, size) in enumerate(arenas)
              for side, address in enumerate((begin-4, begin+size))}
    slack = {S[index]+44: word for index, word in enumerate(SLACK)}
    check(machine.guards == guards and machine.slack_words == slack,
          'constructor guard/slack maps match independent literal geometry')
    check(set(machine.external_bytes()) == {address for first, last in guarded
                                          for address in range(first, last)},
          'exact fresh guarded external ownership')
    check(type(call_start) is int and type(step_start) is int
          and 0 <= call_start <= 512 and 0 <= step_start <= 5000000,
          'inherited counters remain within the shared campaign budget')

    def overlaps(address, width, first, last):
        return address < last and first < address+width

    def stack_access(event):
        return stack-4096 <= event[2] and event[2]+event[3] <= stack+64

    def external_writes(events):
        return [event for event in events if event[0] == 'write' and not stack_access(event)]

    def private_writes(events):
        return [event for event in events if event[0] == 'write'
                and overlaps(event[2], event[3], context, context+48)]

    def compact(events):
        return [(event[2], event[3], event[4]) for event in events]

    def state(bank):
        return machine.words(S[bank], 12)

    def protected():
        check(all(machine.raw(address, 4) == word for address, word in guards.items()),
              'every distinct arena guard remains exact')
        check(all(machine.raw(address, 4) == word for address, word in slack.items()),
              'both protected public backing slack words remain exact')

    def invoke(label, bank, name, status, *args, inert=False, writes=None, **kwargs):
        nonlocal peer_checked
        check(bank in (0, 1), label+' selected bank')
        peer = S[1-bank]
        peer_before = machine.raw(peer-4, 56)
        before = machine.external_bytes()
        steps_before = machine.instruction_steps
        result = machine.call(name, *args, **kwargs)
        check(not any(overlaps(event[2], event[3], peer-4, peer+52)
                      for event in machine.events),
              label+' peer bank read/write is forbidden')
        check(machine.raw(peer-4, 56) == peer_before, label+' complete guarded peer bytes preserved')
        peer_checked += 1
        check(result == status, label+' expected status')
        protected()
        check(machine.call_count <= 512 and machine.instruction_steps <= 5000000
              and machine.instruction_steps-steps_before <= 500000,
              label+' explicit call/campaign instruction budget')
        actual_writes = external_writes(machine.events)
        if status or inert:
            check(not actual_writes and machine.external_bytes() == before,
                  label+' no-store preserves every external byte')
            check(not machine.frame_marks and not machine.frame_steps and not machine.mode_events
                  and not machine.normalization_events and not private_writes(machine.events),
                  label+' no-store has no import/DAG/FP/publication effect')
            if name == 'aud_process_events' and kwargs.get('event_count', 0):
                pointer, amount = kwargs['event_pointer'], kwargs['event_count']
                check(not any(event[0] == 'read' and any(
                              overlaps(event[2], event[3], pointer+12*index+8, pointer+12*index+12)
                              for index in range(amount)) for event in machine.events),
                      label+' rejected list has no raw payload read')
        if writes is not None:
            check(compact(actual_writes) == writes, label+' exact selected external write sequence')
        caller = [event for event in machine.events
                  if overlaps(event[2], event[3], stack+40, stack+52)]
        expected_caller = [(stack+40, 8, kwargs.get('event_pointer', 0)),
                           (stack+48, 4, kwargs.get('event_count', 0))]
        check(compact(caller) == (expected_caller if name == 'aud_process_events' else []),
              label+' exact declared incoming caller slots')
        cases.append({'label': label, 'function': name, 'selected_bank': bank, 'status': result,
                      'caller_mxcsr': machine.entry_mxcsr,
                      'instruction_steps': machine.instruction_steps-steps_before,
                      'frame_count': len(machine.frame_marks), 'external_stores': len(actual_writes),
                      'trace_sha256': trace_digest(machine.events),
                      'peer_guarded_sha256': sha256(peer_before.to_bytes(56, 'little')).hexdigest()})
        return result

    def prepare(bank, capacity=4096):
        expected = [MAGIC, capacity, RATE, FINGERPRINT, 0, *DEFAULT_PARAMS, 0, 0, 0, 0]
        invoke('prepare bank'+str(bank)+' capacity'+str(capacity), bank, 'aud_prepare', 0,
               S[bank], 44, r9=capacity, xmm2=RATE,
               writes=[(S[bank]+4*index, 4, word) for index, word in enumerate(expected)])
        check(state(bank) == expected+[SLACK[bank]], 'literal prepared selected public words')

    def setter(bank, index, word):
        previous = state(bank)
        invoke('setter bank'+str(bank)+' index'+str(index), bank, 'aud_set_param', 0,
               S[bank], index, xmm2=word, writes=[(S[bank]+20+4*index, 4, word)])
        previous[5+index] = word
        check(state(bank) == previous, 'setter preserves selected old quiet/report/header')

    def process(label, bank, length, events=None, *, mode=0x1F80,
                absolute=None, retain=False, semantic_accumulator=None, audio_accumulator=None):
        nonlocal frames_checked, publications
        check(type(length) is int and 0 <= length <= 4096, label+' finite requested frame extent')
        is_event = events is not None
        events = tuple(events or ())
        check(len(events) <= 8, label+' at most eight newly specified event triples')
        if events:
            machine.put_words(E, [word for row in events for word in row])
        previous = state(bank)
        machine.put_words(O, [POISON]*4096)
        machine.entry_mxcsr = mode
        kwargs = {'event_pointer': E, 'event_count': len(events)} if is_event else {}
        invoke(label, bank, 'aud_process_events' if is_event else 'aud_process', 0,
               S[bank], 0, O, length, inert=(length == 0), **kwargs)
        trace = machine.events
        check(len(machine.frame_marks) == len(machine.frame_steps) == length,
              label+' exact requested frame count')
        check(compact([event for event in external_writes(trace)
                       if overlaps(event[2], event[3], O, O+16384)])
              == [(O+4*index, 4, 0) for index in range(length)],
              label+' exact output address/value sequence')
        if length == 0:
            check(state(bank) == previous and machine.words(O, 4096) == [POISON]*4096,
                  label+' zero preserves raw quiet/current parameters/prior report/audio')
            return {'state': previous, 'frames': 0}

        marks = machine.frame_marks
        check(all(0 <= mark < len(trace) for mark in marks)
              and all(first < second for first, second in zip(marks, marks[1:])),
              label+' strictly ordered actual frame trace indices')
        first_prefix = trace[:marks[0]]
        imports = [event for event in first_prefix if event[0] == 'read' and event[2] == S[bank]+16]
        imported = [event for event in first_prefix if event[0] == 'write' and event[2] == context]
        incoming = int(previous[4] != 0)
        check(compact(imports) == [(S[bank]+16, 4, previous[4])]
              and compact(imported) == [(context, 4, incoming)],
              label+' one full selected raw quiet read and canonical private import')
        norm = machine.normalization_events
        check(len(norm) == 1 and norm[0][0] == 'setne' and norm[0][3] == (previous[4] & 255)
              and norm[0][4] == incoming and norm[0][5] == (previous[4] == 0),
              label+' full-word nonzero quiet normalization')
        modes = machine.mode_events
        check(len(modes) == 3 and [event[0] for event in modes] == ['save', 'load', 'load']
              and [event[3] for event in modes] == [mode, FP_MODE, mode],
              label+' complete caller save/configure/restore')
        check(imports[0][5] < norm[0][2] < imported[0][5] < modes[0][1],
              label+' private quiet import before caller FP save')
        preflight = [event for event in first_prefix if event[0] == 'read'
                     and E <= event[2] < E+49152 and event[5] < modes[0][1]]
        check(compact(preflight) == [(E+12*index+offset, 4, row[offset//4])
                                    for index, row in enumerate(events) for offset in (0, 4)]
              and (not preflight or preflight[-1][5] < imports[0][5]),
              label+' complete offset/index preflight before payload/import/FP')

        # One pass builds output/payload indices. No frame rescans the whole trace.
        output_indices, payloads = [], {}
        for index, event in enumerate(trace):
            if event[0] == 'write' and overlaps(event[2], event[3], O, O+16384):
                output_indices.append(index)
            if event[0] == 'read' and E <= event[2] < E+49152:
                check(event[3] == 4 and event[2]+4 <= E+12*len(events),
                      label+' event reads stay within declared raw list')
                if (event[2]-E) % 12 == 8:
                    payloads.setdefault((event[2]-E)//12, []).append((index, event))
        params, cursor, last_output = list(previous[5:7]), 0, -1
        expected_external = []
        semantic = sha256(FRAME_PREFIX)
        audio = sha256(AUDIO_PREFIX)
        retained = []
        observed_first_flags = None
        for frame, (mark, output_index) in enumerate(zip(marks, output_indices)):
            check(last_output < mark <= output_index,
                  label+' one ordered DAG/capture/commit/output interval')
            gap = trace[last_output+1:mark]
            applied = []
            event_indices = []
            while cursor < len(events) and events[cursor][0] == frame:
                _, parameter, word = events[cursor]
                params[parameter] = word
                applied.append((S[bank]+20+4*parameter, 4, word))
                event_indices.append(cursor)
                cursor += 1
            check(compact([event for event in external_writes(gap)]) == applied,
                  label+' ordered event stores before frame')
            for event_index in event_indices:
                seen = payloads.get(event_index, [])
                check(len(seen) == 1 and last_output < seen[0][0] < mark
                      and seen[0][1][3:5] == (4, events[event_index][2]),
                      label+' raw payload read exactly once before its frame')
            body = trace[mark:output_index+1]
            parameter_reads = [event for event in body if event[0] == 'read'
                               and overlaps(event[2], event[3], S[bank], S[bank]+44)]
            check(compact(parameter_reads) == [(S[bank]+20, 4, params[0]), (S[bank]+24, 4, params[1])],
                  label+' per-frame selected raw parameter reads')
            quiet_reads = [event for event in body if event[0] == 'read' and event[2] == context]
            check(compact(quiet_reads) == [(context, 4, incoming)],
                  label+' actual private incoming quiet read once')
            check(quiet_reads[0] == body[0] and quiet_reads[0][5] == machine.frame_steps[frame],
                  label+' declared frame mark/step binds the actual incoming load')
            dag = [incoming, *params, 1, 0]
            report = [1+2*incoming, *params, 0]
            expected_private = ([(context+4+4*index, 4, word) for index, word in enumerate(dag)]
                                + [(context+32+4*index, 4, word) for index, word in enumerate(report)]
                                + [(context, 4, 1)])
            actual_private = private_writes(body)
            check(compact(actual_private) == expected_private,
                  label+' all five DAG words then four captures then quiet commit')
            if frame == 0:
                observed_first_flags = actual_private[5][4]
            check(body[-1][0] == 'write' and body[-1][2:5] == (O+4*frame, 4, 0)
                  and actual_private[-1][5] < body[-1][5]
                  and all(event[7] == FP_MODE for event in body),
                  label+' deferred commit before positive-zero audio under configured mode')
            if absolute is not None:
                absolute_frame = absolute+frame
                check(tuple(params) == timeline_parameters(absolute_frame)
                      and report == [1 if absolute_frame == 0 else 3, *timeline_parameters(absolute_frame), 0],
                      label+' independent piecewise large-timeline literals')
            packed = struct.pack('<14I', quiet_reads[0][4], *[event[4] for event in parameter_reads],
                                 *[event[4] for event in actual_private[:5]],
                                 *[event[4] for event in actual_private[5:9]], actual_private[9][4], body[-1][4])
            semantic.update(packed)
            audio.update(struct.pack('<I', body[-1][4]))
            if semantic_accumulator is not None:
                semantic_accumulator.update(packed)
            if audio_accumulator is not None:
                audio_accumulator.update(struct.pack('<I', body[-1][4]))
            if retain and (frame == 0 or frame == length-1
                           or (absolute is not None and absolute+frame in BOUNDARIES)):
                retained.append({'frame': frame, 'absolute_frame': None if absolute is None else absolute+frame,
                    'frame_step': machine.frame_steps[frame], 'incoming_quiet_word': quiet_reads[0][4],
                    'parameter_words': [event[4] for event in parameter_reads],
                    'dag_words': [event[4] for event in actual_private[:5]],
                    'dag_sites': [event[1] for event in actual_private[:5]],
                    'report_words': [event[4] for event in actual_private[5:9]],
                    'capture_sites': [event[1] for event in actual_private[5:9]],
                    'committed_quiet_word': actual_private[9][4], 'quiet_commit_site': actual_private[9][1],
                    'audio_word': body[-1][4], 'audio_site': body[-1][1]})
            expected_external.extend(applied)
            expected_external.append((O+4*frame, 4, 0))
            incoming, last_output = 1, output_index
            frames_checked += 1
        check(cursor == len(events) and set(payloads) == set(range(len(events))),
              label+' every declared event payload consumed and no other payload')
        expected_external += [(S[bank]+16, 4, 1)]+[(S[bank]+28+4*index, 4, word)
                                                   for index, word in enumerate(report)]
        actual_external = external_writes(trace)
        check(compact(actual_external) == expected_external,
              label+' exact event/audio then selected final quiet/report publication')
        publication = actual_external[-5:]
        check(trace[last_output][5] < modes[-1][1] < publication[0][5]
              and all(event[7] == mode for event in publication),
              label+' final audio then caller restore then five selected publication stores')
        check(state(bank) == previous[:4]+[1]+params+report+[SLACK[bank]],
              label+' complete selected public state matches independent final words')
        check(machine.words(O, 4096) == [0]*length+[POISON]*(4096-length),
              label+' exact audio words and full poisoned tail')
        publications += 1
        for row in retained:
            boundaries.append({'case': label, 'selected_bank': bank, **row})
        cases[-1].update(semantic_sha256=semantic.hexdigest(), audio_sha256=audio.hexdigest(),
                         final_selected_words=state(bank))
        return {'state': state(bank), 'frames': length, 'semantic_sha256': semantic.hexdigest(),
                'audio_sha256': audio.hexdigest(), 'first_flags': observed_first_flags}

    # Prefix first: semantic controls must fail here before expensive long calls.
    prepare(0, 64)
    prepare(1, 64)
    peer_seed = state(1)
    peer_seed[4] = 1  # A forbidden final store of1 to peer quiet is a same-value store.
    machine.put_words(S[1], peer_seed)
    process('event64 prefix selected A peer already true', 0, 64, TIMELINE[:3],
            mode=CALLER_MODES[0], absolute=0, retain=True)
    process('ordinary64 selected B incoming true', 1, 64, mode=CALLER_MODES[1], retain=True)
    for bank, api in ((0, 'aud_process'), (1, 'aud_process_events')):
        machine.put_words(O, [POISON]*4096)
        kwargs = {'event_pointer': E, 'event_count': 0} if api.endswith('_events') else {}
        invoke('prepared64 rejects65 '+api, bank, api, 2, S[bank], 0, O, 65, **kwargs)

    prepare(0)
    whole = process('whole4096 eight-event literal timeline', 0, 4096, TIMELINE,
                    mode=CALLER_MODES[2], absolute=0, retain=True)
    check(whole['state'][4:11] == [1, 0xFF812345, 0xFF800000, 3, 0xFF812345, 0xFF800000, 0],
          'literal complete whole4096 public result')
    prepare(1)
    process('ordinary4096 selected B', 1, 4096, mode=CALLER_MODES[3], retain=True)
    prepare(1)
    combined_semantic, combined_audio = sha256(FRAME_PREFIX), sha256(AUDIO_PREFIX)
    for chunk in range(64):
        offset = 64*chunk
        local = [(frame-offset, parameter, word) for frame, parameter, word in TIMELINE
                 if offset <= frame < offset+64]
        result = process('chunk64 '+str(chunk), 1, 64, local, mode=CALLER_MODES[chunk % 4],
                         absolute=offset, retain=chunk in (0, 1, 31, 32, 63),
                         semantic_accumulator=combined_semantic, audio_accumulator=combined_audio)
        check(result['state'][7:11] == chunk_report(chunk), 'independent chunk-end report '+str(chunk))
        chunk_ends.append({'chunk': chunk, 'parameter_words': result['state'][5:7],
                           'report_words': result['state'][7:11]})
        if chunk in (0, 31, 63):
            process('inert zero after chunk '+str(chunk), 1, 0, [], mode=CALLER_MODES[chunk % 4])
    check(state(1)[:11] == whole['state'][:11]
          and combined_semantic.hexdigest() == whole['semantic_sha256']
          and combined_audio.hexdigest() == whole['audio_sha256'],
          'whole4096 versus64rebased chunks complete frame/state equivalence')

    # Five small selected-bank first reports remain visible, unlike long-call endpoints.
    for index, (raw, flags) in enumerate(zip(RAW_QUIET, FIRST_FLAGS)):
        bank = index % 2
        prepare(bank)
        seeded = state(bank)
        seeded[4], seeded[7:11] = raw, [0x12345678, 0x87654321, 0x80000000, 0x13579BDF]
        machine.put_words(S[bank], seeded)
        process('raw quiet inert zero '+hex(raw), bank, 0, [])
        result = process('raw quiet one-frame first report '+hex(raw), bank, 1, [], retain=True)
        check(result['state'][7] == flags, 'five explicit selected raw quiet first-flag literals')
        raw_bool_rows.append({'selected_bank': bank, 'raw_quiet': raw,
                              'first_flags': result['state'][7], 'final_quiet': result['state'][4]})

    for bank in (0, 1):
        prepare(bank)
        for label, last in (('late offset4096', (4096, 1, 0xFF800000)),
                            ('late descending4094', (4094, 1, 0xFF800000)),
                            ('late parameter2', (4095, 2, 0xFF800000))):
            bad = TIMELINE[:-1]+(last,)
            machine.put_words(E, [word for row in bad for word in row])
            seeded = state(bank)
            seeded[4], seeded[7:11] = 0x80000000, [0x12345678, 0x87654321, 0x80000000, 0x13579BDF]
            machine.put_words(S[bank], seeded)
            machine.put_words(O, [POISON]*4096)
            invoke(label+' bank'+str(bank), bank, 'aud_process_events', 4,
                   S[bank], 0, O, 4096, event_pointer=E, event_count=8)
            check(not any(event[0] == 'read' and any(
                          overlaps(event[2], event[3], E+12*index+8, E+12*index+12)
                          for index in range(8)) for event in machine.events),
                  label+' complete late-invalid preflight before any raw payload')
        invoke('zero with event bank'+str(bank), bank, 'aud_process_events', 4,
               S[bank], 0, O, 0, event_pointer=E, event_count=1)
        for api in ('aud_process', 'aud_process_events'):
            kwargs = {'event_pointer': E, 'event_count': 0} if api.endswith('_events') else {}
            invoke('hard4097 bank'+str(bank)+' '+api, bank, api, 2,
                   S[bank], 0, O, 4097, **kwargs)

    def retain_lifecycle(step, bank):
        lifecycle.append({'step': step, 'selected_bank': bank,
                          'state0_words': state(0), 'state1_words': state(1)})

    # Contract's alternating16 requests; setup writes outside calls are explicit above.
    prepare(0); retain_lifecycle(1, 0)
    prepare(1); retain_lifecycle(2, 1)
    setter(0, 0, 0x7F812345); retain_lifecycle(3, 0)
    setter(1, 1, 0xFFC54321); retain_lifecycle(4, 1)
    process('lifecycle5 A event', 0, 1, [(0, 1, 1)], retain=True); retain_lifecycle(5, 0)
    check(state(0)[7:11] == [1, 0x7F812345, 1, 0], 'lifecycle A first current-event report')
    process('lifecycle6 B ordinary', 1, 1); retain_lifecycle(6, 1)
    previous = state(0)
    invoke('lifecycle7 reset A', 0, 'aud_reset', 0, S[0],
           writes=[(S[0]+16, 4, 0)]+[(S[0]+28+4*index, 4, 0) for index in range(4)])
    check(state(0) == previous[:4]+[0]+previous[5:7]+[0]*4+[SLACK[0]],
          'lifecycle reset clears selected quiet/report and preserves raw parameters')
    retain_lifecycle(7, 0)
    process('lifecycle8 B remains quiet true', 1, 1); retain_lifecycle(8, 1)
    check(state(1)[7:11] == [3, 0x3F800000, 0xFFC54321, 0], 'peer reset did not reset B')
    process('lifecycle9 A zero', 0, 0, []); retain_lifecycle(9, 0)
    previous = state(1)
    invoke('lifecycle10 release B', 1, 'aud_release', 0, S[1], writes=[(S[1], 4, 0)])
    check(state(1) == [0]+previous[1:], 'lifecycle release changes selected magic only')
    retain_lifecycle(10, 1)
    process('lifecycle11 A after peer release', 0, 1); retain_lifecycle(11, 0)
    check(state(0)[7:11] == [1, 0x7F812345, 1, 0], 'selected reset restores first flags1')
    machine.put_words(O, [POISON]*4096)
    invoke('lifecycle12 released B refuses', 1, 'aud_process', 1, S[1], 0, O, 1)
    retain_lifecycle(12, 1)
    process('lifecycle13 A remains valid', 0, 1); retain_lifecycle(13, 0)
    check(state(0)[7:11] == [3, 0x7F812345, 1, 0], 'peer release/refusal preserves A live report')
    prepare(1); retain_lifecycle(14, 1)
    process('lifecycle15 A zero', 0, 0); retain_lifecycle(15, 0)
    process('lifecycle16 B newly prepared', 1, 1); retain_lifecycle(16, 1)
    check(state(1)[7:11] == [1, *DEFAULT_PARAMS, 0], 'reprepared B first report uses defaults and incoming false')

    check(len(chunk_ends) == 64 and len(lifecycle) == 16 and len(raw_bool_rows) == 5,
          'complete source-declared compact evidence inventory')
    check(machine.call_count-call_start == len(cases) == 123
          and frames_checked == 12427 and publications == 79 and peer_checked == 123,
          'exact source-declared finite call/frame/publication inventory')
    return {'schema': 1, 'source_sha256': SOURCE_SHA256, 'literal_contract_sha256': CONTRACT_SHA256,
            'scope': 'finite decoded Incoming64/4096 and two-bank observations; no native execution',
            'case_count': len(cases), 'assertion_count': assertions,
            'raw_instruction_steps': machine.instruction_steps-step_start,
            'call_counter_start': call_start, 'call_counter_end': machine.call_count,
            'instruction_counter_start': step_start, 'instruction_counter_end': machine.instruction_steps,
            'unique_instruction_sites': len(machine.visited),
            'capture_before_commit_frames': frames_checked, 'ordered_publication_calls': publications,
            'peer_checked_calls': peer_checked, 'caller_modes': list(CALLER_MODES),
            'max_positive_frames': 4096, 'max_positive_event_count': 8,
            'state_banks': list(BANKS), 'public_bytes_per_bank': 44, 'backing_bytes_per_bank': 48,
            'output_words': 4096, 'guard_words': len(guards), 'protected_slack_words': slack,
            'trace_digest_format': 'MQ-C073-trace-v1/ASCII-JSON-eight-field-row/newline',
            'semantic_digest_format': 'MQ-C073-semantic-frame-v1/14-little-endian-u32-per-frame',
            'whole4096_semantic_sha256': whole['semantic_sha256'],
            'chunk4096_semantic_sha256': combined_semantic.hexdigest(),
            'whole4096_audio_sha256': whole['audio_sha256'], 'chunk4096_audio_sha256': combined_audio.hexdigest(),
            'actual_boundary_frames': boundaries, 'actual_chunk_end_reports': chunk_ends,
            'actual_raw_bool_rows': raw_bool_rows, 'actual_alternating_lifecycle': lifecycle,
            'cases': cases, 'prerequisite_site_coverage_not_recredited': True,
            'native_execution': False, 'runtime_evidence': False, 'full_legacy18_cell_authority': False}
