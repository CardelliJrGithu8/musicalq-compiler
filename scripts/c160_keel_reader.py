"""Independent finite saved-parameter recall reader. It never loads a DLL."""
from __future__ import annotations

import argparse
from fractions import Fraction as F
import hashlib
import json
from pathlib import Path
import struct
import types

BASE_SHA = '72a9d6347cf4aed240f305e2a8be803647292bda1bbc26e38e82df99125d8290'
P, UNSET = 0x7FC0A5A5, 0xFFFFFFFF
FINGERPRINT, CAPACITY, FRAMES = 6623332, 16, 512
RECORD_WORDS, RECORDS, HEADER_WORDS = 12696, 34, 64
CAPTURE_BYTES = 4 * (HEADER_WORDS + RECORDS * RECORD_WORDS)
NATIVE_BEFORE, NATIVE_AFTER = 1216, 6364
HOST_BEFORE, HOST_AFTER = 11512, 11576
BLOB_START, MESSAGE_START = 11640, 12664


def need(ok, label):
    if not ok:
        raise ValueError('C160 capture refused: ' + label)


def same(actual, expected, label):
    if actual != expected:
        index = next((i for i, (a, b) in enumerate(zip(actual, expected)) if a != b),
                     min(len(actual), len(expected)))
        raise ValueError(f'C160 capture refused: {label} first differing index {index}')


def primitives():
    path = Path(__file__).resolve().with_name('c158_keel_reader.py')
    with path.open('rb') as stream:
        raw = stream.read(11790)
    need(len(raw) == 11789 and hashlib.sha256(raw).hexdigest() == BASE_SHA,
         'qualified mathematical/storage primitives')
    base = types.ModuleType('c160_qualified_c158_reader_primitives')
    base.__file__ = str(path)
    exec(compile(raw, str(path), 'exec'), base.__dict__)
    return base


def operations():
    def op(kind, slot, n=0, pos=0, xs=(), gains=(), plain=None, blob=0, context=UNSET, point=None):
        return dict(kind=kind, slot=slot, n=n, pos=pos, xs=list(map(F, xs)),
                    gains=list(map(F, gains)), plain=plain, blob=blob, context=context, point=point)

    result = [
        op(1, 0), op(2, 0, plain=F(1, 4)), op(3, 0, blob=1, context=2),
        op(2, 0, plain=F(1)), op(5, 0, 4, 0, [1, 0, 0, F(7, 8)], [1] * 4),
        op(4, 0, pos=4, blob=2, context=2), op(4, 0, pos=4, blob=3, context=2),
        op(5, 0, 1, 4, [1], [1]), op(5, 0, 3, 5, [0] * 3, [1] * 3),
        op(4, 0, pos=8, blob=1, context=2), op(5, 0, 0, 8), op(6, 0, pos=8),
        op(1, 1), op(4, 1, blob=1, context=1), op(5, 1, 0, 0), op(6, 1),
        op(5, 0, 1, 8, [1], [F(1, 4)]), op(5, 1, 1, 0, [1], [F(1, 4)]),
        op(5, 0, 1, 9, [1], [1], point=(0, F(1))),
        op(5, 0, 3, 10, [0, 1, 0], [1, F(1, 2), F(1, 2)], point=(1, F(1, 2))),
        op(5, 1, 1, 1, [1], [1], point=(0, F(1))),
        op(5, 1, 3, 2, [0, 1, 0], [1, F(1, 2), F(1, 2)], point=(1, F(1, 2))),
        op(4, 0, pos=13, blob=1, context=2), op(5, 0, 0, 13), op(6, 0, pos=13),
        op(5, 0, 3, 13, [1] * 3, [F(1, 2)] * 3),
        op(5, 0, 1, 16, [1], [F(1, 4)]),
        op(5, 0, 3, 17, [0] * 3, [F(1, 4)] * 3),
        op(7, 0, pos=20, point=(1, F(1))), op(4, 0, pos=20, blob=1, context=2),
        op(5, 0, 2, 20, [1, 1], [F(1, 4), 1]),
        op(8, 0, pos=22), op(8, 1, pos=5),
    ]
    need(len(result) == 33 and sum(x['n'] for x in result) == 27,
         'external operation/frame census')
    return result


class Instance:
    def __init__(self, base):
        self.ref = base.Reference()
        self.control, self.audio = F(1, 2), F(1, 2)
        self.loads = self.audio_loads = self.inbox = self.lifecycle = 0
        self.live = False
        self.callbacks = [UNSET, UNSET]

    def configure(self, word):
        ref = self.ref
        self.live, self.lifecycle = True, 2
        ref.cap, ref.configures, ref.prepared, ref.raw = CAPACITY, 1, 1, 0
        ref.state = [0x41554401, CAPACITY, word(48000), FINGERPRINT, 0x80000000, word(F(1, 2))]
        ref.memory = F(0)
        ref.host_input = [P] * FRAMES
        ref.host_output = [P] * FRAMES

    def process(self, spec, word):
        ref, n = self.ref, spec['n']
        ref.calls += 1
        ref.raw, ref.adapter, ref.set_status, ref.event_count = 0, UNSET, UNSET, 0
        ref.sync, ref.set_mx, ref.mx = P, 0, 0x9FFF
        ref.lane = [P] * FRAMES
        self.callbacks = [0, 0]
        if not n:
            ref.state[5] = ref.sync = word(self.audio)
            ref.set_status, ref.set_mx = 0, 0x9FFF
            return
        self.audio_loads = self.loads
        self.audio = self.control
        ref.adapter, ref.event_count = 0, n
        ref.input, ref.output, ref.events = [P] * FRAMES, [P] * FRAMES, [P] * (3 * FRAMES)
        for i, (x, gain) in enumerate(zip(spec['xs'], spec['gains'])):
            driven = x * gain
            word(driven)
            output = driven + ref.memory
            half = ref.memory / 2
            word(half)
            ref.memory = half + driven
            ref.input[i], ref.output[i], ref.lane[i] = word(x), word(output), word(gain)
            ref.events[3 * i:3 * i + 3] = [i, 0, word(gain)]
        if self.inbox or spec['point'] is not None:
            self.control = self.audio = spec['gains'][-1]
        self.inbox = 0
        ref.state[4:6] = [word(ref.memory), word(spec['gains'][-1])]
        ref.host_output[:CAPACITY] = ref.output[:CAPACITY]

    def control_fields(self, word):
        return [1, word(self.control), 0, self.loads, 1, self.lifecycle, 0, 0]

    def audio_fields(self, word):
        return [1, word(self.audio), self.audio_loads, self.inbox] if self.live else [0, UNSET, UNSET, UNSET]

    def model_fields(self):
        ref = self.ref
        return [ref.raw, ref.adapter, ref.event_count, ref.calls, ref.configures, ref.resets,
                ref.flushes, ref.set_status, ref.mx, ref.mx, ref.sync, ref.set_mx, ref.set_mx,
                0, ref.prepared, *self.callbacks, 0, 1, ref.cap, 0, 0, 0, 0]

    def host_words(self):
        return self.ref.host_input[:CAPACITY] + self.ref.host_output[:CAPACITY]


def nrt_csr(raw, label):
    need(raw <= 0xFFFF and raw & ~0x3F == 0x1F80, label + ' NRT caller controls')


def read_header(header, guarded):
    expected = [0] * HEADER_WORDS
    expected[:11] = [0x30363143, 0x3154554F, 1, 64, RECORD_WORDS, 40, FRAMES,
                     FINGERPRINT, 24, 5632, 0]
    for i in [12, 13, 15, 16, 19]:
        nrt_csr(header[i], 'query')
        expected[i] = header[i]
    need(header[12] == header[13] and header[15] == header[16] == header[19],
         'query whole-word preservation')
    expected[17:19] = [1, 1]
    expected[20:34] = guarded([1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000])
    expected[34:41] = guarded([1, 20, 12, 4, 4096])
    expected[41:62] = [16, 34, 2, 4096, 128, 27, 13, 3, 3, 1, 6, 4, 2, 5, 2, 23, 110, 7, 192, 2574, 32]
    same(header, expected, 'complete header/query profile')


def check_blob(record, meta, blobs, label):
    raw = struct.pack('<1024I', *record[BLOB_START:MESSAGE_START])
    size, role = meta[13:15]
    need(size <= 4096, label + ' saved-byte extent')
    need(raw[size:] == bytes(4096 - size), label + ' complete saved-byte padding')
    if role == 0:
        need(size == 0, label + ' absent saved-byte role')
        return
    need(role in (1, 2, 3) and size >= 8, label + ' saved-byte role/extent')
    blob = raw[:size]
    need(blob[:8] == b'KLST\x01\x00\x00\x00', label + ' canonical KLST framing')
    if role in blobs:
        need(blob == blobs[role], label + ' repeated saved-byte identity')
    elif role == 1:
        suffix = struct.pack('<I', 7) + b'version\x02' + struct.pack('<q', 1)
        need(blob.endswith(suffix), label + ' fixed module-version suffix')
        for key, value in [(b'musicalqcompiler.c158.gain', 0.25), (b'keel.bypass', 0.0)]:
            marker = struct.pack('<I', len(key)) + key + b'\x03' + struct.pack('<d', value)
            need(blob.count(marker) == 1, label + ' saved stable-ID value marker')
        blobs[role] = blob
    else:
        need(1 in blobs, label + ' original saved bytes precede controls')
        if role == 2:
            need(blob == blobs[1][:-1], label + ' exact one-byte truncated saved state')
        else:
            need(blob == blobs[1][:-8] + struct.pack('<q', 2),
                 label + ' exact canonical future-version change')
        blobs[role] = blob


def literal_trajectory_checks(operations_data, observed_outputs, word):
    expected = {
        5: [1, 1, F(1, 2), F(9, 8)], 8: [2], 9: [F(3, 2), F(3, 4), F(3, 8)],
        17: [F(7, 16)], 18: [F(1, 4)], 19: [F(43, 32)],
        20: [F(75, 64), F(139, 128), F(203, 256)], 21: [F(5, 4)],
        22: [F(9, 8), F(17, 16), F(25, 32)],
        26: [F(459, 512), F(1227, 1024), F(2763, 2048)],
        27: [F(4811, 4096)], 28: [F(5835, 8192), F(5835, 16384), F(5835, 32768)],
        31: [F(22219, 65536), F(169675, 131072)],
    }
    need(set(expected) == {i for i, spec in enumerate(operations_data, 1) if spec['n']},
         'literal positive-operation census')
    for seq, values in expected.items():
        same(observed_outputs[seq], list(map(word, values)), f'record {seq} literal dyadic outputs')


def read_capture(data):
    need(type(data) is bytes and len(data) == CAPTURE_BYTES, 'exact complete capture extent')
    base = primitives()
    word = base.word
    words = struct.unpack('<' + str(len(data) // 4) + 'I', data)
    read_header(list(words[:HEADER_WORDS]), base.guarded)
    instances = [Instance(base), Instance(base)]
    counters, blobs, observed_outputs = [0] * 16, {}, {}
    schedule = operations()
    for seq, spec in enumerate(schedule + [dict(kind=9, slot=2, n=0, pos=0, blob=0,
                                              context=UNSET, point=None)], 1):
        begin = HEADER_WORDS + (seq - 1) * RECORD_WORDS
        record = list(words[begin:begin + RECORD_WORDS])
        meta, kind, slot, n = record[:192], spec['kind'], spec['slot'], spec['n']
        label = f'record {seq}'
        target = instances[slot] if slot < 2 else None
        if kind == 5 and n:
            target.ref.host_input[:CAPACITY] = list(map(word, spec['xs'])) + [P] * (CAPACITY - n)
            target.ref.host_output[:CAPACITY] = [P] * CAPACITY
        controls_before = sum((i.control_fields(word) for i in instances), [])
        audio_before = sum((i.audio_fields(word) for i in instances), [])
        native_before = sum((i.ref.snapshot() for i in instances), [])
        host_before = sum((i.host_words() for i in instances), [])
        counters[12] += sum(i.live for i in instances)
        same(meta[11:13], [0x1FBF, 0x1FBF], label + ' selected outer operation caller words')
        check_blob(record, meta, blobs, label)
        result_kind, result_value, domain, code = 0, UNSET, UNSET, UNSET
        validity, message = 0, ''
        decode = [UNSET] * 12
        push = [0, 0, UNSET, UNSET]
        if spec['point'] is not None:
            frame, gain = spec['point']
            push = [1, 1, frame, word(gain)]
            counters[8] += 1
            counters[9] += 1
            target.inbox += 1
        if kind == 1:
            target.configure(word)
            result_kind, result_value, domain, code, validity = 1, 1, 0, 0, 1
            counters[10] += 1
            counters[13] += 1
        elif kind == 2:
            target.control = spec['plain']
            push[3] = word(spec['plain'])
        elif kind == 3:
            result_kind, result_value = 3, len(blobs[1])
            counters[4] += 1
            counters[14] += 1
        elif kind == 4:
            counters[5] += 1
            counters[14] += 1
            result_kind, domain = 1, 0
            if spec['blob'] in (2, 3):
                result_value, domain = 0, 1
                code = 12 if spec['blob'] == 2 else 13
                message = ('binary state ends in the middle of a value' if spec['blob'] == 2
                           else 'module state was written by a newer build')
                counters[7] += 1
            else:
                target.control = F(1, 4)
                target.loads += 1
                result_value, code = 1, 0
                counters[6] += 1
        elif kind == 5:
            target.process(spec, word)
            result_kind, result_value, validity = 2, 0, 1 if n else 3
            if n:
                counters[0] += 1
                counters[1] += n
                observed_outputs[seq] = list(target.ref.output[:n])
                counters[13] += 1
            else:
                counters[2] += 1
                counters[13] += 2
        elif kind == 6:
            target.ref.flushes += 1
            target.ref.raw = UNSET
            counters[3] += 1
        elif kind == 7:
            result_kind, result_value = 4, 1
        elif kind == 8:
            target.lifecycle = 1
            target.ref.raw, target.ref.prepared, target.ref.state[0] = 0, 0, 0
            result_kind, result_value, validity = 0, UNSET, 1
            counters[11] += 1
            counters[13] += 1
        else:
            need(kind == 9, 'external operation kind')
        if kind in (1, 6, 8):
            target.ref.mx = 0x9FFF if kind == 6 else 0x1FBF
        if kind in (3, 4):
            if spec['blob'] == 2:
                decode = [0, 1, 12] + [UNSET] * 9
            else:
                decode = [1, 0, 0, 1, 1, 2, 2 if spec['blob'] == 3 else 1,
                          2, word(F(1, 4)), 0, 5, 1]
        counters[12] += sum(i.live for i in instances)
        counters[15] = seq
        expected = [0] * 192
        expected[:15] = [kind, seq, slot, seq, n, spec['pos'], result_kind, result_value,
                         domain, code, validity, meta[11], meta[12],
                         len(blobs[spec['blob']]) if spec['blob'] else 0, spec['blob']]
        expected[15:27] = decode
        expected[27] = 1 if spec['blob'] else 0
        expected[28:32] = push
        expected[34:38] = [FINGERPRINT, word(48000), CAPACITY, spec['context']]
        expected[48:64] = controls_before
        expected[64:80] = sum((i.control_fields(word) for i in instances), [])
        expected[80:88] = audio_before
        expected[88:96] = sum((i.audio_fields(word) for i in instances), [])
        expected[96:144] = sum((i.model_fields() for i in instances), [])
        expected[144:160] = counters
        for start, end, name in [(0, 48, 'operation/status/decode/current-Native validity'),
                                 (48, 64, 'Control before'), (64, 80, 'Control after'),
                                 (80, 88, 'Audio before'), (88, 96, 'Audio after'),
                                 (96, 144, 'retained/current Model Native fields'),
                                 (144, 160, 'operation census'), (160, 192, 'reserved metadata')]:
            same(meta[start:end], expected[start:end], label + ' complete ' + name)
        same(record[192:NATIVE_BEFORE], sum((i.ref.lane for i in instances), []),
             label + ' complete both-instance Lane')
        same(record[NATIVE_BEFORE:NATIVE_AFTER], native_before,
             label + ' complete both-instance Native before')
        same(record[NATIVE_AFTER:HOST_BEFORE], sum((i.ref.snapshot() for i in instances), []),
             label + ' complete both-instance Native after')
        same(record[HOST_BEFORE:HOST_AFTER], host_before, label + ' complete both-instance Host before')
        same(record[HOST_AFTER:BLOB_START], sum((i.host_words() for i in instances), []),
             label + ' complete both-instance Host after')
        encoded = message.encode('utf-8')
        wanted_message = list(struct.unpack('<32I', encoded + bytes(128 - len(encoded))))
        same(record[MESSAGE_START:], wanted_message, label + ' complete static status message')
    literal_trajectory_checks(schedule, observed_outputs, word)
    same(counters, [13, 27, 3, 3, 1, 6, 4, 2, 5, 5, 2, 2, 110, 23, 7, 34],
         'independent aggregate census')
    need(set(blobs) == {1, 2, 3}, 'complete saved/truncated/future byte evidence')
    need(instances[0].ref.memory == F(300747, 262144) and instances[1].ref.memory == F(25, 64),
         'final independent Native histories')
    return {'status': 'C160_FINITE_RECALL_CAPTURE_ACCEPTED', 'records': RECORDS,
            'positive_callbacks': 13, 'positive_frames': 27, 'zero_callbacks': 3,
            'explicit_flushes': 3, 'saved_chunks': 1, 'load_attempts': 6,
            'successful_loads': 4, 'refused_loads': 2, 'accepted_push_responses': 5,
            'body_Native_calls_source_derived': 23, 'Audio_probe_scopes_source_derived': 110,
            'explicit_decode_calls_source_derived': 7, 'failures': 0,
            'words_inspected': len(words), 'capture_bytes': len(data),
            'capture_sha256': hashlib.sha256(data).hexdigest(),
            'canonical_byte_evidence': {str(k): {'bytes': len(v), 'sha256': hashlib.sha256(v).hexdigest()}
                                        for k, v in sorted(blobs.items())},
            'scope': 'One dyadic two-Instance saved-parameter/tick/event recall profile. Canonical codec bytes and reported decode facts; no full codec interoperability, Native memory serialization, RT/timing/format/DAW claim.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    args = parser.parse_args()
    with args.capture.open('rb') as stream:
        raw = stream.read(CAPTURE_BYTES + 1)
    print(json.dumps(read_capture(raw), sort_keys=True))

