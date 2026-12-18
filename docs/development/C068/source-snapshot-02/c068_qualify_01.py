"""Root C068 source staging/freeze and one compile/assembler campaign; no DSP RUN."""
from pathlib import Path
import importlib,importlib.util,json,re,subprocess,sys,time,traceback
import c068_context_01 as c
P,H,PD,A,BUILD,TEMP=c.P,c.H,c.PD,c.A,c.BUILD,c.TEMP
sha,read,save,write=c.sha,c.read,c.save,c.write
DECL=Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\docs\development\C036\DECLARATION_01.json')
POLICY=P/'scripts/c062_usage_policy.py';POLICY_SHA='07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'

def stage():
    c.guard();c.resource();assert (H/'BASELINE_01.json').exists() and not c.SOURCE.exists()
    failed=read(H/'FAILED_STAGE_01.json');assert failed['status']=='C068_STAGE01_FAILED_PRESERVED' and not failed['compiler_or_assembler_started']
    oldh=P/'artifacts/development-C064';registration=read(oldh/'CHECKOUT_02.json')
    root=Path(registration['root']);original=read(oldh/'SOURCE_FREEZE_02.json')['consumed'];pairs={}
    for source,digest in original.items():
        source=Path(source)
        if source.resolve().is_relative_to(root.resolve()):
            assert sha(source)==digest;target=c.SOURCE/source.relative_to(root)
            write(target,source.read_bytes());pairs[str(source)]=str(target)
    assert len(pairs)==50
    mirrors={}
    for name in c.MIRRORS:
        source=PD/'source-mirror'/name
        target=c.SOURCE/('src/native_public.rs' if name=='native_public.rs' else 'tests/support/'+name)
        if name=='native_public.rs':
            assert (H/'source-parent/native_public.rs').read_bytes()==target.read_bytes()
            old=target.read_bytes();new=source.read_bytes()
            hook=b'\r\n#[cfg(test)]\r\n#[path = "../tests/support/c068_computed_events.rs"]\r\nmod completion_computed_event_tests;\r\n'
            assert new==old+hook,'C068 emitter must differ only by exact cfg(test) wiring'
            target.write_bytes(new)
        else:write(target,source.read_bytes())
        assert sha(source)==sha(target);mirrors[str(source)]=str(target)
    source_files={path.relative_to(c.SOURCE).as_posix():sha(path) for path in sorted(c.SOURCE.rglob('*')) if path.is_file()}
    save(H/'STAGE_01.json',{'copied_source_pairs':pairs,'mirror_pairs':mirrors,'source_files':source_files,
        'source_file_count':len(source_files),'base_consumed_sha256':sha(oldh/'SOURCE_FREEZE_02.json'),
        'failed_stage_sha256':sha(H/'FAILED_STAGE_01.json'),'failed_source_area_preserved':True,'source_area':str(c.SOURCE),
        'base_registration_sha256':sha(oldh/'CHECKOUT_02.json'),'plain_source_area':True,
        'production_emitter_body_changed':False,'generated_dsp_execution_authorized':False})
    c.guard();c.resource();print('C068 exact compile closure staged with cfg(test) wiring only')

def environment():
    decl=read(DECL);env=dict(decl['environment']);rust=P.parent/'MusicalQ/.tools/rustup/toolchains/1.90.0-x86_64-pc-windows-msvc/bin'
    env.update(CARGO_HOME=str(P/'.tools/cargo'),CARGO_TARGET_DIR=str(BUILD),CARGO_INCREMENTAL='0',CARGO_BUILD_JOBS='1',
        RUSTC=str(rust/'rustc.exe'),RUSTFLAGS='-C target-cpu=x86-64 -C no-vectorize-loops -C no-vectorize-slp',
        MUSICALQ_TEST_ARTIFACT_ROOT=str(A/'tests'),TEMP=str(TEMP),TMP=str(TEMP))
    env.update(read(P/'docs/development/C060/TEST_INPUTS_02.json')['environment'])
    env['C064_C060_EVENTS_ROOT']=str(Path(r'C:\Users\profe\.codex\worktrees\c060-native-event-arithmetic-r2\MusicalQCompiler')/'artifacts/checkpoint-C060-02/tests/c060-object')
    env['C068_C064_INCOMING_ROOT']=str(P/'artifacts/checkpoint-C064-02/tests/c064-object')
    tools={row['path']:row['sha256'] for name,row in decl['tools'].items()
        if name in ('cargo','rustc','clang','llvm-objdump','llvm-readobj','link','python','git')}
    assert len(tools)==8
    for path,wanted in tools.items():assert sha(path)==wanted,path
    return env,tools,[str(rust/'cargo.exe'),'test','--offline','--locked','--lib','c068_','--','--test-threads=1','--nocapture']

def consumed():
    paths=[path for path in c.SOURCE.rglob('*') if path.is_file()]
    # Only these staged files compile here. External accepted closure inputs
    # include documentation templates whose relative includes apply at staging.
    pending=list(paths);seen=set()
    old=read(P/'artifacts/development-C064/SOURCE_FREEZE_02.json')['consumed'];root=Path(read(P/'artifacts/development-C064/CHECKOUT_02.json')['root'])
    paths += [Path(path) for path in old if not Path(path).resolve().is_relative_to(root.resolve())]
    while pending:
        path=pending.pop().resolve()
        if path in seen:continue
        seen.add(path)
        if path.suffix=='.rs':
            for include in re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"',path.read_text(encoding='utf-8')):
                dependency=(path.parent/include).resolve();paths.append(dependency);pending.append(dependency)
    paths += [P/'artifacts/checkpoint-C064-02/tests/c064-object'/('wrapper.'+ext) for ext in ('bin','obj','s')]
    return {str(path):sha(path) for path in sorted(set(paths))}

def freeze():
    c.guard();c.resource();env,tools,argv=environment();pins=dict(read(c.OLDH/'SOURCE_FREEZE_01.json')['sources'])
    used=consumed();pins.update(used);pins.update(tools)
    paths=[H/name for name in c.HELPERS]
    paths += [H/name for name in ('BASELINE_01.json','RESOURCE_INTAKE_01.json','FAILED_STAGE_01.json','FAILED_STAGE_PROVENANCE_02.json','FREEZE_FAILED_01.json','STAGE_01.json','source-parent/ROADMAP.md','source-parent/native_public.rs')]
    paths += [p for p in PD.rglob('*') if p.is_file()]
    paths += [p for p in (H/'source-history').rglob('*') if p.is_file() and p.suffix!='.pyc']
    paths += [DECL,P/'docs/development/C060/TEST_INPUTS_02.json',POLICY,c.OLDH/'FINAL_REVIEW_01.json',c.OLDH/'CLOSURE_01.json',
        c.OLDH/'CHECKPOINT_01.json',c.OLDH/'FINAL_CHECK_01.json',c.OLDH/'SOURCE_CHECKPOINT_01.json',c.OLDH/'NATIVE_VERIFICATION_01.json',
        P/'docs/development/C067/NATIVE_DATA_REVIEW_01.md',P/'docs/development/C067/NATIVE_RESOURCE_REVIEW_01.md']
    pins.update({str(path):sha(path) for path in paths});assert len(pins)<=1200
    for name in c.HELPERS:assert sha(H/name)==sha(PD/'source-snapshot-02'/name)
    save(H/'SOURCE_FREEZE_01.json',{'sources':pins,'consumed':used,'tools':tools,'environment':env,'argv':argv,
        'working_directory':str(c.SOURCE),'remaining_percentage_floor':None,'generated_dsp_execution_authorized':False,
        'scope':'compile/assembler only','source_file_count':read(H/'STAGE_01.json')['source_file_count']})
    print('C068 current compile sources/includes/tools/contracts/producer closure frozen')

def frozen():
    c.guard()
    for path,wanted in read(H/'SOURCE_FREEZE_01.json')['sources'].items():assert sha(path)==wanted,path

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
        'provenance':'fresh root usage-limit and UTC tools','remaining_percentage_floor':None,'scope':'compile/assembler only; no DSP'}
    policy().require(row,now=int(time.time()),expected_reset=c.EXPECTED_RESET);save(H/'BUILD_CONTEXT_01.json',row)

def gate():return policy().require(read(H/'BUILD_CONTEXT_01.json'),now=int(time.time()),expected_reset=c.EXPECTED_RESET)

def test_summary(stdout):
    rows=re.findall(rb'^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [^\r\n]+\r?$',stdout,re.M)
    assert len(rows)==1 and rows[0][:4]==(b'3',b'0',b'0',b'0'),rows
    assert re.search(rb'^running 3 tests\r?$',stdout,re.M)
    return {'passed':3,'failed':0,'ignored':0,'measured':0,'filtered_out':int(rows[0][4])}

def ready():
    assert not (H/'BUILD_CONTEXT_01.json').exists();print('C068 COMPILE READY_FOR_FRESH_CONTEXT_01',flush=True);deadline=time.monotonic()+60
    while time.monotonic()<deadline:
        try:read(H/'BUILD_CONTEXT_01.json')
        except (FileNotFoundError,json.JSONDecodeError):time.sleep(.05)
        else:return
    raise TimeoutError('fresh root context not supplied within60seconds')

def run():
    save(H/'COMPILE_ATTEMPT_01.json',{'producer_sha256':sha(Path(__file__)),'started_at':int(time.time()),'unchanged_retry_authorized':False})
    error=None;result=None;checks={};failures=[]
    try:
        frozen();before=c.resource();approved=read(PD/'SOURCE_ACCEPTANCE_01.json')
        assert approved['status']=='C068_COMPILE_ONLY_SOURCE_ACCEPTED' and approved['freeze_sha256']==sha(H/'SOURCE_FREEZE_01.json')
        assert not any(path.exists() for path in (A,BUILD,TEMP,c.NATIVE))
        ready();usage=gate();A.mkdir();BUILD.mkdir();TEMP.mkdir();(A/'tests').mkdir()
        definition=read(H/'SOURCE_FREEZE_01.json')
        save(A/'DECLARATION_01.json',{'sources':definition['sources'],'source_acceptance_sha256':sha(PD/'SOURCE_ACCEPTANCE_01.json'),
            'usage_before':usage,'resources_before':before,'generated_dsp_executions':0,'scope':'compile/assembler only'})
        frozen();live=c.resource();usage=gate();begun=time.monotonic()
        try:child=subprocess.run(definition['argv'],cwd=c.SOURCE,env=definition['environment'],capture_output=True,timeout=180)
        except subprocess.TimeoutExpired as timeout:
            write(A/'cargo.stdout',timeout.stdout or b'');write(A/'cargo.stderr',timeout.stderr or b'')
            save(A/'cargo.timeout.json',{'argv':definition['argv'],'seconds':180,'cleanup_verified':False,'root_cleanup_required':True});raise
        write(A/'cargo.stdout',child.stdout);write(A/'cargo.stderr',child.stderr)
        save(A/'cargo.command.json',{'argv':definition['argv'],'exit_code':child.returncode,'elapsed_seconds':time.monotonic()-begun,'usage':usage})
        assert child.returncode==0;summary=test_summary(child.stdout)
        assert len(child.stdout)+len(child.stderr)<=2*1024**2 and not c.NATIVE.exists()
        result={'status':'C068_COMPILE_ASSEMBLER_PASS','test_methods':3,'test_summary':summary,'generated_dsp_executions':0,
            'runtime_evidence':False,'machine_admitted':False,'linked':False,'resources_before_qa':live,'qa_elapsed_seconds':time.monotonic()-begun}
    except BaseException:error=traceback.format_exc()
    finally:
        for name,action in (('source_history',frozen),('resources',c.resource),('usage',gate)):
            try:checks[name]=action()
            except BaseException:failures.append({'check':name,'error':traceback.format_exc()})
        save((A if A.exists() else H)/'FINAL_GATES_01.json',{'checks':checks,'errors':failures})
    if error or failures:
        save(H/'COMPILE_FAILED_01.json',{'error':error,'final_gate_errors':failures,'partial_evidence_preserved':True,
            'unchanged_retry_authorized':False,'generated_dsp_executions':0})
        raise RuntimeError('C068 producing campaign failed; preserve evidence and require reviewed changed successor')
    result.update(resources_after=checks['resources'],usage_after=checks['usage'],remaining_percentage_floor=None,
        artifacts={path.relative_to(A).as_posix():sha(path) for path in sorted(A.rglob('*')) if path.is_file()})
    save(A/'RECEIPT_01.json',result);print('C068 three focused compile/assembler methods passed; DSP remains gated')

if __name__=='__main__':{'stage':stage,'freeze':freeze,'context':context,'run':run}[sys.argv[1]]()
