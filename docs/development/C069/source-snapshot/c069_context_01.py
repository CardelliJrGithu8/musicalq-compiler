"""C069 immutable Computed parent and shared C068 resource accounting; no DSP."""
from pathlib import Path
import hashlib,importlib,importlib.util,json,sys,zipfile

if not sys.dont_write_bytecode or not sys.flags.ignore_environment or sys.flags.optimize:
    raise RuntimeError('Pinned Python -E -B without optimization required')
P=Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H=P/'artifacts/development-C069';PD=P/'docs/development/C069';A=P/'artifacts/checkpoint-C069-01'
TEMP=P/'artifacts/temp-C069-01';BUILD=P/'artifacts/build-C069-01'
SOURCE=P/'artifacts/source-C069-01';NATIVE=P/'artifacts/checkpoint-C069-native-01'
OLDH=P/'artifacts/development-C068';OLDPD=P/'docs/development/C068'
OBJECT=P/'artifacts/checkpoint-C068-02/tests/c068-object/wrapper.obj'
LISTING=P/'artifacts/checkpoint-C068-02/tests/c068-object/wrapper.disassembly.txt'
OBJECT_SHA='ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
CANONICAL=P/'docs/development/C035/fixtures/computed.aud'
CANONICAL_SHA='ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
AUDITOR=PD/'source-snapshot/c069_computed_event_audit.py'
WITNESS=PD/'source-snapshot/c069_computed_event_witness.py'
HELPERS=('c069_context_01.py','c069_qualify_01.py','c069_finish_01.py')
PARENT='934bf0d0919b226dda668855854f7c82fbf51056';EXPECTED_RESET=1793135604;GIT_CAP=32*1024**2
HOLDS={'source_area':8*1024**2,'build':1024**3,'temporary':256*1024**2,
       'aggregate_output':32*1024**2,'source_copies':4*1024**2,'roadmap':128*1024}
PARENT_CONTEXT_SHA='93c98cbf6c852c9ad9a9b6a8fdc8e697b3f58c603029f8f69d80c1fc8e34ae6a'
PARENT_FREEZE_SHA='41ad10c17c89be75d36956868b285f8673dd5d2d80fb2e49659f3a90ffd774a6'
PARENT_REVIEW_SHA='f48b24cb220fe1f53186b54b5d4b6745fb7f07efc6a11d85d185b9970b42150f'
_base=None

def extended(path):
    path=Path(path)
    return path if str(path).startswith('\\\\?\\') else Path('\\\\?\\'+str(path.absolute()))
def sha(path):return hashlib.sha256(extended(path).read_bytes()).hexdigest()
def read(path):return json.loads(extended(path).read_text(encoding='utf-8'))
def write(path,data):
    path=Path(path);path.parent.mkdir(parents=True,exist_ok=True)
    with path.open('xb') as out:out.write(data)
def save(path,row):write(path,(json.dumps(row,indent=2,sort_keys=True)+'\n').encode())

def base():
    global _base
    path=OLDH/'c068_context_02.py';assert sha(path)==PARENT_CONTEXT_SHA
    if _base is None:
        previous=list(sys.path);name='c068_context_02'
        try:
            sys.path.insert(0,str(OLDH));spec=importlib.util.find_spec(name)
            assert spec and Path(spec.origin).resolve()==path.resolve()
            _base=importlib.import_module(name);assert Path(_base.__file__).resolve()==path.resolve()
        finally:sys.path[:]=previous
    return _base

def git(*args):return base().git(*args)
def inventory(path):return base().inventory(path)
def measure(roots):return base().measure(roots)
def disk():return base().disk()
def parent_path(path):
    path=Path(path)
    return H/'source-parent/ROADMAP.md' if path.resolve()==(P/'ROADMAP.md').resolve() and (H/'source-parent/ROADMAP.md').exists() else path

def history():
    roots=[OLDH,OLDPD]
    roots += [P/f'artifacts/{stem}-C068-{suffix}' for stem in ('checkpoint','build','temp') for suffix in ('01','02')]
    roots += [P/f'artifacts/source-C068-{suffix}' for suffix in ('01','02','03')]
    return {str(root):inventory(root) for root in roots}

def parent_guard():
    # Old ownership guards refer to their old HEAD/output namespaces; do not call them.
    base().parent_guard()
    assert sha(OLDH/'FINAL_REVIEW_02.json')==PARENT_REVIEW_SHA
    review=read(OLDH/'FINAL_REVIEW_02.json');assert review['status']=='C068_FINAL_REVIEW_ACCEPTED'
    for key,name in (('final_check_sha256','FINAL_CHECK_02.json'),('checkpoint_sha256','CHECKPOINT_02.json'),
        ('closure_sha256','CLOSURE_02.json'),('verification_sha256','VERIFICATION_02.json'),
        ('source_freeze_sha256','SOURCE_FREEZE_02.json'),('failed_baseline_sha256','FAILED_BASELINE_02.json')):
        assert sha(OLDH/name)==review[key],name
    assert sha(OLDH/'SOURCE_FREEZE_02.json')==PARENT_FREEZE_SHA
    pins=read(OLDH/'SOURCE_FREEZE_02.json')['sources'];assert len(pins)==1034
    for path,wanted in pins.items():assert sha(parent_path(path))==wanted,path
    closure=read(OLDH/'CLOSURE_02.json');assert len(closure['archive_copies'])==3
    for path,wanted in closure['archive_copies'].items():assert sha(path)==wanted,path
    for row in closure['archive_member_sources'].values():assert sha(parent_path(row['path']))==row['sha256']
    assert sha(OBJECT)==OBJECT_SHA and sha(CANONICAL)==CANONICAL_SHA
    if (H/'BASELINE_01.json').exists():
        baseline=read(H/'BASELINE_01.json');assert history()==baseline['c068_history'],'C068 history changed'
        assert sha(H/'source-parent/ROADMAP.md')==baseline['parent_roadmap_sha256']
    assert not any(path.exists() for path in (BUILD,TEMP,SOURCE,NATIVE))

def resource():
    # Reuse the already charged C068 envelope; add no hold a second time.
    prior=base().resource();sample=disk()
    assert prior['required_free_c_bytes']==111062845367 and prior['required_free_d_bytes']==4294967296
    assert sample['free_c_bytes']>=111062845367 and sample['free_d_bytes']>=4294967296
    output=measure({'parent_records':str(OLDH),'parent_docs':str(OLDPD),
        'parent_failed_artifacts':str(P/'artifacts/checkpoint-C068-01'),
        'parent_artifacts':str(P/'artifacts/checkpoint-C068-02'),'records':str(H),'docs':str(PD),'artifacts':str(A)})
    copies=sum(path.stat().st_size for root in (OLDH,OLDPD,H,PD) for path in root.rglob('*')
        if path.is_file() and path.suffix.lower() in ('.py','.rs'))
    assert output['total_file_bytes']<=HOLDS['aggregate_output'] and copies<=HOLDS['source_copies']
    assert (P/'ROADMAP.md').stat().st_size<=HOLDS['roadmap']
    assert prior['source_area']['total_file_bytes']<=HOLDS['source_area']
    assert prior['build']['total_file_bytes']<=HOLDS['build'] and prior['temporary']['total_file_bytes']<=HOLDS['temporary']
    assert prior['oldest_git_cap_bytes']==GIT_CAP and prior['oldest_git_growth_bytes']<=GIT_CAP
    assert not any(path.exists() for path in (BUILD,TEMP,SOURCE,NATIVE))
    return {'resources_eligible':True,'context':sample,'prior':prior,'shared_c068_holds_c':HOLDS,
        'additional_holds_c':{},'additional_git_cap_bytes':0,'additional_git_hold_bytes':0,
        'required_free_c_bytes':111062845367,'required_free_d_bytes':4294967296,
        'aggregate':output,'source_copy_bytes':copies,'source_area':prior['source_area'],
        'build':prior['build'],'temporary':prior['temporary'],'oldest_git_cap_bytes':GIT_CAP,
        'oldest_git_growth_bytes':prior['oldest_git_growth_bytes'],'all_prior_holds_and_effective_caps_retained':True,
        'c068_and_c069_share_existing_caps':True,'remaining_percentage_floor':None,
        'generated_dsp_execution_authorized':False,'new_build_source_temp_or_native_root':False,
        'reservation_created':False,'allocated_blocks_or_peak_measured':False}

def guard():
    parent_guard()
    expected=read(H/'CHECKPOINT_01.json')['primary_head'] if (H/'CHECKPOINT_01.json').exists() else PARENT
    assert git('rev-parse','HEAD')==expected
    own=lambda path:path=='ROADMAP.md' or path.startswith('docs/development/C069/')
    assert all(path=='CODEX HANDOFF.md' or own(path) for path in git('diff','--name-only').splitlines())
    assert all(own(path) for path in git('ls-files','--others','--exclude-standard').splitlines())
    staged=git('diff','--cached','--name-only').splitlines()
    assert not staged or (H/'CHECKPOINT_CLAIM_01.json').exists();assert all(own(path) for path in staged)
    if (H/'BASELINE_01.json').exists():assert sha(P/'CODEX HANDOFF.md')==read(H/'BASELINE_01.json')['handoff_sha256']

def intake():
    assert not (H/'BASELINE_01.json').exists() and not any(path.exists() for path in (A,BUILD,TEMP,SOURCE,NATIVE))
    parent_guard();assert git('rev-parse','HEAD')==PARENT and git('diff','--name-only')=='CODEX HANDOFF.md'
    assert git('diff','--cached','--name-only')==''
    before=resource() # Actual capacity before baseline/QA output allocation.
    write(H/'source-parent/ROADMAP.md',(P/'ROADMAP.md').read_bytes())
    closure=read(OLDH/'CLOSURE_02.json')
    for path,wanted in closure['archive_copies'].items():
        assert sha(path)==wanted
        with zipfile.ZipFile(extended(path)) as archive:
            names=archive.namelist();assert archive.testzip() is None
            assert len(names)==len(set(names))==len(closure['archive_member_sources'])
            assert set(names)==set(closure['archive_member_sources'])
            for name,row in closure['archive_member_sources'].items():
                assert archive.read(name)==extended(parent_path(row['path'])).read_bytes(),name
    save(H/'BASELINE_01.json',{'parent':PARENT,'c068_history':history(),
        'parent_roadmap_sha256':sha(H/'source-parent/ROADMAP.md'),'handoff_sha256':sha(P/'CODEX HANDOFF.md'),
        'parent_final_review_sha256':PARENT_REVIEW_SHA,'parent_source_freeze_sha256':PARENT_FREEZE_SHA,
        'parent_pins':1034,'shared_c068_holds_and_caps':True,'additional_holds_c':{},
        'additional_git_cap_bytes':0,'oldest_git_cap_bytes':GIT_CAP,'resources_before_allocation':before,
        'generated_dsp_links':0,'generated_dsp_executions':0})
    guard();save(H/'RESOURCE_INTAKE_01.json',resource())
    print('C069 exact C068 history retained; original capacity envelope shared, no new holds or build/temp roots')

if __name__=='__main__':intake()
