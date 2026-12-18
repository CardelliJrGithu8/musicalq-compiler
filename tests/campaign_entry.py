"""Adversarial plain-file recorder tests; no compiler or audio code execution."""
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import shutil
import sys
import time
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT/'scripts'))
from campaign_entry import Entry, Refused, recover_into, encoded


def need(value, message):
    if not value: raise AssertionError(message)


def snapshot(home):
    if not home.exists(): return {}
    return {p.relative_to(home).as_posix():p.read_bytes() for p in home.rglob('*') if p.is_file()}


def refused(action):
    try: action()
    except (Refused, FileNotFoundError, ValueError): return
    raise AssertionError('expected refusal')


def main(out):
    out.mkdir(parents=True,exist_ok=False)
    passed, skipped = [], []
    def ok(name): passed.append(name)
    # Existing receipt shape is irrelevant; no directory/token/body changes follow.
    for label,data in [('valid',b'{"status":"PASS"}'),('malformed',b'{'),('empty',b'')]:
        home=out/label;home.mkdir();(home/'validation.json').write_bytes(data);before=snapshot(home)
        with patch('subprocess.run',side_effect=AssertionError('forbidden tool')):
            refused(lambda:Entry.claim(ROOT,home))
        need(snapshot(home)==before and not (home/'.campaign-entry.json').exists(),'early refusal mutated receipt home')
        ok('early-'+label)
    home=out/'directory-receipt';home.mkdir();(home/'validation.json').mkdir()
    refused(lambda:Entry.claim(ROOT,home));need(sorted(p.name for p in home.iterdir())==['validation.json'],'directory refusal allocated output');ok('early-directory')
    for label,kind in [('empty-reservation','empty'),('directory-reservation','directory'),('outcome-only','outcome')]:
        home=out/label;home.mkdir()
        if kind=='directory':(home/'.campaign-entry.json').mkdir()
        else:(home/('.campaign-outcome.json' if kind=='outcome' else '.campaign-entry.json')).write_bytes(b'')
        before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));need(snapshot(home)==before,'closed metadata changed');ok('early-'+label)
    outside=ROOT.parent/'C024-forbidden-output'
    refused(lambda:Entry.claim(ROOT,outside));need(not outside.exists(),'outside workspace created');ok('outside-namespace-refusal')
    refused(lambda:Entry.claim(ROOT,out/'namespace'/'..'/'alias'));ok('noncanonical-namespace-refusal')
    home=out/'broken-receipt';home.mkdir()
    try: os.symlink(home/'missing',home/'validation.json')
    except OSError as error: skipped.append({'control':'early-broken-symlink','error':str(error)})
    else:
        refused(lambda:Entry.claim(ROOT,home));need(not (home/'.campaign-entry.json').exists(),'broken receipt allocated reservation');ok('early-broken-symlink')
    actual=ROOT/'docs/development/C023/evidence';before=snapshot(actual)
    refused(lambda:Entry.claim(ROOT,actual));need(snapshot(actual)==before,'actual C023 receipt changed');ok('actual-C023-refusal')
    # The concrete successor must reject before review/HEAD reads or subprocesses.
    import record_c024
    home=out/'concrete-entry';home.mkdir();(home/'validation.json').write_bytes(b'prior')
    with patch.object(record_c024,'HOME',home),patch.object(record_c024,'ART',out/'forbidden-artifacts'),patch('subprocess.check_output',side_effect=AssertionError('forbidden HEAD query')),patch('subprocess.run',side_effect=AssertionError('forbidden child')):
        refused(record_c024.main)
    need(not (out/'forbidden-artifacts').exists() and snapshot(home)=={'validation.json':b'prior'},'successor early refusal had side effects');ok('concrete-successor-refusal')
    # Execute the concrete timeout branch with synthetic provenance and forbidden children.
    fake=out/'timeout-workspace';fake.mkdir()
    for name in ['scripts/campaign_entry.py','scripts/record_c024.py','scripts/validate_c024.py','tests/campaign_entry.py','docs/development/C024/EXPERIMENT.md']:
        target=fake/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(ROOT/name,target)
    (fake/'docs/development/C024/INDEPENDENT_REVIEW.md').write_text('C024_SOURCE_PROTOCOL_ACCEPTED\n')
    prior=fake/'docs/development/C023/evidence/validation.json';prior.parent.mkdir(parents=True);prior.write_bytes(encoded({'source_hashes':{}}))
    with patch.object(record_c024,'ROOT',fake),patch.object(record_c024,'HOME',fake/'e'),patch.object(record_c024,'ART',fake/'a'),patch('subprocess.check_output',return_value=record_c024.BASE+'\n'),patch('subprocess.run',side_effect=subprocess.TimeoutExpired(['fixture'],120,output=b'partial stdout',stderr=b'partial stderr')):
        try:record_c024.main()
        except subprocess.TimeoutExpired:pass
        else:raise AssertionError('concrete timeout accepted')
    log=fake/'a/attempt-01/controls.log';need(log.read_bytes()==b'partial stdoutpartial stderr\nDECLARED CONTROL TIMEOUT\n','timeout output lost')
    need(json.loads((fake/'a/attempt-01/controls-command.json').read_bytes())['exit_code'] is None,'timeout command missing')
    need(json.loads((fake/'e/.campaign-outcome.json').read_bytes())['status']=='FAILED' and not (fake/'e/validation.json').exists(),'timeout entry did not close as failed')
    ok('concrete-timeout-retention')
    home=out/'normal';entry=Entry.claim(ROOT,home);calls=[]
    entry.run(lambda e:calls.append('body') or {'status':'fixture-pass'})
    need(calls==['body'] and json.loads(entry.receipt.read_bytes())['status']=='fixture-pass','accepted body/publication absent')
    before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));need(snapshot(home)==before,'completed entry changed');ok('success-and-no-repeat')
    home=out/'late-receipt';entry=Entry.claim(ROOT,home);entry.receipt.write_bytes(b'other');calls=[]
    refused(lambda:entry.run(lambda e:calls.append(1) or {}));need(not calls and entry.receipt.read_bytes()==b'other','late receipt ran body or overwrote');ok('receipt-before-body')
    home=out/'during-body';entry=Entry.claim(ROOT,home)
    def collide(e):e.receipt.write_bytes(b'other');return {}
    refused(lambda:entry.run(collide));need(entry.receipt.read_bytes()==b'other','publication collision overwrote');ok('receipt-during-body')
    home=out/'ownership';entry=Entry.claim(ROOT,home);entry.reservation.write_bytes(b'changed');calls=[]
    refused(lambda:entry.run(lambda e:calls.append(1) or {}));need(not calls and not entry.receipt.exists(),'changed owner ran body');ok('ownership-refusal')
    home=out/'partial-reservation'
    with patch('campaign_entry.os.fsync',side_effect=OSError('injected sync failure')):
        try:Entry.claim(ROOT,home)
        except OSError:pass
        else:raise AssertionError('reservation sync failure accepted')
    before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));need(snapshot(home)==before,'uncertain reservation reused');ok('reservation-sync-failure')
    home=out/'partial-publication';entry=Entry.claim(ROOT,home)
    import campaign_entry
    original=campaign_entry.write_new
    def interrupt(path,data):
        if Path(path)==entry.receipt:
            path.write_bytes(data[:7]);raise OSError('injected partial publication')
        original(path,data)
    with patch('campaign_entry.write_new',side_effect=interrupt):
        try:entry.run(lambda e:{'fixture':1})
        except OSError:pass
        else:raise AssertionError('partial publication accepted')
    before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));need(snapshot(home)==before and entry.receipt.read_bytes()==encoded({'fixture':1})[:7],'partial receipt reused/changed')
    refused(lambda:recover_into(ROOT,home,out/'partial-recovery',sha256(entry.marker).hexdigest()));ok('partial-publication-refusal')
    home=out/'failed-body';entry=Entry.claim(ROOT,home)
    def fail(e):(e.home/'partial-work.bin').write_bytes(b'preserve me');raise RuntimeError('fixture body failure')
    try:entry.run(fail)
    except RuntimeError:pass
    else:raise AssertionError('failed body accepted')
    before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));refused(lambda:recover_into(ROOT,home,out/'wrong-token','0'*64));need(snapshot(home)==before,'wrong-token recovery changed source')
    fresh=recover_into(ROOT,home,out/'recovered',sha256(entry.marker).hexdigest());fresh.run(lambda e:{'status':'recovered-fixture'})
    need(snapshot(home)==before and (fresh.home/'recovery.json').exists(),'recovery lost previous bytes');ok('failed-body-explicit-fresh-recovery')
    refused(lambda:recover_into(ROOT,home,fresh.home,sha256(entry.marker).hexdigest()));need(snapshot(home)==before,'repeated recovery changed source');ok('recovery-destination-refusal')
    for index,marker in enumerate([b'',b'{',b'null',b'[]',encoded({'schema':True,'home':str(out/'invalid'),'token':'0'*32})]):
        invalid=out/f'malformed-recovery-{index}';invalid.mkdir();(invalid/'.campaign-entry.json').write_bytes(marker)
        (invalid/'.campaign-outcome.json').write_bytes(encoded({'schema':1,'status':'FAILED','reservation_sha256':sha256(marker).hexdigest(),'receipt_present':False}))
        before=snapshot(invalid);refused(lambda:recover_into(ROOT,invalid,out/f'invalid-destination-{index}',sha256(marker).hexdigest()));need(snapshot(invalid)==before,'malformed source changed')
    ok('malformed-recovery-marker-refusal')
    # Abandonment is exercised by an actual abruptly exiting Python process.
    home=out/'abandoned'
    child="import os,sys;from pathlib import Path;sys.path.insert(0,sys.argv[1]);from campaign_entry import Entry;Entry.claim(sys.argv[2],sys.argv[3]);os._exit(17)"
    r=subprocess.run([sys.executable,'-c',child,str(ROOT/'scripts'),str(ROOT),str(home)],capture_output=True,timeout=15)
    need(r.returncode==17,'abandonment child failed');before=snapshot(home);refused(lambda:Entry.claim(ROOT,home));refused(lambda:recover_into(ROOT,home,out/'abandoned-recovery',sha256((home/'.campaign-entry.json').read_bytes()).hexdigest()));need(snapshot(home)==before,'abandoned entry reclaimed');ok('abandoned-child-refusal')
    # Two real independent processes overlap while the winning body is held open.
    home=out/'concurrent'; release=out/'release.txt'
    child="import sys,time;from pathlib import Path;sys.path.insert(0,sys.argv[1]);from campaign_entry import Entry,Refused;\ntry:e=Entry.claim(sys.argv[2],sys.argv[3])\nexcept Refused:sys.exit(23)\n(e.home/('body-'+sys.argv[5])).write_text('started');\nwhile not Path(sys.argv[4]).exists():time.sleep(.01)\ne.run(lambda e:{'winner':sys.argv[5]})"
    argv=[sys.executable,'-c',child,str(ROOT/'scripts'),str(ROOT),str(home),str(release)]
    children=[subprocess.Popen(argv+[str(n)],stdout=subprocess.PIPE,stderr=subprocess.PIPE) for n in range(2)]
    try:
        start=time.monotonic()
        while not list(home.glob('body-*')) or not any(p.poll()==23 for p in children):
            need(time.monotonic()-start<10,'live reservation refusal did not complete');time.sleep(.01)
        need(sum(p.poll() is None for p in children)==1 and not (home/'validation.json').exists(),'loser did not refuse a live unpublished reservation')
        release.write_text('go')
        outputs=[p.communicate(timeout=15) for p in children]
        need(sorted(p.returncode for p in children)==[0,23],repr(outputs))
        need(len(list(home.glob('body-*')))==1,'two entrants reached body')
    finally:
        for p in children:
            if p.poll() is None:p.terminate();p.wait(timeout=5)
    ok('two-process-reservation')
    # Receipt appears inside reservation publication, before the post-claim check.
    home=out/'claim-race'
    def race(path,data):
        original(path,data)
        if Path(path).name=='.campaign-entry.json':(Path(path).parent/'validation.json').write_bytes(b'arrived')
    with patch('campaign_entry.write_new',side_effect=race):refused(lambda:Entry.claim(ROOT,home))
    need((home/'validation.json').read_bytes()==b'arrived','claim race overwrote');ok('receipt-during-claim')
    result={'status':'C024_GUARD_CONTROLS_PASS','passed':len(passed),'controls':passed,'skipped':skipped,
            'native_or_compiler_execution':False}
    (out/'results.json').write_bytes(encoded(result));print(json.dumps(result))


if __name__=='__main__':
    need(len(sys.argv)==3 and sys.argv[1]=='--out','--out NEW_DIR required')
    main(Path(sys.argv[2]))
