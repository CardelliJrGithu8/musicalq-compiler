import pathlib,json,hashlib,struct,re,collections
R=pathlib.Path('.').resolve();vp=R/'docs/development/C016/evidence/validation.json';mp=R/'docs/development/C016/evidence/root-machine-check.json';v=json.loads(vp.read_text());m=json.loads(mp.read_text());H=lambda b:hashlib.sha256(b).hexdigest();u16=lambda b,o:struct.unpack_from('<H',b,o)[0];u32=lambda b,o:struct.unpack_from('<I',b,o)[0]
def bind(p,h):
 b=(R/p).read_bytes();assert H(b)==h,(p,'hash');return b
assert H(vp.read_bytes())==m['execution_record_sha256']
root=R/'artifacts/development-C016/attempt-01/regression/public-literals'
for ext,key in [('obj','candidate_objects'),('dll','candidate_dlls')]:assert sorted(str(p.relative_to(R)).replace('\\','/') for p in root.rglob('*.'+ext))==m[key]
rx=re.compile(r'^\s*([0-9a-f]+):\s*((?:[0-9a-f]{2}\s+)+)\s*([a-z][a-z0-9]*)\b(.*)$')
def listing(p,h):
 out=[]
 for line in bind(p,h).decode().splitlines():
  q=rx.match(line)
  if q:out.append((int(q[1],16),bytes.fromhex(q[2]),q[3],q[4].strip()))
 assert out,p;return out
GP={3:'rbx',5:'rbp',6:'rsi',7:'rdi',12:'r12',13:'r13',14:'r14',15:'r15'};regnum={n:k for k,n in GP.items()};alias={**{n:n for n in GP.values()},'ebx':'rbx','bx':'rbx','bl':'rbx','bh':'rbx','ebp':'rbp','bp':'rbp','bpl':'rbp','esi':'rsi','si':'rsi','sil':'rsi','edi':'rdi','di':'rdi','dil':'rdi'}
for n in range(12,16):
 for tail in ['d','w','b']:alias[f'r{n}{tail}']=f'r{n}'
def unwind(read,adr):
 h=read(adr,4);assert h[0]==1 and h[3]==0,(adr,h.hex());count=h[2];codes=read(adr+4,count*2);ops=[];i=0
 while i<count:
  off=codes[2*i];op=codes[2*i+1]&15;info=codes[2*i+1]>>4;i+=1
  if op==0:ops.append([off,'push',info])
  elif op==1:
   if info==0:size=u16(codes,2*i)*8;i+=1
   else:assert info==1;size=u32(codes,2*i);i+=2
   ops.append([off,'alloc',size])
  elif op==2:ops.append([off,'alloc',info*8+8])
  elif op==8:ops.append([off,'xmm',info,u16(codes,2*i)*16]);i+=1
  else:raise AssertionError(('unwind-op',op,info,adr))
 assert i==count and [x[0] for x in ops]==sorted([x[0] for x in ops],reverse=True)
 return {'rva_or_section_offset':adr,'header_hex':h.hex(),'prolog_size':h[1],'operations':ops,'total':sum(8 if x[1]=='push' else x[2] if x[1]=='alloc' else 0 for x in ops)}
memrx=re.compile(r'(?:xmmword ptr )?\[rsp(?: \+ (0x[0-9a-f]+))?\]$')
def slot(s):
 q=memrx.fullmatch(s);assert q,('slot',s);return int(q[1],16) if q[1] else 0
def prove(ins,read,beg,end,uw,probe=False,image=0):
 code=[x for x in ins if beg<=x[0]<end];assert code and code[0][0]==beg;cursor=beg;starts={x[0] for x in code}
 for a,b,mn,op in code:
  assert a==cursor and read(a,len(b))==b,(a,cursor);cursor+=len(b)
  if mn.startswith('j'):
   q=re.match(r'0x([0-9a-f]+)',op);assert q and int(q[1],16)-image in starts,('branch',a,op)
  if mn.startswith('call'):assert probe,('call',a)
 assert cursor==end;pend=beg+uw['prolog_size'];pro=[x for x in code if x[0]<pend];assert pro[-1][0]+len(pro[-1][1])==pend
 ops=[];push=[];alloc=0;saves=[];amount=None;probecalls=[]
 for a,b,mn,op in pro:
  off=a+len(b)-beg
  if mn=='push':assert op in regnum;push.append(op);ops.append([off,'push',regnum[op]])
  elif mn=='sub':
   if op.startswith('rsp, 0x'):z=int(op.split(', ')[1],16)
   else:assert probe and op=='rsp, rax' and amount;z=amount
   assert alloc==0;alloc=z;ops.append([off,'alloc',z])
  elif mn=='movaps':
   dest,src=op.split(', ');assert re.fullmatch(r'xmm(?:[6-9]|1[0-5])',src);s=(int(src[3:]),slot(dest));saves.append(s);ops.append([off,'xmm',*s])
  elif probe and mn in ('mov','movabs') and op.startswith('eax, 0x'):amount=int(op.split(', ')[1],16)
  elif probe and mn.startswith('call'):probecalls.append(a)
  else:raise AssertionError(('prologue',a,mn,op))
 assert ops[::-1]==uw['operations'],('unwind mismatch',beg,ops,uw);total=alloc+8*len(push);assert total==uw['total'] and len(set(push))==len(push) and len({x[0] for x in saves})==len(saves)
 for n,s in saves:assert 6<=n<=15 and s+16<=alloc and (8-total+s)%16==0
 returns=[];eps=[];epadr=set()
 for idx,(a,b,mn,op) in enumerate(code):
  if mn!='ret':continue
  assert not op;returns.append(a);j=idx-1
  for name in push:assert code[j][2:]==('pop',name),(a,'pop',name,code[j]);epadr.add(code[j][0]);j-=1
  if alloc:assert code[j][2:]==('add',f'rsp, {hex(alloc)}'),(a,'allocation restore',code[j]);epadr.add(code[j][0]);j-=1
  restored=[]
  while j>=0 and code[j][2]=='movaps' and code[j][3].startswith('xmm'):
   dest,src=code[j][3].split(', ');restored.append((int(dest[3:]),slot(src)));epadr.add(code[j][0]);j-=1
  assert sorted(restored)==sorted(saves),(a,'XMM restore',restored,saves);eps.append({'return':a,'begin':code[j+1][0],'hex':b''.join(x[1] for x in code[j+1:idx+1]).hex()})
 assert returns
 for a,b,mn,op in code:
  if (op.split(', ')[0]=='rsp' and mn in ('sub','add','mov','lea','pop')) or mn=='push':
   assert a<pend or a in epadr,('body-stack-change',a,mn,op)
  if mn=='ret' or mn.startswith('j') or mn in ('cmp','test','ucomiss','comiss') or mn.startswith('call'):continue
  dest=op.split(', ')[0]
  if dest in alias:assert alias[dest] in push,('unsaved-GP',a,dest)
  q=re.fullmatch(r'xmm(\d+)',dest)
  if q and int(q[1])>=6:assert int(q[1]) in {x[0] for x in saves},('unsaved-XMM',a,dest)
 return {'begin':beg,'end':end,'prolog_hex':b''.join(x[1] for x in pro).hex(),'allocation':alloc,'push_bytes':8*len(push),'total':total,'operations':ops,'unwind':uw,'xmm_slots':saves,'returns':returns,'epilogues':eps,'instruction_count':len(code),'all_direct_branches_owned':True,'probe_call_offsets':probecalls}
def pe(path,h,lp,lh):
 b=bind(path,h);assert b[:2]==b'MZ';p=u32(b,0x3c);assert b[p:p+4]==b'PE\0\0' and u16(b,p+4)==0x8664 and u32(b,p+8)==0;o=p+24;assert u16(b,o)==0x20b and u32(b,o+16)==0 and u16(b,p+22)&0x2000;image=struct.unpack_from('<Q',b,o+24)[0];assert u16(b,o+70)&0x140==0x140;dirs=[struct.unpack_from('<II',b,o+112+8*i) for i in range(16)]
 for i in [1,11,12,13]:assert dirs[i]==(0,0),(path,'imports',i)
 sections=[]
 for i in range(u16(b,p+6)):
  z=o+u16(b,p+20)+40*i;n=b[z:z+8].split(b'\0')[0].decode();vs,va,sz,ptr=struct.unpack_from('<IIII',b,z+8);flags=u32(b,z+36);sections.append((n,va,sz,ptr,flags,vs));assert ptr+sz<=len(b)
 def read(r,n):
  for name,va,sz,ptr,flags,vs in sections:
   if va<=r and r+n<=va+sz:return b[ptr+r-va:ptr+r-va+n]
  raise AssertionError(('unbacked-rva',path,r,n))
 def zstr(r):
  out=bytearray()
  while True:
   c=read(r,1)[0];r+=1
   if not c:return out.decode()
   out.append(c)
 exr,exsz=dirs[0];ex=read(exr,40);fc,nc=u32(ex,20),u32(ex,24);assert fc==nc and nc in (6,8);fb,nb,ob=u32(ex,28),u32(ex,32),u32(ex,36);exports={}
 for i in range(nc):
  name=zstr(u32(read(nb+4*i,4),0));ord=u16(read(ob+2*i,2),0);assert ord<fc;a=u32(read(fb+4*ord,4),0);assert not exr<=a<exr+exsz;exports[name]=a;own=[s for s in sections if s[1]<=a<s[1]+s[2]];assert len(own)==1 and own[0][4]&0x20000000 and not own[0][4]&0x80000000
 req={'aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process'}
 if nc==8:req|={'aud_query_events','aud_process_events'}
 assert set(exports)==req and len(set(exports.values()))==nc;inst=[(a-image,raw,mn,op) for a,raw,mn,op in listing(lp,lh)]
 for a,raw,mn,op in inst:assert read(a,len(raw))==raw and not mn.startswith('call')
 rows=[];pr,psz=dirs[3];assert psz%12==0
 for i in range(psz//12):
  beg,end,ur=struct.unpack('<III',read(pr+12*i,12));assert beg<end and (not rows or rows[-1][1]<=beg);uw=unwind(read,ur);assert uw['total']<4096;rows.append((beg,end,uw))
 proofs=[]
 for name in sorted(req&{'aud_process','aud_process_events'}):
  own=[r for r in rows if r[0]==exports[name]];assert len(own)==1,(path,name,'pdata');beg,end,uw=own[0];q=prove(inst,read,beg,end,uw,image=image);q['export']=name;proofs.append(q)
 return {'path':path,'sha256':h,'listing':{'path':lp,'sha256':lh},'exports':exports,'runtime_entries':len(rows),'runtime_rows':[{'begin':a,'end':e,'unwind':u} for a,e,u in rows],'processing':proofs,'no_imports_or_calls':True,'zero_entrypoint_and_timestamp':True}
prs=[];by=collections.defaultdict(list)
for e in m['entries']:by[e['path']].append(e)
assert sorted(by)==m['candidate_dlls']
for path,es in sorted(by.items()):
 e=es[0];lr=e['linked_disassembly'];pr=pe(path,e['sha256'],lr['path'],lr['sha256']);prs.append(pr)
 for q in pr['processing']:
  rr=[x for x in es if x['process_name']==q['export']];assert len(rr)==1;rr=rr[0]
  for k,j in [('process_begin','begin'),('process_end','end'),('actual_allocation_bytes','allocation'),('pushed_bytes','push_bytes'),('actual_stack_bytes','total'),('actual_return_rvas','returns'),('actual_prolog_hex','prolog_hex'),('actual_operations','operations')]:assert rr[k]==q[j],(path,k)
  assert rr['exports']==pr['exports'] and rr['unwind_operations']==q['unwind']['operations']
crs=[]
for row in m['object_diagnostics']:
 path=row['path'];b=bind(path,row['sha256']);machine,ns,stamp,sp,nsy,opth,flags=struct.unpack_from('<HHIIIHH',b);assert machine==0x8664 and opth==0;st=sp+18*nsy;sl=u32(b,st);assert st+sl<=len(b);sy={};i=0
 while i<nsy:
  z=sp+18*i;raw=b[z:z+8]
  if raw[:4]==b'\0'*4:q=st+u32(raw,4);name=b[q:b.index(0,q)].decode()
  else:name=raw.split(b'\0')[0].decode()
  sy[i]={'name':name,'value':u32(b,z+8),'section':struct.unpack_from('<h',b,z+12)[0],'type':u16(b,z+14),'storage':b[z+16]};i+=b[z+17]+1
 sections=[]
 for si in range(ns):
  z=20+40*si;name=b[z:z+8].split(b'\0')[0].decode();sz,ptr,relp=struct.unpack_from('<III',b,z+16);nr=u16(b,z+32);assert ptr+sz<=len(b) and relp+nr*10<=len(b);rels=[]
  for ri in range(nr):off,sym,kind=struct.unpack_from('<IIH',b,relp+10*ri);assert sym in sy;rels.append((off,sy[sym],kind))
  sections.append({'name':name,'data':b[ptr:ptr+sz],'relocations':rels,'number':si+1})
 sm={s['name']:s for s in sections};text=sm['.text']['data'];dr=row['disassembly'];ins=listing(dr['path'],dr['sha256']);cursor=0
 for a,raw,mn,op in ins:assert a==cursor and text[a:a+len(raw)]==raw;cursor+=len(raw)
 assert cursor==len(text),(path,'text coverage',cursor,len(text));funcs=sorted([x for x in sy.values() if x['section']==sm['.text']['number'] and x['type']==0x20 and x['storage']==2],key=lambda x:x['value']);undefined=[x for x in sy.values() if x['section']==0 and x['storage']==2];assert {x['name'] for x in undefined}==({'__chkstk'} if not row['linked'] else set()),(path,'undefined',undefined);calls=[]
 for off,sym,kind in sm['.text']['relocations']:
  if sym['section']==0:
   assert kind==4 and sym['name']=='__chkstk' and text[off-1]==0xe8;owner=[f for f in funcs if f['value']<off][-1]['name'];calls.append({'offset':off-1,'relocation_offset':off,'symbol':sym['name'],'owner':owner,'kind':kind})
 assert [a for a,raw,mn,op in ins if mn.startswith('call')]==[x['offset'] for x in calls];assert len(calls)==len(row['helper_call_lines'])==len(row['stack_probe_relocations']);pd=sm['.pdata'];rm={a:(s,k) for a,s,k in pd['relocations']};assert len(rm)==len(pd['relocations']);pdrows=[]
 for po in range(0,len(pd['data']),12):
  resolved=[]
  for j in [0,4,8]:sym,kind=rm[po+j];assert kind==3 and sym['section']>0;resolved.append((sym['section'],sym['value']+u32(pd['data'],po+j)))
  assert resolved[0][0]==resolved[1][0]==sm['.text']['number'] and resolved[2][0]==sm['.xdata']['number'];beg,end=resolved[0][1],resolved[1][1];uw=unwind(lambda a,n:sm['.xdata']['data'][a:a+n],resolved[2][1]);pdrows.append((beg,end,uw))
 proofs=[]
 for fn in funcs:
  if fn['name'] not in ('aud_process','aud_process_events'):continue
  rows=[x for x in pdrows if x[0]==fn['value']];assert len(rows)==1;beg,end,uw=rows[0];q=prove(ins,lambda a,n:text[a:a+n],beg,end,uw,probe=not row['linked']);q['export']=fn['name'];proofs.append(q)
  if row['linked']:
   dll=str(pathlib.PurePosixPath(path).with_suffix('.dll'));pr=[x for x in prs if x['path']==dll][0];pp=[x for x in pr['processing'] if x['export']==fn['name']][0];assert(q['total'],q['operations'],q['prolog_hex'])==(pp['total'],pp['operations'],pp['prolog_hex'])
  else:assert q['total']>=4096 and q['probe_call_offsets']==[x['offset'] for x in calls if x['owner']==fn['name']]
 crs.append({'path':path,'sha256':row['sha256'],'listing':dr,'linked':row['linked'],'case':row['case'],'opt':row['opt'],'events':row['events'],'undefined_externals':undefined,'actual_probe_relocations':calls,'processing':proofs,'complete_text_bytes_verified':len(text),'instruction_count':len(ins),'runtime_entries':len(pdrows)})
report={'schema':1,'decision':'C016','reviewer':'/root/c015_review','status':'INDEPENDENT_RAW_PE_COFF_PROCESSING_REVIEW_PASS','execution_record_sha256':H(vp.read_bytes()),'root_machine_report_sha256':H(mp.read_bytes()),'method':'Independent inline standard-library PE32+/COFF/unwind/prologue/all-return reader; no root audit imports, generating tools or DLL loading. Root llvm-objdump listings consumed only after binding every decoded instruction byte to actual PE/COFF sections.','decoder_tool':m['decoder_tool'],'objects':len(crs),'dlls':len(prs),'processing_functions':sum(len(x['processing']) for x in prs),'maximum_accepted_frame':max(p['total'] for x in prs for p in x['processing']),'dll_reports':prs,'object_reports':crs}
assert report['objects']==13 and report['dlls']==11 and report['processing_functions']==17 and report['maximum_accepted_frame']==1240
out=R/'docs/development/C016/evidence/independent-machine.json';assert not out.exists();out.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8');print('PASS',out.relative_to(R),H(out.read_bytes()))
for x in prs:print(x['path'].split('public-literals/')[1],[(p['export'],p['total'],len(p['returns'])) for p in x['processing']],'runtime',x['runtime_entries'])
for x in crs:
 if not x['linked']:print('REJECTED',x['path'],[(p['export'],p['allocation'],p['push_bytes'],p['total']) for p in x['processing']],x['actual_probe_relocations'])
