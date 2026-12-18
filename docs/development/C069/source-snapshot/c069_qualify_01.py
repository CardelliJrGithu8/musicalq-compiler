"""Root-only complete finite Computed COFF admission; no compiler/linker/DSP."""
from pathlib import Path
import importlib,importlib.util,json,re,subprocess,sys,time,traceback
import c069_context_01 as c
P,H,PD,A,TEMP=c.P,c.H,c.PD,c.A,c.TEMP
sha,read,save,write=c.sha,c.read,c.save,c.write
PYTHON=Path(r'C:\Python313\python.exe');OBJDUMP=Path(r'C:\Program Files\LLVM\bin\llvm-objdump.exe')
PYTHON_SHA='7d96a4ed35d6e596cd9dd8933feafc66349cc21f75be3b15c89fd336e50140c1'
OBJDUMP_SHA='bfdc5de7c990d201a1393dea95a9dae6dac2dd42f50f5f367b215ec73ae1f5aa'
POLICY=P/'scripts/c062_usage_policy.py';POLICY_SHA='07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'
MAX_SECONDS=180

def normal_module(path,wanted):
    path=Path(path);assert sha(path)==wanted,path
    name=path.stem;previous=list(sys.path)
    try:
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:assert Path(sys.modules[name].__file__).resolve()==path.resolve()
        spec=importlib.util.find_spec(name);assert spec and Path(spec.origin).resolve()==path.resolve()
        result=importlib.import_module(name);assert Path(result.__file__).resolve()==path.resolve();return result
    finally:sys.path[:]=previous

def module():
    path=c.AUDITOR
    wanted=read(H/'SOURCE_FREEZE_01.json')['sources'][str(path)] if (H/'SOURCE_FREEZE_01.json').exists() else sha(path)
    return normal_module(path,wanted)

def runtime_sources():
    # Definition imports only: never call structure/audit/witness/mutant producers.
    audit=module();_,_,dependencies=audit.dependencies()
    assert Path(audit.WITNESS_PATH).resolve()==c.WITNESS.resolve()
    audit.normal_module(audit.WITNESS_PATH,audit.WITNESS_SHA256)
    paths=set();root=PYTHON.parent.resolve()
    for loaded in list(sys.modules.values()):
        filename=getattr(loaded,'__file__',None)
        if filename:
            path=Path(filename)
            if path.is_file() and path.resolve().is_relative_to(root):paths.add(path)
    paths.update(root.glob('*.dll'));paths.update((root/'DLLs').glob('*.dll'))
    result={str(path):sha(path) for path in sorted(paths)}
    for path,wanted in dependencies.items():assert sha(path)==wanted,path
    result.update(dependencies);result[str(c.WITNESS)]=audit.WITNESS_SHA256
    return result

def inputs():
    pins=dict(read(c.OLDH/'SOURCE_FREEZE_02.json')['sources']);assert len(pins)==1034
    paths=[H/name for name in c.HELPERS]
    paths += [H/name for name in ('BASELINE_01.json','RESOURCE_INTAKE_01.json','source-parent/ROADMAP.md')]
    paths += [c.OBJECT,c.LISTING,c.CANONICAL,c.AUDITOR,c.WITNESS,POLICY,PYTHON,OBJDUMP]
    paths += [p for p in PD.rglob('*') if p.is_file()]
    paths += [p for p in (H/'source-history').rglob('*') if p.is_file() and p.suffix!='.pyc']
    paths += [c.OLDH/name for name in ('SOURCE_FREEZE_02.json','FINAL_REVIEW_02.json','CLOSURE_02.json',
        'CHECKPOINT_02.json','FINAL_CHECK_02.json','VERIFICATION_02.json','FAILED_BASELINE_02.json','UPSTREAM_02.json')]
    pins.update({str(path):sha(path) for path in paths});pins.update(runtime_sources())
    assert pins[str(PYTHON)]==PYTHON_SHA and pins[str(OBJDUMP)]==OBJDUMP_SHA and pins[str(POLICY)]==POLICY_SHA
    assert len(pins)<=1600
    for path,wanted in pins.items():assert sha(path)==wanted,path
    for name in c.HELPERS:assert sha(H/name)==sha(PD/'source-snapshot'/name)
    return pins

def freeze():
    c.guard();c.resource();pins=inputs();audit=module()
    stages=dict(audit.MUTATION_STAGES);obligations=dict(audit.MUTATION_OBLIGATIONS)
    reasons=dict(audit.MUTATION_EXPECTED_REASONS)
    assert set(stages)==set(obligations)==set(reasons) and 20<=len(stages)<=64
    assert all(type(reason) is str and 1<=len(reason)<=300 for reason in reasons.values())
    assert set(stages.values())<=set(('semantic','structure'))
    assert set(obligations.values())<=set(('raw-word','trace','structure'))
    for label in stages:assert (stages[label]=='structure')==(obligations[label]=='structure')
    save(H/'SOURCE_FREEZE_01.json',{'sources':pins,'python_argv':[str(PYTHON),'-E','-B'],
        'object':str(c.OBJECT),'listing':str(c.LISTING),'objdump':str(OBJDUMP),
        'mutation_stages':stages,'mutation_obligations':obligations,'mutation_expected_reasons':reasons,
        'expected_control_count':len(stages),
        'runtime_definition_imports_only':True,'model_calls':0,'generated_dsp_links':0,
        'generated_dsp_execution_authorized':False,'remaining_percentage_floor':None})
    print('C069 exact Computed/dependency/tool/runtime/control closure frozen; no model calls')

def frozen():
    c.guard()
    for path,wanted in read(H/'SOURCE_FREEZE_01.json')['sources'].items():assert sha(path)==wanted,path

def policy():return normal_module(POLICY,POLICY_SHA)

def context():
    remaining,observed,reset=map(int,sys.argv[2:5])
    row={'ordinary_usage_allowed':True,'usage':{'remaining_percent':remaining,'observed_at':observed,'reset':reset},
        'provenance':'fresh root usage-limit and UTC tools','remaining_percentage_floor':None,
        'scope':'finite offline Computed raw-machine admission only; no DSP execution'}
    policy().require(row,now=int(time.time()),expected_reset=c.EXPECTED_RESET);save(H/'BUILD_CONTEXT_01.json',row)

def gate():return policy().require(read(H/'BUILD_CONTEXT_01.json'),now=int(time.time()),expected_reset=c.EXPECTED_RESET)

def listing(home,object_path,deadline):
    usage=gate();remaining=deadline-time.monotonic();assert remaining>0,'aggregate admission deadline'
    argv=[str(OBJDUMP),'-d','--x86-asm-syntax=intel',str(object_path)];start=time.monotonic()
    try:
        result=subprocess.run(argv,cwd=P,env={'SystemRoot':r'C:\Windows','PATH':r'C:\Windows\System32',
            'TEMP':str(A),'TMP':str(A)},capture_output=True,timeout=min(30,remaining))
    except subprocess.TimeoutExpired as error:
        write(home/'objdump.stdout',error.stdout or b'');write(home/'objdump.stderr',error.stderr or b'')
        save(home/'objdump.timeout.json',{'argv':argv,'seconds':min(30,remaining),'cleanup_verified':False,
            'root_cleanup_required':True});raise
    write(home/'objdump.stdout',result.stdout);write(home/'objdump.stderr',result.stderr)
    save(home/'objdump.command.json',{'argv':argv,'exit_code':result.returncode,
        'elapsed_seconds':time.monotonic()-start,'usage':usage})
    assert result.returncode==0 and len(result.stdout)+len(result.stderr)<=128*1024
    assert time.monotonic()<=deadline,'aggregate admission deadline'
    return result.stdout.decode('utf-8')

def edits(before,after):
    assert len(before)==len(after) and before!=after
    changed=[i for i,(a,b) in enumerate(zip(before,after)) if a!=b];spans=[]
    for i in changed:
        if spans and i==spans[-1][1]:spans[-1][1]+=1
        else:spans.append([i,i+1])
    return [{'offset':begin,'before':before[begin:end].hex(),'after':after[begin:end].hex()} for begin,end in spans]

def diagnostics(home,error):
    row=getattr(error,'diagnostics',None)
    if isinstance(row,dict):save(home/'admission-diagnostics.json',row)

def fatal(auditor,error):
    return isinstance(error,(auditor.CoverageError,auditor.PrerequisiteError))

def run(await_context):
    frozen();before=c.resource();accepted=read(PD/'SOURCE_ACCEPTANCE_01.json')
    assert accepted['status']=='C069_OFFLINE_SOURCE_ACCEPTED'
    assert accepted['freeze_sha256']==sha(H/'SOURCE_FREEZE_01.json')
    assert not any(path.exists() for path in (A,TEMP,c.BUILD,c.SOURCE,c.NATIVE))
    if await_context:
        path=H/'BUILD_CONTEXT_01.json';assert not path.exists()
        print('C069 ADMISSION READY_FOR_FRESH_CONTEXT_01',flush=True);end=time.monotonic()+60
        while time.monotonic()<end:
            try:read(path)
            except (json.JSONDecodeError,FileNotFoundError):time.sleep(.05)
            else:break
        else:raise TimeoutError('fresh context not supplied within60seconds')
    usage=gate();A.mkdir()
    save(A/'DECLARATION_01.json',{'sources':read(H/'SOURCE_FREEZE_01.json')['sources'],
        'source_acceptance_sha256':sha(PD/'SOURCE_ACCEPTANCE_01.json'),'before':before,'usage_before':usage,
        'generated_dsp_links':0,'generated_dsp_executions':0,'native_execution_authorized':False})
    frozen();live=c.resource();usage=gate();begun=time.monotonic();deadline=begun+MAX_SECONDS
    auditor=module();original=c.extended(c.OBJECT).read_bytes();home=A/'positive';home.mkdir()
    assert sha(c.OBJECT)==c.OBJECT_SHA and len(original)==4288
    write(home/'original.obj',original);text=listing(home,home/'original.obj',deadline)
    try:report=auditor.audit(original,text)
    except ValueError as error:diagnostics(home,error);raise
    assert report['machine_admitted'] is True and report['finite_computed_only'] is True
    assert report['finite_event_only'] is True and report['finite_raw_word_only'] is True
    assert report['source_sha256']==c.CANONICAL_SHA and report['object_sha256']==c.OBJECT_SHA
    assert report['native_execution'] is False and report['linked_image'] is False and report['runtime_evidence'] is False
    assert report['text_size']==3555 and type(report['instruction_count']) is int and report['instruction_count']>0
    save(home/'audit.json',report)
    # Selection/constructor errors are outside refusal classification and are fatal.
    controls=auditor.mutants(original,text);f=read(H/'SOURCE_FREEZE_01.json')
    stages=auditor.MUTATION_STAGES;obligations=auditor.MUTATION_OBLIGATIONS
    reasons=auditor.MUTATION_EXPECTED_REASONS
    assert stages==f['mutation_stages'] and obligations==f['mutation_obligations'] and reasons==f['mutation_expected_reasons']
    assert set(stages)=={label for label,_ in controls} and len(controls)==f['expected_control_count']
    assert len({label for label,_ in controls})==len({data for _,data in controls})==len(controls)
    rows=[];folders=set()
    for label,data in controls:
        assert time.monotonic()<=deadline and re.fullmatch(r'[A-Za-z0-9 -]{1,100}',label)
        folder=re.sub(r' +','-',label.lower());assert folder not in folders;folders.add(folder)
        home=A/'mutants'/folder;home.mkdir(parents=True)
        write(home/'candidate.obj',data)
        save(home/'edits.json',{'label':label,'expected_stage':stages[label],
            'obligation_kind':obligations[label],'expected_reason_fragment':reasons[label],'spans':edits(original,data)})
        changed_listing=listing(home,home/'candidate.obj',deadline);actual_stage=None;reason=None
        try:auditor.structure(data,changed_listing)
        except ValueError as error:
            diagnostics(home,error)
            if fatal(auditor,error):raise
            actual_stage='structure';reason=str(error)
        if actual_stage is None:
            assert stages[label]=='semantic','structural control unexpectedly passes complete structure: '+label
            try:auditor.audit(data,changed_listing)
            except ValueError as error:
                diagnostics(home,error)
                if fatal(auditor,error):raise
                actual_stage='semantic';reason=str(error)
        assert actual_stage==stages[label] and reason,'mutant passed or wrong refusal stage: '+label
        assert reasons[label] in reason,'mutant refused for an undeclared cause: '+label+': '+reason
        row={'label':label,'folder':folder,'expected_stage':stages[label],'actual_stage':actual_stage,
            'obligation_kind':obligations[label],'expected_reason_fragment':reasons[label],'refused':True,'reason':reason,
            'object_sha256':sha(home/'candidate.obj'),'listing_sha256':sha(home/'objdump.stdout')}
        save(home/'refusal.json',row);rows.append(row)
    save(A/'CONTROLS_01.json',{'count':len(rows),'semantic':sum(r['actual_stage']=='semantic' for r in rows),
        'structure':sum(r['actual_stage']=='structure' for r in rows),
        'obligations':{key:sum(r['obligation_kind']==key for r in rows) for key in ('raw-word','trace','structure')},'rows':rows})
    assert time.monotonic()<=deadline,'aggregate admission deadline'
    assert not any(p.suffix.lower() in ('.dll','.exe','.pyd') for p in A.rglob('*') if p.is_file())
    return {'status':'C069_FINITE_COMPUTED_MACHINE_ADMISSION_PASS','control_count':len(rows),
        'source_pins':len(f['sources']),'instruction_count':report['instruction_count'],'text_bytes':report['text_size'],
        'qa_elapsed_seconds':time.monotonic()-begun,'resources_before_qa':live,'usage_before_qa':usage,
        'generated_dsp_links':0,'generated_dsp_executions':0,'runtime_evidence':False,'linked_image_admitted':False}

def once(await_context):
    save(H/'RUN_INVOCATION_01.json',{'started_at':int(time.time()),'producer_sha256':sha(Path(__file__)),
        'freeze_sha256':sha(H/'SOURCE_FREEZE_01.json'),'generated_dsp_execution_authorized':False,
        'unchanged_retry_authorized':False})
    error=None;result=None;checks={};failures=[]
    try:result=run(await_context)
    except BaseException:error=traceback.format_exc()
    finally:
        for name,action in (('source_history',frozen),('resources',c.resource),('usage',gate)):
            try:checks[name]=action()
            except BaseException:failures.append({'check':name,'error':traceback.format_exc()})
        save((A if A.exists() else H)/'FINAL_GATES_01.json',{'checks':checks,'errors':failures})
    if error or failures:
        save(H/'RUN_FAILED_01.json',{'error':error,'final_gate_errors':failures,'partial_evidence_preserved':True,
            'unchanged_retry_authorized':False,'generated_dsp_executions':0})
        raise RuntimeError('C069 attempt failed; retain all evidence and require a reviewed changed successor')
    result.update(resources_after=checks['resources'],usage_after=checks['usage'],
        artifacts={p.relative_to(A).as_posix():sha(p) for p in sorted(A.rglob('*')) if p.is_file()})
    save(A/'RECEIPT_01.json',result)
    print('C069 complete finite Computed machine admission and changed-COFF controls pass; no DSP execution')

if __name__=='__main__':
    if sys.argv[1]=='run':
        assert sys.argv[2:] in ([],['--await-context']);once('--await-context' in sys.argv[2:])
    else:{'freeze':freeze,'context':context}[sys.argv[1]]()
