"""Independent retained-data reads; no producer imports, subprocesses or extraction."""
import ast
import base64
from hashlib import sha1, sha256
import json
import os
from pathlib import Path
import re
import stat
import tomllib

ROOT=Path(__file__).resolve().parents[4]
HOME=ROOT/'docs/development/C025/evidence'
PIN='63963bbcaf10b6cf01e1df1909239981d4a192a1'
PATHS={'Cargo.toml','Cargo.lock','build.rs','.cargo/config.toml','rust-toolchain.toml',
       'src/accounting.rs','src/backend.rs','src/bench.rs','src/frontend.rs','src/host.rs',
       'src/ir.rs','src/lib.rs','src/main.rs','src/syntax.rs','src/math.aud',
       'src/bin/audiorun.rs','tools/bench_compare.rs','tools/icount.rs','tools/json.rs','tools/stats.rs'}
SOURCES={
    'scripts/campaign_entry.py':'07f8b30e9d89b212174ac719d014ea6c23bb9d8d0db2f1547d2ee0838c9ef0d1',
    'scripts/provision_frontend.py':'031c240695d71990280b16f009a395827dd0364cfe730b546d54f2d281bd909d',
    'tests/frontend_provision.py':'cdaa1bc3669765960ad2976ff24784bc479701ad1966da058952f0169a152baa',
    'scripts/record_c025.py':'8806e39103c06a2eb73621646c623708b9fe37cc872f8d52c4e86a06b7ed3aec',
    'scripts/validate_c025.py':'cf086a6871aea0b0da8efebdd80dd3f00693c6fd4c02b7644c5f2eedfae0a147',
    'docs/development/C025/EXPERIMENT.md':'bcb4986440c627e14875df0dd0207df7a7842da82ac98ef67b81e459a3bc0f36',
    'docs/development/C025/PROPOSAL.md':'c2539341f610e14a975c5752d1d6d1a882b0f137c18eb7483cc10ab44071e438',
    'Cargo.toml':'320be9af8d9eef3e0a56f0c10f8201896c3fb26162d5b5a2d783672c1f673f73',
    'Cargo.lock':'af233c6a7b20ee77effd96ae5234519272be25b8f60fde73612a5ceb9db0938e'}
BOUND={}

def digest(path):return sha256(Path(path).read_bytes()).hexdigest()
def relative(path):return path.relative_to(ROOT).as_posix()
def pairs(items):
    result={}
    for key,value in items:
        assert key not in result,('duplicate JSON key',key)
        result[key]=value
    return result
def read(path):return json.loads(Path(path).read_bytes(),object_pairs_hook=pairs)
def member(root,name):
    assert not Path(name).is_absolute() and '..' not in Path(name).parts
    path=root/name
    assert path.resolve()==path and path.is_relative_to(root)
    return path
def bind(path,expected=None):
    h=digest(path)
    assert expected is None or h==expected,relative(path)
    name=relative(path)
    assert name not in BOUND or BOUND[name]==h
    BOUND[name]=h
def population(home):
    return {relative(p):digest(p) for p in home.rglob('*')
            if p.is_file() and '__pycache__' not in p.parts and p.suffix!='.pyc'}
def oid(kind,data):
    return sha1(kind.encode()+b' '+str(len(data)).encode()+b'\0'+data).hexdigest()
def tree(raw):
    entries={};position=0
    while position<len(raw):
        space=raw.index(b' ',position);zero=raw.index(b'\0',space+1)
        assert space>position and zero>space and zero+21<=len(raw)
        mode=raw[position:space].decode('ascii')
        name=raw[space+1:zero].decode('utf-8')
        assert mode in {'40000','100644','100755','120000','160000'}
        assert name not in entries and name not in {'','.','..'} and '/' not in name and '\\' not in name
        entries[name]=(mode,raw[zero+1:zero+21].hex());position=zero+21
    return entries
def plain(path,directory=False):
    info=path.lstat()
    assert not stat.S_ISLNK(info.st_mode) and not (getattr(info,'st_file_attributes',0)&0x400)
    assert (stat.S_ISDIR if directory else stat.S_ISREG)(info.st_mode)

record=read(HOME/'validation.json')
assert (record['schema'],record['decision'],record['status'])==(1,'C025','C025_SOURCE_PROVISION_QUALIFICATION_PASS')
assert record['base_commit']=='542d093ae0c5f4edfefe83ab932247a0bea0b541'
for flag in ['compiler_or_native_execution','performance_measured','pin_changed','original_manifests_changed','two_checkout_compiler_reproduction_verified']:
    assert record[flag] is False
attempt=member(ROOT,record['attempt'])
assert attempt.parent==ROOT/'artifacts/development-C025' and re.fullmatch(r'attempt-[0-9]{2,}',attempt.name)
SOURCES[relative(attempt/'pre-execution-review.md')]=digest(attempt/'pre-execution-review.md')
assert record['source_hashes']==SOURCES
inherited={}
for decision in ['C023','C024']:
    previous=read(ROOT/f'docs/development/{decision}/evidence/validation.json')
    for name,h in previous['source_hashes'].items():
        assert name not in inherited or inherited[name]==h
        inherited[name]=h
assert inherited==record['inherited_source_hashes'] and len(inherited)==178
c023=read(ROOT/'docs/development/C023/evidence/validation.json')
assert c023['status']=='INCONCLUSIVE_QUIET' and c023['completed_timing_runs']==0 and c023['completed_pairs']==0
historical={**population(ROOT/'docs/development/C023'),**population(ROOT/'docs/development/C024')}
assert historical==record['historical_evidence_hashes']
for key in ['source_hashes','inherited_source_hashes','historical_evidence_hashes','artifact_hashes']:
    for name,h in record[key].items():
        path=member(ROOT,name)
        if key=='artifact_hashes':assert path.is_relative_to(attempt)
        bind(path,h)
assert population(attempt)==record['artifact_hashes']
for name,h in SOURCES.items():assert digest(member(attempt/'sources',name))==h
assert read(attempt/'pre-execution.json')=={key:record[key] for key in ['source_hashes','inherited_source_hashes','historical_evidence_hashes']}
review=(attempt/'pre-execution-review.md').read_bytes()
assert b'C025_SOURCE_PROTOCOL_ACCEPTED' in review and (ROOT/'docs/development/C025/INDEPENDENT_REVIEW.md').read_bytes().startswith(review)
identity=read(HOME/'.campaign-entry.json')
assert set(identity)=={'schema','token','home'} and type(identity['schema']) is int and identity['schema']==1
assert identity['home']==str(HOME) and isinstance(identity['token'],str) and re.fullmatch('[0-9a-f]{32}',identity['token'])
assert read(HOME/'.campaign-outcome.json')=={'schema':1,'status':'PUBLISHED','reservation_sha256':digest(HOME/'.campaign-entry.json'),'receipt_sha256':digest(HOME/'validation.json')}
for name in ['validation.json','.campaign-entry.json','.campaign-outcome.json']:bind(HOME/name)
controls=record['controls']
assert read(attempt/'controls.json')==controls
log=(attempt/'controls.log').read_bytes()
assert json.loads(log.splitlines()[0],object_pairs_hook=pairs)==controls
declared=ast.parse((ROOT/'tests/frontend_provision.py').read_bytes())
names={'__main__.SourceProvisionControls.'+method.name for cls in declared.body
       if isinstance(cls,ast.ClassDef) and cls.name=='SourceProvisionControls'
       for method in cls.body if isinstance(method,ast.FunctionDef) and method.name.startswith('test_')}
assert controls['schema']==1 and controls['status']=='C025_FRONTEND_PROVISION_CONTROLS_PASS'
assert controls['failures']==controls['errors']==controls['skips']==0
assert controls['tests_run']==len(controls['control_names'])==len(set(controls['control_names']))==len(names)==28
assert set(controls['control_names'])==names
stderr=b'\n'.join(log.splitlines()[1:])
for name in names:assert name.encode() in stderr
assert b'Ran 28 tests' in stderr and stderr.rstrip().endswith(b'OK')
tools=record['tools'];assert read(attempt/'tools.json')==tools and set(tools)=={'python','git'}
for tool in tools.values():
    path=Path(tool['path']);assert path.is_absolute() and path.resolve()==path
    assert digest(path)==tool['sha256'] and tool['version']
assert read(attempt/'controls-command.json')=={'argv':[tools['python']['path'],'tests/frontend_provision.py'],'exit_code':0}
snapshot=record['source_receipt'];destination=attempt/'frontend'
assert read(destination/'source-receipt.json')==snapshot
assert snapshot['schema']==1 and snapshot['status']=='C025_PINNED_FRONTEND_SOURCE_PROVISION_PASS' and snapshot['pin']==PIN
assert snapshot['destination']==str(destination) and set(snapshot['files'])==PATHS
assert snapshot['acceptance']=={'terminal_filename':'source-receipt.json','pending_filename':'.source-receipt.pending.json','publication_candidate_filename':'.source-receipt.publish.json','pending_file_is_accepted':False,'publication_candidate_is_accepted':False}
observed={p.relative_to(destination).as_posix() for p in destination.rglob('*') if p.is_file()}
assert PATHS|{'source-receipt.json'}<=observed<=PATHS|{'source-receipt.json','.source-receipt.pending.json','.source-receipt.publish.json'}
if '.source-receipt.pending.json' in observed:assert read(destination/'.source-receipt.pending.json')=={**snapshot,'status':'C025_FRONTEND_SOURCE_PROVISION_PENDING'}
if '.source-receipt.publish.json' in observed:assert (destination/'.source-receipt.publish.json').read_bytes()==(destination/'source-receipt.json').read_bytes()
cache=Path(snapshot['source_cache'])
assert cache==ROOT/'.tools/cargo/git/checkouts/Repository-3d85d8f4fd36b3cc/63963bb' and cache.resolve()==cache
plain(cache,True);plain(destination,True)
commit=base64.b64decode(snapshot['git_proof']['commit_base64'],validate=True)
assert oid('commit',commit)==PIN and commit.split(b'\n',1)[0]==b'tree '+snapshot['tree'].encode('ascii')
trees={}
for name,value in snapshot['git_proof']['trees'].items():
    raw=base64.b64decode(value,validate=True)
    assert oid('tree',raw)==name
    trees[name]=tree(raw)
used=set();total_bytes=0
for name,entry in snapshot['files'].items():
    output=member(destination,name);current=member(cache,name)
    for top in [destination,cache]:
        parent=top
        for part in name.split('/')[:-1]:
            parent=parent/part;plain(parent,True)
    plain(output);plain(current)
    raw=output.read_bytes();assert current.read_bytes()==raw
    assert entry=={'mode':'100644','git_blob':oid('blob',raw),'sha256':sha256(raw).hexdigest(),'bytes':len(raw)}
    node=snapshot['tree'];parts=name.split('/')
    for part in parts[:-1]:
        used.add(node);mode,node=trees[node][part];assert mode=='40000'
    used.add(node);assert trees[node][parts[-1]]==('100644',entry['git_blob'])
    bind(output);bind(current);total_bytes+=len(raw)
assert set(trees)==used
manifest=tomllib.loads((destination/'Cargo.toml').read_text(encoding='utf-8'))
assert manifest['package']=={'name':'musicalqlang','version':'0.1.0','edition':'2021','rust-version':'1.90'} and manifest['dependencies']=={}
assert set(manifest)=={'workspace','package','bin','profile','dependencies'}
assert tomllib.loads((ROOT/'Cargo.toml').read_text(encoding='utf-8'))['dependencies']['musicalqlang']['rev']==PIN
bind(Path(__file__).resolve())
receipt={'schema':1,'status':'C025_INDEPENDENT_RETAINED_REVIEW_PASS',
         'validation_sha256':digest(HOME/'validation.json'),
         'snapshot_receipt_sha256':digest(destination/'source-receipt.json'),
         'reader_sha256':digest(Path(__file__).resolve()),
         'controls':28,'source_files':20,'source_bytes':total_bytes,'git_trees':len(trees),
         'frozen_sources':len(SOURCES),'inherited_sources':len(inherited),
         'historical_files':len(historical),'artifact_files':len(record['artifact_hashes']),
         'immutable_identities':len(BOUND),'compiler_or_native_execution':False,
         'performance_measured':False,'two_checkout_reproduction_verified':False,
         'evidence_hashes':BOUND}
with (HOME/'independent-review.json').open('xb') as output:
    output.write((json.dumps(receipt,sort_keys=True,indent=2)+'\n').encode())
    output.flush();os.fsync(output.fileno())
print(json.dumps({key:value for key,value in receipt.items() if key!='evidence_hashes'}))
print('independent_receipt_sha256='+digest(HOME/'independent-review.json'))

