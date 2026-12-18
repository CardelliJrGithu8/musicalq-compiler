"""Read-only retained source membership and campaign closure validation."""
import argparse
import ast
import base64
from hashlib import sha1, sha256
import json
from pathlib import Path
import re
import subprocess

ROOT=Path(__file__).resolve().parent.parent
HOME=ROOT/'docs/development/C025/evidence'
ART=ROOT/'artifacts/development-C025'
PIN='63963bbcaf10b6cf01e1df1909239981d4a192a1'
PATHS=set(['Cargo.toml','Cargo.lock','build.rs','.cargo/config.toml','rust-toolchain.toml',
           'src/accounting.rs','src/backend.rs','src/bench.rs','src/frontend.rs','src/host.rs',
           'src/ir.rs','src/lib.rs','src/main.rs','src/syntax.rs','src/math.aud',
           'src/bin/audiorun.rs','tools/bench_compare.rs','tools/icount.rs','tools/json.rs','tools/stats.rs'])


def digest(path):return sha256(Path(path).read_bytes()).hexdigest()


def oid(kind,data):return sha1(kind.encode()+b' '+str(len(data)).encode()+b'\0'+data).hexdigest()


def tree(data):
    result={};position=0
    while position<len(data):
        space=data.index(b' ',position);zero=data.index(b'\0',space+1)
        assert zero+21<=len(data)
        mode=data[position:space].decode('ascii');name=data[space+1:zero].decode('utf-8')
        assert name not in result and name not in ('','.','..') and '/' not in name and '\\' not in name
        result[name]=(mode,data[zero+1:zero+21].hex());position=zero+21
    return result


def population(home):
    return {p.relative_to(ROOT).as_posix():digest(p) for p in home.rglob('*')
            if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc'}


def member(root,name):
    assert not Path(name).is_absolute() and '..' not in Path(name).parts
    path=root/name;assert path.resolve()==path and path.is_relative_to(root)
    return path


def main():
    parser=argparse.ArgumentParser();parser.add_argument('--require-independent-review',action='store_true');parser.add_argument('--check-git-head',action='store_true');args=parser.parse_args()
    final=HOME/'validation.json';record=json.loads(final.read_bytes())
    assert (record['schema'],record['decision'],record['status'])==(1,'C025','C025_SOURCE_PROVISION_QUALIFICATION_PASS')
    for flag in ['compiler_or_native_execution','performance_measured','pin_changed','original_manifests_changed','two_checkout_compiler_reproduction_verified']:assert record[flag] is False
    attempt=member(ROOT,record['attempt']);assert attempt.parent==ART and re.fullmatch(r'attempt-[0-9]{2,}',attempt.name)
    keys=['source_hashes','inherited_source_hashes','historical_evidence_hashes']
    for key in keys+['artifact_hashes']:
        for name,h in record[key].items():
            path=member(ROOT,name)
            if key=='artifact_hashes':assert path.is_relative_to(attempt)
            assert digest(path)==h,name
    assert population(attempt)==record['artifact_hashes']
    historical={**population(ROOT/'docs/development/C023'),**population(ROOT/'docs/development/C024')}
    assert historical==record['historical_evidence_hashes']
    assert json.loads((attempt/'pre-execution.json').read_bytes())=={key:record[key] for key in keys}
    for name,h in record['source_hashes'].items():assert digest(member(attempt/'sources',name))==h,name
    review=(attempt/'pre-execution-review.md').read_bytes()
    assert b'C025_SOURCE_PROTOCOL_ACCEPTED' in review
    assert (ROOT/'docs/development/C025/INDEPENDENT_REVIEW.md').read_bytes().startswith(review)
    marker=(HOME/'.campaign-entry.json').read_bytes();identity=json.loads(marker)
    assert type(identity['schema']) is int and identity['schema']==1 and identity['home']==str(HOME)
    assert re.fullmatch('[0-9a-f]{32}',identity['token'])
    assert json.loads((HOME/'.campaign-outcome.json').read_bytes())=={'schema':1,'status':'PUBLISHED','reservation_sha256':sha256(marker).hexdigest(),'receipt_sha256':digest(final)}
    controls=record['controls'];assert json.loads((attempt/'controls.json').read_bytes())==controls
    assert controls['status']=='C025_FRONTEND_PROVISION_CONTROLS_PASS' and not controls['failures'] and not controls['errors']
    declared=ast.parse((ROOT/'tests/frontend_provision.py').read_bytes())
    names={'__main__.SourceProvisionControls.'+n.name for c in declared.body if isinstance(c,ast.ClassDef) and c.name=='SourceProvisionControls' for n in c.body if isinstance(n,ast.FunctionDef) and n.name.startswith('test_')}
    assert controls['schema']==1 and controls['skips']==0 and controls['tests_run']==len(controls['control_names'])==len(names)==28
    assert set(controls['control_names'])==names
    assert json.loads((attempt/'controls.log').read_bytes().splitlines()[0])==controls
    command=json.loads((attempt/'controls-command.json').read_bytes());assert command['exit_code']==0
    assert len(command['argv'])==2 and Path(command['argv'][0]).resolve()==Path(record['tools']['python']['path']) and command['argv'][1]=='tests/frontend_provision.py'
    assert json.loads((attempt/'tools.json').read_bytes())==record['tools']
    for tool in record['tools'].values():assert digest(tool['path'])==tool['sha256']
    receipt=record['source_receipt'];destination=attempt/'frontend'
    assert json.loads((destination/'source-receipt.json').read_bytes())==receipt
    assert receipt['schema']==1 and receipt['status']=='C025_PINNED_FRONTEND_SOURCE_PROVISION_PASS' and receipt['pin']==PIN
    assert receipt['acceptance']=={'terminal_filename':'source-receipt.json','pending_filename':'.source-receipt.pending.json','publication_candidate_filename':'.source-receipt.publish.json','pending_file_is_accepted':False,'publication_candidate_is_accepted':False}
    assert receipt['destination']==str(destination) and set(receipt['files'])==PATHS
    observed={p.relative_to(destination).as_posix() for p in destination.rglob('*') if p.is_file()}
    assert PATHS|{'source-receipt.json'}<=observed<=PATHS|{'source-receipt.json','.source-receipt.pending.json','.source-receipt.publish.json'}
    if '.source-receipt.pending.json' in observed:assert json.loads((destination/'.source-receipt.pending.json').read_bytes())=={**receipt,'status':'C025_FRONTEND_SOURCE_PROVISION_PENDING'}
    if '.source-receipt.publish.json' in observed:assert (destination/'.source-receipt.publish.json').read_bytes()==(destination/'source-receipt.json').read_bytes()
    commit=base64.b64decode(receipt['git_proof']['commit_base64'],validate=True)
    assert oid('commit',commit)==PIN and commit.split(b'\n',1)[0]==b'tree '+receipt['tree'].encode('ascii')
    trees={}
    for identity,encoded in receipt['git_proof']['trees'].items():
        data=base64.b64decode(encoded,validate=True);assert oid('tree',data)==identity;trees[identity]=tree(data)
    used=set();cache=Path(receipt['source_cache']);assert cache.resolve()==cache and cache.is_relative_to(ROOT/'.tools/cargo/git/checkouts')
    for name,info in receipt['files'].items():
        source=member(destination,name);data=source.read_bytes()
        assert info=={'mode':'100644','git_blob':oid('blob',data),'sha256':sha256(data).hexdigest(),'bytes':len(data)}
        assert member(cache,name).read_bytes()==data,name
        current=receipt['tree'];parts=name.split('/')
        for part in parts[:-1]:
            used.add(current);mode,current=trees[current][part];assert mode=='40000'
        used.add(current);assert trees[current][parts[-1]]==('100644',info['git_blob'])
    assert set(trees)==used
    if args.require_independent_review:
        independent=json.loads((HOME/'independent-review.json').read_bytes())
        assert independent['status']=='C025_INDEPENDENT_RETAINED_REVIEW_PASS' and independent['validation_sha256']==digest(final)
        assert 'C025_INDEPENDENT_RETAINED_REVIEW_PASS' in (ROOT/'docs/development/C025/INDEPENDENT_REVIEW.md').read_text()
        for name,h in independent['evidence_hashes'].items():assert digest(member(ROOT,name))==h,name
    if args.check_git_head:
        names=[n for n in record['source_hashes'] if not n.startswith('artifacts/')]
        names+=list(population(ROOT/'docs/development/C025'))
        for name in set(names):assert sha256(subprocess.check_output(['git','show','HEAD:'+name],cwd=ROOT)).hexdigest()==digest(ROOT/name),name
    print(json.dumps({'status':'C025_RETAINED_VALIDATION_PASS','source_files':len(PATHS),'controls':controls['tests_run'],'compiler_execution':False,'independent_required':args.require_independent_review}))


if __name__=='__main__':main()
