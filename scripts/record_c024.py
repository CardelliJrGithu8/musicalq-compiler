"""Guard qualification successor; this slice starts no compiler or timing worker."""
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import sys
from campaign_entry import Entry, write_new, encoded

ROOT = Path(__file__).resolve().parent.parent
HOME = ROOT/'docs/development/C024/evidence'
ART = ROOT/'artifacts/development-C024'
BASE = 'ae0ec2ef1d64210e7a84215b38203dfbb07913da'


def main():
    # Deliberately precedes review/HEAD/source reads and every subprocess call.
    entry = Entry.claim(ROOT, HOME)

    def qualify(entry):
        review = ROOT/'docs/development/C024/INDEPENDENT_REVIEW.md'
        assert 'C024_SOURCE_PROTOCOL_ACCEPTED' in review.read_text()
        assert subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip() == BASE
        ART.mkdir(exist_ok=True)
        numbers = [int(p.name[8:]) for p in ART.glob('attempt-*') if p.is_dir() and p.name[8:].isdigit()]
        attempt = ART/f'attempt-{max(numbers,default=0)+1:02}'
        attempt.mkdir()
        snapshot = attempt/'pre-execution-review.md'; shutil.copyfile(review,snapshot)
        names = ['scripts/campaign_entry.py','scripts/record_c024.py','scripts/validate_c024.py','tests/campaign_entry.py',
                 'docs/development/C024/EXPERIMENT.md',snapshot.relative_to(ROOT).as_posix()]
        sources = {n:sha256((ROOT/n).read_bytes()).hexdigest() for n in names}
        for n,h in sources.items():
            target = attempt/'sources'/n; target.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(ROOT/n,target); assert sha256(target.read_bytes()).hexdigest() == h
        prior = json.loads((ROOT/'docs/development/C023/evidence/validation.json').read_text())
        historical = {p.relative_to(ROOT).as_posix():sha256(p.read_bytes()).hexdigest()
                      for p in (ROOT/'docs/development/C023').rglob('*')
                      if p.is_file() and '__pycache__' not in p.parts and p.suffix != '.pyc'}
        frozen = {'sources':sources,'C023_source_hashes':prior['source_hashes'],'C023_evidence_hashes':historical}
        write_new(attempt/'pre-execution.json',encoded(frozen))
        for n,h in prior['source_hashes'].items(): assert sha256((ROOT/n).read_bytes()).hexdigest() == h,n
        argv = [sys.executable,'tests/campaign_entry.py','--out',str(attempt/'controls')]
        try:
            result = subprocess.run(argv,cwd=ROOT,capture_output=True,timeout=120)
        except subprocess.TimeoutExpired as error:
            write_new(attempt/'controls.log',(error.stdout or b'')+(error.stderr or b'')+b'\nDECLARED CONTROL TIMEOUT\n')
            write_new(attempt/'controls-command.json',encoded({'argv':argv,'exit_code':None,'timeout_seconds':120}))
            raise
        write_new(attempt/'controls.log',result.stdout+result.stderr)
        write_new(attempt/'controls-command.json',encoded({'argv':argv,'exit_code':result.returncode}))
        assert result.returncode == 0,result.stderr.decode(errors='replace')
        controls = json.loads((attempt/'controls/results.json').read_text())
        for n,h in sources.items(): assert sha256((ROOT/n).read_bytes()).hexdigest() == h,n
        for n,h in prior['source_hashes'].items(): assert sha256((ROOT/n).read_bytes()).hexdigest() == h,n
        for n,h in historical.items(): assert sha256((ROOT/n).read_bytes()).hexdigest() == h,n
        files = {p.relative_to(ROOT).as_posix():sha256(p.read_bytes()).hexdigest()
                 for p in attempt.rglob('*') if p.is_file()}
        return {'schema':1,'decision':'C024','status':'C024_ENTRY_QUALIFICATION_PASS','base_commit':BASE,
                'attempt':attempt.relative_to(ROOT).as_posix(),'source_hashes':sources,
                'C023_source_hashes':prior['source_hashes'],'C023_evidence_hashes':historical,
                'artifact_hashes':files,'controls':controls,'argv':argv,'exit_code':result.returncode,
                'compiler_or_native_execution':False,'performance_measured':False,
                'guard_required_before_future_campaign_body':True}
    result = entry.run(qualify)
    print(json.dumps({'status':result['status'],'controls':result['controls']['passed']}))


if __name__ == '__main__':
    main()
