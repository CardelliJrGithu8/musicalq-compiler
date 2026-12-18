"""Independent finite C158 Host capture reader. Pure bytes; never loads a DLL."""
from __future__ import annotations

import argparse
from fractions import Fraction as F
import hashlib
import json
from pathlib import Path
import struct

P = 0x7FC0A5A5
LEFT, RIGHT = 0x13579BDF, 0x2468ACE0
UNSET, FINGERPRINT = 0xFFFFFFFF, 6623332
FRAMES, RECORD_WORDS, RECORDS = 512, 6716, 54
CAPTURE_BYTES = 256 + RECORDS * RECORD_WORDS * 4


def need(ok, message):
    if not ok:
        raise ValueError('C158 capture refused: ' + message)


def same(actual, expected, label):
    if actual != expected:
        if isinstance(actual, (list, tuple)) and isinstance(expected, (list, tuple)):
            index = next((i for i, (a, b) in enumerate(zip(actual, expected)) if a != b), min(len(actual), len(expected)))
            raise ValueError(f'C158 capture refused: {label} first differing index {index}')
        raise ValueError(f'C158 capture refused: {label}: {actual!r} != {expected!r}')


def word(value):
    """Encode exact finite dyadics; refuse a rounding-dependent oracle."""
    value = F(value)
    raw = struct.pack('<f', float(value))
    need(F(struct.unpack('<f', raw)[0]) == value, 'oracle requires binary32 rounding')
    return struct.unpack('<I', raw)[0]


def guarded(words):
    return [LEFT, *words, RIGHT]


def operations():
    """Frozen external schedule; no C++/Lane/native output is read as an oracle."""
    xs = list(map(F, [1, F(1, 2), -1, 2, 0, F(-1, 2), 1, -2, F(1, 4), 1, 0, -1, 2, F(-1, 4), F(1, 2), 0]))
    points = [(0, F(1, 2)), (2, F(1, 4)), (2, F(1)), (5, F(1, 4)),
              (8, F(0)), (10, F(2)), (12, F(1, 2)), (15, F(1))]
    gains = []
    gain = F(1, 2)
    for i in range(16):
        for frame, plain in points:
            if frame == i:
                gain = plain
        gains.append(gain)
    result = []

    def op(kind, slot, scenario, n=0, pos=0, x=(), g=(), queue=0, rate=48000, cap=512, same_config=False):
        result.append(dict(kind=kind, slot=slot, scenario=scenario, n=n, pos=pos, x=list(x), g=list(g),
                           queue=queue, rate=rate, cap=cap, same_config=same_config))

    for slot, parts in [(1, [16]), (2, [1] * 16), (3, [3, 1, 7, 5])]:
        op(2, slot, slot)
        start = 0
        for n in parts:
            count = sum(start <= f < start + n for f, _ in points)
            op(1, slot, slot, n, start, xs[start:start + n], gains[start:start + n], count)
            start += n
        op(6, slot, slot)
    op(2, 4, 4)
    op(1, 4, 4, 1, 0, [1], [F(1, 2)])
    op(1, 4, 5, 0, 1, g=[2], queue=2)
    op(1, 4, 6, 1, 1, [1], [2])
    op(4, 4, 7, queue=1)
    op(1, 4, 8, 0, 2, g=[F(1, 4)])
    op(1, 4, 9, 1, 2, [1], [F(1, 4)])
    op(4, 4, 10, queue=1)
    op(1, 4, 11, 1, 3, [1], [1])
    op(3, 4, 12)
    op(1, 4, 13, 1, 4, [1], [1])
    op(2, 4, 14, same_config=True)
    op(1, 4, 15, 1, 5, [1], [1])
    op(2, 4, 16, rate=96000, cap=256)
    op(1, 4, 17, 1, 6, [1], [1])
    op(5, 4, 18, 1, 7, [1], [1])
    op(6, 4, 19)
    op(2, 5, 20)
    op(2, 6, 20)
    op(1, 5, 21, 1, 0, [1], [F(1, 4)], queue=1)
    op(1, 6, 21, 1, 0, [1], [2], queue=1)
    op(1, 5, 22, 1, 1, [1], [F(1, 4)])
    op(1, 6, 22, 1, 1, [1], [2])
    op(1, 5, 23, 0, 2, g=[1], queue=1)
    op(6, 5, 24)
    op(6, 6, 24)
    need(len(result) == 53, 'oracle operation census')
    return result


class Reference:
    def __init__(self):
        self.state = [P] * 6
        self.input = [P] * FRAMES
        self.output = [P] * FRAMES
        self.events = [P] * (3 * FRAMES)
        self.lane = [P] * FRAMES
        self.host_input = [P] * FRAMES
        self.host_output = [P] * FRAMES
        self.memory = F(0)
        self.cap = self.calls = self.configures = self.resets = self.flushes = 0
        self.raw = self.adapter = self.set_status = UNSET
        self.event_count = 0
        self.sync = P
        self.mx = self.set_mx = 0
        self.prepared = 0

    def snapshot(self):
        return guarded(self.state) + guarded(self.input) + guarded(self.output) + guarded(self.events)


def read_capture(data, image_bytes=5632, fingerprint=FINGERPRINT):
    need(type(data) is bytes and len(data) == CAPTURE_BYTES, 'exact complete capture extent')
    need(image_bytes == 5632 and fingerprint == FINGERPRINT, 'finite admitted image profile')
    words = struct.unpack('<' + str(len(data) // 4) + 'I', data)
    header = list(words[:64])
    expected = [0] * 64
    expected[:11] = [0x38353143, 0x3154554F, 1, 64, RECORD_WORDS, 64, FRAMES, fingerprint, 24, image_bytes, 0]
    # Query entry words are observations; require complete preservation separately.
    for i in [12, 13, 15, 16, 19]:
        need(header[i] <= 0xFFFF and header[i] & ~0x3F == 0x1F80, 'query MXCSR controls/reserved bits')
        expected[i] = header[i]
    same(header[12], header[13], 'ordinary query full caller word')
    same(header[15], header[16], 'event query full caller word')
    same(header[16], header[19], 'post-query caller word')
    expected[17:19] = [1, 1]
    expected[20:34] = guarded([1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000])
    expected[34:41] = guarded([1, 20, 12, 4, 4096])
    same(header, expected, 'complete header')
    instances = {}
    total_frames = total_pushes = callbacks = zero = 0
    for sequence, op in enumerate(operations(), 1):
        at = 64 + (sequence - 1) * RECORD_WORDS
        record = list(words[at:at + RECORD_WORDS])
        meta = record[:32]
        ref = instances.setdefault(op['slot'], Reference())
        before = ref.snapshot()
        previous = ref.calls
        kind, n = op['kind'], op['n']
        # Independently inspect full incoming/outgoing native words. Nonprocess
        # lifecycle records retain prior set/adapter/lane observations by contract.
        if kind != 5:
            need(meta[19] <= 0xFFFF and meta[19] == meta[20], f'record {sequence} full native MXCSR')
            controls = 0x9FC0 if kind in (1, 3) else 0x1F80
            need(meta[19] & ~0x3F == controls, f'record {sequence} native incoming controls')
            ref.mx = meta[19]
        need(meta[17] <= 0xFFFF and meta[18] <= 0xFFFF, f'record {sequence} outer MXCSR reserved bits')
        need((meta[17] & ~0x3F) == (meta[18] & ~0x3F), f'record {sequence} outer control bits')
        if kind in (1, 5):
            same(meta[17:19], [0x1FBF, 0x1FBF], f'record {sequence} finite saturated Host word')
            same(meta[19:21], [0x9FFF, 0x9FFF], f'record {sequence} finite native caller word')
            ref.host_input = [word(x) for x in op['x']] + [P] * (FRAMES - n)
            ref.host_output = [P] * FRAMES
        else:
            need(meta[17] & ~0x3F == 0x1F80, f'record {sequence} NRT outer controls')
        if kind == 2:
            if op['same_config']:
                ref.resets += 1
                ref.state[4] = 0x80000000
            else:
                ref.configures += 1
                ref.cap = op['cap']
                ref.state = [0x41554401, ref.cap, word(op['rate']), fingerprint, 0x80000000, word(F(1, 2))]
                ref.input, ref.output, ref.events = [P] * FRAMES, [P] * FRAMES, [P] * (3 * FRAMES)
                ref.lane = [P] * FRAMES
            ref.memory = F(0)
            ref.prepared, ref.raw = 1, 0
            ref.host_input = [0] * ref.cap + [P] * (FRAMES - ref.cap)
            ref.host_output = list(ref.host_input)
        elif kind == 1:
            ref.calls += 1
            callbacks += 1
            ref.raw, ref.set_status, ref.adapter = 0, UNSET, UNSET
            ref.set_mx, ref.event_count, ref.sync = 0, 0, P
            ref.lane = [P] * FRAMES
            if n == 0:
                zero += 1
                ref.state[5] = ref.sync = word(op['g'][0])
                ref.set_status = 0
                same(meta[26:28], [ref.mx, ref.mx], f'record {sequence} zero set full caller word')
                ref.set_mx = ref.mx
            else:
                ref.adapter, ref.event_count = 0, n
                ref.input, ref.output, ref.events = [P] * FRAMES, [P] * FRAMES, [P] * (3 * FRAMES)
                for frame, (x, gain) in enumerate(zip(op['x'], op['g'])):
                    # Each intermediate must encode exactly as binary32.
                    driven = F(x) * F(gain)
                    word(driven)
                    y = driven + ref.memory
                    half = ref.memory / 2
                    word(half)
                    ref.memory = half + driven
                    ref.input[frame], ref.output[frame] = word(x), word(y)
                    ref.events[3 * frame:3 * frame + 3] = [frame, 0, word(gain)]
                    ref.lane[frame] = word(gain)
                ref.state[4:6] = [word(ref.memory), word(op['g'][-1])]
                ref.host_output[:n] = ref.output[:n]
                total_frames += n
        elif kind == 3:
            ref.resets += 1
            ref.raw, ref.memory, ref.state[4] = 0, F(0), 0x80000000
        elif kind == 4:
            ref.flushes += 1
            ref.raw = UNSET
        elif kind == 5:
            ref.host_output[:n] = [0] * n
        elif kind == 6:
            ref.raw, ref.prepared, ref.state[0] = 0, 0, 0
        else:
            need(False, 'unknown oracle kind')
        # Inactive processing uses the smaller configured Host extent; padding
        # beyond capacity is retained poison in every record.
        need(ref.cap in (256, 512), 'configured finite capacity')
        status = 3 if kind == 5 else 0  # block.hpp: Continue, Tail, Sleep, Error.
        predicted = [kind, sequence, op['slot'], op['scenario'], n, op['pos'], 0, status,
                     ref.raw, ref.adapter, ref.event_count, previous, ref.calls,
                     ref.configures, ref.resets, ref.flushes, ref.set_status,
                     meta[17], meta[18], ref.mx, ref.mx, ref.sync, 0, 1, ref.cap,
                     fingerprint, ref.set_mx, ref.set_mx, 0, ref.prepared,
                     op['queue'], (1 << op['queue']) - 1]
        total_pushes += op['queue']
        same(meta, predicted, f'record {sequence} complete metadata')
        same(record[32:544], ref.lane, f'record {sequence} complete Lane')
        same(record[544:3118], before, f'record {sequence} complete prestate/buffers/guards')
        same(record[3118:5692], ref.snapshot(), f'record {sequence} complete poststate/buffers/guards')
        same(record[5692:6204], ref.host_input, f'record {sequence} complete Host input')
        same(record[6204:6716], ref.host_output, f'record {sequence} complete Host output')
    summary = list(words[64 + 53 * RECORD_WORDS:])
    expected_summary = [0] * RECORD_WORDS
    expected_summary[:5] = [9, RECORDS, RECORDS, 90153, 0]
    same(summary, expected_summary, 'complete final summary')
    same((callbacks, zero, total_frames, total_pushes), (35, 3, 59, 31), 'independent operation census')
    return {'status': 'C158_FINITE_CAPTURE_ACCEPTED', 'records': RECORDS, 'Model_callbacks': callbacks,
            'positive_callbacks': callbacks - zero, 'zero_callbacks': zero, 'inactive_Host_refusals': 1,
            'literal_frames_and_events': total_frames, 'captured_push_responses': total_pushes,
            'checks_reported': 90153, 'failures': 0, 'words_inspected': len(words),
            'capture_bytes': len(data), 'capture_sha256': hashlib.sha256(data).hexdigest(),
            'claims': 'Finite real-Host capture only; no general SDK sticky restoration, RT/performance/DAW/completion authority.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    args = parser.parse_args()
    with args.capture.open('rb') as stream:
        raw = stream.read(CAPTURE_BYTES + 1)
    print(json.dumps(read_capture(raw), sort_keys=True))
