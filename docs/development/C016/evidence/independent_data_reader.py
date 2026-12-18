import pathlib,json,hashlib,re,struct,ast,collections
R=pathlib.Path('.').resolve();vp=R/'docs/development/C016/evidence/validation.json';v=json.loads(vp.read_text());H=lambda b:hashlib.sha256(b).hexdigest();hashfile=lambda p:H((R/p).read_bytes())
def bind(p,h):
 b=(R/p).read_bytes();assert H(b)==h,(p,'hash');return b
assert H(vp.read_bytes())=='56718b885d274bb3fdf5824234b263ba456562a5cc647c3da8bfc12403fb505c'
freeze=json.loads((R/v['pre_execution_freeze']).read_text());assert freeze==v['source_hashes'];assert len(freeze)==129
for p,h in freeze.items():
 bind(p,h);a=v['pre_execution_source_archive'][p];assert a['sha256']==h;bind(a['path'],h)
for key in ['historical_evidence_hashes','prior_attempt_hashes','artifact_hashes']:
 for p,h in v[key].items():bind(p,h)
assert len(v['historical_evidence_hashes'])==323 and not v['prior_attempt_hashes'] and len(v['artifact_hashes'])==4656
archive=R/'artifacts/development-C016/attempt-01';physical={str(p.relative_to(R)).replace('\\','/') for p in archive.rglob('*') if p.is_file()};assert physical==set(v['artifact_hashes']),(len(physical),len(v['artifact_hashes']))
review=bind(v['pre_execution_review'],freeze[v['pre_execution_review']]).decode();assert 'C016_SOURCE_PROTOCOL_ACCEPTED' in review
p=v['incoming_handoff'];bind(p['path'],p['sha256']);assert p['sha256']=='ecb4618bde687422a7f6c28c8a30c12214436dd4c0545582b0d6a3ba63bac21e'
cli=v['attempt_compiler_executable'];bind(cli['path'],cli['sha256']);assert (R/cli['path']).read_bytes()==(R/'target/release/audioc.exe').read_bytes()
prior=json.loads(bind(v['predecessor_record']['path'],v['predecessor_record']['sha256']));prevroot='artifacts/development-C015/attempt-04/regression/';currroot='artifacts/development-C016/attempt-01/regression/'
expected={p[len(prevroot):]:h for p,h in prior['artifact_hashes'].items() if p.startswith(prevroot) and pathlib.PurePosixPath(p).suffix in ['.bin','.dll']};assert len(expected)==866
assert collections.Counter(pathlib.PurePosixPath(x).suffix for x in expected)=={'.bin':536,'.dll':330}
rows=v['legacy_generated_byte_bindings'];assert len(rows)==866 and {x['current_path'][len(currroot):]:x['sha256'] for x in rows}==expected
for x in rows:
 bind(x['current_path'],x['sha256']);bind(x['previous_path'],x['sha256']);assert x['previous_path']==prevroot+x['current_path'][len(currroot):];assert (R/x['current_path']).read_bytes()==(R/x['previous_path']).read_bytes()
commands=v['commands'];assert len(commands)==3
assert commands[0]['command'][1:]==['scripts/validate_c015.py','--historical','--require-machine-audit']
assert commands[1]['command']==['cargo','build','--release','--offline','--locked','--bin','audioc']
assert commands[2]['command']==['cargo','test','--release','--offline','--locked','--all-targets','--','--test-threads=1']
for c in commands:assert c['exit_code']==0;bind(c['log'],c['log_sha256'])
log=(R/commands[2]['log']).read_text();groups=[int(n) for n in re.findall(r'test result: ok\. (\d+) passed; 0 failed; 0 ignored;',log) if int(n)>0];assert groups==v['release_test_group_counts'] and sum(groups)==v['release_tests_total']==103
for name in ['independent_typed_short_witness_matches_public_interned_routes_and_frozen_words','public_raw_word_payload_keys_transport_and_finite_rounding_are_independent','poly_public_interning_admission_and_reference_differential_are_retained','public_literal_cli_equals_api_and_unsupported_combinations_emit_nothing']:
 assert ('test '+name+' ... ok') in log,name
m=json.loads((R/'docs/development/C016/evidence/root-machine-check.json').read_text());bind(m['decoder_tool']['path'],m['decoder_tool']['sha256']);bind('scripts/audit_c016.py',m['audit_source_sha256']);bind(m['dependency_source_path'],m['dependency_source_sha256'])
a=v['literal_artifact_bindings'];root=R/currroot/'public-literals'
def desc(b):
 assert len(b)%4==0;w=list(struct.unpack('<'+'I'*(len(b)//4),b));hd=w[:16];assert hd[0]==0x3143514d and hd[1]==len(b) and hd[2:4]==[1,0] and hd[7:10]==[4096,1024,40896] and hd[11:13]==[1,1] and hd[14:16]==[0,0]
 version,inp,V,N,P,W,out=w[16:23];assert version in [1,2,3];width=3 if version==1 else 4;pos=23;inst=[]
 for i in range(V):inst.append(w[pos:pos+width]);pos+=width
 kinds=w[pos:pos+N] if version==3 else [0]*N
 if version==3:pos+=N
 initial=w[pos:pos+N];pos+=N;params=w[pos:pos+P];pos+=P;writes=[w[pos+2*i:pos+2*i+2] for i in range(W)];pos+=W*2;assert pos==len(w) and hd[13]==len(b)-64 and hd[4]==V+N+2 and hd[5:7]==[N,P] and hd[10]==inp
 return {'version':version,'input':inp,'values':V,'states':N,'params':P,'output':out,'instructions':inst,'state_types':kinds,'initial':initial,'parameter_initial':params,'writes':writes,'constants':[[i,x[1]] for i,x in enumerate(inst) if x[0]==0]}
IR=[];descriptors={}
for case in ['short','payload','poly']:
 directory=root/case;b=(directory/'descriptor.bin').read_bytes();d=desc(b);descriptors[case]=d;identity=a['identities'][case];assert H(b)==identity['sha256'] and [d['values'],d['states'],d['params']]==[identity['values'],identity['state_words'],identity['parameter_words']]
 constants=d['constants'];first={};mapping={};reps=[]
 for i,w in constants:
  if w not in first:first[w]=i;reps.append([i,w])
  mapping[i]=first[w]
 duplicates=[i for i,w in constants if mapping[i]!=i]
 for event in [False,True]:
  suffix='events' if event else 'ordinary';lp=directory/f'legacy-{suffix}.ll';ip=directory/f'interned-{suffix}.ll';legacy=lp.read_text();interned=ip.read_text();prefix,body=legacy.split('define internal void @mq_public_body_v1',1);ibodyhead,ibody=interned.split('define internal void @mq_public_body_v1',1);assert prefix==ibodyhead
  body,wrappers=body.split('\ndefine i32 @aud_query(',1);ibody,iwrappers=ibody.split('\ndefine i32 @aud_query(',1);assert wrappers==iwrappers
  setup,loop=body.split('  br label %loop\n',1);isetup,iloop=ibody.split('  br label %loop\n',1)
  def setups(text):
   ls=text.splitlines();pairs=[]
   for pos,line in enumerate(ls):
    q=re.fullmatch(r'  %literal(\d+) = bitcast i32 (\d+) to float',line)
    if q:
     i,w=map(int,q.groups());assert ls[pos+1]==f'  %v{i} = call float asm sideeffect "", "=x,0,~{{memory}}"(float %literal{i}) strictfp';pairs.append([i,w])
   assert sum('call float asm sideeffect "", "=x,0,~{memory}"' in line for line in ls)==len(pairs);return pairs
  assert setups(setup)==constants and setups(isetup)==reps
  remove=set()
  for i in duplicates:
   w=dict(constants)[i];remove|={f'  %literal{i} = bitcast i32 {w} to float',f'  %v{i} = call float asm sideeffect "", "=x,0,~{{memory}}"(float %literal{i}) strictfp'}
  kept=[];removed=0
  for line in setup.splitlines(keepends=True):
   if line.rstrip('\n') in remove:removed+=1
   else:kept.append(line)
  assert removed==2*len(duplicates);assert ''.join(kept)==isetup
  normalized=re.sub(r'%v(\d+)\b',lambda q:'%v'+str(mapping.get(int(q[1]),int(q[1]))),loop);assert normalized==iloop
  assert interned.count('"no-builtin-memset"')==2 and f'%fpsaved = getelementptr i8, ptr %context, i64 {d["states"]*4}' in interned and f'%fpmode = getelementptr i8, ptr %context, i64 {d["states"]*4+4}' in interned
  assert interned.count(f'%context = alloca [{d["states"]+2} x i32], align 16')==(2 if event else 1)
  row=[x for x in a['ordered_ir_pairs'] if x['case']==case and x['events']==event][0];assert row['occurrences']==constants and row['representatives']==reps and row['removed_duplicate_setups']==len(duplicates);assert row['legacy_ir_sha256']==H(lp.read_bytes()) and row['interned_ir_sha256']==H(ip.read_bytes())
  if case!='payload':
   old=R/prevroot/'public-ssa'/case/f'ssa-O3-{suffix}/public-llvm.ll';regenerated=R/currroot/'public-ssa'/case/f'ssa-{suffix}.ll';assert lp.read_bytes()==old.read_bytes()==regenerated.read_bytes()
  IR.append({'case':case,'events':event,'descriptor_sha256':H(b),'legacy_ir_sha256':H(lp.read_bytes()),'interned_ir_sha256':H(ip.read_bytes()),'literal_occurrences':len(constants),'first_exact_words':len(reps),'removed_setup_pairs':len(duplicates),'whole_ir_literal_only_conservation':True,'declarations_and_complete_wrappers_exact':True,'physical_context_words':d['states']+2})
assert [(x['literal_occurrences'],x['first_exact_words']) for x in IR]==[(17,3)]*2+[(30,15)]*2+[(361,4)]*2
keys=[0,0x80000000,1,0x80000001,0x007fffff,0x807fffff,0x00800000,0x80800000,0x3f800000,0x33800000,0x3f000000,0x7fc01234,0x7fc05678,0x7f801234,0xffc01234];arith=[0x3f800000,0,0x80000000,0,0x80000000];outputs=[0x80000000,1,0x80000001,0x7fc01234,0x7fc05678,0x7f801234,0xffc01234,0];events=[[0,0,0],[0,0,0x80000000],[1,0,1],[2,0,0x80000001],[3,0,0x3f000000],[3,0,0x7fc01234],[4,0,0x7fc05678],[5,0,0x7f801234],[6,0,0xffc01234],[7,0,0]]
d=descriptors['payload'];expected_inst=[[0,w,0] for w in keys+keys[::-1]]+[[6,21,9],[8,23,10],[8,7,19],[8,27,8],[8,3,21],[3,0,0]];assert d['instructions']==expected_inst and [d['version'],d['input'],d['values'],d['states'],d['params'],d['output']]==[1,0,36,36,1,35] and d['initial']==[0]*36 and d['parameter_initial']==[0x80000000] and d['writes']==[[i,i] for i in range(36)]
ps=a['payload_specification'];spec=json.loads(bind(ps['path'],ps['sha256']));assert spec==ps['record']
for key,val in [('key_words',keys),('literal_words',keys+keys[::-1]),('arithmetic_words',arith),('parameter_output_words',outputs),('events',events),('initial_state_words',[0]*36),('initial_parameter_words',[0x80000000]),('nodes',36),('state_words',36),('parameter_words',1),('physical_context_words',38)]:assert spec[key]==val
assert not (root/'payload/source.aud').exists()
# Parse immutable Rust data arrays; no compiler/evaluator execution.
manifest=json.loads((R/'docs/development/C013/held-out.json').read_text());fixture=(R/'tests/fixtures/public_compact_held_out_data.rs').read_text();arrays={}
for q in re.finditer(r'pub const (\w+):\s*[^=]+?=\s*([\s\S]*?);',fixture):
 if q[2].lstrip().startswith('['):arrays[q[1]]=ast.literal_eval(q[2].replace('&[','['))
def words(x):return [words(y) for y in x] if isinstance(x,list) else int(x,16)
for name,key in [('INPUT','input_words'),('OUTPUT','output_words'),('INITIAL_STATE','initial_state_words'),('INITIAL_PARAMETERS','initial_parameter_words'),('STATES','state_words'),('PARAMETERS','parameter_words')]:assert arrays[name]==words(manifest[key])
assert arrays['RATES']==manifest['rates'] and arrays['PARTITIONS']==manifest['partitions'];assert arrays['EVENTS']==[(x['offset'],x['index'],int(x['value_word'],16)) for x in manifest['events']];assert len(arrays)==9
assert manifest['source_sha256']==hashfile('docs/development/C013/held-out.aud');assert a['independent_oracle_transcription']['manifest_sha256']==hashfile('docs/development/C013/held-out.json') and a['independent_oracle_transcription']['rust_data_sha256']==hashfile('tests/fixtures/public_compact_held_out_data.rs')
original=(R/'docs/development/C013/held-out.aud').read_text();reduced=original[:original.index('        let half8 =')]+original[original.index('        left <- next_left;'):].replace('held <- restored299','held <- restored7');assert reduced==(R/'docs/development/C014/held-out.aud').read_text()==(root/'short/source.aud').read_text();assert (root/'poly/source.aud').read_bytes()==(R/'docs/development/C013/poly.aud').read_bytes()
# Bind matrix rows, complete emitted descriptor/IR/metadata and exact link/no-link commands.
assert len(a['matrices'])==12;outcomes=[]
for case in ['short','payload','poly']:
 resultpath=root/case/'build-results.json';result=json.loads(resultpath.read_text());assert len(result)==4
 for opt in [0,3]:
  for enabled in [False,True]:
   label=f'interned-O{opt}-'+('events' if enabled else 'ordinary');dir=root/case/label;row=[x for x in result if x['opt']==opt and x['events']==enabled][0];rr=[x for x in a['matrices'] if x['case']==case and x['opt']==opt and x['events']==enabled][0]
   assert all(rr[k]==z for k,z in row.items());bind(rr['results_path'],rr['results_sha256']);assert row['literal_policy']=='interned' and row['storage']=='ssa'
   assert (dir/'public-llvm.descriptor.bin').read_bytes()==(root/case/'descriptor.bin').read_bytes();assert (dir/'public-llvm.ll').read_bytes()==(root/case/('interned-events.ll' if enabled else 'interned-ordinary.ll')).read_bytes()
   cmd=(dir/'public-llvm.commands.txt').read_text()
   accepted=case!='poly' or opt==3;assert row['status']==('accepted' if accepted else 'rejected')
   if accepted:
    assert pathlib.Path(row['dll']).samefile(dir/'public-llvm.dll') and 'lld-link.exe ["/dll"' in cmd;meta=json.loads((dir/'public-llvm.metadata.json').read_text());assert meta['llvm_literals']=='interned' and meta['literal_scope']=='public-ssa-block-only-exact-u32-first-occurrence'
   else:assert row['dll'] is None and row['error']=='public module contains a helper call or stack probe; emission rejected' and not (dir/'public-llvm.dll').exists() and 'lld-link.exe ["/dll"' not in cmd and not (dir/'public-llvm.metadata.json').exists()
   outcomes.append({'case':case,'opt':opt,'events':enabled,'status':row['status'],'results_sha256':H(resultpath.read_bytes())})
# CLI command ordering/file identities and whole-artifact equivalence.
c=a['cli'];cc=json.loads(bind(c['path'],c['sha256']));assert cc==c['record'] and cc['exit_code']==0;args=cc['command'];assert len(args)==17 and args[1]=='build' and args[3:-1]==['--abi','public','--public-events','on','--public-storage','ssa','--llvm-literals','interned','--backend','llvm','--llvm-opt','3','--out'];assert pathlib.Path(args[0]).samefile(R/'target/release/audioc.exe') and pathlib.Path(args[2]).samefile(R/'docs/development/C014/held-out.aud') and pathlib.Path(args[-1]).samefile(root/'cli-short');bind(str(pathlib.PurePosixPath(c['path']).with_suffix('.log')),c['log_sha256'])
for ext,h in a['cli_api_equal_sha256'].items():assert H((root/'cli-short'/('public-llvm.'+ext)).read_bytes())==h and (root/'cli-short'/('public-llvm.'+ext)).read_bytes()==(root/'short/interned-O3-events'/('public-llvm.'+ext)).read_bytes()
assert len(a['cli_rejections'])==11
for c in a['cli_rejections']:
 cc=json.loads(bind(c['path'],c['sha256']));assert cc==c['record'] and cc['exit_code']!=0;args=cc['command'];assert pathlib.Path(args[0]).samefile(R/'target/release/audioc.exe') and pathlib.Path(args[2]).samefile(R/'docs/development/C014/held-out.aud');out=pathlib.Path(args[args.index('--out')+1]);assert not out.exists();bind(str(pathlib.PurePosixPath(c['path']).with_suffix('.log')),c['log_sha256'])
# Exact default Legacy SSA files, with all stable IR/control records checked against the sealed predecessor.
control=R/currroot/'public-ssa';oldcontrol=R/prevroot/'public-ssa';control_ir=[]
for p in control.rglob('*.ll'):
 if p.name.endswith('.optimized.ll'):continue
 rel=p.relative_to(control);old=oldcontrol/rel;assert old.exists() and p.read_bytes()==old.read_bytes(),('Legacy control IR',rel);control_ir.append({'path':str(p.relative_to(R)).replace('\\','/'),'sha256':H(p.read_bytes()),'previous_path':str(old.relative_to(R)).replace('\\','/')})
report={'schema':1,'decision':'C016','reviewer':'/root/c015_review','status':'INDEPENDENT_RETAINED_SOURCE_DATA_IR_REVIEW_PASS','execution_record_sha256':H(vp.read_bytes()),'root_machine_report_sha256':hashfile('docs/development/C016/evidence/root-machine-check.json'),'independent_machine_sha256':hashfile('docs/development/C016/evidence/independent-machine.json'),'method':'Independent inline standard-library hash, log, binary descriptor, complete IR reconstruction and direct Rust oracle transcription reader; no collector/validator/audit imports and no generating or DLL execution. Runtime observations are retained root test pass, not independent module re-execution.','source_and_archive_bindings':len(freeze),'historical_bindings':len(v['historical_evidence_hashes']),'artifact_bindings':len(v['artifact_hashes']),'physical_artifact_set_exact':True,'commands':commands,'release_test_group_counts':groups,'release_tests_total':103,'inherited_complete_file_bindings':866,'inherited_bin_count':536,'inherited_dll_count':330,'legacy_control_whole_ir_bindings':control_ir,'payload_descriptor':descriptors['payload'],'payload_specification':ps,'independent_oracle_arrays':9,'oracle_source_sha256':manifest['source_sha256'],'oracle_manifest_sha256':hashfile('docs/development/C013/held-out.json'),'oracle_rust_arrays_sha256':hashfile('tests/fixtures/public_compact_held_out_data.rs'),'literal_ir_pairs':IR,'outcomes':outcomes,'cli_api_equal_sha256':a['cli_api_equal_sha256'],'cli_rejection_count':11,'incoming_handoff':v['incoming_handoff'],'archived_compiler':v['attempt_compiler_executable'],'limitations':['Poly numerical reference remains Plan differential, not independent oracle.','Late-invalid-event runtime checks belong to inherited Legacy control tests; candidate complete wrappers are structurally conserved.','Short and payload runtime assertions retained in full successful test log; no independent generated module execution or per-callback observed trace reconstruction.','Speed, deadlines, DAW/KEEL hosting, concurrent mutation, listening, exhaustive language parity and cross-platform execution not verified.']}
out=R/'docs/development/C016/evidence/independent-retained-data.json';assert not out.exists();out.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8');print('PASS',out.relative_to(R),H(out.read_bytes()),'legacy_ir',len(control_ir),'IR',[(x['case'],x['events'],x['literal_occurrences'],x['first_exact_words']) for x in IR])
