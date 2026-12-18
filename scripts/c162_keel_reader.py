"""Independent finite C162 retained-byte reader; no SDK, Host or DLL execution."""
from __future__ import annotations

import argparse
from fractions import Fraction as F
import hashlib
import json
from pathlib import Path
import re
import struct

P, U = 0x7FC0A5A5, 0xFFFFFFFF
LEFT, RIGHT = 0x13579BDF, 0x2468ACE0
FP, IMAGE_BYTES = 6623332, 5632
GAIN_ID, BYPASS_ID = 0x4ADC429D, 0x591FD9F2
RECORDS, RECORD_WORDS, CAPACITY = 18, 6308, 64
CAPTURE_BYTES = 256 + RECORDS * RECORD_WORDS * 4
CPP_SHA = 'a11c8c00d3eb97b05bb611f995dca9ac98a37096c8bfcf86e70729dcc4dd3266'
WIRE_SHA = 'c0b3157b46a5884ccbb73bcbd6b9bd4295b0afd59385ee4ad6e8611101910cb2'
MODEL_SHA = 'e34f759569272d0ac09a325aa02cd181b553bc026d4ec9576987da466fd2b2e1'
INITIAL_CONTEXT_STATE = 146958
CHECKS = [7, 13, 20, 93, 101, 107, 113, 120, 200, 205, 282, 357, 434,
          440, 446, 451, 456, 464]


def need(ok, label):
    if not ok:
        raise ValueError('C162 capture refused: ' + label)


def same(actual, expected, label):
    if actual != expected:
        if isinstance(actual, (list, tuple)) and isinstance(expected, (list, tuple)):
            at = next((i for i, (a, b) in enumerate(zip(actual, expected)) if a != b),
                      min(len(actual), len(expected)))
            raise ValueError(f'C162 capture refused: {label} first differing word {at}')
        raise ValueError('C162 capture refused: ' + label)


def word(value):
    """Require exact binary32 representation of each independent rational."""
    value = F(value)
    raw = struct.pack('<f', float(value))
    need(F(struct.unpack('<f', raw)[0]) == value, 'rounding-dependent oracle')
    return struct.unpack('<I', raw)[0]


def double(value):
    return list(struct.unpack('<2I', struct.pack('<d', float(value))))


def integer(value):
    return [value & U, (value >> 32) & U]


def guarded(values):
    return [LEFT, *values, RIGHT]


def nrt_mx(value, label):
    need(type(value) is int and 0 <= value <= 0xFFFF and value & ~0x3F == 0x1F80,
         label + ' reserved/control bits')
    return value


def trajectories():
    """Independent recurrence and literal alternatives, not consumer readback."""
    step_gains = [F(1, 2)] * 3 + [F(3, 2)] * 2 + [F(1, 4)]
    curve_gains = [F(3, 4), F(1), F(5, 4), F(3, 2), F(3, 2), F(1, 4)]
    outputs = []
    for gains in (step_gains, curve_gains):
        memory, ys = F(0), []
        for gain in gains:
            y = gain + memory
            half = memory / 2
            word(y)
            word(half)
            memory = half + gain
            word(memory)
            ys.append(y)
        outputs.append(ys)
    literal_step = [F(1, 2), F(1), F(5, 4), F(19, 8), F(55, 16), F(87, 32)]
    literal_curve = [F(3, 4), F(7, 4), F(21, 8), F(55, 16), F(127, 32), F(191, 64)]
    same(outputs[0], literal_step, 'step rational/literal agreement')
    same(outputs[1], literal_curve, 'curve rational/literal agreement')
    need(all(a != b for a, b in zip(*outputs)), 'six-sample diagnostic discriminator')
    return step_gains, curve_gains, *outputs


def incoming_context(final=False):
    if final:
        return [1, 0, *double(48000), *integer(96000), *integer(1000),
                *double(999), 13, 7, *double(9), *double(8), *double(8), *double(16)]
    return [1, INITIAL_CONTEXT_STATE, *double(48000), *integer(48000), *integer(0),
            *double(96), 3, 4, *double(F(5, 2)), *double(2), *double(2), *double(4)]


def block_context(callback, frames, position, final=False):
    a = [0] * 64
    # Local callback position is separate from project transport time.
    a[:9] = [1, callback, frames, *integer(position), int(callback == 1), 1, 1, 1]
    if final:
        a[9:19] = [0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
        a[19:23] = [*double(120), 4, 4]
        a[31:35] = [*integer(96000), *double(2)]
    else:
        a[9:19] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 0]
        a[19:31] = [*double(96), 3, 4, *double(F(5, 2)), *double(2), *double(2), *double(4)]
        a[31:35] = [*integer(48000), *double(1)]
    return a


class State:
    """Logical/native storage oracle; no provider or old-reader imports."""
    def __init__(self, policy):
        self.policy = policy
        # Prospective exact positive status requires actual machine-code admission before DSP.
        self.positive_mx = 0x1FA0 if policy == 'curves' else 0x9FFF
        self.flush_mx = 0x1F80 if policy == 'curves' else 0x9FFF
        self.lane_facts = [0, U, U, 0]
        self.available = self.running = False
        self.configured = False
        self.lifecycle = 0
        self.gain = F(1, 2)
        self.memory = F(0)
        self.state = [P] * 6
        self.input = [P] * 512
        self.output = [P] * 512
        self.events = [P] * 1536
        self.lane = [P] * 512
        self.host_input, self.host_output = [P] * CAPACITY, [P] * CAPACITY
        self.context = [0, 0] + [U] * 62
        self.raw = self.adapter = self.set_status = U
        self.mx = self.set_mx = 0
        self.event_count = self.calls = self.configures = self.flushes = 0
        self.prepared = self.capacity = 0
        self.callback_equal = self.callback_overlap = U
        self.commands = self.probes = self.processes = self.sets = 0
        self.frames = self.positive = self.zeros = self.point_reads = 0

    def control(self):
        return ([1, word(self.gain), 0, 0, 1, self.lifecycle, 0, 0]
                if self.available else [0] + [U] * 7)

    def probe(self):
        if not self.available or not self.running:
            return [0] + [U] * 3
        self.commands += 1
        if not self.configured:
            return [0] + [U] * 3
        self.probes += 1
        return [1, word(self.gain), 0, 0]

    def snapshot(self):
        return (guarded(self.state) + guarded(self.input) + guarded(self.output) + guarded(self.events)
                if self.available else [U] * 2574)

    def model(self):
        if not self.available:
            return [U] * 24
        return [self.raw, self.adapter, self.event_count, self.calls, self.configures, 0,
                self.flushes, self.set_status, self.mx, self.mx, P, self.set_mx, self.set_mx,
                0, self.prepared, self.callback_equal, self.callback_overlap, 0, 1, self.capacity,
                0, 0, 0, 0]

    def host(self):
        return guarded(self.host_input) + guarded(self.host_output)

    def observation(self):
        return (self.control(), self.probe(), self.model(), self.snapshot(),
                list(self.context) if self.available else [U] * 64,
                self.host(), int(self.available), int(self.running),
                list(self.lane_facts) if self.available else [0, U, U, U])

    def positive_call(self, gains, position):
        n = len(gains)
        self.calls += 1
        self.event_count, self.raw, self.adapter = n, 0, 0
        self.set_status, self.set_mx, self.mx = U, 0, self.positive_mx
        self.callback_equal = self.callback_overlap = 0
        self.input, self.output, self.events = [P] * 512, [P] * 512, [P] * 1536
        self.lane = [P] * 512
        for local, gain in enumerate(gains):
            self.input[local] = word(1)
            self.output[local] = word(gain + self.memory)
            half = self.memory / 2
            word(half)
            self.memory = half + gain
            self.lane[local] = word(gain)
            self.events[local * 3:local * 3 + 3] = [local, 0, word(gain)]
        self.gain = gains[-1]
        self.state[4:6] = [word(self.memory), word(self.gain)]
        self.host_output = self.output[:CAPACITY]
        self.frames += n
        self.positive += 1
        kind = 2 if self.policy == 'curves' else (0 if self.positive == 2 else 1)
        self.lane_facts = [1, kind, n, self.positive]
        self.context = block_context(self.positive, n, position, final=self.positive == 3)


def read_capture(data, expected_policy, image_bytes=IMAGE_BYTES, fingerprint=FP):
    need(expected_policy in ('point', 'curves'), 'external fixed policy')
    policy_id = int(expected_policy == 'curves')
    need(type(data) is bytes and len(data) == CAPTURE_BYTES, 'exact complete capture extent')
    need(image_bytes == IMAGE_BYTES and fingerprint == FP, 'finite admitted image profile')
    words = struct.unpack('<' + str(len(data) // 4) + 'I', data)
    sg, cg, sy, cy = trajectories()
    gains, outputs, other_outputs = (cg, cy, sy) if policy_id else (sg, sy, cy)
    header = list(words[:64])
    wanted = [0] * 64
    wanted[:11] = [0x32363143, 0x3254554F, 2, 64, RECORD_WORDS, 24, 512, FP, 24, IMAGE_BYTES, 0]
    for at in (12, 13, 15, 16, 19):
        wanted[at] = nrt_mx(header[at], 'query MXCSR')
    need(header[12] == header[13] == header[15] == header[16] == header[19],
         'complete query caller-word preservation')
    wanted[17:19] = [1, 1]
    wanted[20:34] = guarded([1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000])
    wanted[34:41] = guarded([1, 20, 12, 4, 4096])
    wanted[41:57] = [64, 18, 2, 6, 3, 1, GAIN_ID, BYPASS_ID, 2574, 132, 64, 256, 5, 3, 1, 1]
    wanted[60:64] = [policy_id, 1, 48000, 0x9E7C1208]
    same(header, wanted, 'complete guarded header and external policy')
    state = State(expected_policy)
    mapping = [2, 0, GAIN_ID, 0, 1, *double(F(1, 4)), *double(F(1, 2)), *double(F(3, 4)), 0, BYPASS_ID]
    frames_at = {4: (1, 0), 9: (4, 0), 11: (1, 4), 12: (0, 5), 13: (1, 5)}
    sdk_status = {1: 0, 2: 0, 3: 1, 4: 1, 5: 0, 7: 0, 8: 0, 9: 0, 11: 0,
                  12: 0, 13: 0, 14: 0, 15: 0, 17: 0}
    worker_ops = {3, 4, 8, 9, 11, 12, 13, 14}
    current_native = {7, 9, 11, 13, 16}
    for seq in range(1, RECORDS + 1):
        start = 64 + (seq - 1) * RECORD_WORDS
        record = list(words[start:start + RECORD_WORDS])
        meta = record[:256]
        n, position = frames_at.get(seq, (0, 0))
        if seq in frames_at:
            state.point_reads = 0
            if n:
                state.host_input = [word(1)] * n + [P] * (CAPACITY - n)
                state.host_output = [P] * CAPACITY
        before = state.observation()
        if seq == 1:
            state.available = state.running = True
        elif seq in worker_ops:
            state.commands += 1
            if seq in {3, 8, 14}:
                state.sets += 1
                if seq == 14:
                    state.running = False
            else:
                state.processes += 1
                if seq in {9, 11, 13}:
                    begin = state.frames
                    state.positive_call(gains[begin:begin + n], position)
                    if seq == 9:
                        state.point_reads = 1
                elif seq == 12:
                    state.gain = F(1, 4)
                    state.point_reads = 1
                    state.zeros += 1
                    state.flushes += 1
                    state.raw, state.mx = U, state.flush_mx
        elif seq == 7:
            state.configured, state.lifecycle = True, 2
            state.capacity, state.configures, state.prepared, state.raw = 64, 1, 1, 0
            state.state = [0x41554401, 64, word(48000), FP, 0x80000000, word(F(1, 2))]
            state.mx = nrt_mx(meta[80], 'prepare Native MXCSR')
        elif seq == 15:
            state.lifecycle = 1
        elif seq == 16:
            state.prepared, state.raw, state.state[0] = 0, 0, 0
            state.mx = nrt_mx(meta[80], 'release Native MXCSR')
        elif seq == 17:
            state.available = False
        after = state.observation()
        want = [0] * 256
        want[:15] = [seq, seq, n, position, sdk_status.get(seq, U), int(seq in current_native),
                     int(seq in worker_ops), 0x1FBF if seq in worker_ops else 0x1F80,
                     0x1FBF if seq in worker_ops else nrt_mx(meta[8], 'main caller MXCSR'),
                     0, CHECKS[seq - 1], before[6], after[6], before[7], after[7]]
        want[18] = U
        if seq in (9, 13):
            want[15:17] = [1, INITIAL_CONTEXT_STATE if seq == 9 else 0]
            want[128:148] = incoming_context(final=seq == 13)
        if seq in (9, 12):
            want[17:21] = [1, 3 if seq == 9 else 0, *double(F(3, 4) if seq == 9 else F(1, 8))]
        attached = int(2 <= seq <= 16)
        want[21:32] = [GAIN_ID, BYPASS_ID, 0, CAPACITY, 0, 0, attached, attached, 1, 1, state.frames]
        want[32:45] = mapping
        want[45:48] = [1, *double(F(1, 4) if seq >= 6 else 0)]
        want[48:64] = before[0] + after[0]
        want[64:72] = before[1] + after[1]
        want[72:120] = after[2] + before[2]
        want[120:124] = [state.commands, state.probes, state.processes, state.sets]
        want[124:128] = [2, 1, 0, 0] if seq == 18 else [U] * 4
        if seq == 5:
            want[148:163] = [1, 1, *double(48000), 64,
                             *double(F(48000) + F(1, 2**20)), 64,
                             *double(48000), 65, 3, 0, 0, 1]
        want[176:200] = [word(x) for values in (sy, cy, sg, cg) for x in values]
        want[200:208] = [policy_id if state.frames == 6 else U,
                         0 if policy_id else state.frames,
                         state.frames if policy_id else 0, state.positive,
                         state.zeros, state.point_reads, 1, 1]
        want[222:230] = before[8] + after[8]
        same(meta, want, f'record {seq} complete metadata/status/roles/lifecycle/counters')
        same(record[256:768], state.lane if state.available else [U] * 512,
             f'record {seq} complete retained Lane')
        same(record[768:3342], before[3], f'record {seq} complete Native before/guards/tails')
        same(record[3342:5916], after[3], f'record {seq} complete Native after/guards/tails')
        same(record[5916:6048], before[5], f'record {seq} complete Host before/guards/tails')
        same(record[6048:6180], after[5], f'record {seq} complete Host after/guards/tails')
        same(record[6180:6244], before[4], f'record {seq} complete copied context before')
        same(record[6244:6308], after[4], f'record {seq} complete copied context after')
    need((state.frames, state.positive, state.zeros, state.calls, state.configures,
          state.flushes, state.commands, state.probes, state.processes, state.sets) ==
         (6, 3, 1, 3, 1, 1, 34, 14, 5, 3), 'finite phase/callback/worker census')
    return {'status': 'C162_FINITE_NORMALIZED_CURVE_CAPTURE_ACCEPTED' if policy_id else
                      'C162_FINITE_POINT_TARGET_CAPTURE_ACCEPTED',
            'external_expected_policy': expected_policy,
            'SDK_interpolation_requirement': 'FINITE_SDK_LINEAR_PROFILE_ACCEPTED' if policy_id else
                                             'SDK_LINEAR_NOT_MET',
            'records': RECORDS, 'words_inspected': len(words), 'positive_frames': 6,
            'positive_Model_callbacks': 3, 'Model_flushes': 1, 'SDK_process_entries': 5,
            'Native_body_calls_source_derived': 5, 'Native_preflight_queries': 2,
            'accepted_policy_gain_bits': [word(x) for x in gains],
            'accepted_policy_output_bits': [word(x) for x in outputs],
            'other_policy_oracle_output_bits': [word(x) for x in other_outputs],
            'accepted_final_memory_bits': word(state.memory),
            'SDK_setup_requests': 3, 'intended_setup_refusals': 2,
            'extra_observational_Lane_getters_source_derived': 3,
            'positive_callback_MXCSR': state.positive_mx, 'zero_callback_MXCSR': state.flush_mx,
            'preexecution_machine_code_FP_order_admission_required': True,
            'six_output_differences': 6, 'failures': 0, 'reported_checks': CHECKS[-1],
            'capture_bytes': len(data), 'capture_sha256': hashlib.sha256(data).hexdigest(),
            'source_bindings': {'CPP_SHA256': CPP_SHA, 'wire_SHA256': WIRE_SHA,
                                'unchanged_Model_header_SHA256': MODEL_SHA},
            'scope': 'Exact externally selected six-frame headless policy capture with full storage/context and canonical Lane facts. '
                     'Finite normalized arithmetic acceptance is separate from generic SDK, DAW, installed bundle, '
                     'RT, timing, concurrency, production and pre-execution machine-code admission.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('expected_sha256')
    parser.add_argument('expected_policy', choices=('point', 'curves'))
    args = parser.parse_args()
    need(re.fullmatch('[0-9a-f]{64}', args.expected_sha256) is not None, 'external capture digest syntax')
    with args.capture.open('rb') as stream:
        data = stream.read(CAPTURE_BYTES + 1)
    need(hashlib.sha256(data).hexdigest() == args.expected_sha256, 'external capture digest')
    print(json.dumps(read_capture(data, args.expected_policy), sort_keys=True))
