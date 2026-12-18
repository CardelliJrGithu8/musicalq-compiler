"""C068 reviewed successor: preserve two passed methods, verify one repaired assembler method."""
from pathlib import Path
import hashlib,io,re,struct,sys,traceback,zipfile
import c068_qualify_02 as q
c=q.c

def coff(raw,trusted=False):
    def u16(at):assert at+2<=len(raw);return struct.unpack_from('<H',raw,at)[0]
    def u32(at):assert at+4<=len(raw);return struct.unpack_from('<I',raw,at)[0]
    assert u16(0)==0x8664 and u16(16)==0
    count=u16(2);assert count in ((3,5) if trusted else (3,))
    sections={};names=[]
    for i in range(count):
        at=20+40*i;name=raw[at:at+8].split(b'\0')[0].decode()
        size,offset,rel,n=u32(at+16),u32(at+20),u32(at+24),u16(at+32)
        assert offset+size<=len(raw) and rel+n*10<=len(raw) and name not in sections
        names.append(name);sections[name]={'data':raw[offset:offset+size],
            'relocations':[struct.unpack_from('<IIH',raw,rel+j*10) for j in range(n)]}
    assert {'.text','.pdata','.xdata'}<=set(sections)<=set(('.text','.pdata','.xdata','.data','.bss'))
    for name in set(sections)-{'.text','.pdata','.xdata'}:
        assert trusted and not sections[name]['data'] and not sections[name]['relocations']
    start,n=u32(8),u32(12);strings=start+18*n;string_size=u32(strings)
    assert strings+string_size<=len(raw);symbols={};index=0
    while index<n:
        at=start+18*index
        if u32(at)==0:
            offset=u32(at+4);assert 4<=offset<string_size
            name=raw[strings+offset:strings+string_size].split(b'\0')[0]
        else:name=raw[at:at+8].split(b'\0')[0]
        symbols[index]=(name.decode(),u32(at+8),u16(at+12),u16(at+14),raw[at+16])
        index+=1+raw[at+17]
    assert index==n;meanings=[]
    for offset,symbol,kind in sections['.pdata']['relocations']:
        row=symbols[symbol];assert 1<=row[2]<=len(names) and kind==3 and offset+4<=len(sections['.pdata']['data'])
        name=names[row[2]-1];assert name in ('.text','.xdata')
        meanings.append((offset,name,row[1]+struct.unpack_from('<I',sections['.pdata']['data'],offset)[0],kind))
    globals={row[0]:row[1] for row in symbols.values() if row[4]==2}
    assert len(globals)==sum(row[4]==2 for row in symbols.values())
    for row in symbols.values():
        if row[4]==2:
            leaf=row[0] in ('aud_completion_info_v1','aud_completion_read_v1')
            expected_kind=0x20 if not trusted or leaf else 0
            assert row[2]>0 and names[row[2]-1]=='.text' and row[3]==expected_kind
    return sections,globals,sorted(meanings)

def verify():
    q.frozen();receipt=q.read(q.A/'RECEIPT_02.json')
    assert receipt['status']=='C068_COMPILE_ASSEMBLER_PASS' and receipt['test_methods']==1
    assert receipt['qualified_test_methods']==3 and receipt['preserved_passed_test_methods']==2 and receipt['new_passed_test_methods']==1
    assert receipt['prior_campaign_passed'] is False
    assert receipt['generated_dsp_executions']==0 and not receipt['runtime_evidence'] and not receipt['machine_admitted'] and not receipt['linked']
    for path,wanted in receipt['artifacts'].items():assert q.sha(q.A/path)==wanted,path
    assert {p.relative_to(q.A).as_posix() for p in q.A.rglob('*') if p.is_file()}==set(receipt['artifacts'])|{'RECEIPT_02.json'}
    assert q.read(q.A/'FINAL_GATES_02.json')['errors']==[] and not c.NATIVE.exists()
    command=q.read(q.A/'cargo.command.json');assert command['exit_code']==0
    definition=q.read(q.H/'SOURCE_FREEZE_02.json');assert command['argv']==definition['argv']
    declaration=q.read(q.A/'DECLARATION_02.json');approved=q.read(q.PD/'SOURCE_ACCEPTANCE_02.json')
    assert declaration['sources']==definition['sources']
    assert declaration['source_acceptance_sha256']==q.sha(q.PD/'SOURCE_ACCEPTANCE_02.json')
    assert approved['status']=='C068_COMPILE_ONLY_SOURCE_ACCEPTED' and approved['freeze_sha256']==q.sha(q.H/'SOURCE_FREEZE_02.json')
    assert receipt['first_campaign']==definition['first_campaign']==declaration['first_campaign']==c.first_campaign()
    assert declaration['generated_dsp_executions']==0
    log=(q.A/'cargo.stdout').read_bytes();assert q.test_summary(log)==receipt['test_summary']
    assert re.search(rb'^test .*::c068_original_event_object_matches_trusted_assembler \.\.\. ok\r?$',log,re.M)
    oldlog=(c.OLD_A/'cargo.stdout').read_bytes();oldcommand=q.read(c.OLD_A/'cargo.command.json')
    assert oldcommand['exit_code']==101 and q.read(c.OLD_A/'FINAL_GATES_01.json')['errors']==[]
    assert re.search(rb'^test result: FAILED\. 2 passed; 1 failed; 0 ignored; 0 measured; 48 filtered out; finished in [^\r\n]+\r?$',oldlog,re.M)
    for name in ('independent_computed_literals_raw_bool_and_partitions','source_layout_capture_and_historical_preservation'):
        assert re.search(rb'^test .*::c068_'+name.encode()+rb' \.\.\. ok\r?$',oldlog,re.M),name
        assert ('c068_'+name).encode() not in log,'passed method was replayed'
    assert b'c068_original_event_object_matches_trusted_assembler ... FAILED' in oldlog
    assert q.read(q.H/'COMPILE_FAILED_01.json')['final_gate_errors']==[]
    contract=c.OLD_A/'tests/c068-contract';obj=q.A/'tests/c068-object';oracle=c.OLD_A/'tests/c068-oracle'
    for extension in ('bin','obj','s'):
        assert (obj/('wrapper.'+extension)).read_bytes()==(c.OLD_A/'tests/c068-object'/('wrapper.'+extension)).read_bytes(),'original emission changed'
    source=(contract/'source.aud').read_bytes()
    assert source==(q.P/'docs/development/C035/fixtures/computed.aud').read_bytes()
    assert len(source)==237 and hashlib.sha256(source).hexdigest()=='ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
    expected_plan='scalar-tick-v5 ComputedBody input=false context_words=12 fp_mode=0x9fc0\nstate_types [Bool]\ntables []\nv0 = State(0) @ 33..38\nv1 = Parameter(0) @ 59..64\nv2 = Parameter(1) @ 82..88\nv3 = BoolConstant(true) @ 142..146\nv4 = Constant(0) @ 154..157\ncompletion [3, 1, 2] controls [0,1]\noutput v4; commits [(0, 3)]\n'
    assert (contract/'plan.txt').read_bytes()==expected_plan.encode()
    identity=[5,0,5,1,2,1,4,4,0,0,0,3,0,0,0,3,1,0,0,10,1,0,0,0,0,0,0,2,0,0x3f800000,0x40000000,0,3,0,1,3,1,2,0,1]
    header=[0x3143514d,224,1,0,12,1,2,4096,1024,0x9fc0,0,1,1,160,0,0]
    assert len(identity)==40 and (contract/'descriptor.bin').read_bytes()==struct.pack('<56I',*(header+identity))
    feed=bytes.fromhex('436f6d7075746564426f64790000436f6d7075746564426f64792e717569657403ff436f6d7075746564426f64792e6f6e5f696400436f6d7075746564426f64792e6f66665f696400fd01')
    assert len(feed)==75;fingerprint_hash=0x811c9dc5
    for byte in feed:fingerprint_hash=((fingerprint_hash^byte)*0x01000193)&0xffffffff
    assert fingerprint_hash==0x1ccfe317 and (11<<20)|((fingerprint_hash^(fingerprint_hash>>20))&0xfffff)==12575451
    assert q.read(contract/'layout.json')=={'state_bytes':44,'parameter_offset':20,'report_offset':28,'fingerprint':12575451,
        'context_bytes':48,'private_report_offset':32,'saved_mode_offset':24,'mode_offset':28,'ordinary_frame':120,'event_frame':152}
    expected_observations='C068 independent raw-u32 ComputedBody oracle\nsource_sha256=ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9\nfingerprint=12575451; literal_frames=4 ordered_events=7 all_positive_flags=3\npublic_quiet_words=0,1,2,80000000,ffffffff first_flags=3,3,3,3,3\nwrong_incoming_false_root_flags=1; wrong_root_counterfactual_only=true\nmodeled_partitions=single,mixed,64,4096; actual_host_or_DSP_executions=0\nraw_tokens_not_floats=true; import_or_capture_order_not_output_distinguished=true\n'
    assert (oracle/'oracle-observations.txt').read_bytes()==expected_observations.encode()
    assert q.read(oracle/'scope.json')=={'modeled_only':True,'literal_frames':4,'ordered_events':7,'raw_bool_boundary_rows':5,
        'wrong_incoming_root_counterfactual':True,'machine_mutations_observed':0,'generated_native_executions':0}
    own,starts,meaning=coff((obj/'wrapper.obj').read_bytes());asm,asm_starts,asm_meaning=coff((obj/'trusted.obj').read_bytes(),True)
    text=own['.text']['data'];assert len(text)==3555 and text==(obj/'wrapper.bin').read_bytes()==asm['.text']['data']
    assert starts==asm_starts and set(starts)=={'aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process',
        'aud_query_events','aud_process_events','aud_completion_info_v1','aud_completion_read_v1'}
    assert not own['.text']['relocations'] and not asm['.text']['relocations']
    assert own['.xdata']['data']==asm['.xdata']['data']==bytes.fromhex('0104010004e200000107020007011300')
    assert not own['.xdata']['relocations'] and not asm['.xdata']['relocations']
    assert len(own['.pdata']['data'])==len(asm['.pdata']['data'])==24
    expected=[];mutants=[];norm=bytes.fromhex('85c00f95c00fb6c0')
    capture=bytes.fromhex('8b8110000000d1e083c8018981200000008b81080000008981240000008b810c000000898128000000c7812c00000000000000')
    assert len(capture)==51 and text.count(norm)==2
    for i,(name,next_name,frame,context) in enumerate((('aud_process','aud_query_events',120,64),('aud_process_events','aud_completion_info_v1',152,96))):
        begin,end=starts[name],starts[next_name];assert 0<=begin<end<=len(text)
        expected.extend([(12*i,'.text',begin,3),(12*i+4,'.text',end,3),(12*i+8,'.xdata',8*i,3)])
        body=text[begin:end];assert body==(contract/(name+'-original-fragment.bin')).read_bytes()
        prolog=bytes.fromhex('4883ec78') if i==0 else bytes.fromhex('4881ec98000000')
        epilog=bytes.fromhex('4883c478c3') if i==0 else bytes.fromhex('4881c498000000c3')
        assert body.startswith(prolog) and body.endswith(epilog) and body.count(norm)==body.count(capture)==1
        at=body.index(norm);assert body[at-6:at]==bytes.fromhex('8b8110000000')
        assert body[at+8:at+15]==bytes.fromhex('898424')+struct.pack('<I',context)
        at=body.index(capture)
        for suffix,offset,value in (('wrong-incoming-root',2,4),('wrong-on-token',19,12)):
            wrong=bytearray(body);wrong[at+offset:at+offset+4]=struct.pack('<I',value)
            retained=(contract/(name+'-'+suffix+'.bin')).read_bytes();assert retained==wrong and retained!=body and capture not in retained
            changed=[index for index,(a,b) in enumerate(zip(body,retained)) if a!=b];assert changed==[at+offset]
            mutants.append({'function':name,'control':suffix,'changed_byte':changed[0],
                'original_sha256':hashlib.sha256(body).hexdigest(),'mutant_sha256':hashlib.sha256(retained).hexdigest(),
                'structural_shape_only':True,'machine_interpreted':False})
    assert meaning==asm_meaning==expected and len(meaning)==6
    assert q.read(contract/'scope.json')=={'complete_historical_files_equal':18,'static_capture_shape_controls':4,
        'normalization_shape_only':True,'machine_admission':False,'public_factories_remain_closed':True,'generated_native_executions':0}
    scope=q.read(obj/'scope.json')
    assert scope=={'source':'ComputedBody','backend':'native','opt':3,'events':True,'text_bytes':3555,'text_equal':True,
        'unwind_bytes_equal':16,'pdata_meanings_equal':6,'exact_function_symbols':10,'linked':False,'loaded':False,'machine_admission':False,'generated_native_executions':0}
    pairs=[];env=definition['environment']
    for directory,var,stem in (('none-ordinary','C060_NONE_ORDINARY_ROOT','original'),('none-events','C060_NONE_EVENTS_ROOT','original'),
        ('dyadic-ordinary','C060_C055_ORDINARY_ROOT','wrapper'),('latched-events','C060_C057_EVENTS_ROOT','wrapper'),
        ('event-dyadic','C064_C060_EVENTS_ROOT','wrapper'),('incoming-events','C068_C064_INCOMING_ROOT','wrapper')):
        for ext in ('bin','obj','s'):
            fresh=contract/directory/(stem+'.'+ext);prior=Path(env[var])/(stem+'.'+ext)
            assert fresh.read_bytes()==prior.read_bytes();pairs.append({'fresh':str(fresh),'prior':str(prior),'sha256':q.sha(fresh)})
    listing=(obj/'wrapper.disassembly.txt').read_bytes();assert listing==(obj/'disassembly.stdout').read_bytes()
    listing=listing.decode();assert listing.count('setne')==2 and listing.count('stmxcsr')==2 and listing.count('ldmxcsr')==4
    assert not any(word in ('call','callq') for line in listing.splitlines() for word in line.split())
    assert (obj/'wrapper.unwind-symbols.txt').read_bytes()==(obj/'unwind-symbols.stdout').read_bytes()
    for name in ('assemble','disassembly','unwind-symbols'):
        assert (obj/(name+'.status.txt')).read_text().strip()=='exit code: 0'
    q.save(q.H/'VERIFICATION_02.json',{'status':'C068_RETAINED_COMPILE_DATA_VERIFIED','test_methods':1,
        'preserved_passed_test_methods':2,'new_passed_test_methods':1,'qualified_test_methods':3,'prior_campaign_passed':False,
        'preserved_passes_replayed':False,'first_stdout_sha256':q.sha(c.OLD_A/'cargo.stdout'),'first_command_sha256':q.sha(c.OLD_A/'cargo.command.json'),
        'first_failure_sha256':q.sha(q.H/'COMPILE_FAILED_01.json'),'original_emission_byte_equal_across_attempts':True,
        'source_pins':len(definition['sources']),'artifact_pins':len(receipt['artifacts']),'object_sha256':q.sha(obj/'wrapper.obj'),
        'text_sha256':hashlib.sha256(text).hexdigest(),'text_bytes':len(text),'fingerprint':12575451,
        'descriptor_bytes':224,'completion_roots':[3,1,2],'function_starts':starts,'unwind_bytes':16,
        'runtime_relocation_meanings':6,'historical_equal_files':pairs,'static_capture_controls':mutants,
        'generated_dsp_executions':0,'machine_admitted':False,'linked':False,'no_QA_replay':True,'resources':c.resource()})
    print('C068 retained Plan/descriptor/COFF/assembly/fragment/history data verified without replay')

def close():
    q.frozen();before=c.resource();assert q.read(q.H/'VERIFICATION_02.json')['status']=='C068_RETAINED_COMPILE_DATA_VERIFIED'
    for name in ('DATA_REVIEW_02.md','RESOURCE_DATA_REVIEW_02.md','RESULTS_02.md'):assert (q.PD/name).is_file()
    inherited=q.read(c.OLDH/'SOURCE_FREEZE_01.json')['sources'];parent=q.read(c.OLDH/'CLOSURE_01.json')
    for path,digest in inherited.items():assert q.sha(path)==digest,path
    for path,digest in parent['archive_copies'].items():assert q.sha(path)==digest,path
    q.save(q.H/'UPSTREAM_02.json',{'source_pins':inherited,'archive_copies':parent['archive_copies'],
        'closure_sha256':q.sha(c.OLDH/'CLOSURE_01.json'),'all_parent_evidence_unchanged':True})
    members={}
    for label,root in (('records',q.H),('docs',q.PD),('failed-artifacts-01',c.OLD_A),('artifacts',q.A)):
        for path in sorted(root.rglob('*')):
            if path.is_file() and path.suffix.lower() not in ('.zip','.pyc'):members[label+'/'+path.relative_to(root).as_posix()]=path
    old_hashes=set(inherited.values())
    for i,(path,digest) in enumerate(sorted(q.read(q.H/'SOURCE_FREEZE_02.json')['sources'].items())):
        source=Path(path)
        if path not in inherited and digest not in old_hashes and source.suffix.lower() not in ('.exe','.dll','.pyd','.zip','.lib'):
            members[f'consumed/{i:03d}-{source.name}']=source
    members['records/ROADMAP.md']=q.P/'ROADMAP.md';sink=io.BytesIO()
    with zipfile.ZipFile(sink,'w',compression=zipfile.ZIP_DEFLATED) as archive:
        for name,path in sorted(members.items()):
            assert not name.startswith('/') and '..' not in name.split('/') and '\\' not in name
            item=zipfile.ZipInfo(name,date_time=(1980,1,1,0,0,0));item.compress_type=zipfile.ZIP_DEFLATED
            archive.writestr(item,c.extended(path).read_bytes())
    payload=sink.getvalue();assert len(payload)<=4*1024**2
    projected=before['oldest_git_growth_bytes']+len(payload)+512*1024
    assert projected<=c.GIT_CAP and before['aggregate']['total_file_bytes']+3*len(payload)+1024**2<=c.HOLDS['aggregate_output']
    with zipfile.ZipFile(io.BytesIO(payload)) as archive:
        assert archive.testzip() is None and len(archive.namelist())==len(set(archive.namelist()))==len(members)
        for name,path in members.items():assert archive.read(name)==c.extended(path).read_bytes()
    copies=(q.H/'core-evidence-02.zip',q.PD/'evidence-02/core-evidence.zip',q.A/'evidence-02/core-evidence.zip')
    for path in copies:q.write(path,payload)
    digest=hashlib.sha256(payload).hexdigest();assert all(q.sha(path)==digest for path in copies)
    row={'status':'C068_COMPACT_COMPILE_EVIDENCE_CLOSED','archive_sha256':digest,'archive_bytes':len(payload),'members':len(members),
        'archive_copies':{str(path):q.sha(path) for path in copies},
        'archive_member_sources':{name:{'path':str(path),'sha256':q.sha(path)} for name,path in members.items()},
        'git_forecast_bytes':projected,'git_margin_bytes':512*1024,'oldest_git_cap_bytes':c.GIT_CAP,
        'generated_dsp_executions':0,'resources':c.resource()}
    for path in (q.H/'CLOSURE_02.json',q.PD/'CLOSURE_02.json'):q.save(path,row)
    q.frozen();print('C068 compact compile evidence closed in three verified copies within inherited caps')

def checkpoint():
    q.frozen();c.resource();assert q.read(q.H/'CLOSURE_02.json')['status']=='C068_COMPACT_COMPILE_EVIDENCE_CLOSED'
    assert c.git('rev-parse','HEAD')==c.PARENT and c.git('diff','--cached','--name-only')==''
    q.save(q.H/'CHECKPOINT_CLAIM_02.json',{'parent':c.PARENT,'unchanged_retry_authorized':False})
    c.git('add','--','docs/development/C068','ROADMAP.md');c.git('add','-f','--','docs/development/C068/evidence-02/core-evidence.zip')
    paths=c.git('diff','--cached','--name-only').splitlines()
    assert paths and all(path=='ROADMAP.md' or path.startswith('docs/development/C068/') for path in paths)
    c.git('commit','-m','C068: preserve failed qualification and validate exact Computed COFF symbol metadata')
    q.save(q.H/'CHECKPOINT_02.json',{'primary_head':c.git('rev-parse','HEAD'),'parent':c.PARENT,'paths':paths,
        'source_area':str(c.SOURCE),'handoff_excluded':True,'push_performed':False,'resources':c.resource()})
    print('C068 reviewed compile-only evidence and roadmap checkpointed locally')

def final():
    q.frozen();row=q.read(q.H/'CHECKPOINT_02.json');closure=q.read(q.H/'CLOSURE_02.json')
    assert c.git('rev-parse','HEAD')==row['primary_head'] and c.git('rev-parse','HEAD^')==c.PARENT
    assert c.git('diff','--name-only')=='CODEX HANDOFF.md' and c.git('diff','--cached','--name-only')==''
    assert c.git('ls-files','--others','--exclude-standard')==''
    for item in closure['archive_member_sources'].values():assert q.sha(item['path'])==item['sha256']
    for path,digest in closure['archive_copies'].items():assert q.sha(path)==digest
    assert q.sha(q.H/'CLOSURE_02.json')==q.sha(q.PD/'CLOSURE_02.json') and not c.NATIVE.exists()
    q.save(q.H/'FINAL_CHECK_02.json',{'status':'C068_CLOSED_COMPILE_CHECKPOINT_VERIFIED','primary_head':row['primary_head'],
        'parent':c.PARENT,'archive_sha256':closure['archive_sha256'],'all_previous_evidence_exact':True,
        'test_methods':1,'preserved_passed_test_methods':2,'qualified_test_methods':3,
        'prior_campaign_passed':False,'generated_dsp_executions':0,'machine_admitted':False,'linked':False,
        'remaining_percentage_floor':None,'resources':c.resource()})
    print('C068 checkpoint/archive/source/history and final resources verified; DSP not executed')

if __name__=='__main__':
    mode=sys.argv[1];actions={'verify':verify,'close':close,'checkpoint':checkpoint,'final':final};assert mode in actions
    q.save(q.H/(mode.upper()+'_ATTEMPT_02.json'),{'mode':mode,'helper_sha256':q.sha(Path(__file__)),
        'unchanged_retry_authorized':False,'generated_dsp_execution_authorized':False})
    try:actions[mode]()
    except BaseException:
        q.save(q.H/(mode.upper()+'_FAILED_02.json'),{'error':traceback.format_exc(),'partial_evidence_preserved':True});raise
