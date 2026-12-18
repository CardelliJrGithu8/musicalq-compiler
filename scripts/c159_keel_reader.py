"""Independent finite practical/shared Host reader. No compiler, DLL or host calls."""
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
LEFT, RIGHT, FINGERPRINT = 0x13579BDF, 0x2468ACE0, 6623332
RECORD_WORDS, RECORDS, FRAMES = 7744, 63, 512
CAPTURE_BYTES = 256 + RECORDS * RECORD_WORDS * 4


def need(ok, label):
    if not ok:
        raise ValueError('C159 capture refused: ' + label)


def same(actual, expected, label):
    if actual != expected:
        index = next((i for i, (a, b) in enumerate(zip(actual, expected)) if a != b), min(len(actual), len(expected)))
        raise ValueError(f'C159 capture refused: {label} first differing index {index}')


def primitives():
    path = Path(__file__).resolve().with_name('c158_keel_reader.py')
    with path.open('rb') as stream:
        raw = stream.read(11790)
    need(len(raw) == 11789 and hashlib.sha256(raw).hexdigest() == BASE_SHA, 'qualified mathematical/storage primitives')
    base = types.ModuleType('c159_qualified_c158_reader_primitives')
    base.__file__ = str(path)
    exec(compile(raw, str(path), 'exec'), base.__dict__)
    # Reuse only exact-dyadic encoding and guarded storage state. Do not invoke
    # the old reader/schedule or replace any of its functions or globals.
    return base


def gain(frame):
    if frame == 0 or frame == 64 or frame >= 448:
        return F(1, 2)
    if frame < 64:
        return F(1, 4)
    return F(1) if frame < 257 else F(2)


def operations():
    points = [64, 65, 65, 257, 448]
    result = []
    profile = 0
    for cap in [64, 128, 256, 512]:
        for shared in [0, 1]:
            profile += 1
            for kind, n, pos, queue in [(2, 0, 0, 0), (1, 1, 0, 0), (1, 0, 1, 1)]:
                result.append((profile, cap, shared, kind, n, pos, queue))
            for pos in range(1, 513, cap):
                result.append((profile, cap, shared, 1, cap, pos, sum(pos <= x < pos + cap for x in points)))
            result.append((profile, cap, shared, 6, 0, 513, 0))
    need(len(result) == 62, 'oracle operation census')
    return result


def read_capture(data):
    need(type(data) is bytes and len(data) == CAPTURE_BYTES, 'exact complete capture extent')
    base = primitives()
    word, guarded = base.word, base.guarded
    words = struct.unpack('<' + str(len(data) // 4) + 'I', data)
    header = list(words[:64])
    expected = [0] * 64
    expected[:11] = [0x39353143, 0x3254554F, 2, 64, RECORD_WORDS, 64, FRAMES, FINGERPRINT, 24, 5632, 0]
    for i in [12, 13, 15, 16, 19]:
        need(header[i] <= 0xFFFF and header[i] & ~0x3F == 0x1F80, 'query caller controls')
        expected[i] = header[i]
    need(header[12] == header[13] and header[15] == header[16] == header[19], 'query full caller preservation')
    expected[17:19] = [1, 1]
    expected[20:34] = guarded([1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000])
    expected[34:41] = guarded([1, 20, 12, 4, 4096])
    same(header, expected, 'complete header')
    instances = {}
    callback_flags = {}
    callbacks = positive = zero = frames = pushes = 0
    for seq, (profile, cap, shared, kind, n, pos, queue) in enumerate(operations(), 1):
        offset = 64 + (seq - 1) * RECORD_WORDS
        record = list(words[offset:offset + RECORD_WORDS])
        meta = record[:36]
        if profile not in instances:
            instances[profile] = base.Reference()
            callback_flags[profile] = [UNSET, UNSET]
        ref = instances[profile]
        before = ref.snapshot()
        previous = ref.calls
        need(meta[17] <= 0xFFFF and meta[18] <= 0xFFFF, f'record {seq} outer reserved bits')
        need(meta[19] <= 0xFFFF and meta[19] == meta[20], f'record {seq} native full-word restore')
        if kind == 1:
            same(meta[17:21], [0x1FBF, 0x1FBF, 0x9FFF, 0x9FFF], f'record {seq} selected caller/native words')
        else:
            need(all(meta[i] & ~0x3F == 0x1F80 for i in [17, 18, 19, 20]), f'record {seq} NRT caller/native controls')
        ref.mx = meta[19]
        # Reconstruct the physical caller buffers immediately before dispatch.
        # Output is initialized before input when they are the same storage.
        if kind == 1 and n:
            input_words = []
            for j in range(pos, pos + n):
                driven = F(1) if j % 2 == 0 else F(-1, 2)
                input_words.append(word(driven / gain(j)))
            ref.host_input = input_words + [P] * (FRAMES - n)
            ref.host_output = list(ref.host_input) if shared else [P] * FRAMES
        host_before = list(ref.host_input) + list(ref.host_output)
        if kind == 2:
            ref.cap, ref.configures = cap, 1
            ref.state = [0x41554401, cap, word(48000), FINGERPRINT, 0x80000000, word(F(1, 2))]
            ref.prepared, ref.raw, ref.memory = 1, 0, F(0)
            ref.host_input = [0] * cap + [P] * (FRAMES - cap)
            ref.host_output = list(ref.host_input)
        elif kind == 1:
            callbacks += 1
            ref.calls += 1
            ref.raw, ref.adapter, ref.set_status, ref.event_count = 0, UNSET, UNSET, 0
            ref.sync, ref.set_mx = P, 0
            ref.lane = [P] * FRAMES
            callback_flags[profile] = [shared if not n else 0, 0]
            if not n:
                zero += 1
                ref.state[5] = ref.sync = word(F(1, 4))
                ref.set_status, ref.set_mx = 0, 0x9FFF
                # No Host or native array initialization at zero; all buffers
                # remain their exact prior contents, with memory still one.
            else:
                positive += 1
                frames += n
                ref.adapter, ref.event_count = 0, n
                ref.input, ref.output, ref.events = [P] * FRAMES, [P] * FRAMES, [P] * (3 * FRAMES)
                for local, j in enumerate(range(pos, pos + n)):
                    g = gain(j)
                    desired_drive = F(1) if j % 2 == 0 else F(-1, 2)
                    x = desired_drive / g
                    driven = x * g
                    word(driven)
                    y = driven + ref.memory
                    half = ref.memory / 2
                    word(half)
                    ref.memory = half + driven
                    ref.input[local], ref.output[local], ref.lane[local] = word(x), word(y), word(g)
                    ref.events[3 * local:3 * local + 3] = [local, 0, word(g)]
                ref.state[4:6] = [word(ref.memory), word(gain(pos + n - 1))]
                ref.host_output = list(ref.output)
                if shared:
                    ref.host_input = list(ref.output)
        elif kind == 6:
            ref.raw, ref.prepared, ref.state[0] = 0, 0, 0
        else:
            need(False, 'unknown oracle kind')
        pushes += queue
        predicted = [kind, seq, profile, shared, n, pos, 0, 0, ref.raw, ref.adapter, ref.event_count,
                     previous, ref.calls, ref.configures, 0, 0, ref.set_status,
                     meta[17], meta[18], ref.mx, ref.mx, ref.sync, 0, 1, cap, FINGERPRINT,
                     ref.set_mx, ref.set_mx, 0, ref.prepared, queue, (1 << queue) - 1,
                     shared, shared, *callback_flags[profile]]
        same(meta, predicted, f'record {seq} complete metadata/aliases')
        same(record[36:548], ref.lane, f'record {seq} complete Lane')
        same(record[548:3122], before, f'record {seq} complete native before')
        same(record[3122:5696], ref.snapshot(), f'record {seq} complete native after')
        same(record[5696:6720], host_before, f'record {seq} complete Host before')
        same(record[6720:7744], ref.host_input + ref.host_output, f'record {seq} complete Host after')
    summary = list(words[64 + 62 * RECORD_WORDS:])
    wanted = [0] * RECORD_WORDS
    wanted[:5] = [9, RECORDS, RECORDS, 189448, 0]
    same(summary, wanted, 'complete summary')
    need((callbacks, positive, zero, frames, pushes) == (46, 38, 8, 4104, 48), 'independent aggregate census')
    return {'status': 'C159_FINITE_CAPTURE_ACCEPTED', 'profiles': 8, 'records': RECORDS,
            'Model_callbacks': callbacks, 'positive_callbacks': positive, 'zero_callbacks': zero,
            'literal_frames_and_events': frames, 'accepted_push_responses': pushes,
            'checks_reported': 189448, 'failures': 0, 'words_inspected': len(words),
            'capture_bytes': len(data), 'capture_sha256': hashlib.sha256(data).hexdigest(),
            'scope': 'Four capacities, disjoint/shared physical Host IO; nonempty callbacks separated, empty bases may equal. No Native-in-place, RT/timing/format/DAW claim.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    args = parser.parse_args()
    with args.capture.open('rb') as stream:
        raw = stream.read(CAPTURE_BYTES + 1)
    print(json.dumps(read_capture(raw), sort_keys=True))
