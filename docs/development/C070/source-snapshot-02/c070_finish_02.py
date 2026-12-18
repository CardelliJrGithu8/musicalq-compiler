"""C070 retained-byte verification/closure/checkpoint, never model or native replay."""
from pathlib import Path
import hashlib,io,re,struct,sys,traceback,zipfile
import c070_qualify_02 as q
c=q.c

def verify():
    q.frozen();r=q.read(q.A/'RECEIPT_01.json');d=q.read(q.A/'DECLARATION_01.json')
    assert r['status']=='C070_IMAGE_FIXTURE_OFFLINE_PASS' and r['remaining_percentage_floor'] is None
    assert r['generated_dsp_links']==1 and r['generated_dsp_executions']==r['host_processes_launched']==0
    assert not r['runtime_evidence'] and not r['native_execution_authorized'] and not r['machine_recheck_is_new_coverage']
    assert d['sources']==q.read(q.H/'SOURCE_FREEZE_01.json')['sources'] and r['source_pins']==len(d['sources'])
    assert d['source_acceptance_sha256']==q.sha(q.PD/'SOURCE_ACCEPTANCE_01.json')
    for relative,wanted in r['artifacts'].items():assert q.sha(q.A/relative)==wanted,relative
    assert {p.relative_to(q.A).as_posix() for p in q.A.rglob('*') if p.is_file()}==set(r['artifacts'])|{'RECEIPT_01.json'}
    assert q.read(q.A/'FINAL_GATES_01.json')['errors']==[]
    image=(q.A/'image/wrapper.dll').read_bytes();report=q.read(q.A/'image/linked.json')
    obj=c.extended(c.OBJECT).read_bytes();u32=lambda data,at:struct.unpack_from('<I',data,at)[0]
    text_size,text_raw=u32(obj,36),u32(obj,40);assert text_size==3555
    assert image[report['text_file_offset']:report['text_file_offset']+text_size]==obj[text_raw:text_raw+text_size]
    assert q.sha(q.A/'image/wrapper.dll')==report['image_sha256'] and report['object_sha256']==q.sha(c.OBJECT)
    assert report['whole_text_bound'] and report['text_fixups']==0 and report['finite_computed_only'] and report['finite_event_only']
    assert report['linked_image'] and not any(report[k] for k in ('native_execution','runtime_evidence','general_float_domain','full_public_module_authority','native_runner_authority'))
    machine=q.read(c.MACHINE)
    assert report['machine_interpreted_calls']==machine['interpreted_calls']==250
    assert report['machine_interpreted_steps']==machine['interpreted_steps']==159004
    assert report['machine_exercised_instruction_sites']==machine['exercised_instruction_sites']==577
    functions={f['name']:f for f in machine['functions']};exports=report['exports']
    assert len(exports)==len({x['name'] for x in exports})==10 and set(functions)=={x['name'] for x in exports}
    for row in exports:
        assert u32(image,row['eat_offset'])==row['rva']==report['text_rva']+functions[row['name']]['begin']
        assert row['file_offset']==report['text_file_offset']+functions[row['name']]['begin']
        at=row['name_file_offset'];assert image[at:at+len(row['name'])+1]==row['name'].encode()+b'\0'
    assert len(report['runtime_functions'])==2
    for row,begin,end,amount,raw in zip(report['runtime_functions'],(1033,1880),(1749,3081),(120,152),
        (bytes.fromhex('0104010004e20000'),bytes.fromhex('0107020007011300'))):
        assert struct.unpack_from('<III',image,row['pdata_file_offset'])==(report['text_rva']+begin,report['text_rva']+end,row['unwind_rva'])
        assert row['frame_bytes']==amount and row['unwind_hex']==raw.hex()
        assert image[row['unwind_file_offset']:row['unwind_file_offset']+8]==raw
    freeze=q.read(q.H/'SOURCE_FREEZE_01.json')
    rows=q.read(q.A/'linked-controls/manifest.json')['controls']
    assert len(rows)==len({r['label'] for r in rows})==len({r['sha256'] for r in rows})==34
    assert {row['label'] for row in rows}==set(freeze['image_control_stages'])==set(freeze['image_control_expected_reasons'])
    for row in rows:
        target=Path(row['path']);changed=target.read_bytes();assert q.sha(target)==row['sha256']
        assert row==q.read(target.with_suffix('.refusal.json')) and row['refused'] and row['actual_stage']=='image_object'
        assert row['expected_stage']==freeze['image_control_stages'][row['label']]=='image_object'
        assert row['expected_reason_fragment']==freeze['image_control_expected_reasons'][row['label']]
        assert row['expected_reason_fragment'] and row['expected_reason_fragment'] in row['reason']
        assert row['reason'].startswith('C070 linked event admission refused: ') and 'prerequisite:' not in row['reason']
        assert row['before_length']==len(image) and row['after_length']==len(changed)
        rebuilt=bytearray(image);last=0;delta=0
        for span in row['edit_spans']:
            at=span['offset'];before=bytes.fromhex(span['before']);after=bytes.fromhex(span['after'])
            assert at>=last and image[at:at+len(before)]==before and before!=after
            rebuilt[at+delta:at+delta+len(before)]=after;delta+=len(after)-len(before);last=at+len(before)
        assert bytes(rebuilt)==changed and changed!=image
    home=q.A/'cases';fixture=q.read(home/'cases.json');records=fixture['input_records'];expected=fixture['expected_records']
    assert fixture['expected_calls']==len(records)==len(expected)==64
    fields=('id','op','reset_state','state_mode','buffer_mode','event_mode','arg0','arg1','arg2','event_count','caller_mxcsr','reserved0','reserved1')
    arrays=(('state',14),('audio',20),('events',26),('query',14));input_words=[];output_words=[]
    for i,(record,want) in enumerate(zip(records,expected)):
        assert record['id']==i+1 and want['id']==record['id'] and len(want['words'])==164
        assert record['caller_mxcsr'] in (0x1f80,0x1fa5,0x7f80,0x9fc0)
        input_words.extend(record[k] for k in fields)
        for name,size in arrays:
            values=record['data'][name];assert len(values)==size and values[0]==0x13579bdf and values[-1]==0x2468ace0
            input_words.extend(values)
        words=want['words'];output_words.extend(words)
        assert words[:5]==[record['id'],record['op'],want['status'],record['caller_mxcsr'],record['caller_mxcsr']]
        assert words[16:30]==(record['data']['state'] if record['reset_state'] else expected[i-1]['words'][90:104])
        if want['status']!=0 or record['op'] in (4,9) and record['arg0']==0:assert words[16:90]==words[90:164]
        assert len(want['model_frame_traces'])==(record['arg0'] if record['op'] in (4,9) and want['status']==0 else 0)
        assert words[28]==words[102]==0xa5a5a5a5,'44-byte state trailing backing word'
    request=struct.pack('<8s4I',b'C058IN\0\0',1,0,64,87)+struct.pack('<'+str(len(input_words))+'I',*input_words)
    stdout=struct.pack('<8s4I',b'C058OUT\0',1,0,64,164)+struct.pack('<'+str(len(output_words))+'I',*output_words)
    assert request==(home/'computed-events.bin').read_bytes() and len(request)==22296
    assert stdout==(home/'expected-stdout.bin').read_bytes() and len(stdout)==42008
    assert fixture['input_sha256']==q.sha(home/'computed-events.bin')
    assert fixture['requested_frames']==sum(r['arg0'] for r in records if r['op'] in (4,9))==62
    assert fixture['expected_frames']==sum(len(r['model_frame_traces']) for r in expected)==35
    assert fixture['expected_check_words']==[1,0,64,87,164,62,50,1023]
    assert (home/'expected-check.bin').read_bytes()==struct.pack('<8s8I',b'C058CHK\0',*fixture['expected_check_words'])
    assert sum(r['event_count'] for r in records if r['op']==9 and r['event_count']!=4097)==50
    assert {r['op'] for r in records}==set(range(10))
    assert fixture['source_sha256']=='ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
    assert (fixture['public_state_bytes'],fixture['backing_state_bytes'],fixture['fingerprint'])==(44,48,12575451)
    groups=fixture['groups'];whole=expected[groups['whole']]
    literal_parameters=[[0x7f812345,0xffc54321],[0x7f812345,1],[0x7fc12345,1],[0x40000000,0xff812345]]
    literal_reports=[[flag,*pair,0] for flag,pair in zip((3,3,3,3),literal_parameters)]
    assert whole['status']==0 and len(whole['model_frame_traces'])==4
    for i,trace in enumerate(whole['model_frame_traces']):
        assert (trace['incoming_quiet'],trace['audio'],trace['state'],trace['parameters'],trace['report'])==(
            int(i!=0),0,[1],literal_parameters[i],literal_reports[i])
    assert len(groups['caller_modes'])==3
    assert sorted(records[i]['caller_mxcsr'] for i in [groups['whole'],*groups['caller_modes']])==[0x1f80,0x1fa5,0x7f80,0x9fc0]
    assert all(expected[i]['model_frame_traces']==whole['model_frame_traces'] for i in groups['caller_modes'])
    before_literal=[0x41554401,18,0x473b8000,12575451,0,0x3f800000,0x40000000,0,0,0,0,0xa5a5a5a5]
    after_literal=[0x41554401,18,0x473b8000,12575451,1,*literal_parameters[-1],*literal_reports[-1],0xa5a5a5a5]
    for index in [groups['whole'],*groups['caller_modes']]:
        words=expected[index]['words']
        assert words[17:29]==before_literal and words[91:103]==after_literal
        assert words[105:109]==[0]*4 and words[109:123]==[0xa5a5a5a5]*14
    assert expected[groups['partitions'][-1][0]]['words'][90:104]==expected[groups['ordinary'][-1]]['words'][90:104]==whole['words'][90:104]
    quiets=(0,1,2,0x80000000,0xffffffff);first_flags=(3,3,3,3,3)
    controls=((0x3f800000,0x40000000),(0x80000000,0),(0x7f800000,0xff800000),(0xffffffff,0x7fc12345),(1,0x7fffff))
    assert len(groups['raw_bool'])==5
    for row,quiet,flag,parameters in zip(groups['raw_bool'],quiets,first_flags,controls):
        assert row['quiet']==quiet and row['controls']==list(parameters)
        assert all(records[row[key]]['op']==op and records[row[key]]['arg0']==1 for key,op in (('events',9),('ordinary',4)))
        zero,rejected,direct,ordinary=[expected[row[key]] for key in ('zero','rejection','events','ordinary')]
        assert zero['status']==0 and rejected['status']==4 and zero['words'][95]==rejected['words'][95]==quiet
        assert zero['words'][98:102]==rejected['words'][98:102]==[0x12345678,0x87654321,0x80000000,0x13579bdf]
        for wanted in (direct,ordinary):
            assert wanted['status']==0 and wanted['model_public_bool_import']=={'raw_public_word':quiet,'canonical_private_word':int(quiet!=0)}
            assert [trace['report'] for trace in wanted['model_frame_traces']]==[[flag,*parameters,0]]
            assert wanted['words'][95:102]==[1,*parameters,flag,*parameters,0]
            assert wanted['words'][105:106]==[0] and wanted['words'][106:123]==[0xa5a5a5a5]*17
        assert direct['words'][90:124]==ordinary['words'][90:124]
    statuses,ops={},{}
    for record,want in zip(records,expected):
        key=str(want['status']);statuses[key]=statuses.get(key,0)+1
        key=str(record['op']);ops[key]=ops.get(key,0)+1
    assert statuses==fixture['statuses']=={'0':49,'1':3,'2':1,'3':2,'4':9}
    assert ops==fixture['operation_counts']=={'0':1,'1':4,'2':1,'3':8,'4':12,'5':4,'6':1,'7':1,'8':1,'9':31}
    reset_index,positive_index,release_index=(groups[key] for key in ('reset','post_reset','release'))
    reset,positive,released=(expected[index] for index in (reset_index,positive_index,release_index))
    assert records[reset_index]['op']==2 and reset['status']==0
    assert reset['words'][95:102]==[0,1,0x7fffff,0,0,0,0]
    assert records[positive_index]['op']==4 and records[positive_index]['arg0']==1 and positive['status']==0
    assert positive['words'][95:102]==[1,1,0x7fffff,3,1,0x7fffff,0]
    assert positive['words'][105:123]==[0]+[0xa5a5a5a5]*17
    assert len(positive['model_frame_traces'])==1
    trace=positive['model_frame_traces'][0]
    assert (trace['incoming_quiet'],trace['parameters'],trace['state'],trace['report'],trace['audio'])==(
        0,[1,0x7fffff],[1],[3,1,0x7fffff,0],0)
    assert records[release_index]['op']==6 and released['status']==0
    assert released['words'][16:30]==positive['words'][90:104]
    release_words=positive['words'][90:104].copy();release_words[1]=0
    assert released['words'][90:104]==release_words
    for name in ('expected-stdout-inspection.json','expected-check-inspection.json'):
        checked=q.read(home/name);assert checked['modeled_expected_bytes_only'] and not checked['native_execution'] and not checked['runtime_evidence']
    assert q.read(home/'damaged-refusal.json')['refused']
    assert r['usage_after']['eligible'] and r['usage_after']['remaining_percentage_minimum'] is None
    q.save(q.H/'VERIFICATION_01.json',{'status':'C070_RETAINED_IMAGE_FIXTURE_VERIFIED','source_pins':len(d['sources']),
        'artifact_pins':len(r['artifacts']),'changed_images':34,'whole_text_bytes':3555,'export_count':10,'runtime_frames':[120,152],
        'fixture_calls':64,'requested_frames':62,'expected_frames':35,'declared_events':50,
        'reconstructed_input_words':len(input_words),'reconstructed_response_words':len(output_words),
        'independent_literal_frames':4,'independent_raw_bool_groups':5,'literal_caller_modes':4,
        'remaining_percentage_floor':None,'model_replayed':False,'generated_dsp_links':1,'generated_dsp_executions':0,
        'host_processes_launched':0,'runtime_evidence':False,'resources':c.resource()})
    print('C070 retained image/fixture/control/source/gate bytes verified without replay')

def close():
    q.frozen();before=c.resource();assert q.read(q.H/'VERIFICATION_01.json')['status']=='C070_RETAINED_IMAGE_FIXTURE_VERIFIED'
    for name in ('DATA_REVIEW_01.md','RESOURCE_DATA_REVIEW_01.md','RESULTS_01.md'):assert (q.PD/name).is_file()
    parent=q.read(c.OLDH/'CLOSURE_01.json')
    for path,wanted in parent['archive_copies'].items():assert q.sha(path)==wanted
    q.save(q.H/'UPSTREAM_01.json',{'source_pins':q.read(c.OLDH/'SOURCE_FREEZE_01.json')['sources'],
        'archive_copies':parent['archive_copies'],'closure_sha256':q.sha(c.OLDH/'CLOSURE_01.json'),
        'parent_final_review_sha256':q.sha(c.OLDH/'FINAL_REVIEW_01.json'),'all_prior_evidence_unchanged':True})
    members={}
    for label,root in (('records',q.H),('docs',q.PD),('artifacts',q.A)):
        for path in sorted(root.rglob('*')):
            if path.is_file() and path.suffix.lower() not in ('.zip','.pyc'):members[label+'/'+path.relative_to(root).as_posix()]=path
    inherited=q.read(c.OLDH/'SOURCE_FREEZE_01.json')['sources'];assert len(inherited)==1065
    old_hashes=set(inherited.values())
    for index,(path,digest) in enumerate(sorted(q.read(q.H/'SOURCE_FREEZE_01.json')['sources'].items())):
        path=Path(path)
        if str(path) not in inherited and digest not in old_hashes and path.suffix.lower() not in ('.exe','.dll','.pyd','.zip','.lib'):
            members[f'consumed/{index:03d}-{path.name}']=path
    members['records/ROADMAP.md']=q.P/'ROADMAP.md';sink=io.BytesIO()
    with zipfile.ZipFile(sink,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=9) as archive:
        for name,path in sorted(members.items()):
            assert not name.startswith('/') and '..' not in name.split('/') and '\\' not in name
            item=zipfile.ZipInfo(name,date_time=(1980,1,1,0,0,0));item.compress_type=zipfile.ZIP_DEFLATED
            archive.writestr(item,c.extended(path).read_bytes(),compresslevel=9)
    payload=sink.getvalue();assert len(payload)<=4*1024**2
    projected=before['oldest_git_growth_bytes']+len(payload)+512*1024
    assert projected<=c.GIT_CAP and before['aggregate']['total_file_bytes']+3*len(payload)+1024**2<=c.HOLDS['aggregate_output']
    with zipfile.ZipFile(io.BytesIO(payload)) as archive:
        assert archive.testzip() is None and len(archive.namelist())==len(set(archive.namelist()))==len(members)
        for name,path in members.items():assert archive.read(name)==c.extended(path).read_bytes()
    copies=(q.H/'core-evidence-01.zip',q.PD/'evidence-01/core-evidence.zip',q.A/'evidence-01/core-evidence.zip')
    for path in copies:q.write(path,payload)
    digest=hashlib.sha256(payload).hexdigest();assert all(q.sha(path)==digest for path in copies)
    row={'status':'C070_IMAGE_FIXTURE_EVIDENCE_CLOSED','archive_sha256':digest,'archive_bytes':len(payload),'members':len(members),
        'archive_copies':{str(path):q.sha(path) for path in copies},
        'archive_member_sources':{name:{'path':str(path),'sha256':q.sha(path)} for name,path in members.items()},
        'oldest_git_forecast_bytes':projected,'oldest_git_cap_bytes':c.GIT_CAP,'git_margin_bytes':512*1024,
        'generated_dsp_links':1,'generated_dsp_executions':0,'resources':c.resource()}
    for path in (q.H/'CLOSURE_01.json',q.PD/'CLOSURE_01.json'):q.save(path,row)
    q.frozen();print('C070 evidence byte-verified in three copies within retained Git32MiB cap')

def checkpoint():
    q.frozen();c.resource();assert q.read(q.H/'CLOSURE_01.json')['status']=='C070_IMAGE_FIXTURE_EVIDENCE_CLOSED'
    assert c.git('rev-parse','HEAD')==c.PARENT and c.git('diff','--cached','--name-only')==''
    q.save(q.H/'CHECKPOINT_CLAIM_01.json',{'parent':c.PARENT,'unchanged_retry_authorized':False})
    c.git('add','--','docs/development/C070','ROADMAP.md')
    c.git('add','-f','--','docs/development/C070/evidence-01/core-evidence.zip')
    paths=c.git('diff','--cached','--name-only').splitlines()
    assert paths and all(path=='ROADMAP.md' or path.startswith('docs/development/C070/') for path in paths)
    c.git('commit','-m','C070: admit Computed Native event image and independent host fixture')
    q.save(q.H/'CHECKPOINT_01.json',{'primary_head':c.git('rev-parse','HEAD'),'parent':c.PARENT,'paths':paths,
        'handoff_excluded':True,'push_performed':False,'resources':c.resource()})
    print('C070 scoped image/fixture admission and roadmap checkpointed locally')

def final():
    q.frozen();checkpoint=q.read(q.H/'CHECKPOINT_01.json');closure=q.read(q.H/'CLOSURE_01.json')
    assert c.git('rev-parse','HEAD')==checkpoint['primary_head'] and c.git('rev-parse','HEAD^')==c.PARENT
    assert c.git('diff','--name-only')=='CODEX HANDOFF.md' and c.git('diff','--cached','--name-only')==''
    assert c.git('ls-files','--others','--exclude-standard')==''
    for path,wanted in closure['archive_copies'].items():assert q.sha(path)==wanted
    for row in closure['archive_member_sources'].values():assert q.sha(row['path'])==row['sha256']
    assert q.sha(q.H/'CLOSURE_01.json')==q.sha(q.PD/'CLOSURE_01.json')
    q.save(q.H/'FINAL_CHECK_01.json',{'status':'C070_CLOSED_IMAGE_FIXTURE_CHECKPOINT_VERIFIED',
        'primary_head':checkpoint['primary_head'],'parent':c.PARENT,'archive_sha256':closure['archive_sha256'],
        'all_previous_evidence_exact':True,'linked_image_admitted':True,'fixture_modeled_only':True,
        'generated_dsp_links':1,'generated_dsp_executions':0,'host_processes_launched':0,
        'remaining_percentage_floor':None,'resources':c.resource()})
    print('C070 checkpoint/history/archive/final resources verified; no DSP execution')

if __name__=='__main__':
    mode=sys.argv[1];assert mode in ('verify','close','checkpoint','final')
    q.save(q.H/(mode.upper()+'_ATTEMPT_01.json'),{'mode':mode,'source_sha256':q.sha(Path(__file__)),
        'unchanged_retry_authorized':False,'generated_dsp_execution_authorized':False})
    try:{'verify':verify,'close':close,'checkpoint':checkpoint,'final':final}[mode]()
    except BaseException:
        q.save(q.H/(mode.upper()+'_FAILED_01.json'),{'error':traceback.format_exc(),'partial_evidence_preserved':True});raise
