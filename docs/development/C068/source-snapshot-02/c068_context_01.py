"""C068 immutable parent evidence, isolated source area and compile-only resources."""
from pathlib import Path
import hashlib,importlib,importlib.util,sys,zipfile
if not sys.dont_write_bytecode or not sys.flags.ignore_environment or sys.flags.optimize:
    raise RuntimeError('Pinned Python -E -B without optimization required')
P=Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H=P/'artifacts/development-C068';PD=P/'docs/development/C068'
A=P/'artifacts/checkpoint-C068-01';BUILD=P/'artifacts/build-C068-01';TEMP=P/'artifacts/temp-C068-01'
SOURCE=P/'artifacts/source-C068-02';FAILED_SOURCE=P/'artifacts/source-C068-01';NATIVE=P/'artifacts/checkpoint-C068-native-01'
OLDH=P/'artifacts/development-C067';PARENT='c89bc684bb6322a5cde981ca8c8b576e29fb0534'
EXPECTED_RESET=1793135604;GIT_CAP=32*1024**2
HOLDS={'source_area':8*1024**2,'build':1024**3,'temporary':256*1024**2,
       'aggregate_output':32*1024**2,'source_copies':4*1024**2,'roadmap':128*1024}
HELPERS=('c068_context_01.py','c068_qualify_01.py','c068_finish_01.py')
MIRRORS=('native_public.rs','c068_computed_events.rs','c068_computed_oracle.rs')
CONTEXT_SHA='57792f499062c75144ae24b15f6dd7a39da37faa5b46bf7fb8ff09f8dbf60025'
REVIEW_SHA='d81fe1ba1fdeab78aaf0654aa9043b83ed556efb8ce8662d8d7f3cdcc8e34f61'
_prior=None

def legacy():
    global _prior
    if _prior is None:
        assert hashlib.sha256((OLDH/'c067_context_01.py').read_bytes()).hexdigest()==CONTEXT_SHA
        previous=list(sys.path);name='c067_context_01'
        try:
            sys.path.insert(0,str(OLDH));spec=importlib.util.find_spec(name)
            assert spec and Path(spec.origin).resolve()==(OLDH/(name+'.py')).resolve()
            _prior=importlib.import_module(name);assert Path(_prior.__file__).resolve()==(OLDH/(name+'.py')).resolve()
        finally:sys.path[:]=previous
    return _prior

def sha(path):return legacy().sha(path)
def read(path):return legacy().read(path)
def save(path,row):return legacy().save(path,row)
def write(path,data):return legacy().write(path,data)
def git(*args):return legacy().git(*args)
def extended(path):return legacy().extended(path)
def inventory(path):return legacy().inventory(path)
def disk():return legacy().disk()
def measure(roots):return legacy().measure(roots)

def parent_path(path):
    if Path(path).resolve()==(P/'ROADMAP.md').resolve() and (H/'source-parent/ROADMAP.md').exists():
        return H/'source-parent/ROADMAP.md'
    return Path(path)

def history():
    roots=(OLDH,P/'docs/development/C067',P/'artifacts/checkpoint-C067-01',
           P/'artifacts/temp-C067-01',P/'artifacts/checkpoint-C067-native-01')
    return {str(root):inventory(root) for root in roots}

def parent_guard():
    legacy().parent_guard();assert sha(OLDH/'FINAL_REVIEW_01.json')==REVIEW_SHA
    review=read(OLDH/'FINAL_REVIEW_01.json');assert review['status']=='C067_FINAL_REVIEW_ACCEPTED'
    bindings={'final_check_sha256':'FINAL_CHECK_01.json','checkpoint_sha256':'CHECKPOINT_01.json',
        'closure_sha256':'CLOSURE_01.json','source_checkpoint_sha256':'SOURCE_CHECKPOINT_01.json',
        'source_freeze_sha256':'SOURCE_FREEZE_01.json','native_verification_sha256':'NATIVE_VERIFICATION_01.json'}
    for key,name in bindings.items():assert sha(OLDH/name)==review[key],name
    for path,wanted in read(OLDH/'SOURCE_FREEZE_01.json')['sources'].items():assert sha(path)==wanted,path
    closure=read(OLDH/'CLOSURE_01.json')
    for path,wanted in closure['archive_copies'].items():assert sha(path)==wanted,path
    for row in closure['archive_member_sources'].values():assert sha(parent_path(row['path']))==row['sha256'],row['path']
    source=read(OLDH/'SOURCE_CHECKPOINT_01.json')
    assert sha(source['pre_native_archive_path'])==source['pre_native_archive_sha256']
    for row in source['pre_native_archive_members'].values():assert sha(row['path'])==row['sha256'],row['path']
    for name,wanted in read(OLDH/'NATIVE_VERIFICATION_01.json')['native_artifacts'].items():
        assert sha(P/'artifacts/checkpoint-C067-native-01'/name)==wanted,name
    if (H/'BASELINE_01.json').exists():
        baseline=read(H/'BASELINE_01.json');assert history()==baseline['c067_history'],'C067 scope changed'
        assert sha(H/'source-parent/ROADMAP.md')==baseline['parent_roadmap_sha256']
    assert not NATIVE.exists(),'C068 admits compile/assembler only'

def resource():
    prior=legacy().resource();sample=disk();required=prior['required_free_c_bytes']+sum(HOLDS.values())
    assert sum(HOLDS.values())==1388445696 and required==111062845367
    assert sample['free_c_bytes']>=required and sample['free_d_bytes']>=4294967296
    output=measure({'records':str(H),'docs':str(PD),'artifacts':str(A)})
    source=measure({'source_area':str(SOURCE),'failed_source_area':str(FAILED_SOURCE)});build=measure({'build':str(BUILD)});temp=measure({'temporary':str(TEMP)})
    copies=sum(path.stat().st_size for root in (H,PD) for path in root.rglob('*')
               if path.is_file() and path.suffix.lower() in ('.py','.rs'))
    for actual,cap in ((output['total_file_bytes'],'aggregate_output'),(source['total_file_bytes'],'source_area'),
        (build['total_file_bytes'],'build'),(temp['total_file_bytes'],'temporary'),(copies,'source_copies')):
        assert actual<=HOLDS[cap],cap
    assert (P/'ROADMAP.md').stat().st_size<=HOLDS['roadmap'] and not NATIVE.exists()
    assert prior['oldest_git_cap_bytes']==GIT_CAP and prior['oldest_git_growth_bytes']<=GIT_CAP
    return {'resources_eligible':True,'context':sample,'prior':prior,'additional_holds_c':HOLDS,
        'required_free_c_bytes':required,'required_free_d_bytes':4294967296,'aggregate':output,'source_area':source,
        'build':build,'temporary':temp,'source_copy_bytes':copies,'oldest_git_cap_bytes':GIT_CAP,
        'oldest_git_growth_bytes':prior['oldest_git_growth_bytes'],'additional_git_cap_bytes':0,'additional_git_hold_bytes':0,
        'all_prior_holds_and_effective_caps_retained':True,'remaining_percentage_floor':None,
        'generated_dsp_execution_authorized':False,'reservation_created':False,'allocated_blocks_or_peak_measured':False}

def guard():
    parent_guard();expected=read(H/'CHECKPOINT_01.json')['primary_head'] if (H/'CHECKPOINT_01.json').exists() else PARENT
    assert git('rev-parse','HEAD')==expected
    own=lambda path:path=='ROADMAP.md' or path.startswith('docs/development/C068/')
    assert all(path=='CODEX HANDOFF.md' or own(path) for path in git('diff','--name-only').splitlines())
    assert all(own(path) for path in git('ls-files','--others','--exclude-standard').splitlines())
    staged=git('diff','--cached','--name-only').splitlines()
    assert not staged or (H/'CHECKPOINT_CLAIM_01.json').exists();assert all(own(path) for path in staged)
    if (H/'BASELINE_01.json').exists():assert sha(P/'CODEX HANDOFF.md')==read(H/'BASELINE_01.json')['handoff_sha256']
    if (H/'FAILED_STAGE_01.json').exists():
        failed=read(H/'FAILED_STAGE_01.json');assert failed['status']=='C068_STAGE01_FAILED_PRESERVED'
        assert Path(failed['failed_source_root']).resolve()==FAILED_SOURCE.resolve()
        assert {path.relative_to(FAILED_SOURCE).as_posix():sha(path) for path in sorted(FAILED_SOURCE.rglob('*')) if path.is_file()}==failed['source_files']
        corrected=read(H/'FAILED_STAGE_PROVENANCE_02.json');assert corrected['status']=='C068_STAGE01_PROVENANCE_CORRECTED'
        assert corrected['failed_stage_receipt_sha256']==sha(H/'FAILED_STAGE_01.json')
        for path,wanted in corrected['recovered_files'].items():assert sha(path)==wanted,path
        assert corrected['actual_failed_stage_context_sha256']=='5282a45a554d3bf2f5965da12a669be0033fb02c0b9ae90d1f02b7da7611dcb5'
        assert corrected['actual_failed_stage_qualifier_sha256']=='408b1e2d675ac4e5d934ae5dc66bf79423424f6053ef94b459513ff403704d2b'
    if (H/'STAGE_01.json').exists():
        stage=read(H/'STAGE_01.json')
        actual={path.relative_to(SOURCE).as_posix():sha(path) for path in sorted(SOURCE.rglob('*')) if path.is_file()}
        assert actual==stage['source_files'],'isolated source area changed'
        for source,target in stage['mirror_pairs'].items():assert sha(source)==sha(target)

def intake():
    assert not (H/'BASELINE_01.json').exists() and not any(path.exists() for path in (A,BUILD,TEMP,SOURCE,FAILED_SOURCE,NATIVE))
    parent_guard();assert git('rev-parse','HEAD')==PARENT and git('diff','--name-only')=='CODEX HANDOFF.md'
    assert git('diff','--cached','--name-only')==''
    write(H/'source-parent/ROADMAP.md',(P/'ROADMAP.md').read_bytes())
    closure=read(OLDH/'CLOSURE_01.json')
    for path,wanted in closure['archive_copies'].items():
        assert sha(path)==wanted
        with zipfile.ZipFile(extended(path)) as archive:
            assert archive.testzip() is None and len(archive.namelist())==len(set(archive.namelist()))==len(closure['archive_member_sources'])
            for name,row in closure['archive_member_sources'].items():assert archive.read(name)==extended(parent_path(row['path'])).read_bytes()
    save(H/'BASELINE_01.json',{'parent':PARENT,'c067_history':history(),'parent_roadmap_sha256':sha(H/'source-parent/ROADMAP.md'),
        'handoff_sha256':sha(P/'CODEX HANDOFF.md'),'parent_final_review_sha256':REVIEW_SHA,'git_cap_retained_bytes':GIT_CAP})
    guard();save(H/'RESOURCE_INTAKE_01.json',resource());print('C068 parent preservation and additive compile-only resources pass')

if __name__=='__main__':intake()
