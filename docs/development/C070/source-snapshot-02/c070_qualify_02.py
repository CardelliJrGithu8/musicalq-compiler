"""Root-only Computed image and independent modeled fixture admission; no DSP."""
from pathlib import Path
import importlib,importlib.util,json,re,subprocess,sys,time,traceback
import c070_context_02 as c
P,H,PD,A,TEMP=c.P,c.H,c.PD,c.A,c.TEMP
sha,read,save,write=c.sha,c.read,c.save,c.write
PYTHON=Path(r'C:\Python313\python.exe');LLVM=Path(r'C:\Program Files\LLVM\bin')
PYTHON_SHA='7d96a4ed35d6e596cd9dd8933feafc66349cc21f75be3b15c89fd336e50140c1'
TOOLS={'lld-link.exe':'72de1900946337aba56616b14713a2efa293ecdf54b945a9d7d0f6676c3b9ecd',
       'llvm-readobj.exe':'0d4c7679f1fca788f765623116e77cef96571d8ff12e3b6dbe36693e472af571'}
POLICY=P/'scripts/c062_usage_policy.py';POLICY_SHA='07a446151f8cd26362a591a197fef7512461725d62d7a480c7499f175fbe5616'
MACHINE_PATH=P/'docs/development/C069/source-snapshot/c069_computed_event_audit.py'
MACHINE_SHA='fa99f870d92b91a00af358d0154b1c7812491a81abe96bb9a02bc8710635ac7f'
MAX_SECONDS=180

def normal_module(path,wanted):
    path=Path(path);assert sha(path)==wanted,path
    name=path.stem;previous=list(sys.path)
    try:
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:assert Path(sys.modules[name].__file__).resolve()==path.resolve()
        spec=importlib.util.find_spec(name);assert spec and Path(spec.origin).resolve()==path.resolve()
        module=importlib.import_module(name);assert Path(module.__file__).resolve()==path.resolve();return module
    finally:sys.path[:]=previous

def module(path,check=True):
    path=Path(path)
    wanted=read(H/'SOURCE_FREEZE_01.json')['sources'][str(path)] if check else sha(path)
    return normal_module(path,wanted)

def runtime_sources():
    # Definitions/dependency loaders only: no object_structure/audit/mutations,
    # witness.run, fixture.construct/build or reader inspection is invoked.
    linked=module(c.AUDITOR,False)
    assert Path(linked.MACHINE_PATH).resolve()==MACHINE_PATH.resolve() and linked.MACHINE_SHA==MACHINE_SHA
    machine,dependencies=linked.dependencies()
    assert Path(machine.__file__).resolve()==MACHINE_PATH.resolve()
    machine.normal_module(machine.WITNESS_PATH,machine.WITNESS_SHA256)
    module(c.FIXTURE,False);module(c.READER,False);normal_module(POLICY,POLICY_SHA)
    paths=set();root=PYTHON.parent.resolve()
    for loaded in list(sys.modules.values()):
        filename=getattr(loaded,'__file__',None)
        if filename:
            path=Path(filename)
            if path.is_file() and path.resolve().is_relative_to(root):paths.add(path)
    paths.update(root.glob('*.dll'));paths.update((root/'DLLs').glob('*.dll'))
    result={str(path):sha(path) for path in sorted(paths)}
    for path,wanted in dependencies.items():assert sha(path)==wanted,path
    result.update(dependencies)
    result[str(machine.WITNESS_PATH)]=machine.WITNESS_SHA256
    return result

def inputs():
    pins=dict(read(c.OLDH/'SOURCE_FREEZE_01.json')['sources']);assert len(pins)==1065
    paths=[H/name for name in c.HELPERS]
    # Preserve the failed pre-baseline intake and all original helper paths,
    # in addition to their unchanged documentation mirrors and source reviews.
    paths += [H/name for name in ('c070_context_01.py','c070_qualify_01.py','c070_finish_01.py','FAILED_INTAKE_01.json')]
    paths += [H/name for name in ('BASELINE_01.json','RESOURCE_INTAKE_01.json','source-parent/ROADMAP.md')]
    paths += [c.OBJECT,c.LISTING,c.MACHINE,c.CANONICAL,c.AUDITOR,c.FIXTURE,c.HOST,c.READER,
              PYTHON,POLICY,*[LLVM/name for name in TOOLS]]
    paths += [c.OLDH/name for name in ('SOURCE_FREEZE_01.json','FINAL_REVIEW_01.json','FINAL_CHECK_01.json',
        'CHECKPOINT_01.json','CLOSURE_01.json','VERIFICATION_01.json','UPSTREAM_01.json')]
    paths += [path for path in PD.rglob('*') if path.is_file()]
    paths += [path for path in (H/'source-history').rglob('*') if path.is_file() and path.suffix!='.pyc']
    for path in paths:
        digest=sha(path)
        if str(path) in pins:assert pins[str(path)]==digest,path
        pins[str(path)]=digest
    for path,digest in runtime_sources().items():
        if path in pins:assert pins[path]==digest,path
        pins[path]=digest
    assert pins[str(PYTHON)]==PYTHON_SHA and pins[str(POLICY)]==POLICY_SHA
    for name,wanted in TOOLS.items():assert pins[str(LLVM/name)]==wanted,name
    for name in c.HELPERS:assert sha(H/name)==sha(PD/'source-snapshot-02'/name)
    assert len(pins)<=1800
    for path,wanted in pins.items():assert sha(path)==wanted,path
    return pins

def freeze():
    c.guard();c.resource();pins=inputs();linked=module(c.AUDITOR,False)
    stages=dict(linked.MUTATION_STAGES);reasons=dict(linked.MUTATION_EXPECTED_REASONS)
    assert len(stages)==34 and set(stages)==set(reasons) and set(stages.values())=={'image_object'}
    assert all(type(reason) is str and 1<=len(reason)<=300 for reason in reasons.values())
    save(H/'SOURCE_FREEZE_01.json',{'sources':pins,'python_argv':[str(PYTHON),'-E','-B'],
        'object':str(c.OBJECT),'listing':str(c.LISTING),'machine_report':str(c.MACHINE),
        'image_control_stages':stages,'image_control_expected_reasons':reasons,'expected_control_count':34,
        'runtime_definition_imports_only':True,'model_calls':0,'generated_dsp_links':0,
        'remaining_percentage_floor':None,'generated_dsp_execution_authorized':False})
    print('C070 exact image/fixture/tool/runtime/control closure frozen; definitions only, no proof calls')

def frozen():
    c.guard()
    for path,wanted in read(H/'SOURCE_FREEZE_01.json')['sources'].items():assert sha(path)==wanted,path

def policy():return normal_module(POLICY,POLICY_SHA)

def context():
    remaining,observed,reset=map(int,sys.argv[2:5])
    row={'ordinary_usage_allowed':True,'usage':{'remaining_percent':remaining,'observed_at':observed,'reset':reset},
        'provenance':'fresh root usage-limit and UTC tools','remaining_percentage_floor':None,
        'scope':'C070 offline image and modeled fixture admission only; no host or DSP execution'}
    policy().require(row,now=int(time.time()),expected_reset=c.EXPECTED_RESET);save(H/'BUILD_CONTEXT_01.json',row)

def gate():return policy().require(read(H/'BUILD_CONTEXT_01.json'),now=int(time.time()),expected_reset=c.EXPECTED_RESET)

def tool(label,argv,deadline,seconds=30):
    usage=gate();left=deadline-time.monotonic();assert left>0,'aggregate admission deadline'
    start=time.monotonic();argv=list(map(str,argv));timeout=min(seconds,left)
    assert Path(argv[0]) in (LLVM/'lld-link.exe',LLVM/'llvm-readobj.exe'),'fixed admitted tool only'
    try:
        result=subprocess.run(argv,cwd=P,env={'SystemRoot':r'C:\Windows','PATH':r'C:\Windows\System32',
            'TEMP':str(A),'TMP':str(A)},capture_output=True,timeout=timeout)
    except subprocess.TimeoutExpired as error:
        write(A/(label+'.stdout'),error.stdout or b'');write(A/(label+'.stderr'),error.stderr or b'')
        save(A/(label+'.timeout.json'),{'argv':argv,'seconds':timeout,'cleanup_verified':False,
            'root_cleanup_required':True,'partial_streams_preserved':True});raise
    write(A/(label+'.stdout'),result.stdout);write(A/(label+'.stderr'),result.stderr)
    save(A/(label+'.command.json'),{'argv':argv,'cwd':str(P),'exit_code':result.returncode,
        'elapsed_seconds':time.monotonic()-start,'usage':usage})
    assert result.returncode==0 and len(result.stdout)+len(result.stderr)<=512*1024,label
    assert time.monotonic()<=deadline,'aggregate admission deadline'
    return result

def edits(before,after):
    assert type(before) is bytes and type(after) is bytes and before!=after
    sites=[i for i in range(max(len(before),len(after))) if before[i:i+1]!=after[i:i+1]];spans=[]
    for i in sites:
        if spans and i==spans[-1][1]:spans[-1][1]+=1
        else:spans.append([i,i+1])
    return [{'offset':begin,'before':before[begin:end].hex(),'after':after[begin:end].hex()} for begin,end in spans]

def diagnostic(path,error):
    detail=getattr(error,'diagnostics',None)
    if isinstance(detail,dict):save(path,detail)

def run(await_context):
    frozen();before=c.resource();accepted=read(PD/'SOURCE_ACCEPTANCE_01.json')
    assert accepted['status']=='C070_OFFLINE_SOURCE_ACCEPTED' and accepted['freeze_sha256']==sha(H/'SOURCE_FREEZE_01.json')
    assert not any(path.exists() for path in (A,TEMP,c.BUILD,c.SOURCE,c.NATIVE))
    if await_context:
        path=H/'BUILD_CONTEXT_01.json';assert not path.exists()
        print('C070 ADMISSION READY_FOR_FRESH_CONTEXT_01',flush=True);end=time.monotonic()+60
        while True:
            left=end-time.monotonic()
            if left<=0:raise TimeoutError('fresh context not supplied within60seconds')
            try:read(path)
            except (json.JSONDecodeError,FileNotFoundError):time.sleep(min(.05,left))
            else:assert time.monotonic()<=end;break
    usage=gate();A.mkdir()
    save(A/'DECLARATION_01.json',{'sources':read(H/'SOURCE_FREEZE_01.json')['sources'],
        'source_acceptance_sha256':sha(PD/'SOURCE_ACCEPTANCE_01.json'),'before':before,'usage_before':usage,
        'remaining_percentage_floor':None,'generated_dsp_executions':0,'native_execution_authorized':False})
    frozen();live=c.resource();usage=gate();begun=time.monotonic();deadline=begun+MAX_SECONDS
    linked=module(c.AUDITOR);home=A/'image';home.mkdir();dll=home/'wrapper.dll'
    # Known C066 LLD profile; the inert import-library/map outputs are retained.
    tool('link',[LLVM/'lld-link.exe','/dll','/noentry','/nodefaultlib','/machine:x64','/timestamp:0',
        '/incremental:no','/nxcompat','/dynamicbase',*['/export:'+name for name in sorted(linked.EXPORTS)],
        '/out:'+str(dll),'/map:'+str(home/'wrapper.map'),c.OBJECT],deadline)
    tool('image-inspection',[LLVM/'llvm-readobj.exe','--file-headers','--sections','--coff-exports',
        '--coff-imports','--unwind',dll],deadline)
    obj=c.extended(c.OBJECT).read_bytes();listing=c.extended(c.LISTING).read_text(encoding='utf-8');image=dll.read_bytes()
    assert sha(c.OBJECT)==c.OBJECT_SHA and len(obj)==4288
    try:report=linked.audit(image,obj,listing)
    except ValueError as error:diagnostic(home/'admission-diagnostics.json',error);raise
    assert report['linked_image'] is True and report['event_machine_admitted'] is True
    assert all(report[key] is True for key in ('finite_event_only','finite_computed_only','finite_raw_word_only'))
    assert report['native_execution'] is False and report['runtime_evidence'] is False
    assert report['text_bound_bytes']==3555 and report['machine_source_sha256']==MACHINE_SHA
    assert report['source_sha256']==c.CANONICAL_SHA and report['object_sha256']==c.OBJECT_SHA
    save(home/'linked.json',report)
    controls=linked.mutations(report,image);freeze=read(H/'SOURCE_FREEZE_01.json')
    stages=linked.MUTATION_STAGES;reasons=linked.MUTATION_EXPECTED_REASONS
    assert stages==freeze['image_control_stages'] and reasons==freeze['image_control_expected_reasons']
    assert len(controls)==34 and set(stages)=={label for label,_ in controls}
    assert len({label for label,_ in controls})==len({data for _,data in controls})==34
    rows=[];folders=set()
    for i,(label,data) in enumerate(controls):
        assert time.monotonic()<=deadline,'aggregate admission deadline'
        gate();assert re.fullmatch(r'[A-Za-z0-9_-]{1,100}',label)
        folder=f'{i:02d}-{label}';assert folder not in folders;folders.add(folder)
        target=A/'linked-controls'/(folder+'.dll');write(target,data)
        changed=edits(image,data);actual_stage='image_object'
        try:linked.audit(data,obj,listing)
        except ValueError as error:
            reason=str(error);detail=getattr(error,'diagnostics',None);prefix=linked.REFUSAL_PREFIX
            if (isinstance(error,linked.PrerequisiteError) or isinstance(detail,dict)
                or not reason.startswith(prefix) or 'prerequisite:' in reason.lower()
                or actual_stage!=stages[label] or reasons[label] not in reason):
                save(target.with_suffix('.failure.json'),{'label':label,'reason':reason,
                    'expected_stage':stages[label],'actual_stage':actual_stage,
                    'expected_reason_fragment':reasons[label],'counted_as_image_refusal':False,
                    'before_length':len(image),'after_length':len(data),'edit_spans':changed})
                diagnostic(target.with_suffix('.diagnostics.json'),error);raise
        else:raise AssertionError('changed image admitted: '+label)
        row={'label':label,'path':str(target),'sha256':sha(target),'refused':True,'reason':reason,
            'expected_stage':stages[label],'actual_stage':actual_stage,'expected_reason_fragment':reasons[label],
            'before_length':len(image),'after_length':len(data),'edit_spans':changed}
        save(target.with_suffix('.refusal.json'),row);rows.append(row)
    save(A/'linked-controls/manifest.json',{'count':len(rows),'controls':rows,'generated_dsp_executions':0})
    assert time.monotonic()<=deadline,'aggregate admission deadline'
    gate();fixture=module(c.FIXTURE);cases=A/'cases';summary=fixture.build(cases)
    save(A/'FIXTURE_BUILD_01.json',summary);data=read(cases/'cases.json');reader=module(c.READER)
    stdout=(cases/'expected-stdout.bin').read_bytes();check=(cases/'expected-check.bin').read_bytes()
    inspected=reader.inspect_stdout(stdout,data);inspected['modeled_expected_bytes_only']=True
    save(cases/'expected-stdout-inspection.json',inspected)
    inspected=reader.inspect_check(check,data);inspected['modeled_expected_bytes_only']=True
    save(cases/'expected-check-inspection.json',inspected)
    changed=bytearray(stdout);changed[-4]^=1;write(cases/'damaged-expected-stdout.bin',changed)
    try:reader.inspect_stdout(bytes(changed),data)
    except ValueError as error:save(cases/'damaged-refusal.json',{'refused':True,'reason':str(error),'modeled_only':True})
    else:raise AssertionError('damaged modeled expected stdout admitted')
    assert data['source_sha256']==c.CANONICAL_SHA and data['fingerprint']==12575451
    assert data['public_state_bytes']==44 and data['backing_state_bytes']==48
    assert data['expected_calls']==64 and data['requested_frames']==62 and data['expected_frames']==35
    assert data['expected_check_words']==[1,0,64,87,164,62,50,1023]
    assert len(stdout)==42008 and len(check)==40 and (cases/'computed-events.bin').stat().st_size==22296
    assert time.monotonic()<=deadline,'aggregate admission deadline'
    assert not any(path.exists() for path in (TEMP,c.BUILD,c.SOURCE,c.NATIVE))
    assert not any(path.suffix.lower() in ('.exe','.pyd') for path in A.rglob('*') if path.is_file())
    return {'status':'C070_IMAGE_FIXTURE_OFFLINE_PASS','source_pins':len(freeze['sources']),
        'linked_controls_refused':34,'remaining_percentage_floor':None,'fixture_calls':64,
        'requested_frames':62,'expected_frames':35,'declared_events':50,'expected_response_words':10496,
        'expected_stdout_bytes':42008,'qa_elapsed_seconds':time.monotonic()-begun,
        'resources_before_qa':live,'usage_before_qa':usage,'generated_dsp_links':1,
        'generated_dsp_executions':0,'host_processes_launched':0,'machine_recheck_is_new_coverage':False,
        'runtime_evidence':False,'native_execution_authorized':False}

def once(await_context):
    save(H/'RUN_INVOCATION_01.json',{'started_at':int(time.time()),'producer_sha256':sha(Path(__file__)),
        'freeze_sha256':sha(H/'SOURCE_FREEZE_01.json'),'remaining_percentage_floor':None,
        'unchanged_retry_authorized':False,'generated_dsp_execution_authorized':False})
    error=None;result=None;checks={};failures=[]
    try:result=run(await_context)
    except BaseException:error=traceback.format_exc()
    finally:
        for name,action in (('source_history',frozen),('resources',c.resource),('usage',gate)):
            try:checks[name]=action()
            except BaseException:failures.append({'check':name,'error':traceback.format_exc()})
        save((A if A.exists() else H)/'FINAL_GATES_01.json',{'checks':checks,'errors':failures})
    if error or failures:
        save(H/'RUN_FAILED_01.json',{'error':error,'final_gate_errors':failures,
            'partial_evidence_preserved':True,'unchanged_retry_authorized':False,'generated_dsp_executions':0})
        raise RuntimeError('C070 failed; preserve all bytes and use a reviewed changed successor')
    result.update(resources_after=checks['resources'],usage_after=checks['usage'],
        artifacts={path.relative_to(A).as_posix():sha(path) for path in sorted(A.rglob('*')) if path.is_file()})
    save(A/'RECEIPT_01.json',result)
    print('C070 Computed image,34causal image refusals and independent64/62/35/50 fixture pass; no host/DSP execution')

if __name__=='__main__':
    if sys.argv[1]=='run':
        assert sys.argv[2:] in ([],['--await-context']);once('--await-context' in sys.argv[2:])
    else:{'freeze':freeze,'context':context}[sys.argv[1]]()
