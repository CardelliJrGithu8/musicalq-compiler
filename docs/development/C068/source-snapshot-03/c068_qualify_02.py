"""C068 changed assembler-test successor: one selected method, no DSP RUN."""
from pathlib import Path
import importlib,importlib.util,json,re,subprocess,sys,time,traceback
import c068_context_02 as c
P,H,PD,A,BUILD,TEMP=c.P,c.H,c.PD,c.A,c.BUILD,c.TEMP
sha,read,save,write=c.sha,c.read,c.save,c.write
POLICY=P/'scripts/c062_usage_policy.py';POLICY_SHA='07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'
OLD_TEST_SHA='3af2df74e057d7e960b99e61268ef9569d9cd861056522f91f72a2498ac70815'
NEW_TEST_SHA='6e85b89495980b9a6a1e22833c2c79b684f63944845cec11d53146e2d6343d4e'
MIRRORS=('native_public.rs','c068_computed_events.rs','c068_computed_oracle.rs')

def test_repair(old,new):
    assert sha(c.OLD_SOURCE/'tests/support/c068_computed_events.rs')==OLD_TEST_SHA
    assert sha(PD/'source-mirror-02/c068_computed_events.rs')==NEW_TEST_SHA
    # Inverse of the reviewed representation-only predicate/signature/call changes.
    restored=new
    changes=[
        (b'fn check_globals(coff:&Coff<\'_>,encoding:&PublicEncoding,trusted:bool){',
         b'fn check_globals(coff:&Coff<\'_>,encoding:&PublicEncoding){'),
        (b'        // Clang has no .def for the eight wrapper labels; both appended query leaves do.\n'
         b'        let expected_kind=if trusted&&!matches!(f.name,"aud_completion_info_v1"|"aud_completion_read_v1"){0}else{0x20};\n',b''),
        (b's.kind==expected_kind',b's.kind==0x20'),
        (b'check_globals(&original,&e,false)',b'check_globals(&original,&e)'),
        (b'check_globals(&assembled,&e,true)',b'check_globals(&assembled,&e)')]
    for before,after in changes:
        assert restored.count(before)==1,before
        restored=restored.replace(before,after,1)
    assert restored==old,'repair changed more than role-specific symbol metadata checks'

def stage():
    c.guard();c.resource();assert (H/'FAILED_BASELINE_02.json').exists() and not c.SOURCE.exists()
    previous=read(H/'STAGE_01.json');assert previous['source_file_count']==52
    pairs={}
    for relative,wanted in previous['source_files'].items():
        source=c.OLD_SOURCE/relative;assert sha(source)==wanted
        target=c.SOURCE/relative;write(target,source.read_bytes());pairs[str(source)]=str(target)
    assert len(pairs)==52
    old=(c.SOURCE/'tests/support/c068_computed_events.rs').read_bytes()
    new=(PD/'source-mirror-02/c068_computed_events.rs').read_bytes();test_repair(old,new)
    (c.SOURCE/'tests/support/c068_computed_events.rs').write_bytes(new)
    mirrors={}
    for name in MIRRORS:
        source=PD/'source-mirror-02'/name
        target=c.SOURCE/('src/native_public.rs' if name=='native_public.rs' else 'tests/support/'+name)
        assert sha(source)==sha(target);mirrors[str(source)]=sha(source)
    source_files={p.relative_to(c.SOURCE).as_posix():sha(p) for p in sorted(c.SOURCE.rglob('*')) if p.is_file()}
    assert len(source_files)==52
    changed=[name for name,digest in source_files.items() if digest!=previous['source_files'][name]]
    assert changed==['tests/support/c068_computed_events.rs']
    save(H/'STAGE_02.json',{'copied_source_pairs':pairs,'source_files':source_files,'source_file_count':52,
        'source_area':str(c.SOURCE),'mirror_hashes':mirrors,'changed_files':changed,
        'old_test_sha256':OLD_TEST_SHA,'new_test_sha256':NEW_TEST_SHA,'old_stage_sha256':sha(H/'STAGE_01.json'),
        'failed_baseline_sha256':sha(H/'FAILED_BASELINE_02.json'),'production_emitter_body_changed':False,
        'oracle_changed':False,'generated_dsp_execution_authorized':False})
    c.guard();c.resource();print('C068 successor staged52files; only reviewed symbol-metadata test changed')

def environment():
    original=read(H/'SOURCE_FREEZE_01.json');env=dict(original['environment'])
    changes={'CARGO_TARGET_DIR':str(BUILD),'MUSICALQ_TEST_ARTIFACT_ROOT':str(A/'tests'),'TEMP':str(TEMP),'TMP':str(TEMP)}
    env.update(changes)
    assert {key for key in env if env[key]!=original['environment'][key]}==set(changes)
    argv=list(original['argv']);assert argv[1:6]==['test','--offline','--locked','--lib','c068_']
    argv[5]=c.FAILED
    assert argv[6:]==['--','--test-threads=1','--nocapture']
    assert env['CARGO_BUILD_JOBS']=='1' and env['CARGO_INCREMENTAL']=='0'
    tools=dict(original['tools']);assert len(tools)==8
    for path,wanted in tools.items():assert sha(path)==wanted,path
    return env,tools,argv

def consumed():
    paths=[p for p in c.SOURCE.rglob('*') if p.is_file()];pending=list(paths);seen=set()
    # Historical documentation mirrors retain their accepted complete closure;
    # only actual candidate files seed new relative-include traversal.
    previous=read(H/'SOURCE_FREEZE_01.json')['consumed']
    paths += [Path(path) for path in previous if not Path(path).resolve().is_relative_to(c.OLD_SOURCE.resolve())]
    while pending:
        path=pending.pop().resolve()
        if path in seen:continue
        seen.add(path)
        if path.suffix=='.rs':
            for include in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"',path.read_text(encoding='utf-8')):
                dependency=(path.parent/include).resolve();paths.append(dependency);pending.append(dependency)
    result={str(path):sha(path) for path in sorted(set(paths))};assert len(result)==97
    return result

def freeze():
    c.guard();c.resource();env,tools,argv=environment()
    original=read(H/'SOURCE_FREEZE_01.json');pins=dict(original['sources']);assert len(pins)==958
    used=consumed();pins.update(used);pins.update(tools)
    paths=[H/name for name in c.HELPERS]
    paths += [H/name for name in ('FAILED_BASELINE_02.json','RESOURCE_INTAKE_02.json','STAGE_02.json',
        'SOURCE_FREEZE_01.json','COFF_SYMBOL_DIAGNOSIS_01.json','COMPILE_FAILED_01.json')]
    paths += [PD/'SOURCE_ACCEPTANCE_01.json']
    paths += [p for p in PD.rglob('*') if p.is_file()]
    paths += [p for p in (H/'source-history').rglob('*') if p.is_file() and p.suffix!='.pyc']
    pins.update({str(path):sha(path) for path in paths});assert len(pins)<=1400
    for name in c.HELPERS:assert sha(H/name)==sha(PD/'source-snapshot-03'/name)
    save(H/'SOURCE_FREEZE_02.json',{'sources':pins,'consumed':used,'tools':tools,'environment':env,'argv':argv,
        'working_directory':str(c.SOURCE),'source_file_count':52,'old_source_pins_preserved':958,
        'source_freeze01_sha256':sha(H/'SOURCE_FREEZE_01.json'),'first_campaign':c.first_campaign(),
        'remaining_percentage_floor':None,'generated_dsp_execution_authorized':False,
        'scope':'one repaired compile/assembler method; two previous passes retained, not replayed'})
    print('C068 successor source/input/tool closure frozen; exactly one repaired method selected')

def frozen():
    c.guard()
    for path,wanted in read(H/'SOURCE_FREEZE_02.json')['sources'].items():assert sha(path)==wanted,path

def policy():
    assert sha(POLICY)==POLICY_SHA;previous=list(sys.path);name='c062_usage_policy'
    try:
        sys.path.insert(0,str(POLICY.parent));spec=importlib.util.find_spec(name)
        assert spec and Path(spec.origin).resolve()==POLICY.resolve()
        module=importlib.import_module(name);assert Path(module.__file__).resolve()==POLICY.resolve();return module
    finally:sys.path[:]=previous

def context():
    remaining,observed,reset=map(int,sys.argv[2:5])
    row={'ordinary_usage_allowed':True,'usage':{'remaining_percent':remaining,'observed_at':observed,'reset':reset},
        'provenance':'fresh root usage-limit and UTC tools','remaining_percentage_floor':None,
        'scope':'one repaired compile/assembler method; no DSP'}
    policy().require(row,now=int(time.time()),expected_reset=c.EXPECTED_RESET);save(H/'BUILD_CONTEXT_02.json',row)

def gate():return policy().require(read(H/'BUILD_CONTEXT_02.json'),now=int(time.time()),expected_reset=c.EXPECTED_RESET)

def test_summary(stdout):
    rows=re.findall(rb'^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [^\r\n]+\r?$',stdout,re.M)
    assert len(rows)==1 and rows[0][:4]==(b'1',b'0',b'0',b'0'),rows
    assert re.search(rb'^running 1 test\r?$',stdout,re.M)
    wanted=b'test native_public::completion_computed_event_tests::'+c.FAILED.encode()+b' ... ok'
    assert stdout.count(wanted)==1
    return {'passed':1,'failed':0,'ignored':0,'measured':0,'filtered_out':int(rows[0][4])}

def ready():
    assert not (H/'BUILD_CONTEXT_02.json').exists();print('C068 COMPILE READY_FOR_FRESH_CONTEXT_02',flush=True)
    deadline=time.monotonic()+60
    while time.monotonic()<deadline:
        try:read(H/'BUILD_CONTEXT_02.json')
        except (FileNotFoundError,json.JSONDecodeError):time.sleep(.05)
        else:return
    raise TimeoutError('fresh root context02 not supplied within60seconds')

def run():
    save(H/'COMPILE_ATTEMPT_02.json',{'producer_sha256':sha(Path(__file__)),'started_at':int(time.time()),
        'changed_successor':True,'unchanged_retry_authorized':False,'selected_method':c.FAILED})
    error=None;result=None;checks={};failures=[]
    try:
        frozen();before=c.resource();approved=read(PD/'SOURCE_ACCEPTANCE_02.json')
        assert approved['status']=='C068_COMPILE_ONLY_SOURCE_ACCEPTED'
        assert approved['freeze_sha256']==sha(H/'SOURCE_FREEZE_02.json')
        assert not any(path.exists() for path in (A,BUILD,TEMP,c.NATIVE))
        ready();usage=gate();A.mkdir();BUILD.mkdir();TEMP.mkdir();(A/'tests').mkdir()
        definition=read(H/'SOURCE_FREEZE_02.json');env,tools,argv=environment()
        assert (env,tools,argv)==(definition['environment'],definition['tools'],definition['argv'])
        save(A/'DECLARATION_02.json',{'sources':definition['sources'],'source_acceptance_sha256':sha(PD/'SOURCE_ACCEPTANCE_02.json'),
            'usage_before':usage,'resources_before':before,'first_campaign':c.first_campaign(),
            'generated_dsp_executions':0,'scope':'one repaired compile/assembler method'})
        frozen();live=c.resource();usage=gate();begun=time.monotonic()
        try:child=subprocess.run(argv,cwd=c.SOURCE,env=env,capture_output=True,timeout=180)
        except subprocess.TimeoutExpired as timeout:
            write(A/'cargo.stdout',timeout.stdout or b'');write(A/'cargo.stderr',timeout.stderr or b'')
            save(A/'cargo.timeout.json',{'argv':argv,'seconds':180,'cleanup_verified':False,'root_cleanup_required':True});raise
        write(A/'cargo.stdout',child.stdout);write(A/'cargo.stderr',child.stderr)
        save(A/'cargo.command.json',{'argv':argv,'exit_code':child.returncode,'elapsed_seconds':time.monotonic()-begun,'usage':usage})
        assert child.returncode==0;summary=test_summary(child.stdout)
        assert len(child.stdout)+len(child.stderr)<=2*1024**2 and not c.NATIVE.exists()
        result={'status':'C068_COMPILE_ASSEMBLER_PASS','test_methods':1,'qualified_test_methods':3,
            'preserved_passed_test_methods':2,'new_passed_test_methods':1,'prior_campaign_passed':False,
            'test_summary':summary,'first_campaign':c.first_campaign(),'generated_dsp_executions':0,
            'runtime_evidence':False,'machine_admitted':False,'linked':False,'resources_before_qa':live,
            'qa_elapsed_seconds':time.monotonic()-begun}
    except BaseException:error=traceback.format_exc()
    finally:
        for name,action in (('source_history',frozen),('resources',c.resource),('usage',gate)):
            try:checks[name]=action()
            except BaseException:failures.append({'check':name,'error':traceback.format_exc()})
        save((A if A.exists() else H)/'FINAL_GATES_02.json',{'checks':checks,'errors':failures})
    if error or failures:
        save(H/'COMPILE_FAILED_02.json',{'error':error,'final_gate_errors':failures,'partial_evidence_preserved':True,
            'unchanged_retry_authorized':False,'generated_dsp_executions':0})
        raise RuntimeError('C068 successor producing failure; preserve evidence and require reviewed changed successor')
    result.update(resources_after=checks['resources'],usage_after=checks['usage'],remaining_percentage_floor=None,
        artifacts={p.relative_to(A).as_posix():sha(p) for p in sorted(A.rglob('*')) if p.is_file()})
    save(A/'RECEIPT_02.json',result);print('C068 repaired assembler method passed; two old passes retained; DSP remains gated')

if __name__=='__main__':{'stage':stage,'freeze':freeze,'context':context,'run':run}[sys.argv[1]]()
