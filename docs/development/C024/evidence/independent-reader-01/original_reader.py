from hashlib import sha256
import json, os, re
from pathlib import Path
root=Path.cwd().resolve(); home=root/'docs/development/C024/evidence'
def digest(p): return sha256(Path(p).read_bytes()).hexdigest()
def unique(pairs):
    value={}
    for key,item in pairs:
        assert key not in value, ('duplicate JSON key',key)
        value[key]=item
    return value
def read(p): return json.loads(Path(p).read_bytes(),object_pairs_hook=unique)
def rel(p): return p.relative_to(root).as_posix()
path=home/'validation.json'; data=read(path)
assert (data['schema'],data['decision'],data['status'])==(1,'C024','C024_ENTRY_QUALIFICATION_PASS')
assert data['compiler_or_native_execution'] is False and data['performance_measured'] is False and data['guard_required_before_future_campaign_body'] is True
assert data['base_commit']=='ae0ec2ef1d64210e7a84215b38203dfbb07913da'
attempt=root/data['attempt']; assert attempt.resolve()==attempt and attempt.parent==root/'artifacts/development-C024' and re.fullmatch(r'attempt-[0-9]{2,}',attempt.name)
expected_sources={'scripts/campaign_entry.py':'07f8b30e9d89b212174ac719d014ea6c23bb9d8d0db2f1547d2ee0838c9ef0d1','scripts/record_c024.py':'ddf5abeb8cbb2128ebd73b55e4499164677a787d1b23e1343fb3e7b6a2619da5','scripts/validate_c024.py':'361af343a593c43d611f67109d82337adcaee853a345f19fe635cf1c2223be57','tests/campaign_entry.py':'3593b0c5b095824148bcdddb9ade619a1ad246e45e9b48767b202ff35753060b','docs/development/C024/EXPERIMENT.md':'60dd098f999add2694a1f4b9e290262365da9ff87639b5104f041b68b8611971'}
expected_sources[rel(attempt/'pre-execution-review.md')]=digest(attempt/'pre-execution-review.md')
assert data['source_hashes']==expected_sources
bound={}
for key in ['source_hashes','C023_source_hashes','C023_evidence_hashes','artifact_hashes']:
    for name,h in data[key].items():
        p=root/name; assert p.resolve().is_relative_to(root)
        if key=='artifact_hashes': assert p.resolve().is_relative_to(attempt)
        assert digest(p)==h,(key,name)
        assert name not in bound or bound[name]==h
        bound[name]=h
actual={rel(p):digest(p) for p in attempt.rglob('*') if p.is_file()}
assert actual==data['artifact_hashes']
old=read(root/'docs/development/C023/evidence/validation.json')
assert old['source_hashes']==data['C023_source_hashes'] and old['status']=='INCONCLUSIVE_QUIET'
assert old['completed_timing_runs']==0 and old['completed_timing_pairs']==0
historical={rel(p):digest(p) for p in (root/'docs/development/C023').rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc'}
assert historical==data['C023_evidence_hashes']
freeze=read(attempt/'pre-execution.json')
assert freeze=={'sources':data['source_hashes'],'C023_source_hashes':data['C023_source_hashes'],'C023_evidence_hashes':data['C023_evidence_hashes']}
for name,h in data['source_hashes'].items(): assert digest(attempt/'sources'/name)==h
review=(attempt/'pre-execution-review.md').read_bytes()
assert (root/'docs/development/C024/INDEPENDENT_REVIEW.md').read_bytes().startswith(review) and b'C024_SOURCE_PROTOCOL_ACCEPTED' in review
marker=home/'.campaign-entry.json'; identity=read(marker)
assert set(identity)=={'schema','token','home'} and type(identity['schema']) is int and identity['schema']==1
assert identity['home']==str(home) and isinstance(identity['token'],str) and re.fullmatch('[0-9a-f]{32}',identity['token'])
outcome=read(home/'.campaign-outcome.json')
assert outcome=={'schema':1,'status':'PUBLISHED','reservation_sha256':digest(marker),'receipt_sha256':digest(path)}
for p in [path,marker,home/'.campaign-outcome.json']: bound[rel(p)]=digest(p)
controls=data['controls']; cells=attempt/'controls'
assert read(cells/'results.json')==controls and read(attempt/'controls.log')==controls
all_names={'early-valid','early-malformed','early-empty','early-directory','early-empty-reservation','early-directory-reservation','early-outcome-only','outside-namespace-refusal','noncanonical-namespace-refusal','early-broken-symlink','actual-C023-refusal','concrete-successor-refusal','concrete-timeout-retention','success-and-no-repeat','receipt-before-body','receipt-during-body','ownership-refusal','reservation-sync-failure','partial-publication-refusal','failed-body-explicit-fresh-recovery','recovery-destination-refusal','malformed-recovery-marker-refusal','abandoned-child-refusal','two-process-reservation','receipt-during-claim'}
assert controls['status']=='C024_GUARD_CONTROLS_PASS' and controls['native_or_compiler_execution'] is False
assert len(controls['controls'])==len(set(controls['controls']))==controls['passed']==24
assert len(controls['skipped'])==1 and controls['skipped'][0]['control']=='early-broken-symlink' and controls['skipped'][0]['error']
assert set(controls['controls'])==all_names-{'early-broken-symlink'} and not os.path.lexists(cells/'broken-receipt/validation.json')
assert (cells/'directory-receipt/validation.json').is_dir() and (cells/'directory-reservation/.campaign-entry.json').is_dir()
for name,b in [('valid',b'{"status":"PASS"}'),('malformed',b'{'),('empty',b'')]:
    h=cells/name; assert (h/'validation.json').read_bytes()==b and set(p.name for p in h.iterdir())=={'validation.json'}
assert (cells/'empty-reservation/.campaign-entry.json').read_bytes()==b'' and (cells/'outcome-only/.campaign-outcome.json').read_bytes()==b''
assert (cells/'concrete-entry/validation.json').read_bytes()==b'prior' and not (cells/'forbidden-artifacts').exists()
assert read(cells/'normal/validation.json')=={'status':'fixture-pass'}
for name in ['late-receipt','during-body']:
    assert (cells/name/'validation.json').read_bytes()==b'other'
    assert read(cells/name/'.campaign-outcome.json')['receipt_present'] is True
assert (cells/'ownership/.campaign-entry.json').read_bytes()==b'changed' and not (cells/'ownership/validation.json').exists()
assert read(cells/'ownership/.campaign-outcome.json')['error_type']=='Refused'
assert (cells/'partial-reservation/.campaign-entry.json').exists() and not (cells/'partial-reservation/.campaign-outcome.json').exists()
assert (cells/'partial-publication/validation.json').read_bytes()==b'{\n  "fi' and read(cells/'partial-publication/.campaign-outcome.json')['receipt_present'] is True
for name in ['partial-recovery','wrong-token','abandoned-recovery']:
    assert not os.path.lexists(cells/name)
assert (cells/'failed-body/partial-work.bin').read_bytes()==b'preserve me'
failed=read(cells/'failed-body/.campaign-outcome.json'); assert failed['status']=='FAILED' and failed['receipt_present'] is False and failed['reservation_sha256']==digest(cells/'failed-body/.campaign-entry.json')
recovery=read(cells/'recovered/recovery.json')
assert recovery=={'schema':1,'previous':str(cells/'failed-body'),'reservation_sha256':digest(cells/'failed-body/.campaign-entry.json'),'outcome_sha256':digest(cells/'failed-body/.campaign-outcome.json'),'previous_entry_preserved':True}
assert read(cells/'recovered/validation.json')=={'status':'recovered-fixture'}
for index in range(5):
    h=cells/f'malformed-recovery-{index}'; assert read(h/'.campaign-outcome.json')['reservation_sha256']==digest(h/'.campaign-entry.json') and not os.path.lexists(cells/f'invalid-destination-{index}')
assert (cells/'abandoned/.campaign-entry.json').is_file() and not (cells/'abandoned/.campaign-outcome.json').exists() and not (cells/'abandoned/validation.json').exists()
winners=list((cells/'concurrent').glob('body-*')); assert len(winners)==1 and winners[0].name in ['body-0','body-1']
assert read(cells/'concurrent/validation.json')=={'winner':winners[0].name[5:]} and (cells/'release.txt').read_text()=='go'
assert (cells/'claim-race/validation.json').read_bytes()==b'arrived' and not (cells/'claim-race/.campaign-outcome.json').exists()
fake=cells/'timeout-workspace'
assert (fake/'a/attempt-01/controls.log').read_bytes()==b'partial stdoutpartial stderr\nDECLARED CONTROL TIMEOUT\n'
command=read(fake/'a/attempt-01/controls-command.json'); assert command['exit_code'] is None and command['timeout_seconds']==120
assert read(fake/'e/.campaign-outcome.json')['status']=='FAILED' and read(fake/'e/.campaign-outcome.json')['error_type']=='TimeoutExpired' and not (fake/'e/validation.json').exists()
assert read(attempt/'controls-command.json')=={'argv':data['argv'],'exit_code':0} and data['exit_code']==0
refusal_path=home/'completed-entry-refusal.json'; refusal=read(refusal_path); refusal_log=root/'artifacts/development-C024/delivery/completed-entry-refusal.log'
assert refusal['status']=='C024_COMPLETED_RECORDER_EARLY_REFUSAL_PASS' and refusal['exit_code']==1 and refusal['evidence_and_attempt_population_unchanged'] is True and refusal['performance_or_native_work'] is False
assert refusal['log_sha256']==digest(refusal_log)=='eaffdacc0d3e00336ee269a5ec9976e51addef2af7c16702a9d1d61ed154fa56'
assert b'existing final receipt' in refusal_log.read_bytes()
for p in [refusal_path,refusal_log]:bound[rel(p)]=digest(p)
receipt={'schema':1,'status':'C024_INDEPENDENT_RETAINED_REVIEW_PASS','validation_sha256':digest(path),'control_count':24,'unexecuted_controls':controls['skipped'],'source_files':len(data['source_hashes']),'C023_source_files':len(data['C023_source_hashes']),'C023_evidence_files':len(data['C023_evidence_hashes']),'artifact_files':len(actual),'immutable_identities':len(bound),'completed_recorder_refusal_bound':True,'native_or_compiler_execution':False,'performance_measured':False,'evidence_hashes':bound}
target=home/'independent-review.json'
with target.open('xb') as stream:
    stream.write((json.dumps(receipt,sort_keys=True,indent=2)+'\n').encode());stream.flush();os.fsync(stream.fileno())
print(json.dumps({k:v for k,v in receipt.items() if k not in ['evidence_hashes','unexecuted_controls']}))
print('independent_receipt_sha256='+digest(target))
