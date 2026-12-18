"""C069 retained-file verification and local closure; never replay the machine."""
from pathlib import Path
import hashlib,io,json,re,struct,sys,traceback,zipfile
import c069_qualify_01 as q
c=q.c
OBJECT_SHA='ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
TEXT_SHA='c7f704f30fba96c506ecf40260b4696312d71752f092d7748d811ad359bd32f2'
SOURCE_SHA='ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
EXPORTS=('aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process',
         'aud_query_events','aud_process_events','aud_completion_info_v1','aud_completion_read_v1')
STARTS=(0,201,440,657,834,1033,1749,1880,3081,3237)

def sections(data):
    assert len(data)==4288 and struct.unpack_from('<HH',data)==(0x8664,3)
    answer={}
    for index in range(3):
        at=20+index*40;name=data[at:at+8].split(b'\0')[0].decode()
        size,offset=struct.unpack_from('<II',data,at+16)
        assert name not in answer and offset+size<=len(data)
        answer[name]={'offset':offset,'size':size,'data':data[offset:offset+size]}
    assert set(answer)=={'.text','.pdata','.xdata'}
    return answer

def listing(home,filename,data):
    text=sections(data)['.text']['data'];frontier=0;rows=[]
    for line in (home/'objdump.stdout').read_text().splitlines():
        match=re.match(r'^\s*([0-9a-fA-F]+):\s+((?:[0-9a-fA-F]{2}\s+)+)',line)
        if match:
            at=int(match[1],16);body=bytes.fromhex(match[2])
            assert at==frontier and text[at:at+len(body)]==body
            rows.append((at,body));frontier+=len(body)
    assert frontier==len(text)
    command=q.read(home/'objdump.command.json')
    assert command['exit_code']==0
    assert command['argv']==[str(q.OBJDUMP),'-d','--x86-asm-syntax=intel',str(home/filename)]
    assert command['usage']['eligible'] and command['usage']['remaining_percentage_minimum'] is None
    return rows

def verify():
    q.frozen();r=q.read(q.A/'RECEIPT_01.json');d=q.read(q.A/'DECLARATION_01.json')
    assert r['status']=='C069_FINITE_COMPUTED_MACHINE_ADMISSION_PASS'
    assert r['generated_dsp_links']==r['generated_dsp_executions']==0
    assert not r['runtime_evidence'] and not r['linked_image_admitted']
    assert d['sources']==q.read(q.H/'SOURCE_FREEZE_01.json')['sources']
    assert r['source_pins']==len(d['sources'])
    assert d['source_acceptance_sha256']==q.sha(q.PD/'SOURCE_ACCEPTANCE_01.json')
    for relative,wanted in r['artifacts'].items():assert q.sha(q.A/relative)==wanted,relative
    assert {p.relative_to(q.A).as_posix() for p in q.A.rglob('*') if p.is_file()}==set(r['artifacts'])|{'RECEIPT_01.json'}
    assert q.read(q.A/'FINAL_GATES_01.json')['errors']==[]
    home=q.A/'positive';original=(home/'original.obj').read_bytes()
    assert original==c.extended(c.OBJECT).read_bytes() and q.sha(home/'original.obj')==OBJECT_SHA
    ss=sections(original);report=q.read(home/'audit.json');rows=listing(home,'original.obj',original)
    assert ss['.text']['size']==3555 and hashlib.sha256(ss['.text']['data']).hexdigest()==TEXT_SHA
    assert report['object_sha256']==OBJECT_SHA and report['source_sha256']==SOURCE_SHA
    assert report['machine_admitted'] and not report['native_execution']
    assert not report['runtime_evidence'] and not report['linked_image']
    assert report['finite_raw_word_only'] and report['finite_computed_only'] and report['finite_event_only']
    assert 0<len(rows)<1000 and len(rows)==report['instruction_count']==report['exercised_instruction_sites']==len(report['rows'])
    for (at,body),row in zip(rows,report['rows']):assert row['offset']==at and bytes.fromhex(row['bytes'])==body
    assert report['public_layout']=={'bytes':44,'quiet_offset':16,'parameter_offset':20,'report_offset':28,
        'fingerprint':12575451,'protected_backing_bytes':48}
    assert report['private_context']=={'bytes':48,'saved_mode_offset':24,'mode_offset':28,'report_offset':32,
        'ordinary_frame':120,'ordinary_context_offset':64,'event_frame':152,'event_context_offset':96}
    assert ss['.xdata']['data']==bytes.fromhex('0104010004e200000107020007011300')
    functions=report['functions']
    assert [f['name'] for f in functions]==list(EXPORTS) and [f['begin'] for f in functions]==list(STARTS)
    assert functions[-1]['end']==3555 and all(a['end']==b['begin'] for a,b in zip(functions,functions[1:]))
    assert [f['frame_bytes'] for f in functions]==[0,0,0,0,0,120,0,152,0,0]
    witness=report['semantic_witness']
    assert witness['source_sha256']==SOURCE_SHA and not witness['native_execution'] and not witness['runtime_evidence']
    assert witness['public_bytes']==44 and witness['protected_backing_bytes']==48
    assert witness['five_DAG_words'] and witness['raw_bool_nonzero_import']
    assert witness['whole_list_preflight_before_import_or_write'] and witness['zero_and_rejection_preserve_raw_bool']
    assert witness['literal_timeline_frames']==4 and witness['literal_timeline_events']==7
    assert not witness['full_legacy18_cell_authority']
    literal=witness['literal_machine_frames'];assert len(literal)==4
    tokens=((0x7f812345,0xffc54321),(0x7f812345,1),(0x7fc12345,1),(0x40000000,0xff812345))
    for index,(frame,(on,off)) in enumerate(zip(literal,tokens)):
        incoming=int(index!=0)
        assert frame['frame']==index and frame['incoming_quiet_word']==incoming
        assert frame['parameter_words']==[on,off] and frame['report_words']==[3,on,off,0]
        assert frame['dag_words']==[incoming,on,off,1,0]
        assert frame['audio_word']==0 and frame['committed_quiet_word']==1
    bools=witness['raw_bool_observations'];assert len(bools)==10
    assert {(row['function'],row['raw_public_quiet']) for row in bools}=={
        (name,word) for name in ('aud_process','aud_process_events') for word in (0,1,2,0x80000000,0xffffffff)}
    for row in bools:
        assert row['canonical_private_quiet']==int(row['raw_public_quiet']!=0)
        assert row['first_flags']==3 and row['final_public_quiet']==1
    freeze=q.read(q.H/'SOURCE_FREEZE_01.json')
    controls=q.read(q.A/'CONTROLS_01.json');assert controls['count']==r['control_count']==len(controls['rows'])
    assert controls['count']==freeze['expected_control_count']
    assert controls['count']==controls['semantic']+controls['structure'] and 20<=controls['count']<=64
    assert len({row['label'] for row in controls['rows']})==controls['count']
    assert {row['label'] for row in controls['rows']}==set(freeze['mutation_expected_reasons'])
    assert set(freeze['mutation_expected_reasons'])==set(freeze['mutation_obligations'])
    digests=set()
    for row in controls['rows']:
        folder=q.A/'mutants'/row['folder'];changed=(folder/'candidate.obj').read_bytes()
        listing(folder,'candidate.obj',changed)
        assert q.sha(folder/'candidate.obj')==row['object_sha256'] and q.sha(folder/'objdump.stdout')==row['listing_sha256']
        assert row['refused'] and row['actual_stage']==row['expected_stage'] and row['reason']
        assert row['expected_stage']==freeze['mutation_stages'][row['label']]
        assert row['obligation_kind'] in ('raw-word','trace','structure')
        assert row['obligation_kind']==freeze['mutation_obligations'][row['label']]
        assert row['expected_reason_fragment']==freeze['mutation_expected_reasons'][row['label']]
        assert row['expected_reason_fragment'] and row['expected_reason_fragment'] in row['reason']
        assert (row['obligation_kind']=='structure')==(row['actual_stage']=='structure')
        assert q.read(folder/'refusal.json')==row
        edits=q.read(folder/'edits.json');rebuilt=bytearray(original);occupied=set()
        assert edits['expected_reason_fragment']==row['expected_reason_fragment']
        assert edits['obligation_kind']==row['obligation_kind']
        for span in edits['spans']:
            begin=span['offset'];before=bytes.fromhex(span['before']);after=bytes.fromhex(span['after'])
            assert len(before)==len(after) and before and original[begin:begin+len(before)]==before
            sites=set(range(begin,begin+len(before)));assert not occupied.intersection(sites);occupied.update(sites)
            rebuilt[begin:begin+len(after)]=after
        assert bytes(rebuilt)==changed and changed!=original;digests.add(row['object_sha256'])
    assert len(digests)==controls['count']
    assert not any(p.suffix.lower() in ('.exe','.dll','.pyd') for p in q.A.rglob('*') if p.is_file())
    q.save(q.H/'VERIFICATION_01.json',{'status':'C069_RETAINED_MACHINE_DATA_VERIFIED','source_pins':len(d['sources']),
        'artifact_pins':len(r['artifacts']),'instruction_sites':len(rows),'text_bytes':3555,'control_count':controls['count'],
        'semantic_controls':controls['semantic'],'structural_controls':controls['structure'],'object_sha256':OBJECT_SHA,
        'text_sha256':TEXT_SHA,'receipt_sha256':q.sha(q.A/'RECEIPT_01.json'),'report_sha256':q.sha(home/'audit.json'),
        'interpreted_calls':report['interpreted_calls'],'interpreted_steps':report['interpreted_steps'],
        'model_replayed':False,'generated_dsp_executions':0,'resources':c.resource()})
    print('C069 retained original/listing/control edits/source/history verified without machine replay')

def close():
    q.frozen();before=c.resource()
    assert q.read(q.H/'VERIFICATION_01.json')['status']=='C069_RETAINED_MACHINE_DATA_VERIFIED'
    for name in ('DATA_REVIEW_01.md','RESOURCE_DATA_REVIEW_01.md','RESULTS_01.md'):assert (q.PD/name).is_file()
    inherited=q.read(c.OLDH/'SOURCE_FREEZE_02.json')['sources'];parent=q.read(c.OLDH/'CLOSURE_02.json')
    assert len(inherited)==1034
    for path,wanted in inherited.items():assert q.sha(path)==wanted,path
    for path,wanted in parent['archive_copies'].items():assert q.sha(path)==wanted,path
    q.save(q.H/'UPSTREAM_01.json',{'source_pins':inherited,'archive_copies':parent['archive_copies'],
        'closure_sha256':q.sha(c.OLDH/'CLOSURE_02.json'),'all_parent_evidence_unchanged':True})
    members={}
    for label,root in (('records',q.H),('docs',q.PD),('artifacts',q.A)):
        for path in sorted(root.rglob('*')):
            if path.is_file() and path.suffix.lower() not in ('.zip','.pyc'):members[label+'/'+path.relative_to(root).as_posix()]=path
    old_hashes=set(inherited.values())
    for index,(path,digest) in enumerate(sorted(q.read(q.H/'SOURCE_FREEZE_01.json')['sources'].items())):
        source=Path(path)
        if path not in inherited and digest not in old_hashes and source.suffix.lower() not in ('.exe','.dll','.pyd','.zip','.lib'):
            members[f'consumed/{index:04d}-{source.name}']=source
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
    row={'status':'C069_FINITE_MACHINE_EVIDENCE_CLOSED','archive_sha256':digest,'archive_bytes':len(payload),
        'members':len(members),'archive_copies':{str(path):q.sha(path) for path in copies},
        'archive_member_sources':{name:{'path':str(path),'sha256':q.sha(path)} for name,path in members.items()},
        'git_forecast_bytes':projected,'git_margin_bytes':512*1024,'oldest_git_cap_bytes':c.GIT_CAP,
        'generated_dsp_executions':0,'resources':c.resource()}
    for path in (q.H/'CLOSURE_01.json',q.PD/'CLOSURE_01.json'):q.save(path,row)
    q.frozen();print('C069 compact evidence verified in three copies within unchanged shared caps')

def checkpoint():
    q.frozen();c.resource();assert q.read(q.H/'CLOSURE_01.json')['status']=='C069_FINITE_MACHINE_EVIDENCE_CLOSED'
    assert c.git('rev-parse','HEAD')==c.PARENT and c.git('diff','--cached','--name-only')==''
    q.save(q.H/'CHECKPOINT_CLAIM_01.json',{'parent':c.PARENT,'unchanged_retry_authorized':False})
    c.git('add','--','docs/development/C069','ROADMAP.md')
    c.git('add','-f','--','docs/development/C069/evidence-01/core-evidence.zip')
    paths=c.git('diff','--cached','--name-only').splitlines()
    assert paths and all(path=='ROADMAP.md' or path.startswith('docs/development/C069/') for path in paths)
    c.git('commit','-m','C069: admit finite Computed Native event machine semantics')
    q.save(q.H/'CHECKPOINT_01.json',{'primary_head':c.git('rev-parse','HEAD'),'parent':c.PARENT,
        'paths':paths,'handoff_excluded':True,'push_performed':False,'resources':c.resource()})
    print('C069 machine evidence and roadmap checkpointed locally')

def final():
    q.frozen();checkpoint=q.read(q.H/'CHECKPOINT_01.json');closure=q.read(q.H/'CLOSURE_01.json')
    assert c.git('rev-parse','HEAD')==checkpoint['primary_head'] and c.git('rev-parse','HEAD^')==c.PARENT
    assert c.git('diff','--name-only')=='CODEX HANDOFF.md' and c.git('diff','--cached','--name-only')==''
    assert c.git('ls-files','--others','--exclude-standard')==''
    for path,wanted in closure['archive_copies'].items():assert q.sha(path)==wanted,path
    for item in closure['archive_member_sources'].values():assert q.sha(item['path'])==item['sha256'],item['path']
    assert q.sha(q.H/'CLOSURE_01.json')==q.sha(q.PD/'CLOSURE_01.json')
    q.save(q.H/'FINAL_CHECK_01.json',{'status':'C069_CLOSED_MACHINE_CHECKPOINT_VERIFIED',
        'primary_head':checkpoint['primary_head'],'parent':c.PARENT,'archive_sha256':closure['archive_sha256'],
        'all_previous_evidence_exact':True,'machine_admitted':True,'linked':False,'generated_dsp_executions':0,
        'remaining_percentage_floor':None,'resources':c.resource()})
    print('C069 checkpoint/archive/source/history and final resources verified; no generated DSP execution')

if __name__=='__main__':
    mode=sys.argv[1]
    # Keep attempt claims exclusive, including failed verification/closure/checkpoints.
    actions={'verify':verify,'close':close,'checkpoint':checkpoint,'final':final};assert mode in actions
    q.save(q.H/(mode.upper()+'_ATTEMPT_01.json'),{'mode':mode,'helper_sha256':q.sha(Path(__file__)),
        'unchanged_retry_authorized':False,'generated_dsp_execution_authorized':False})
    try:actions[mode]()
    except BaseException:
        q.save(q.H/(mode.upper()+'_FAILED_01.json'),{'error':traceback.format_exc(),'partial_evidence_preserved':True});raise
