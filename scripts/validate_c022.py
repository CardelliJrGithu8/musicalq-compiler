"""Read-only C022 retained evidence and source/Git validation."""
import argparse
from hashlib import sha256
import json
import subprocess
from record_c022 import ROOT, OUT, PREVIOUS, PREVIOUS_SHA, STATUS, EXPECTED_TESTS, digest, relative, hashes, check_hashes, source_paths, historical_paths, baseline_paths, artifact_paths, binary_controls, emission_controls, diagnostic_bindings, lifecycle_bindings, analysis_bindings, control_reports


def main():
    parser=argparse.ArgumentParser(); group=parser.add_mutually_exclusive_group()
    group.add_argument('--historical',action='store_true'); group.add_argument('--check-git-head',action='store_true')
    parser.add_argument('--require-independent-review',action='store_true'); args=parser.parse_args()
    path=OUT/'validation.json'; record=json.loads(path.read_text(encoding='utf-8'))
    assert record['schema']==1 and record['decision']=='C022' and record['status']==STATUS
    assert record['release_tests_total']==sum(record['release_test_group_counts'])==EXPECTED_TESTS
    assert record['candidate_default_off'] and not any(record[k] for k in ['plan_modified','default_changed','admission_changed','fallback','audio_runtime_performance_measured','compile_time_measured'])
    for key in ['artifact_hashes','historical_evidence_hashes','baseline_input_hashes','executables']: check_hashes(record[key])
    assert hashes(artifact_paths())==record['artifact_hashes'] and hashes(historical_paths())==record['historical_evidence_hashes']
    assert hashes(baseline_paths())==record['baseline_input_hashes']
    assert digest(PREVIOUS)==PREVIOUS_SHA==record['predecessor']['sha256']
    old=json.loads(PREVIOUS.read_text(encoding='utf-8')); prefix=old['test_artifact_root']+'/'
    assert record['tool_hashes']==old['tool_hashes']
    for name,expected in [('legacy_generated_byte_bindings',binary_controls(old)),('unchanged_public_emission_bindings',emission_controls(old))]:
        assert {row['previous_path']:row['sha256'] for row in record[name]}==expected
        for row in record[name]:
            assert row['path']==record['test_artifact_root']+'/'+row['previous_path'].removeprefix(prefix)
            assert digest(ROOT/row['path'])==row['sha256']
    assert set(record['source_archive'])==set(record['source_hashes'])
    for name,row in record['source_archive'].items(): assert digest(ROOT/row['path'])==row['sha256']==record['source_hashes'][name]
    attempt=ROOT/record['attempt']; snapshot=attempt/'pre-execution-review.md'
    assert 'C022_SOURCE_PROTOCOL_ACCEPTED' in snapshot.read_text(encoding='utf-8')
    assert json.loads((attempt/'pre-execution-hashes.json').read_text(encoding='utf-8'))==record['source_hashes']
    assert json.loads((attempt/'pre-execution-tools.json').read_text(encoding='utf-8'))=={'hashes':record['tool_hashes'],'versions':record['tool_versions']}
    if not args.historical:
        check_hashes(record['source_hashes']); assert hashes(source_paths()+[snapshot])==record['source_hashes']
    for row in record['commands']:
        assert row['exit_code']==row['expected_exit_code'] and digest(ROOT/row['log'])==row['sha256']
    root=ROOT/record['test_artifact_root']
    assert diagnostic_bindings(root)==record['diagnostic_bindings'] and len(record['diagnostic_bindings'])==70
    assert lifecycle_bindings(root)==record['lifecycle_bindings'] and len(record['lifecycle_bindings'])==391
    assert analysis_bindings(root)==record['analysis_bindings'] and control_reports(root)==record['control_reports']
    assert len(record['machine_cases'])==20 and sum(row['policy']=='first-frame' for row in record['machine_cases'])==10
    for row in record['machine_cases']:
        for key in ['object','dll','object_listing','listing']:
            if row[key] is not None: assert digest(ROOT/row[key]['path'])==row[key]['sha256']
        assert row['optimization'] in [0,3] and row['policy'] in ['legacy','first-frame'] and row['loaded']
        metadata=json.loads((ROOT/row['object']['path']).with_suffix('.metadata.json').read_text(encoding='utf-8'))
        assert metadata.get('llvm_interval_divisions','legacy')==row['policy'] and metadata['llvm_opt']==row['optimization']
    assert [x['name'] for x in record['cli_requests']]==['render-legacy','render-first-frame','invalid-backend','invalid-public','invalid-command','invalid-tick-render','invalid-policy']
    for row in record['cli_requests']:
        assert record['commands'][row['command_index']]['exit_code']==row['expected_exit_code']
        for key in ['input','wav']:
            if row[key] is not None: assert digest(ROOT/row[key]['path'])==row[key]['sha256']
        if row['expected_exit_code']!=0: assert not (ROOT/row['out_directory']).exists()
    assert record['cli_requests'][0]['wav']['sha256']==record['cli_requests'][1]['wav']['sha256']
    if args.require_independent_review:
        assert 'C022_INDEPENDENT_RETAINED_DATA_REVIEW_PASS' in (OUT.parent/'INDEPENDENT_REVIEW.md').read_text(encoding='utf-8')
        receipt=json.loads((OUT/'independent-review.json').read_text(encoding='utf-8'))
        assert receipt['status']=='C022_INDEPENDENT_REVIEW_PASS' and receipt['validation_sha256']==digest(path)
        check_hashes(receipt['evidence_hashes'])
    if args.check_git_head:
        checked=dict(record['source_hashes'])
        for p in OUT.parent.rglob('*'):
            if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc': checked[relative(p)]=digest(p)
        for name,value in checked.items(): assert sha256(subprocess.check_output(['git','show',f'HEAD:{name}'],cwd=ROOT)).hexdigest()==value,name
    print(json.dumps({'status':'C022_RETAINED_VALIDATION_PASS','tests':EXPECTED_TESTS,'inherited_equal':960,'emissions':187,'machine_cases':len(record['machine_cases']),'cli_requests':7,'independent_required':args.require_independent_review}))


if __name__=='__main__': main()
