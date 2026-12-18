"""Guarded source-only provisioning qualification; no compiler or native execution."""
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import sys
from campaign_entry import Entry, encoded, write_new

ROOT=Path(__file__).resolve().parent.parent
HOME=ROOT/'docs/development/C025/evidence'
ART=ROOT/'artifacts/development-C025'
BASE='542d093ae0c5f4edfefe83ab932247a0bea0b541'
CACHE=ROOT/'.tools/cargo/git/checkouts/Repository-3d85d8f4fd36b3cc/63963bb'


def digest(path):return sha256(Path(path).read_bytes()).hexdigest()


def main():
    entry=Entry.claim(ROOT,HOME)
    def qualify(entry):
        review=ROOT/'docs/development/C025/INDEPENDENT_REVIEW.md'
        assert 'C025_SOURCE_PROTOCOL_ACCEPTED' in review.read_text()
        git=Path(shutil.which('git')).resolve(strict=True)
        assert subprocess.check_output([str(git),'rev-parse','HEAD'],cwd=ROOT,text=True).strip()==BASE
        ART.mkdir(exist_ok=True);numbers=[int(p.name[8:]) for p in ART.glob('attempt-*') if p.is_dir() and p.name[8:].isdigit()]
        attempt=ART/f'attempt-{max(numbers,default=0)+1:02}';attempt.mkdir()
        snapshot=attempt/'pre-execution-review.md';shutil.copyfile(review,snapshot)
        names=['scripts/campaign_entry.py','scripts/provision_frontend.py','tests/frontend_provision.py',
               'scripts/record_c025.py','scripts/validate_c025.py','docs/development/C025/EXPERIMENT.md',
               'docs/development/C025/PROPOSAL.md','Cargo.toml','Cargo.lock',snapshot.relative_to(ROOT).as_posix()]
        sources={n:digest(ROOT/n) for n in names}
        for n,h in sources.items():
            target=attempt/'sources'/n;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(ROOT/n,target);assert digest(target)==h
        inherited={}
        for decision in ['C023','C024']:
            old=json.loads((ROOT/f'docs/development/{decision}/evidence/validation.json').read_bytes())
            inherited.update(old['source_hashes'])
        historical={p.relative_to(ROOT).as_posix():digest(p) for decision in ['C023','C024']
                    for p in (ROOT/f'docs/development/{decision}').rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc'}
        frozen={'source_hashes':sources,'inherited_source_hashes':inherited,'historical_evidence_hashes':historical}
        write_new(attempt/'pre-execution.json',encoded(frozen))
        for name,h in inherited.items():assert digest(ROOT/name)==h,name
        for name in ['Cargo.toml','Cargo.lock']:
            assert sha256(subprocess.check_output([str(git),'show',BASE+':'+name],cwd=ROOT)).hexdigest()==sources[name],name
        tools={'python':{'path':str(Path(sys.executable).resolve(strict=True)),'sha256':digest(sys.executable),'version':sys.version},
               'git':{'path':str(git),'sha256':digest(git),'version':subprocess.check_output([str(git),'--version'],text=True).strip()}}
        write_new(attempt/'tools.json',encoded(tools))
        argv=[tools['python']['path'],'tests/frontend_provision.py']
        try:r=subprocess.run(argv,cwd=ROOT,capture_output=True,timeout=120)
        except subprocess.TimeoutExpired as error:
            write_new(attempt/'controls.log',(error.stdout or b'')+(error.stderr or b'')+b'\nDECLARED CONTROL TIMEOUT\n')
            write_new(attempt/'controls-command.json',encoded({'argv':argv,'exit_code':None,'timeout_seconds':120}));raise
        write_new(attempt/'controls.log',r.stdout+r.stderr);write_new(attempt/'controls-command.json',encoded({'argv':argv,'exit_code':r.returncode}))
        assert r.returncode==0,r.stderr.decode(errors='replace')
        controls=json.loads(r.stdout);write_new(attempt/'controls.json',encoded(controls))
        from provision_frontend import read_cache, provision
        admitted=read_cache(CACHE)
        source_receipt=provision(ROOT,attempt/'frontend',admitted)
        for mapping in [sources,inherited,historical]:
            for name,h in mapping.items():assert digest(ROOT/name)==h,name
        for tool in tools.values():assert digest(tool['path'])==tool['sha256']
        assert Path(shutil.which('git')).resolve(strict=True)==git
        files={p.relative_to(ROOT).as_posix():digest(p) for p in attempt.rglob('*') if p.is_file()}
        return {'schema':1,'decision':'C025','status':'C025_SOURCE_PROVISION_QUALIFICATION_PASS','base_commit':BASE,
                'attempt':attempt.relative_to(ROOT).as_posix(),**frozen,'artifact_hashes':files,
                'controls':controls,'source_receipt':source_receipt,'tools':tools,'compiler_or_native_execution':False,
                'performance_measured':False,'pin_changed':False,'original_manifests_changed':False,
                'two_checkout_compiler_reproduction_verified':False}
    result=entry.run(qualify);print(json.dumps({'status':result['status'],'source_files':len(result['source_receipt']['files'])}))


if __name__=='__main__':main()
