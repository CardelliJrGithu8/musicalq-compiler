"""C068 changed test-only successor; every attempt shares the original caps."""
from pathlib import Path
import hashlib,importlib,importlib.util,json,sys

if not sys.dont_write_bytecode or not sys.flags.ignore_environment or sys.flags.optimize:
    raise RuntimeError('Pinned Python -E -B without optimization required')
P=Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H=P/'artifacts/development-C068';PD=P/'docs/development/C068'
A=P/'artifacts/checkpoint-C068-02';BUILD=P/'artifacts/build-C068-02';TEMP=P/'artifacts/temp-C068-02'
SOURCE=P/'artifacts/source-C068-03';NATIVE=P/'artifacts/checkpoint-C068-native-01'
OLD_A=P/'artifacts/checkpoint-C068-01';OLD_BUILD=P/'artifacts/build-C068-01'
OLD_TEMP=P/'artifacts/temp-C068-01';FAILED_SOURCE=P/'artifacts/source-C068-01';OLD_SOURCE=P/'artifacts/source-C068-02'
OLDH=P/'artifacts/development-C067';PARENT='c89bc684bb6322a5cde981ca8c8b576e29fb0534'
EXPECTED_RESET=1793135604;GIT_CAP=32*1024**2
HOLDS={'source_area':8*1024**2,'build':1024**3,'temporary':256*1024**2,
       'aggregate_output':32*1024**2,'source_copies':4*1024**2,'roadmap':128*1024}
HELPERS=('c068_context_02.py','c068_qualify_02.py','c068_finish_02.py')
BASE_CONTEXT_SHA='9c8bfff14a6b467639a06953c268c25053dc768e2c8b926cb98c240ce25a0344'
OLD_FREEZE_SHA='3c473e6c6833e870bb37dfe5a3622b620aee6aa7993775937c30f9125ae2dac1'
OLD_ACCEPTANCE_SHA='c98b4686644118d458775b63d8f9307cfaaa3118ca9cc6d7f010e82d8fa326c7'
FIXED_H=('BASELINE_01.json','RESOURCE_INTAKE_01.json','FAILED_STAGE_01.json','FAILED_STAGE_PROVENANCE_02.json',
         'FREEZE_FAILED_01.json','STAGE_01.json','SOURCE_FREEZE_01.json','BUILD_CONTEXT_01.json',
         'USAGE_BUILD_TOOL_01.json','COMPILE_ATTEMPT_01.json','COMPILE_FAILED_01.json','COFF_SYMBOL_DIAGNOSIS_01.json')
PASSED=('c068_independent_computed_literals_raw_bool_and_partitions',
        'c068_source_layout_capture_and_historical_preservation')
FAILED='c068_original_event_object_matches_trusted_assembler'
_base=None

def sha(path):return hashlib.sha256(extended(path).read_bytes()).hexdigest()
def read(path):return json.loads(extended(path).read_text(encoding='utf-8'))
def write(path,data):
    path=Path(path);path.parent.mkdir(parents=True,exist_ok=True)
    with path.open('xb') as out:out.write(data)
def save(path,row):write(path,(json.dumps(row,indent=2,sort_keys=True)+'\n').encode())

def base():
    global _base
    path=H/'c068_context_01.py';assert sha(path)==BASE_CONTEXT_SHA
    if _base is None:
        previous=list(sys.path);name='c068_context_01'
        try:
            sys.path.insert(0,str(H));spec=importlib.util.find_spec(name)
            assert spec and Path(spec.origin).resolve()==path.resolve()
            _base=importlib.import_module(name);assert Path(_base.__file__).resolve()==path.resolve()
        finally:sys.path[:]=previous
    return _base

def git(*args):return base().git(*args)
def extended(path):
    path=Path(path)
    return path if str(path).startswith('\\\\?\\') else Path('\\\\?\\'+str(path.absolute()))
def inventory(path):return base().inventory(path)
def measure(roots):return base().measure(roots)
def disk():return base().disk()
def parent_path(path):return base().parent_path(path)

def first_campaign():
    stdout=(OLD_A/'cargo.stdout').read_bytes();command=read(OLD_A/'cargo.command.json')
    prefix=b'test native_public::completion_computed_event_tests::'
    for name in PASSED:assert stdout.count(prefix+name.encode()+b' ... ok')==1
    assert stdout.count(prefix+FAILED.encode()+b' ... FAILED')==1
    assert b'test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured;' in stdout
    assert command['exit_code']==101 and read(OLD_A/'FINAL_GATES_01.json')['errors']==[]
    failure=read(H/'COMPILE_FAILED_01.json')
    assert failure['partial_evidence_preserved'] is True and failure['generated_dsp_executions']==0
    return {'passed_methods':list(PASSED),'failed_method':FAILED,'passed':2,'failed':1,'overall_pass':False,
        'stdout_sha256':sha(OLD_A/'cargo.stdout'),'command_sha256':sha(OLD_A/'cargo.command.json'),
        'failure_sha256':sha(H/'COMPILE_FAILED_01.json'),'final_gates_sha256':sha(OLD_A/'FINAL_GATES_01.json')}

def failed_history():
    return {str(root):inventory(root) for root in (FAILED_SOURCE,OLD_SOURCE,OLD_A,OLD_BUILD,OLD_TEMP)}

def parent_guard():
    # The old full guard owns different candidate paths and final HEAD. Never call it.
    base().parent_guard()
    assert sha(H/'SOURCE_FREEZE_01.json')==OLD_FREEZE_SHA
    old=read(H/'SOURCE_FREEZE_01.json');assert len(old['sources'])==958
    for path,wanted in old['sources'].items():assert sha(path)==wanted,path
    assert sha(PD/'SOURCE_ACCEPTANCE_01.json')==OLD_ACCEPTANCE_SHA
    if (H/'FAILED_BASELINE_02.json').exists():
        baseline=read(H/'FAILED_BASELINE_02.json')
        assert baseline['status']=='C068_FIRST_CAMPAIGN_FAILED_PRESERVED'
        assert failed_history()==baseline['roots'],'failed C068 attempt changed'
        for path,wanted in baseline['fixed_records'].items():assert sha(path)==wanted,path
        assert first_campaign()==baseline['first_campaign']
    assert not NATIVE.exists(),'C068 remains compile/assembler only'

def resource():
    # C067's resource table is the inherited base. Add C068 holds exactly once.
    prior=base().legacy().resource();sample=disk()
    required=prior['required_free_c_bytes']+sum(HOLDS.values())
    assert sum(HOLDS.values())==1388445696 and required==111062845367
    assert sample['free_c_bytes']>=required and sample['free_d_bytes']>=4294967296
    output=measure({'records':str(H),'docs':str(PD),'failed_artifacts':str(OLD_A),'artifacts':str(A)})
    source=measure({'failed_source01':str(FAILED_SOURCE),'failed_source02':str(OLD_SOURCE),'source_area':str(SOURCE)})
    build=measure({'failed_build':str(OLD_BUILD),'build':str(BUILD)})
    temp=measure({'failed_temporary':str(OLD_TEMP),'temporary':str(TEMP)})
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
        'all_prior_holds_and_effective_caps_retained':True,'all_c068_attempts_share_original_caps':True,
        'remaining_percentage_floor':None,'generated_dsp_execution_authorized':False,
        'reservation_created':False,'allocated_blocks_or_peak_measured':False}

def guard():
    parent_guard()
    expected=read(H/'CHECKPOINT_02.json')['primary_head'] if (H/'CHECKPOINT_02.json').exists() else PARENT
    assert git('rev-parse','HEAD')==expected
    own=lambda path:path=='ROADMAP.md' or path.startswith('docs/development/C068/')
    assert all(path=='CODEX HANDOFF.md' or own(path) for path in git('diff','--name-only').splitlines())
    assert all(own(path) for path in git('ls-files','--others','--exclude-standard').splitlines())
    staged=git('diff','--cached','--name-only').splitlines()
    assert not staged or (H/'CHECKPOINT_CLAIM_02.json').exists();assert all(own(path) for path in staged)
    assert sha(P/'CODEX HANDOFF.md')==read(H/'BASELINE_01.json')['handoff_sha256']
    if (H/'STAGE_02.json').exists():
        stage=read(H/'STAGE_02.json')
        actual={p.relative_to(SOURCE).as_posix():sha(p) for p in sorted(SOURCE.rglob('*')) if p.is_file()}
        assert actual==stage['source_files'],'successor source area changed'
        for path,wanted in stage['mirror_hashes'].items():assert sha(path)==wanted,path

def intake():
    assert not (H/'FAILED_BASELINE_02.json').exists()
    assert not any(p.exists() for p in (A,BUILD,TEMP,SOURCE,NATIVE))
    parent_guard();assert git('rev-parse','HEAD')==PARENT
    assert git('diff','--cached','--name-only')==''
    records={str(H/name):sha(H/name) for name in FIXED_H}
    records[str(PD/'SOURCE_ACCEPTANCE_01.json')]=sha(PD/'SOURCE_ACCEPTANCE_01.json')
    save(H/'FAILED_BASELINE_02.json',{'status':'C068_FIRST_CAMPAIGN_FAILED_PRESERVED','roots':failed_history(),
        'fixed_records':records,'first_campaign':first_campaign(),'source_freeze_sha256':OLD_FREEZE_SHA,
        'source_acceptance_sha256':OLD_ACCEPTANCE_SHA,'old_source_pins':958,'remaining_percentage_floor':None,
        'same_original_c068_holds_and_caps':True,'generated_dsp_executions':0,
        'cause':'Trusted assembler marks its first eight exported labels type0; original Native marks all ten type32. '
                'The two completion leaves already carry type32 in trusted assembly. Exact names/starts/storage/text/unwind/pdata remain required.'})
    guard();save(H/'RESOURCE_INTAKE_02.json',resource())
    print('C068 failed attempt preserved; changed test successor shares every original cap')

if __name__=='__main__':intake()
