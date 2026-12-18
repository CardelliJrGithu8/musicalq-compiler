"""Read-only entry qualification/provenance checks; never invokes a recorder."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parent.parent
HOME = ROOT/'docs/development/C024/evidence'
ART = ROOT/'artifacts/development-C024'
CONTROLS = {'early-valid','early-malformed','early-empty','early-directory',
            'early-empty-reservation','early-directory-reservation','early-outcome-only',
            'outside-namespace-refusal','noncanonical-namespace-refusal','early-broken-symlink',
            'actual-C023-refusal','concrete-successor-refusal','concrete-timeout-retention',
            'success-and-no-repeat','receipt-before-body','receipt-during-body','ownership-refusal',
            'reservation-sync-failure','partial-publication-refusal','failed-body-explicit-fresh-recovery',
            'recovery-destination-refusal','malformed-recovery-marker-refusal','abandoned-child-refusal',
            'two-process-reservation','receipt-during-claim'}


def digest(path): return sha256(Path(path).read_bytes()).hexdigest()


def main():
    parser=argparse.ArgumentParser();parser.add_argument('--require-independent-review',action='store_true');parser.add_argument('--check-git-head',action='store_true');args=parser.parse_args()
    path=HOME/'validation.json';record=json.loads(path.read_bytes())
    assert (record['schema'],record['decision'],record['status'])==(1,'C024','C024_ENTRY_QUALIFICATION_PASS')
    assert not record['performance_measured'] and not record['compiler_or_native_execution'] and record['guard_required_before_future_campaign_body']
    attempt=ROOT/record['attempt']
    assert attempt.resolve()==attempt and attempt.parent==ART and re.fullmatch(r'attempt-[0-9]{2,}',attempt.name)
    for mapping in ['source_hashes','C023_source_hashes','C023_evidence_hashes','artifact_hashes']:
        for name,h in record[mapping].items():
            candidate=ROOT/name;assert candidate.resolve().is_relative_to(ROOT),name
            if mapping=='artifact_hashes':assert candidate.resolve().is_relative_to(attempt),name
            assert digest(candidate)==h,name
    actual_artifacts={p.relative_to(ROOT).as_posix():digest(p) for p in attempt.rglob('*') if p.is_file()}
    assert actual_artifacts==record['artifact_hashes']
    current={p.relative_to(ROOT).as_posix():digest(p) for p in (ROOT/'docs/development/C023').rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc'}
    assert current==record['C023_evidence_hashes']
    frozen=json.loads((attempt/'pre-execution.json').read_bytes())
    assert frozen=={'sources':record['source_hashes'],'C023_source_hashes':record['C023_source_hashes'],'C023_evidence_hashes':record['C023_evidence_hashes']}
    for name,h in record['source_hashes'].items(): assert digest(attempt/'sources'/name)==h,name
    assert (ROOT/'docs/development/C024/INDEPENDENT_REVIEW.md').read_bytes().startswith((attempt/'pre-execution-review.md').read_bytes())
    assert 'C024_SOURCE_PROTOCOL_ACCEPTED' in (attempt/'pre-execution-review.md').read_text()
    marker=(HOME/'.campaign-entry.json').read_bytes();identity=json.loads(marker);outcome=json.loads((HOME/'.campaign-outcome.json').read_bytes())
    assert type(identity['schema']) is int and identity['schema']==1 and identity['home']==str(HOME)
    assert len(identity['token'])==32 and all(c in '0123456789abcdef' for c in identity['token'])
    assert outcome=={'schema':1,'status':'PUBLISHED','reservation_sha256':sha256(marker).hexdigest(),'receipt_sha256':digest(path)}
    controls=record['controls'];home=attempt/'controls';assert json.loads((home/'results.json').read_bytes())==controls
    assert controls['status']=='C024_GUARD_CONTROLS_PASS' and not controls['native_or_compiler_execution']
    assert len(set(controls['controls']))==controls['passed']==len(controls['controls'])
    assert controls['passed']+len(controls['skipped'])==25
    assert set(controls['controls'])==CONTROLS-({item['control'] for item in controls['skipped']})
    if controls['skipped']:
        assert len(controls['skipped'])==1 and controls['skipped'][0]['control']=='early-broken-symlink'
        assert not os.path.lexists(home/'broken-receipt/validation.json')
    else:
        assert (home/'broken-receipt/validation.json').is_symlink() and not (home/'broken-receipt/validation.json').exists()
    assert (home/'directory-receipt/validation.json').is_dir() and (home/'directory-reservation/.campaign-entry.json').is_dir()
    assert (home/'concrete-entry/validation.json').read_bytes()==b'prior' and not (home/'forbidden-artifacts').exists()
    winner=list((home/'concurrent').glob('body-*'));assert len(winner)==1
    assert json.loads((home/'concurrent/validation.json').read_bytes())['winner']==winner[0].name[5:]
    assert (home/'failed-body/partial-work.bin').read_bytes()==b'preserve me'
    recovery=json.loads((home/'recovered/recovery.json').read_bytes());assert recovery['previous_entry_preserved']
    assert recovery['reservation_sha256']==digest(home/'failed-body/.campaign-entry.json') and recovery['outcome_sha256']==digest(home/'failed-body/.campaign-outcome.json')
    assert not (home/'abandoned/validation.json').exists() and not (home/'abandoned-recovery').exists()
    command=json.loads((attempt/'controls-command.json').read_bytes());assert command=={'argv':record['argv'],'exit_code':0} and record['exit_code']==0
    if args.require_independent_review:
        independent=json.loads((HOME/'independent-review.json').read_bytes())
        assert independent['status']=='C024_INDEPENDENT_RETAINED_REVIEW_PASS' and independent['validation_sha256']==digest(path)
        assert 'C024_INDEPENDENT_RETAINED_REVIEW_PASS' in (ROOT/'docs/development/C024/INDEPENDENT_REVIEW.md').read_text()
        for name,h in independent['evidence_hashes'].items(): assert digest(ROOT/name)==h,name
    if args.check_git_head:
        names=[n for n in record['source_hashes'] if not n.startswith('artifacts/')]
        names += [p.relative_to(ROOT).as_posix() for p in (ROOT/'docs/development/C024').rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc']
        for name in set(names): assert sha256(subprocess.check_output(['git','show','HEAD:'+name],cwd=ROOT)).hexdigest()==digest(ROOT/name),name
    print(json.dumps({'status':'C024_RETAINED_VALIDATION_PASS','controls':controls['passed'],'unexecuted':len(controls['skipped']),'native_execution':False,'independent_required':args.require_independent_review}))


if __name__=='__main__':main()
