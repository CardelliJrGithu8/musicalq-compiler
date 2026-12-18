"""C156 finite parser/reader controls. Parser mode never supplies a DLL path."""
from __future__ import annotations
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import types

ROOT=Path(__file__).resolve().parents[1]
SOURCES={'cases':('c156_f03_cases.py','a5f8ef1f8a42670c648a380d019ea2c6d63bc0ed1729bf33ed186575da27f0b6'),
         'reader':('c156_f03_reader.py','adbcc196e88deb6cf1f4845ed06eb0847a90bc10957556c907693963c02795bf')}
LITERAL_SHA='a2baf60e9f155c610f67d02b30b6ec064aff63837736ffc2d76ff5c494410af9'

def need(ok,reason):
    if not ok:raise ValueError('C156 controls: '+reason)

def module(role):
    name,digest=SOURCES[role];path=ROOT/'scripts'/name;raw=path.read_bytes()
    need(hashlib.sha256(raw).hexdigest()==digest,'reviewed '+role+' source identity')
    value=types.ModuleType('c156_control_'+role);value.__file__=str(path)
    exec(compile(raw,str(path),'exec'),value.__dict__)
    return value

def save(path,raw):
    with path.open('xb') as f:f.write(raw)

def record(path,value):save(path,(json.dumps(value,indent=2)+'\n').encode())

def literal_control(reader):
    path=ROOT/'docs/development/C144/f03_literal_rows_01.rs';raw=path.read_bytes()
    need(hashlib.sha256(raw).hexdigest()==LITERAL_SHA,'independent C144 literal identity')
    section=raw.decode().split('pub static F03_ROWS: [F03Row; 11] = [',1)[1].split('\n];',1)[0]
    rows=re.findall(r'F03Row \{ frame: (\d+)u32, controls: \[([^]]+)\], audio: (0x[0-9a-f]+), states: \[([^]]+)\], report: \[([^]]+)\], lease_token: (0x[0-9a-f]+), released: (true|false), retire: (true|false) \}',section)
    need(len(rows)==11,'closed eleven literal rows')
    public=[reader.MAGIC,11,reader.RATE,reader.FINGERPRINT]+[0]*9;eligible=[]
    def words(text):return [int(item.strip(),16) for item in text.split(',')]
    for number,(frame,controls,audio,states,report,token,released,retire) in enumerate(rows):
        need(int(frame)==number,'literal frame order')
        public[6:9]=words(controls);sample=reader.step(public)
        need(sample==int(audio,16) and public[4:6]==words(states) and public[9:13]==words(report),'literal audio/state/three controls/report')
        local=released=='true' and public[9:13]==[3,int(token,16),int(token,16),0] and int(token,16)!=0
        need(local==(retire=='true'),'literal finite eligibility')
        if local:eligible.append(number)
    need(eligible==[2,6,8,10],'official eligibility/stale token three')
    return {'rows':11,'literal_sha256':LITERAL_SHA,'eligible_frames':eligible,'native_execution':False}

def synthetic_stdout(reader,fixture):
    """Self-produced wire model for reader rejection controls, not independent DSP evidence."""
    rows,_=reader.parse_input(fixture)
    banks=[[reader.LEFT]+[reader.POISON]*13+[reader.RIGHT] for _ in range(2)]
    raw=struct.pack('<8s4I',b'C156OUT\0',1,156,len(rows),533)
    for meta,data in rows:
        ident,op,reset,sm,bm,em,n,a1,a2,amount,mode,_,_,bank=meta
        if reset:banks[bank]=data[bank*15:bank*15+15]
        before=banks[0]+banks[1]+data[30:]
        status,after,observer=reader.expected_after(meta,before)
        fields=(ident,op,status,mode,mode,reset,sm,bm,em,n,a1,a2,amount,0,0,0,bank,*observer)
        raw+=struct.pack('<533I',*fields,*before,*after)
        banks=[after[:15],after[15:30]]
    return raw

def stdout_controls(raw):
    _,_,_,count,_=struct.unpack_from('<8s4I',raw)
    records=[struct.unpack_from('<533I',raw,24+i*2132) for i in range(count)]
    positive=next(i for i,row in enumerate(records) if row[17]==0)
    bank=records[positive][16]
    stale=next(i for i,row in enumerate(records) if row[17]==0 and row[20]==0
               and row[277+row[16]*15+10]==3)
    def change(index,word):
        data=bytearray(raw);offset=24+index*2132+word*4
        old=struct.unpack_from('<I',data,offset)[0];struct.pack_into('<I',data,offset,old^1);return bytes(data)
    mutations=[('metadata',0),('status',2),('mxcsr-before',3),('mxcsr-after',4),
               ('read-status',17),('observer-before',18),('observer-after',19),
               ('source-state',277+bank*15+5),('peer-state',277+(1-bank)*15+5),
               ('parameter',277+bank*15+7),('report',277+bank*15+10),
               ('audio',277+31),('guard',277),('observer-tuple',277+243),('unused-audio-tail',277+94)]
    values=[(name,change(positive,word)) for name,word in mutations]
    values.append(('stale-eligibility',change(stale,20)))
    endian=bytearray(raw)
    for offset in range(8,len(endian),4):endian[offset:offset+4]=endian[offset:offset+4][::-1]
    return values+[('wrong-endian',bytes(endian)),('truncated',raw[:-1]),('extra-byte',raw+b'\0')]

def reader_controls(root,args,cases,reader):
    need(bool(args.fixture)==bool(args.stdout),'actual fixture/stdout pair')
    actual=bool(args.fixture)
    if actual:
        fixture=reader.bounded(args.fixture,138264);raw=reader.bounded(args.stdout,272920)
    else:
        fixture=cases.encode(cases.construct()[0]);raw=synthetic_stdout(reader,fixture)
    save(root/'fixture.bin',fixture);save(root/'stdout.bin',raw)
    literal=literal_control(reader);record(root/'literal-control.json',literal)
    accepted=reader.inspect_stdout(raw,fixture);record(root/'accepted.json',accepted)
    results=[]
    for name,mutant in stdout_controls(raw):
        save(root/(name+'.bin'),mutant)
        try:reader.inspect_stdout(mutant,fixture)
        except ValueError as error:row={'name':name,'refused':True,'error':str(error)}
        else:raise ValueError('stdout control accepted: '+name)
        results.append(row);record(root/(name+'.json'),row)
    summary={'schema':'C156-reader-controls-v1','status':'PASSED','controls':results,'literal':literal,
             'basis':'caller-supplied retained capture' if actual else 'self-produced complete wire model',
             'independent_DSP_evidence':False,'native_execution':False,'execution_authority':False,
             'actual_execution_origin_requires_external_job_records':True}
    record(root/'summary.json',summary);print(json.dumps(summary),flush=True)

def parser_controls(root,args,cases,reader):
    need(args.host and args.host_sha256,'host binary/externally bound digest required')
    host=Path(args.host);need(host.is_absolute() and hashlib.sha256(host.read_bytes()).hexdigest()==args.host_sha256,'actual host identity')
    fixture=cases.encode(cases.construct()[0]);results=[]
    for name,raw in [('valid',fixture),*cases.wire_controls(fixture)]:
        folder=root/name;folder.mkdir();path=folder/'fixture.bin';save(path,raw)
        argv=[str(host),'--check-input',str(path.resolve())]
        record(folder/'invocation.json',{'argv':argv,'host_sha256':args.host_sha256,'DSP_execution_possible':False})
        with (folder/'stdout').open('xb') as out,(folder/'stderr').open('xb') as err:
            child=subprocess.run(argv,stdout=out,stderr=err,check=False)
        output=(folder/'stdout').read_bytes();errors=(folder/'stderr').read_bytes()
        row={'name':name,'child_exit_code':child.returncode,'stdout_bytes':len(output),'stderr_bytes':len(errors)}
        record(folder/'result.json',row);results.append(row)
        if name=='valid':need(child.returncode==0 and not errors,'valid parser actual exit/stderr');reader.inspect_check(output,raw)
        else:need(child.returncode==2 and not output and not errors,'expected parser refusal '+name)
    summary={'schema':'C156-actual-parser-controls-v1','status':'PASSED','cases':results,
             'native_DSP_execution':False,'callee_refusal_credit':False,'execution_authority':False}
    record(root/'summary.json',summary);print(json.dumps(summary),flush=True)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('mode',choices=('reader','parser'));parser.add_argument('output_root')
    parser.add_argument('--host');parser.add_argument('--host-sha256');parser.add_argument('--fixture');parser.add_argument('--stdout');args=parser.parse_args()
    root=Path(args.output_root);need(root.is_absolute(),'absolute output root');root.mkdir()
    try:
        cases,reader=module('cases'),module('reader')
        if args.mode=='reader':reader_controls(root,args,cases,reader)
        else:need(not args.fixture and not args.stdout,'parser has no runtime capture');parser_controls(root,args,cases,reader)
    except BaseException as error:
        record(root/'FAILED.json',{'status':'FAILED','error':str(error),'native_execution':False})
        raise
