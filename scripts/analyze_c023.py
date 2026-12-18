"""Exact C023 schedule and engineering gates; no native execution."""
from fractions import Fraction as F
import json
from pathlib import Path
import sys

SHAPES = [(1, 1), (256, 1), (256, 8), (256, 64), (256, 256), (4096, 4096)]
NAMES = ['candidate', 'legacy-aa', 'candidate-aa']


def schedule(run):
    state = (0xc023d00d ^ (run * 0x9e3779b9)) & 0xffffffff
    def shuffle(items):
        nonlocal state
        for i in range(len(items)-1, 0, -1):
            state = (state * 1664525 + 1013904223) & 0xffffffff
            j = state % (i+1); items[i], items[j] = items[j], items[i]
        return items
    tasks = []
    for round_id in range(2):
        for case_order, case in enumerate(shuffle(list(range(18)))):
            for comparison_order, comparison in enumerate(shuffle(list(range(3)))):
                tasks.append(dict(round=round_id, case=case, case_order=case_order, comparison=comparison,
                                  comparison_order=comparison_order, pair_order=shuffle(list(range(12)))))
    return tasks


def median(values):
    ordered = sorted(values); assert ordered
    n = len(ordered)
    return F(ordered[n//2]) if n % 2 else (F(ordered[n//2-1])+F(ordered[n//2]))/2


def rational(value):
    return {'numerator': value.numerator, 'denominator': value.denominator, 'display': float(value)}


def classify(rows, frequency, empty_p95, gain=False):
    assert len(rows) == 72
    floor = max(F(frequency, 10000), 32*max(1, empty_p95))
    strata = []; ratios = {}; floor_ok = all(arm['measurement']['batch_ticks'] > 0 for row in rows for arm in [row['a'], row['b']])
    for comparison in range(3):
        for round_id in range(2):
            for first in ['a', 'b']:
                selected = [r for r in rows if (r['comparison'], r['round'], r['first']) == (comparison, round_id, first)]
                assert len(selected) == 6
                a = [r['a']['measurement']['batch_ticks'] for r in selected]; b = [r['b']['measurement']['batch_ticks'] for r in selected]
                valid = min(median(a), median(b)) >= floor and all(x > 0 for x in a+b)
                floor_ok &= valid
                ratio = median([F(y, x) for x, y in zip(a, b)]) if all(a) else None
                ratios[comparison, round_id, first] = ratio
                strata.append({'comparison': NAMES[comparison], 'round': round_id, 'first': first,
                               'a_median_ticks': rational(median(a)), 'b_median_ticks': rational(median(b)),
                               'floor_pass': valid, 'b_over_a': rational(ratio) if ratio is not None else None})
    aa = [abs(v-1) for (c, _, _), v in ratios.items() if c and v is not None]
    e = max(aa, default=F(1)); aa_ok = len(aa) == 8 and e <= F(3, 100)
    candidate = [v for (c, _, _), v in ratios.items() if c == 0]
    gain_ok = not gain or all(v is not None and abs(v-1) <= F(3, 100) for v in candidate)
    valid = bool(floor_ok and aa_ok and gain_ok)
    benefit = valid and all(v < min(F(95, 100), 1-2*e) for v in candidate)
    regression = valid and all(v > max(F(105, 100), 1+2*e) for v in candidate)
    status = 'BENEFIT' if benefit else 'REGRESSION' if regression else 'NO_CLEAR_DIRECTION' if valid else 'INCONCLUSIVE_INSTRUMENT'
    return {'status': status, 'clock_pass': bool(floor_ok), 'AA_pass': aa_ok, 'Gain_unchanged_pass': gain_ok,
            'control_bias': rational(e), 'floor_ticks': rational(floor), 'strata': strata}


def analyze(raw):
    assert raw['decision'] == 'C023' and raw['phase'] == 'measure' and raw['status'] == 'C023_MEASURE_WORKER_PASS'
    assert raw['schedule'] == schedule(raw['run_index'])
    assert raw['case_count'] == 18 and len(raw['cases']) == 18 and len(raw['samples']) == 1296
    assert raw['timed_source_frames'] == 934281216 and raw['warmup_source_frames'] == 311427072
    assert raw['affinity']['cpu'] == 2 and raw['affinity']['mask'] == '0x0000000000000004'
    assert raw['affinity']['restored_mask'] == raw['affinity']['original_mask']
    frequency = raw['qpc_frequency_hz']; assert frequency > 0
    empty = raw['empty_clock_records']; assert len(empty) == 1024
    end = -1
    def interval(value):
        nonlocal end
        assert value['start_cpu'] == value['end_cpu'] == 2
        assert value['end_tick'] >= value['start_tick'] >= end
        assert value['batch_ticks'] == value['end_tick']-value['start_tick']
        end = value['end_tick']
    for item in empty: interval(item)
    p95 = sorted(item['batch_ticks'] for item in empty)[(1024*95+99)//100-1]
    expected = []
    for task in schedule(raw['run_index']):
        for pair_order, pair in enumerate(task['pair_order']):
            expected.append({k: v for k, v in task.items() if k != 'pair_order'} | {'pair': pair, 'pair_order': pair_order})
    for sequence, (row, wanted) in enumerate(zip(raw['samples'], expected)):
        assert row['sequence'] == sequence and all(row[k] == v for k, v in wanted.items())
        first = 'a' if (row['pair']+row['round']) % 2 == 0 else 'b'
        assert row['first'] == first and row['comparison_name'] == NAMES[row['comparison']]
        slots = [(row['round'], 3-row['round']), (row['round'], 1-row['round']), (2+row['round'], 3-row['round'])][row['comparison']]
        assert (row['a']['slot'], row['b']['slot']) == slots
        for key in [first, 'b' if first == 'a' else 'a']: interval(row[key]['measurement'])
        assert row['a']['input_pointer'] == row['b']['input_pointer'] and row['a']['output_pointer'] == row['b']['output_pointer']
        for field in ['final_output_fnv1a64', 'final_state_fnv1a64', 'final_parameters_fnv1a64']: assert row['a'][field] == row['b'][field]
    cells = []
    for case, info in enumerate(raw['cases']):
        assert info['id'] == case and (info['frames'], info['stride']) == SHAPES[case % 6]
        assert info['horizon_frames'] == (1048576 if case >= 12 else 16384)
        cells.append({'case': case, 'name': info['name'], 'frames': info['frames'], 'stride': info['stride'],
                      **classify([r for r in raw['samples'] if r['case'] == case], frequency, p95, case >= 12)})
    for cell in cells[:12]:
        if cells[12+cell['case'] % 6]['status'] == 'INCONCLUSIVE_INSTRUMENT':
            cell['own_status'] = cell['status']; cell['status'] = 'INCONCLUSIVE_GAIN_SCREEN'
    return {'run_index': raw['run_index'], 'empty_clock_p95_ticks': p95, 'cells': cells}


def self_test():
    def rows(candidate=900, aa=1000):
        return [dict(comparison=c, round=r, first='a' if (p+r) % 2 == 0 else 'b',
                     a={'measurement': {'batch_ticks': 1000}},
                     b={'measurement': {'batch_ticks': candidate if c == 0 else aa}})
                for c in range(3) for r in range(2) for p in range(12)]
    assert classify(rows(), 1000000, 1)['status'] == 'BENEFIT'
    assert classify(rows(1100), 1000000, 1)['status'] == 'REGRESSION'
    assert classify(rows(950), 1000000, 1)['status'] == 'NO_CLEAR_DIRECTION'
    assert classify(rows(900, 1030), 1000000, 1)['AA_pass']
    assert not classify(rows(900, 1031), 1000000, 1)['AA_pass']
    assert classify(rows(940, 1030), 1000000, 1)['status'] == 'NO_CLEAR_DIRECTION'
    assert classify(rows(1000), 1000000, 1, True)['status'] == 'NO_CLEAR_DIRECTION'
    assert not classify(rows(1031), 1000000, 1, True)['Gain_unchanged_pass']
    assert not classify(rows(), 100000000, 1)['clock_pass']
    zero = rows(); zero[0]['a']['measurement']['batch_ticks'] = 0
    assert not classify(zero, 1000000, 1)['clock_pass']
    reversal = rows(); reversal[0]['b']['measurement']['batch_ticks'] = 1200
    assert classify(reversal, 1000000, 1)['status'] == 'BENEFIT' # median, not every pair
    for item in reversal:
        if item['comparison'] == 0 and item['first'] == 'b': item['b']['measurement']['batch_ticks'] = 1100
    assert classify(reversal, 1000000, 1)['status'] == 'NO_CLEAR_DIRECTION'
    for run in range(3):
        tasks = schedule(run); assert len(tasks) == 108
        assert all(sorted(t['pair_order']) == list(range(12)) for t in tasks)
        assert len({(t['round'], t['case'], t['comparison']) for t in tasks}) == 108
    return {'status': 'C023_CONSTRUCTED_ANALYZER_CONTROLS_PASS', 'controls': 12, 'schedule_runs': 3}


def aggregate(analyses):
    decisions = []
    for case in range(12):
        values = [run['cells'][case]['status'] for run in analyses]
        if len(values) != 3: verdict = 'INCONCLUSIVE_NO_COMPLETE_CAMPAIGN'
        elif any(v.startswith('INCONCLUSIVE') for v in values): verdict = 'INCONCLUSIVE_CONTROLS'
        elif all(v == 'BENEFIT' for v in values): verdict = 'REPEATABLE_LOCAL_BENEFIT'
        elif all(v == 'REGRESSION' for v in values): verdict = 'REPEATABLE_LOCAL_REGRESSION'
        else: verdict = 'NO_REPEATABLE_DIRECTION'
        decisions.append({'case': case, 'run_statuses': values, 'decision': verdict})
    return decisions


if __name__ == '__main__':
    if sys.argv[1:] == ['--self-test']: print(json.dumps(self_test()))
    else: print(json.dumps(analyze(json.loads(Path(sys.argv[1]).read_text())), indent=2))
