"""Read-only current/historical C023 provenance and gate validation."""
import argparse
from fractions import Fraction
import json
from hashlib import sha256
import subprocess
from record_c023 import ROOT, OUT, ART, PRIOR, BASE, digest, hashes, check_hashes, source_paths, historical_paths, artifact_paths, bind_worker
from analyze_c023 import analyze, aggregate


def quiet_pass(report):
    if report.get('active_processor_groups') != 1 or report.get('errors') or report.get('close_query_status') != 0: return False
    calls = report.get('api_calls', [])
    if [c['api'] for c in calls] != ['PdhOpenQueryW','PdhAddEnglishCounterW','PdhAddEnglishCounterW','PdhCollectQueryData-prime'] or any(c['status'] != 0 for c in calls): return False
    if report['known_build_processes_before'] or report['known_build_processes_after']: return False
    if len(report['intervals']) != 10: return False
    paths = [r'\Processor(_Total)\% Processor Time', r'\Processor(2)\% Processor Time']
    last = report['priming_qpc']; frequency = report['qpc_frequency_hz']
    for index,row in enumerate(report['intervals']):
        if row['index'] != index or row['start_qpc'] != last or row['end_qpc']-last < frequency or row['collect_status'] != 0: return False
        if [v['path'] for v in row['counters']] != paths: return False
        for value in row['counters']:
            if value['api_status'] != 0 or value['counter_status'] not in [0,1] or value['percent'] is None: return False
            if not 0 <= Fraction(value['percent']) < 10: return False
        last = row['end_qpc']
    return True


def main():
    parser = argparse.ArgumentParser(); group = parser.add_mutually_exclusive_group()
    group.add_argument('--historical',action='store_true'); group.add_argument('--check-git-head',action='store_true')
    parser.add_argument('--require-independent-review',action='store_true'); args = parser.parse_args()
    path = OUT/'validation.json'; record = json.loads(path.read_text())
    assert record['schema'] == 1 and record['decision'] == 'C023' and record['base_commit'] == BASE
    assert record['status'] in ['C023_MEASUREMENT_CAMPAIGN_COMPLETE','INCONCLUSIVE_QUIET']
    assert not record['compiler_changed'] and not record['default_changed']
    for field in ['artifact_hashes','historical_evidence_hashes']: check_hashes(record[field])
    assert hashes(artifact_paths()) == record['artifact_hashes'] and hashes(historical_paths()) == record['historical_evidence_hashes']
    assert set(record['source_archive']) == set(record['source_hashes'])
    for name,row in record['source_archive'].items(): assert digest(ROOT/row['path']) == row['sha256'] == record['source_hashes'][name]
    attempt = ROOT/record['attempt']; snapshot = attempt/'pre-execution-review.md'
    assert 'C023_SOURCE_PROTOCOL_ACCEPTED' in snapshot.read_text()
    assert json.loads((attempt/'pre-execution-hashes.json').read_text()) == record['source_hashes']
    assert json.loads((attempt/'pre-execution-tools.json').read_text()) == record['tool_hashes']
    if not args.historical:
        check_hashes(record['source_hashes']); assert hashes(source_paths()+[snapshot]) == record['source_hashes']
    assert digest(ROOT/record['executable']['path']) == record['executable']['sha256']
    assert digest(ROOT/record['incoming_handoff']['path']) == record['incoming_handoff']['sha256']
    verify = ROOT/record['workers'][0]['path']; raw = bind_worker(verify)
    assert raw['status'] == 'C023_VERIFY_WORKER_PASS' and raw['phase'] == 'verify'
    assert raw['pair_count'] == len(raw['samples']) == 0 and raw['warmup_source_frames'] == raw['timed_source_frames'] == 0
    assert raw['preflight_source_frames'] == 25952256 and raw['affinity']['restored_mask'] == raw['affinity']['original_mask']
    analyses = []
    for index,(worker,gate) in enumerate(zip(record['workers'][1:],record['quiet_gates'])):
        assert worker['run_index'] == gate['run_index'] == index
        qp = ROOT/gate['path']; assert digest(qp) == gate['sha256']; qr = json.loads(qp.read_text())
        assert quiet_pass(qr) == qr['gate_pass'] == gate['gate_pass']
        directory = ROOT/worker['directory']
        if qr['gate_pass']:
            result = bind_worker(directory/'results.json'); assert result['post_go_elapsed_seconds'] <= 300
            analyses.append(analyze(result))
        else:
            prepared = bind_worker(directory/'prepared.json')
            assert prepared['timed_pairs'] == prepared['warmup_pairs'] == 0
            stopped = json.loads((directory/'gate-aborted.json').read_text())
            assert stopped['timed_pairs'] == stopped['warmup_pairs'] == 0
            restored = json.loads((directory/'gate-stop.json').read_text())
            assert restored['affinity']['restored_mask'] == restored['affinity']['original_mask']
            assert (directory/'abort.json').exists() and not any((directory/n).exists() for n in ['go.json','results.json','pairs-progress.json'])
            assert index == len(record['quiet_gates'])-1 and record['status'] == 'INCONCLUSIVE_QUIET'
    assert analyses == record['analyses'] and record['completed_timing_runs'] == len(analyses)
    assert record['campaign_decisions'] == aggregate(analyses)
    assert record['completed_pairs'] == len(analyses)*1296 and record['performance_measured'] == bool(analyses)
    if record['status'] == 'C023_MEASUREMENT_CAMPAIGN_COMPLETE': assert len(analyses) == len(record['quiet_gates']) == 3
    for command in record['commands']:
        assert digest(ROOT/command['log']) == command['sha256']
        assert command['exit_code'] == (1 if command['argv'][-1] == 'measure' and not record['quiet_gates'][-1]['gate_pass'] and command is record['commands'][-1] else 0)
    if args.require_independent_review:
        receipt = json.loads((OUT/'independent-review.json').read_text())
        assert receipt['status'] == 'C023_INDEPENDENT_RETAINED_DATA_PASS' and receipt['validation_sha256'] == digest(path)
        assert 'C023_INDEPENDENT_RETAINED_DATA_REVIEW_PASS' in (OUT.parent/'INDEPENDENT_REVIEW.md').read_text()
        check_hashes(receipt['evidence_hashes'])
    if args.check_git_head:
        checked = dict(record['source_hashes'])
        checked.update(hashes([p for p in OUT.parent.rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix != '.pyc']))
        for name,value in checked.items(): assert sha256(subprocess.check_output(['git','show',f'HEAD:{name}'],cwd=ROOT)).hexdigest() == value, name
    print(json.dumps({'status':'C023_RETAINED_VALIDATION_PASS','outcome':record['status'],'completed_timing_runs':len(analyses),'completed_pairs':record['completed_pairs'],'independent_required':args.require_independent_review}))


if __name__ == '__main__': main()
