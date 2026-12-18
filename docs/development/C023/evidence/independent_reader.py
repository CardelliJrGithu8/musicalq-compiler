"""Independent C023 retained-byte reader. No native calls or producer imports."""
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parents[4]
SHAPES = ((1, 1), (256, 1), (256, 8), (256, 64), (256, 256), (4096, 4096))
NAMES = ('poly-O0', 'poly-O3', 'gain-O3')
COMPARISONS = ('candidate', 'legacy-aa', 'candidate-aa')
INPUT = (0xbf800000, 0xbf400000, 0xbf000000, 0xbe800000,
         0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000)
HALF = (0xbf000000, 0xbec00000, 0xbe800000, 0xbe000000,
        0x3e000000, 0x3e800000, 0x3ec00000, 0x3f000000)
THREE_QUARTERS = (0xbf400000, 0xbf100000, 0xbec00000, 0xbe400000,
                  0x3e400000, 0x3ec00000, 0x3f100000, 0x3f400000)
DLL_SHA = {
    (0, 0): '27e0958b7802b1aad9295d8c560f8e3da7701ea6d62419b756e53a24f689208b',
    (0, 1): 'd8b59fb235308c5c7a15f61387cdf78121685c69ccfd71a76daa14bab245f5ba',
    (1, 0): '1718cb780daa63a0b783329cc1e84dfa7b9dd48d82982bec67abe261c736f26c',
    (1, 1): '8976adc4bf7b425c1dd15f2498f7ccb177e615d7b5a95bd28cd9af5e4685b101',
    (2, 0): '967cc8a7817ef009feb741612b20ec72af483d8455ca877904be7112eec3dc8a',
    (2, 1): '967cc8a7817ef009feb741612b20ec72af483d8455ca877904be7112eec3dc8a',
}


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        need(key not in out, 'duplicate JSON key: ' + key)
        out[key] = value
    return out


def parse_json(data):
    return json.loads(data, object_pairs_hook=unique_object)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fnv(data):
    value = 0xcbf29ce484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return f'{value:016x}'


def integer(value, low=0):
    need(type(value) is int and value >= low, 'invalid integral record')
    return value


def address(value):
    need(isinstance(value, str) and len(value) == 18 and value.startswith('0x'), 'invalid address')
    return integer(int(value, 16))


def raw_words(data):
    need(len(data) % 4 == 0, 'unaligned word file')
    return tuple(item[0] for item in struct.iter_unpack('<I', data))


def packed(values):
    return b''.join(struct.pack('<I', value) for value in values)


class Evidence:
    def __init__(self):
        self.identities = {}

    def read(self, path, expected_sha=None, confined=None, external_tool=False):
        path = Path(path)
        if not path.is_absolute():
            path = ROOT / path
        path = path.resolve()
        need(path.is_relative_to(ROOT) or external_tool and expected_sha is not None,
             'file escapes compiler workspace')
        if confined is not None:
            need(path.is_relative_to(Path(confined).resolve()), 'file escapes declared run')
        data = path.read_bytes()
        digest = sha(data)
        if expected_sha is not None:
            need(digest == expected_sha, 'SHA mismatch: ' + str(path))
        key = path.relative_to(ROOT).as_posix() if path.is_relative_to(ROOT) else path.as_posix()
        self.identities[key] = digest
        return data

    def record(self, record, run):
        data = self.read(record['path'], confined=run)
        need(len(data) == integer(record['bytes']), 'recorded file size differs')
        need(fnv(data) == record['fnv1a64'], 'raw FNV identity differs')
        return data


def pe_exports(data):
    need(data[:2] == b'MZ' and len(data) >= 64, 'not a DOS/PE image')
    offset = struct.unpack_from('<I', data, 60)[0]
    need(data[offset:offset+4] == b'PE\0\0', 'missing PE signature')
    machine, count, _, _, _, optional_size, _ = struct.unpack_from('<HHIIIHH', data, offset+4)
    need(machine == 0x8664 and 0 < count < 100, 'unexpected PE machine/sections')
    optional = offset+24
    need(struct.unpack_from('<H', data, optional)[0] == 0x20b and optional_size >= 120, 'not PE32+')
    exports_rva, exports_size = struct.unpack_from('<II', data, optional+112)
    sections = []
    for index in range(count):
        entry = optional+optional_size+40*index
        virtual_size, virtual_rva, raw_size, raw_offset = struct.unpack_from('<IIII', data, entry+8)
        need(raw_offset+raw_size <= len(data), 'section extends outside file')
        sections.append((virtual_rva, virtual_size, raw_offset, raw_size))

    def at(rva, length):
        candidates = [raw+(rva-base) for base, _, raw, size in sections
                      if base <= rva and rva-base+length <= size]
        need(len(candidates) == 1, 'RVA outside/ambiguous raw section')
        return candidates[0]

    def cstring(rva):
        start = at(rva, 1)
        end = data.find(b'\0', start, min(len(data), start+256))
        need(end > start, 'invalid export name')
        return data[start:end].decode('ascii')

    entry = at(exports_rva, 40)
    _, _, _, _, _, _, function_count, name_count, functions, names, ordinals = struct.unpack_from('<IIHHIIIIIII', data, entry)
    need(name_count == function_count == 3, 'unexpected export population')
    result = {}
    for index in range(name_count):
        name = cstring(struct.unpack_from('<I', data, at(names+4*index, 4))[0])
        ordinal = struct.unpack_from('<H', data, at(ordinals+2*index, 2))[0]
        need(ordinal < function_count and name not in result, 'invalid export ordinal/name')
        rva = struct.unpack_from('<I', data, at(functions+4*ordinal, 4))[0]
        need(not exports_rva <= rva < exports_rva+exports_size, 'forwarded export')
        at(rva, 1)
        result[name] = rva
    need(set(result) == {'mq_tick_v1', 'mq_process_v1', 'mq_query_v1'}, 'wrong export names')
    return result


def descriptor(data, workload):
    values = raw_words(data)
    need(len(values) >= 23, 'descriptor truncated')
    magic, size, major, minor, context, states, parameters, frames, events, mode, has_input, p1, p2, identity_bytes, z1, z2 = values[:16]
    need((magic, size, major, minor, frames, events, mode, p1, p2, z1, z2) ==
         (0x3143514d, len(data), 1, 0, 4096, 1024, 0x9fc0, 1, 1, 0, 0), 'descriptor header changed')
    need(identity_bytes == len(data)-64, 'descriptor identity extent')
    version, input_id, nodes, state_id, parameter_id, writes, output = values[16:23]
    need((has_input, states, parameters, nodes) == ((1, 0, 1, 3) if workload == 2 else (0, 64, 37, 2049)), 'workload shape differs')
    need((input_id, state_id, parameter_id) == (has_input, states, parameters), 'identity header differs')
    need(context == nodes+states+2 and output < nodes, 'context/output differs')
    width = 4 if version >= 2 else 3
    need(version in (1, 2, 3), 'identity version invalid')
    rows = [values[23+width*i:23+width*(i+1)] for i in range(nodes)]
    cursor = 23+width*nodes
    types = values[cursor:cursor+states] if version == 3 else (0,)*states
    cursor += states if version == 3 else 0
    initial_state = values[cursor:cursor+states]
    cursor += states
    initial_parameters = values[cursor:cursor+parameters]
    cursor += parameters
    need(cursor+2*writes == len(values), 'identity trailing extent')
    selected = [i for i, row in enumerate(rows) if row[0] == 9 and
                rows[row[1]][0] == 3 and rows[row[2]][0] == 2]
    need(selected == ([] if workload == 2 else [169+256*i for i in range(8)]), 'exact direct matcher attribution')
    need(all(kind in (0, 1, 2) for kind in types), 'invalid persistent type')
    return dict(context=context, states=states, parameters=parameters, types=types,
                initial_state=initial_state, initial_parameters=initial_parameters)


def schedule(run):
    need(run in (0, 1, 2), 'invalid run index')
    state = (0xc023d00d ^ ((run*0x9e3779b9) & 0xffffffff)) & 0xffffffff

    def permute(size):
        nonlocal state
        items = list(range(size))
        for tail in range(size-1, 0, -1):
            state = (1664525*state+1013904223) & 0xffffffff
            other = state % (tail+1)
            items[tail], items[other] = items[other], items[tail]
        return items

    tasks = []
    for turn in range(2):
        for position, case in enumerate(permute(18)):
            for cmp_position, comparison in enumerate(permute(3)):
                tasks.append(dict(round=turn, case=case, case_order=position,
                                  comparison=comparison, comparison_order=cmp_position,
                                  pair_order=permute(12)))
    return tasks


def median(items):
    ordered = sorted(Fraction(value) for value in items)
    need(bool(ordered), 'empty stratum')
    return (ordered[(len(ordered)-1)//2]+ordered[len(ordered)//2])/2


def rational(value):
    return dict(numerator=value.numerator, denominator=value.denominator)


def classification(rows, frequency, empty_p95, gain):
    need(len(rows) == 72, 'wrong cell paired population')
    floor = max(Fraction(frequency, 10000), 32*max(1, empty_p95))
    clock = all(item[arm]['measurement']['batch_ticks'] > 0 for item in rows for arm in ('a', 'b'))
    ratios, strata = {}, []
    for comparison in range(3):
        for turn in range(2):
            for first in ('a', 'b'):
                values = [item for item in rows if (item['comparison'], item['round'], item['first']) == (comparison, turn, first)]
                need(len(values) == 6, 'unbalanced round/order stratum')
                a = [item['a']['measurement']['batch_ticks'] for item in values]
                b = [item['b']['measurement']['batch_ticks'] for item in values]
                admitted = min(median(a), median(b)) >= floor and min(a+b) > 0
                clock &= admitted
                ratio = median(Fraction(y, x) for x, y in zip(a, b)) if min(a) > 0 else None
                ratios[comparison, turn, first] = ratio
                strata.append(dict(comparison=COMPARISONS[comparison], round=turn, first=first,
                                   a_median_ticks=rational(median(a)), b_median_ticks=rational(median(b)),
                                   floor_pass=admitted, b_over_a=None if ratio is None else rational(ratio)))
    controls = [abs(value-1) for (comparison, _, _), value in ratios.items() if comparison and value is not None]
    bias = max(controls, default=Fraction(1))
    aa = len(controls) == 8 and bias <= Fraction(3, 100)
    candidates = [value for (comparison, _, _), value in ratios.items() if comparison == 0]
    gain_ok = not gain or all(value is not None and abs(value-1) <= Fraction(3, 100) for value in candidates)
    valid = clock and aa and gain_ok
    status = 'INCONCLUSIVE_INSTRUMENT'
    if valid:
        status = 'BENEFIT' if all(value < min(Fraction(95, 100), 1-2*bias) for value in candidates) else (
                 'REGRESSION' if all(value > max(Fraction(105, 100), 1+2*bias) for value in candidates) else 'NO_CLEAR_DIRECTION')
    return dict(status=status, clock_pass=clock, AA_pass=aa, Gain_unchanged_pass=gain_ok,
                control_bias=rational(bias), floor_ticks=rational(Fraction(floor)), strata=strata)


def read_worker(path, evidence, prepared=False):
    path = Path(path).resolve()
    home = path.parent
    raw = parse_json(evidence.read(path))
    run = integer(raw['run_index'])
    need(run < 3 and raw['schema'] == 1 and raw['decision'] == 'C023', 'worker header')
    need(raw['phase'] in ('verify', 'measure'), 'worker phase')
    need(raw['status'] == ('C023_PREPARED_VERIFY_PASS' if prepared else
         'C023_VERIFY_WORKER_PASS' if raw['phase'] == 'verify' else 'C023_MEASURE_WORKER_PASS'), 'worker status')
    need(raw['sample_rate_hz'] == 48000 and raw['horizon_frames_per_arm'] == {'poly': 16384, 'gain': 1048576}, 'workload horizons/rate')
    need(raw['case_count'] == len(raw['cases']) == 18 and len(raw['modules']) == 3, 'worker populations')
    need(raw['preflight_contexts_per_case'] == 4 and raw['preflight_source_frames'] == 25952256, 'preflight budget')
    need((raw['rounds'], raw['pairs_per_comparison_round'], raw['warmup_pairs_per_comparison_round']) == (2, 12, 4), 'sampling budget')
    need(raw['construction_direction'] == ('reverse' if run == 1 else 'forward'), 'construction direction')
    need(raw['schedule'] == schedule(run), 'seeded schedule differs')
    need(parse_json(evidence.read(home/'schedule.json')) == raw['schedule'], 'retained schedule differs')
    affinity = raw['affinity']
    process_mask, system_mask, original_mask = (address(affinity[key]) for key in ('process_mask', 'system_mask', 'original_mask'))
    need(affinity['cpu'] == raw['cpu_prepared'] == 2 and affinity['group'] == 0 and address(affinity['mask']) == 4, 'affinity CPU/group')
    need(process_mask & 4 and process_mask & ~system_mask == 0 and original_mask != 0, 'invalid allowed/original mask')
    need(affinity['restored_mask'] is None if prepared else affinity['restored_mask'] == affinity['original_mask'], 'affinity restoration')
    modules, witnesses = [], []
    for workload, item in enumerate(raw['modules']):
        need(item['id'] == workload and item['name'] == NAMES[workload], 'workload id/name')
        need(item['optimization'] == (0 if workload == 0 else 3), 'workload optimization')
        need(item['literal_policy'] == ('legacy' if workload == 2 else 'interned'), 'literal policy')
        source = evidence.record(item['source'], home)
        source_path = ROOT/('examples/gain.aud' if workload == 2 else 'docs/development/C013/poly.aud')
        need(source == evidence.read(source_path), 'retained source differs')
        desc = evidence.record(item['descriptor'], home)
        info = descriptor(desc, workload)
        need((item['context_words'], item['state_words'], item['parameter_words']) ==
             (info['context'], info['states'], info['parameters']), 'workload descriptor counts')
        initial = list(info['initial_parameters'])
        if workload != 2:
            velocities = (0x3e800000, 0x3ea00000, 0x3ec00000, 0x3ee00000,
                          0x3f000000, 0x3f100000, 0x3f200000, 0x3f300000)
            for voice in range(8):
                pitch = struct.unpack('<I', struct.pack('<f', 220+55*voice))[0]
                initial[4*voice:4*voice+4] = [0x3f800000, 0, pitch, velocities[voice]]
        need(raw_words(evidence.record(item['initial_parameters'], home)) == tuple(initial), 'active initial parameters differ')
        need(item['module_load_order'] == ([1, 0] if run == 1 else [0, 1]), 'module policy load order')
        need(len(item['modules']) == 2, 'module policy population')
        for policy, image in enumerate(item['modules']):
            data = evidence.read(image['dll'], DLL_SHA[workload, policy])
            need(fnv(data) == image['dll_fnv1a64'], 'loaded DLL fingerprint')
            need(evidence.read(Path(image['dll']).with_suffix('.descriptor.bin')) == desc, 'accepted descriptor sidecar differs')
            exports = pe_exports(data)
            base = address(image['module_base'])
            need(base != 0 and base % 65536 == 0, 'invalid PE module base')
            for field, symbol in (('tick', 'mq_tick_v1'), ('process', 'mq_process_v1'), ('query', 'mq_query_v1')):
                need(address(image[field+'_rva']) == exports[symbol] and
                     address(image[field+'_pointer']) == base+exports[symbol], 'actual PE export binding')
        if workload == 2:
            need(item['modules'][0]['dll'] == item['modules'][1]['dll'] and
                 item['modules'][0]['process_pointer'] == item['modules'][1]['process_pointer'], 'Gain label changed code')
            need(evidence.record(item['no_eligible_ir']['legacy'], home) ==
                 evidence.record(item['no_eligible_ir']['first_frame'], home), 'Gain full policy IR differs')
        else:
            need(item['no_eligible_ir'] is None, 'unexpected Poly no-eligible witness')
        modules.append(dict(info=info, initial=tuple(initial), raw=item))

    construction = raw['construction']
    expected_order = [(w, s) for w in (range(2, -1, -1) if run == 1 else range(3))
                      for s in (range(3, -1, -1) if run == 1 else range(4))]
    need(len(construction) == 12, 'context construction count')
    allocations, storage = {}, []
    for index, (item, (workload, slot)) in enumerate(zip(construction, expected_order)):
        need((item['index'], item['workload'], item['slot']) == (index, workload, slot), 'context construction order')
        need(item['policy'] == ('legacy' if slot < 2 else 'first-frame'), 'context policy mapping')
        context, parameters = address(item['context_pointer']), address(item['parameter_pointer'])
        need(context and parameters and context % 4 == parameters % 4 == 0, 'context/parameter alignment')
        allocations[workload, slot] = context, parameters
        info = modules[workload]['info']
        storage.extend([(context, context+4*info['context']), (parameters, parameters+4*info['parameters'])])
    need(all(right <= other_left or other_right <= left for i, (left, right) in enumerate(storage)
             for other_left, other_right in storage[i+1:]), 'live mutable context/parameter allocations overlap')

    for case, item in enumerate(raw['cases']):
        workload, shape = divmod(case, 6)
        frames, stride = SHAPES[shape]
        horizon = 1048576 if workload == 2 else 16384
        callbacks = horizon//frames
        info, initial = modules[workload]['info'], modules[workload]['initial']
        need((item['id'], item['workload'], item['name'], item['frames'], item['stride'], item['horizon_frames'], item['callbacks']) ==
             (case, workload, NAMES[workload], frames, stride, horizon, callbacks), 'exact case matrix')
        high, low, parameter = (0x3f400000, 0x3f000000, 0) if workload == 2 else (0x43a50000, 0x435c0000, 2)
        events = [[offset, parameter, high if index % 2 == 0 else low]
                  for index, offset in enumerate(range(stride, frames, stride))]
        need(item['events'] == events and item['intervals_per_callback'] == frames//stride, 'event envelope/positive intervals')
        input_data = evidence.record(item['input'], home)
        need(input_data == (packed(INPUT[i % 8] for i in range(frames)) if workload == 2 else b''), 'complete input words')
        output = evidence.record(item['reference_output'], home)
        states = evidence.record(item['reference_states'], home)
        parameters = evidence.record(item['reference_parameters'], home)
        need((len(output), len(states), len(parameters)) ==
             (4*horizon, 4*callbacks*info['states'], 4*callbacks*info['parameters']), 'full reference extents')
        output_words = raw_words(output)
        need(all(word & 0x7f800000 != 0x7f800000 for word in output_words) and
             any(word & 0x7fffffff != 0 for word in output_words), 'reference output nonfinite/silent')
        state_words = raw_words(states)
        for index, word in enumerate(state_words):
            kind = info['types'][index % info['states']]
            need(kind != 0 or word & 0x7f800000 != 0x7f800000, 'nonfinite F32 persistent reference')
            need(kind != 2 or word in (0, 1), 'invalid Bool persistent word')
        final_parameters = list(initial)
        if events:
            final_parameters[parameter] = events[-1][2]
        need(parameters == packed(final_parameters)*callbacks, 'complete callback parameter history')
        if workload == 2:
            def callback_bytes(start_gain):
                event_index, gain, out = 0, start_gain, []
                for frame in range(frames):
                    if event_index < len(events) and frame == events[event_index][0]:
                        gain = events[event_index][2]
                        event_index += 1
                    out.append((HALF if gain == low else THREE_QUARTERS)[frame % 8])
                return packed(out)
            expected = callback_bytes(initial[0])+callback_bytes(final_parameters[0])*(callbacks-1)
            need(output == expected and not states, 'independent Gain full-horizon dyadic oracle')
        witnesses.append(dict(output=fnv(output[-4*frames:]), state=fnv(states[-4*info['states']:] if info['states'] else b''),
                              parameters=fnv(packed(final_parameters)), allocations=allocations, workload=workload,
                              input=input_data, frames=frames))

    if prepared:
        need(raw['timed_pairs'] == raw['warmup_pairs'] == 0, 'prepared worker has timings')
    elif raw['phase'] == 'verify':
        need(raw['pair_count'] == raw['warmup_pair_count'] == raw['timed_source_frames'] == raw['warmup_source_frames'] == raw['qpc_frequency_hz'] == 0,
             'verify phase contains timing work')
        need(raw['empty_clock_records'] == raw['samples'] == [] and raw['gate'] is None and raw['post_go_elapsed_seconds'] is None, 'verify phase gate/timer data')
    return raw, witnesses


def read_measurement(raw, witnesses):
    need(raw['pair_count'] == len(raw['samples']) == 1296 and raw['warmup_pair_count'] == 432, 'measured pair budget')
    need((raw['timed_source_frames'], raw['warmup_source_frames']) == (934281216, 311427072), 'measured frame budget')
    need(0 <= raw['post_go_elapsed_seconds'] <= 300, 'post-go worker wall bound')
    frequency = integer(raw['qpc_frequency_hz'], 1)
    empty = raw['empty_clock_records']
    need(len(empty) == 1024, 'empty-clock population')
    last = -1

    def interval(item):
        nonlocal last
        start, end, counts = (integer(item[key]) for key in ('start_tick', 'end_tick', 'batch_ticks'))
        need(item['start_cpu'] == item['end_cpu'] == 2 and start >= last and end >= start and counts == end-start, 'QPC chronology/count/CPU')
        last = end

    for item in empty:
        interval(item)
    p95 = sorted(item['batch_ticks'] for item in empty)[972]
    expected = []
    for task in schedule(raw['run_index']):
        for position, pair in enumerate(task['pair_order']):
            expected.append({key: value for key, value in task.items() if key != 'pair_order'} |
                            dict(pair=pair, pair_order=position))
    audio_addresses = {}
    for sequence, (row, wanted) in enumerate(zip(raw['samples'], expected)):
        need(row['sequence'] == sequence and all(row[key] == value for key, value in wanted.items()), 'actual randomized pair chronology')
        first = 'a' if (row['pair']+row['round']) % 2 == 0 else 'b'
        need(row['first'] == first and row['comparison_name'] == COMPARISONS[row['comparison']], 'first arm/comparison label')
        turn = row['round']
        slots = ((turn, 3-turn), (turn, 1-turn), (2+turn, 3-turn))[row['comparison']]
        witness = witnesses[row['case']]
        for arm, slot in zip(('a', 'b'), slots):
            item = row[arm]
            need(item['slot'] == slot and (address(item['context_pointer']), address(item['parameter_pointer'])) ==
                 witness['allocations'][witness['workload'], slot], 'timed context role/address')
            for key, expected_hash in (('final_output_fnv1a64', witness['output']), ('final_state_fnv1a64', witness['state']),
                                       ('final_parameters_fnv1a64', witness['parameters'])):
                need(item[key] == expected_hash, 'timed final witness differs')
            pointers = tuple(address(item[key]) for key in ('input_pointer', 'input_slice_pointer', 'output_pointer'))
            need(pointers[2] > 0 and pointers[2] % 4 == 0, 'audio output address')
            need(pointers[0] == (pointers[1] if witness['workload'] == 2 else 0), 'generator/input pointer classification')
            if witness['workload'] == 2:
                need(pointers[0] > 0 and pointers[0] % 4 == 0 and
                     (pointers[0]+4*witness['frames'] <= pointers[2] or pointers[2]+4*witness['frames'] <= pointers[0]), 'Gain input/output overlap')
            need(row['case'] not in audio_addresses or audio_addresses[row['case']] == pointers, 'shared audio storage changed')
            audio_addresses[row['case']] = pointers
        for arm in (first, 'b' if first == 'a' else 'a'):
            interval(row[arm]['measurement'])
    cells = []
    for case, info in enumerate(raw['cases']):
        result = classification([row for row in raw['samples'] if row['case'] == case], frequency, p95, case >= 12)
        cells.append(dict(case=case, name=info['name'], frames=info['frames'], stride=info['stride'], **result))
    for cell in cells[:12]:
        if cells[12+cell['case'] % 6]['status'] == 'INCONCLUSIVE_INSTRUMENT':
            cell['own_status'] = cell['status']
            cell['status'] = 'INCONCLUSIVE_GAIN_SCREEN'
    return dict(run_index=raw['run_index'], empty_clock_p95_ticks=p95, cells=cells)


def quiet_decision(report):
    need(report['schema'] == 1 and report['decision'] == 'C023' and report['cpu'] == 2, 'quiet report header')
    paths = [r'\Processor(_Total)\% Processor Time', r'\Processor(2)\% Processor Time']
    good = report.get('active_processor_groups') == 1 and not report['errors'] and report.get('close_query_status') == 0
    calls = report['api_calls']
    wanted_calls = ['PdhOpenQueryW', 'PdhAddEnglishCounterW', 'PdhAddEnglishCounterW', 'PdhCollectQueryData-prime']
    good &= [item['api'] for item in calls] == wanted_calls and all(item['status'] == 0 for item in calls)
    if len(calls) >= 3:
        need([calls[1].get('path'), calls[2].get('path')] == paths, 'quiet counter mapping differs')
    good &= not report['known_build_processes_before'] and not report['known_build_processes_after']
    rows = report['intervals']
    need(len(rows) <= 10, 'extra quiet sampling/retry')
    good &= len(rows) == 10
    frequency = report.get('qpc_frequency_hz')
    previous = report.get('priming_qpc')
    if rows:
        integer(frequency, 1)
        integer(previous)
    for index, row in enumerate(rows):
        start, end = integer(row['start_qpc']), integer(row['end_qpc'])
        need(row['index'] == index and start == previous and end >= start, 'quiet chronology')
        good &= end-start >= frequency and row['collect_status'] == 0
        counters = row['counters']
        need(len(counters) <= 2, 'extra quiet counters')
        good &= [item['path'] for item in counters] == paths
        for counter in counters:
            percent = counter['percent']
            good &= counter['api_status'] == 0 and counter['counter_status'] in (0, 1) and percent is not None
            if percent is not None:
                try:
                    value = Fraction(percent)
                    good &= 0 <= value < 10
                except (ValueError, ZeroDivisionError):
                    good = False
        previous = end
    good = bool(good)
    need(type(report['gate_pass']) is bool and report['gate_pass'] == good, 'quiet decision differs from raw observations')
    need(report['status'] == ('C023_QUIET_GATE_PASS' if good else 'INCONCLUSIVE_QUIET'), 'quiet outcome label')
    return good


def ready_binding(home, run, prepared_bytes, evidence, passed, result=None):
    ready_bytes = evidence.read(home/'ready.json')
    ready = parse_json(ready_bytes)
    need(ready == dict(decision='C023', run_index=run, status='C023_PREPARED_VERIFY_PASS',
                      prepared_fnv1a64=fnv(prepared_bytes), case_count=18, preflight_source_frames=25952256,
                      timed_pairs=0, warmup_pairs=0), 'readiness record differs')
    token = fnv(ready_bytes)
    expected = f'{{"decision":"C023","run_index":{run},"ready_fnv1a64":"{token}"}}\n'.encode()
    marker = home/('go.json' if passed else 'abort.json')
    opposite = home/('abort.json' if passed else 'go.json')
    need(not opposite.exists() and evidence.read(marker) == expected, 'exact go/abort marker token')
    need(not (home/'root-marker.tmp').exists() and not (home/'ready.json.pending').exists(), 'incomplete gate publication')
    if passed:
        gate = result['gate']
        need(gate['ready_fnv1a64'] == token and gate['go_fnv1a64'] == fnv(expected) and
             0 <= gate['wait_seconds'] < 60, 'successful worker gate binding')
    else:
        need(not any((home/name).exists() for name in ('results.json', 'pairs-progress.json')), 'aborted gate executed/retained timings')
        aborted = parse_json(evidence.read(home/'gate-aborted.json'))
        need(aborted == dict(decision='C023', run_index=run, status='C023_GATE_ABORTED_BEFORE_WARMUP',
                            ready_fnv1a64=token, timed_pairs=0, warmup_pairs=0), 'zero-work abort receipt')
        stopped = parse_json(evidence.read(home/'gate-stop.json'))
        need((stopped['decision'], stopped['run_index'], stopped['status'], stopped['prepared_fnv1a64'],
              stopped['timed_pairs'], stopped['warmup_pairs']) ==
             ('C023', run, 'C023_GATE_STOPPED_BEFORE_WARMUP', fnv(prepared_bytes), 0, 0), 'abort final receipt')
        need(stopped['error'] == 'root quiet gate aborted before warmup or timed pairs', 'unexpected gate stop')
        affinity = stopped['affinity']
        original = parse_json(prepared_bytes)['affinity']
        need(affinity == dict(original, restored_mask=original['original_mask']), 'aborted worker affinity restore')


def without_display(value):
    if isinstance(value, dict):
        return {key: without_display(item) for key, item in value.items() if key != 'display'}
    if isinstance(value, list):
        return [without_display(item) for item in value]
    return value


def campaign(analyses):
    results = []
    for case in range(12):
        values = [item['cells'][case]['status'] for item in analyses]
        if len(values) != 3:
            result = 'INCONCLUSIVE_NO_COMPLETE_CAMPAIGN'
        elif any(value.startswith('INCONCLUSIVE') for value in values):
            result = 'INCONCLUSIVE_CONTROLS'
        elif all(value == 'BENEFIT' for value in values):
            result = 'REPEATABLE_LOCAL_BENEFIT'
        elif all(value == 'REGRESSION' for value in values):
            result = 'REPEATABLE_LOCAL_REGRESSION'
        else:
            result = 'NO_REPEATABLE_DIRECTION'
        results.append(dict(case=case, run_statuses=values, decision=result))
    return results


def worker_complete(path, evidence):
    raw, witnesses = read_worker(path, evidence)
    home = Path(path).parent
    prepared_bytes = evidence.read(home/'prepared.json')
    prepared = parse_json(prepared_bytes)
    need(prepared['status'] == 'C023_PREPARED_VERIFY_PASS' and prepared['timed_pairs'] == prepared['warmup_pairs'] == 0,
         'completed worker preparation status')
    need(raw['prepared_fnv1a64'] == fnv(prepared_bytes), 'completed worker prepared byte token')
    for key, value in prepared.items():
        if key not in ('status', 'timed_pairs', 'warmup_pairs', 'affinity'):
            need(raw[key] == value, 'completed worker changed prepared field: '+key)
    need(raw['affinity'] == dict(prepared['affinity'], restored_mask=prepared['affinity']['original_mask']) and
         prepared['affinity']['restored_mask'] is None, 'completed worker prepared affinity')
    return raw, witnesses, prepared_bytes


def controls():
    def rows(candidate=900, aa=1000):
        return [dict(comparison=comparison, round=turn, first='a' if (pair+turn) % 2 == 0 else 'b',
                     a=dict(measurement=dict(batch_ticks=1000)),
                     b=dict(measurement=dict(batch_ticks=candidate if comparison == 0 else aa)))
                for comparison in range(3) for turn in range(2) for pair in range(12)]
    need(classification(rows(), 1000000, 1, False)['status'] == 'BENEFIT', 'benefit control')
    need(classification(rows(1100), 1000000, 1, False)['status'] == 'REGRESSION', 'regression control')
    need(classification(rows(950), 1000000, 1, False)['status'] == 'NO_CLEAR_DIRECTION', 'strict benefit boundary')
    need(classification(rows(1050), 1000000, 1, False)['status'] == 'NO_CLEAR_DIRECTION', 'strict regression boundary')
    need(classification(rows(900, 1030), 1000000, 1, False)['AA_pass'], 'inclusive AA boundary')
    need(not classification(rows(900, 1031), 1000000, 1, False)['AA_pass'], 'failed AA boundary')
    need(classification(rows(940, 1030), 1000000, 1, False)['status'] == 'NO_CLEAR_DIRECTION', 'noise margin boundary')
    need(classification(rows(1030), 1000000, 1, True)['Gain_unchanged_pass'], 'inclusive Gain boundary')
    need(not classification(rows(1031), 1000000, 1, True)['Gain_unchanged_pass'], 'failed Gain boundary')
    need(not classification(rows(), 100000000, 1, False)['clock_pass'], 'absolute floor control')
    need(not classification(rows(), 1000000, 32, False)['clock_pass'], 'empty floor control')
    zero = rows()
    zero[0]['a']['measurement']['batch_ticks'] = 0
    need(not classification(zero, 1000000, 1, False)['clock_pass'], 'single zero interval control')
    negative = rows()
    negative[0]['b']['measurement']['batch_ticks'] = -1
    need(not classification(negative, 1000000, 1, False)['clock_pass'], 'negative interval control')
    reversed_order = rows()
    for item in reversed_order:
        if item['comparison'] == 0 and item['first'] == 'b':
            item['b']['measurement']['batch_ticks'] = 1100
    need(classification(reversed_order, 1000000, 1, False)['status'] == 'NO_CLEAR_DIRECTION', 'order reversal control')
    for run in range(3):
        tasks = schedule(run)
        need(len(tasks) == 108 and len({(x['round'], x['case'], x['comparison']) for x in tasks}) == 108, 'schedule population control')
        need(all(sorted(x['pair_order']) == list(range(12)) for x in tasks), 'schedule permutation control')
    synthetic = [{'cells': [{'status': 'BENEFIT'} for _ in range(18)]} for _ in range(3)]
    need(all(item['decision'] == 'REPEATABLE_LOCAL_BENEFIT' for item in campaign(synthetic)), 'complete repeat control')
    need(all(item['decision'] == 'INCONCLUSIVE_NO_COMPLETE_CAMPAIGN' for item in campaign(synthetic[:2])), 'missing repeat control')
    synthetic[2]['cells'][0]['status'] = 'INCONCLUSIVE_GAIN_SCREEN'
    need(campaign(synthetic)[0]['decision'] == 'INCONCLUSIVE_CONTROLS', 'failed repeat control')
    try:
        parse_json('{"value":1,"value":2}')
    except ValueError:
        pass
    else:
        raise ValueError('duplicate JSON control did not reject')
    quiet = dict(schema=1, decision='C023', cpu=2, active_processor_groups=1, errors=[], close_query_status=0,
                 api_calls=[dict(api='PdhOpenQueryW', status=0),
                            dict(api='PdhAddEnglishCounterW', path=r'\Processor(_Total)\% Processor Time', status=0),
                            dict(api='PdhAddEnglishCounterW', path=r'\Processor(2)\% Processor Time', status=0),
                            dict(api='PdhCollectQueryData-prime', status=0)],
                 known_build_processes_before=[], known_build_processes_after=[], qpc_frequency_hz=1000000,
                 priming_qpc=0, intervals=[dict(index=i, start_qpc=i*1000000, end_qpc=(i+1)*1000000,
                 collect_status=0, counters=[dict(path=path, api_status=0, counter_status=0, percent='1')
                 for path in (r'\Processor(_Total)\% Processor Time', r'\Processor(2)\% Processor Time')]) for i in range(10)],
                 gate_pass=True, status='C023_QUIET_GATE_PASS')
    need(quiet_decision(quiet), 'quiet admission control')
    quiet['intervals'][0]['counters'][1]['percent'] = '10'
    quiet['gate_pass'], quiet['status'] = False, 'INCONCLUSIVE_QUIET'
    need(not quiet_decision(quiet), 'strict quiet boundary control')
    quiet['intervals'][0]['counters'][1]['percent'] = '1'
    quiet['intervals'][0]['counters'][1]['counter_status'] = 2
    need(not quiet_decision(quiet), 'per-counter invalid status control')
    quiet['intervals'][0]['counters'][1]['counter_status'] = 0
    quiet['intervals'][0]['counters'][1]['percent'] = '-1'
    need(not quiet_decision(quiet), 'negative load control')
    return {'status': 'C023_INDEPENDENT_CONSTRUCTED_CONTROLS_PASS', 'controls': 23, 'schedule_runs': 3}


def main():
    if sys.argv[1:] == ['--self-test']:
        print(json.dumps(controls()))
        return
    need(not sys.argv[1:], 'independent reader accepts only no args or --self-test')
    evidence = Evidence()
    path = ROOT/'docs/development/C023/evidence/validation.json'
    validation_bytes = evidence.read(path)
    record = parse_json(validation_bytes)
    need((record['schema'], record['decision'], record['base_commit']) ==
         (1, 'C023', 'd527bc1d8ec376c5c17245e088496e3aa4bc4f9d'), 'campaign record header')
    need(record['status'] in ('C023_MEASUREMENT_CAMPAIGN_COMPLETE', 'INCONCLUSIVE_QUIET'), 'campaign record outcome')
    need(not record['compiler_changed'] and not record['default_changed'] and
         record['frontend_revision'] == '63963bbcaf10b6cf01e1df1909239981d4a192a1', 'compiler/default/frontend boundary')
    for mapping in ('source_hashes', 'historical_evidence_hashes', 'artifact_hashes'):
        for name, digest in record[mapping].items():
            evidence.read(name, digest)
    need(set(record['source_archive']) == set(record['source_hashes']), 'source archive population')
    for name, item in record['source_archive'].items():
        need(item['sha256'] == record['source_hashes'][name], 'source archive identity')
        evidence.read(item['path'], item['sha256'])
    attempt = ROOT/record['attempt']
    frozen = parse_json(evidence.read(attempt/'pre-execution-hashes.json'))
    need(frozen == record['source_hashes'], 'freeze manifest differs')
    snapshot = evidence.read(attempt/'pre-execution-review.md')
    need(b'C023_SOURCE_PROTOCOL_ACCEPTED' in snapshot, 'source acceptance absent')
    current_review = (ROOT/'docs/development/C023/INDEPENDENT_REVIEW.md').read_bytes()
    need(current_review.startswith(snapshot), 'pre-execution review prefix changed')
    evidence.read(record['executable']['path'], record['executable']['sha256'])
    evidence.read(record['incoming_handoff']['path'], record['incoming_handoff']['sha256'])
    need(parse_json(evidence.read(attempt/'pre-execution-tools.json')) == record['tool_hashes'], 'tool freeze differs')
    for name, digest in record['tool_hashes'].items():
        evidence.read(name, digest, external_tool=True)
    prior = parse_json(evidence.read(ROOT/'docs/development/C022/evidence/validation.json',
                                  '29fdb288de1d9b95fd40fef6afd15eed35015a2dde3efd0efe360b3b0ee5115a'))
    evidence.read(ROOT/'docs/development/C022/evidence/independent-review.json',
                  '91f15561079376107d0b4fb91487f4e4d80fe2240da075dd08b4a3891672b754')
    for mapping in ('source_hashes', 'artifact_hashes', 'historical_evidence_hashes', 'baseline_input_hashes'):
        for name, digest in prior[mapping].items():
            evidence.read(name, digest)
    declaration = parse_json(evidence.read(ROOT/'docs/development/C023/declaration.json'))
    need(declaration['source_frames_per_arm'] == {'poly': 16384, 'gain': 1048576} and
         declaration['shapes'] == [list(shape) for shape in SHAPES] and declaration['cpu'] == 2, 'fixed declaration differs')
    workers, gates = record['workers'], record['quiet_gates']
    need(1 <= len(gates) <= 3 and len(workers) == 1+len(gates), 'worker/gate population')
    need(workers[0]['phase'] == 'verify', 'missing untimed verify phase')
    verify, _, _ = worker_complete(ROOT/workers[0]['path'], evidence)
    need(verify['phase'] == 'verify' and verify['run_index'] == 0, 'verify role')
    analyses, quiet_outcomes = [], []
    for run, (worker, item) in enumerate(zip(workers[1:], gates)):
        need(worker['phase'] == 'measure' and worker['run_index'] == item['run_index'] == run, 'run order/retry')
        quiet = parse_json(evidence.read(item['path'], item['sha256']))
        passed = quiet_decision(quiet)
        need(item['gate_pass'] == passed, 'parent quiet decision differs')
        home = ROOT/worker['directory']
        if passed:
            raw, witnesses, prepared_bytes = worker_complete(home/'results.json', evidence)
            need(raw['phase'] == 'measure' and raw['run_index'] == run, 'timed worker role')
            ready_binding(home, run, prepared_bytes, evidence, True, raw)
            need(raw['qpc_frequency_hz'] == quiet['qpc_frequency_hz'] and
                 raw['empty_clock_records'][0]['start_tick'] >= quiet['intervals'][-1]['end_qpc'], 'quiet precedes timer work')
            analysis = read_measurement(raw, witnesses)
            need(parse_json(evidence.read(home/'pairs-progress.json')) == raw['samples'], 'final retained pair-progress differs')
            analyses.append(analysis)
        else:
            prepared_bytes = evidence.read(home/'prepared.json')
            raw, _ = read_worker(home/'prepared.json', evidence, True)
            need(raw['phase'] == 'measure' and raw['run_index'] == run, 'aborted worker role')
            ready_binding(home, run, prepared_bytes, evidence, False)
            need(run == len(gates)-1 and record['status'] == 'INCONCLUSIVE_QUIET', 'continued after rejected quiet gate')
        quiet_outcomes.append(dict(run_index=run, gate_pass=passed, intervals=len(quiet['intervals']),
                                   errors=quiet['errors'], max_total_percent=max((Fraction(row['counters'][0]['percent'])
                                   for row in quiet['intervals'] if len(row['counters']) == 2 and row['counters'][0]['percent'] is not None), default=None).__str__()))
    need(without_display(record['analyses']) == analyses, 'producer classifications differ')
    need(record['campaign_decisions'] == campaign(analyses), 'campaign repeated decisions differ')
    need(record['completed_timing_runs'] == len(analyses) and record['completed_pairs'] == 1296*len(analyses) and
         record['performance_measured'] == bool(analyses), 'recorded timing extent')
    need((record['status'] == 'C023_MEASUREMENT_CAMPAIGN_COMPLETE') == (len(analyses) == 3), 'campaign completeness')
    commands = record['commands']
    expected_logs = ['version-sysroot.log', 'predecessor-validation.log', 'analyzer-controls.log',
                     'version-rustc.log', 'version-cargo.log', 'hardware.log', 'cargo-build.log', 'verify.log']
    expected_logs.extend(f'measure-{run}.log' for run in range(len(gates)))
    need([Path(item['log']).name for item in commands] == expected_logs, 'command population/order changed')
    for index, command in enumerate(commands):
        evidence.read(command['log'], command['sha256'])
        need(command['exit_code'] == (1 if index == len(commands)-1 and not gates[-1]['gate_pass'] else 0), 'command exit status')
    hardware_commands = [item for item in commands if Path(item['log']).name == 'hardware.log']
    need(len(hardware_commands) == 1 and parse_json(evidence.read(hardware_commands[0]['log'])) == record['hardware'], 'hardware receipt/log identity')
    sysroot = Path(evidence.read(commands[0]['log']).decode('utf-8').strip())
    need(sysroot.is_absolute() and commands[0]['argv'] == ['rustc', '--print', 'sysroot'], 'selected Rust sysroot query')
    tool_paths = {str(Path(name).resolve()).casefold(): digest for name, digest in record['tool_hashes'].items()}
    for name in ('rustc.exe', 'cargo.exe'):
        selected = (sysroot/'bin'/name).resolve()
        need(str(selected).casefold() in tool_paths, 'actual Rust binary missing from frozen tool map')
        evidence.read(selected, tool_paths[str(selected).casefold()], external_tool=True)
    status = parse_json(evidence.read(attempt/'status.json'))
    need(status == dict(status=record['status'], accepted_producing_source_unchanged=True), 'attempt terminal status')
    receipt = dict(schema=1, decision='C023', status='C023_INDEPENDENT_RETAINED_DATA_PASS',
                   validation_sha256=sha(validation_bytes), outcome=record['status'], completed_timing_runs=len(analyses),
                   completed_pairs=1296*len(analyses), analyses=analyses, campaign_decisions=campaign(analyses),
                   quiet_outcomes=quiet_outcomes, constructed_controls=controls(),
                   evidence_hashes=dict(sorted(evidence.identities.items())),
                   no_native_or_producer_execution=True, numerical_reference='independent literal Gain tables; Poly shared-Plan differential')
    target = path.parent/'independent-review.json'
    with target.open('x', encoding='utf-8', newline='\n') as output:
        output.write(json.dumps(receipt, indent=2)+'\n')
    print(json.dumps({key: value for key, value in receipt.items() if key not in ('analyses', 'campaign_decisions', 'evidence_hashes')}))


if __name__ == '__main__':
    main()
