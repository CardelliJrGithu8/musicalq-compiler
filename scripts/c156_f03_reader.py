"""Complete finite F03 wire/source reader; never loads a library or issues authority."""
from __future__ import annotations
import argparse
import hashlib
import json
from pathlib import Path
import struct

LEFT,RIGHT,POISON=0x13579BDF,0x2468ACE0,0xA5A5A5A5
SIZES=(15,15,66,146,14)
STARTS=(0,15,30,96,242)
MAGIC,FINGERPRINT,RATE=1096107009,0x00DFF015,0x473B8000
DOMAIN={0,0x3F800000,0x40000000,0x40400000,0x40E00000}

def need(ok,reason):
    if not ok:raise ValueError('C156 reader: '+reason)

def parse_input(raw):
    need(type(raw) is bytes and 24<=len(raw)<=138264,'input bound')
    magic,version,profile,count,stride=struct.unpack_from('<8s4I',raw)
    need((magic,version,profile,stride)==(b'C156IN\0\0',1,156,270),'input identity')
    need(1<=count<=128 and len(raw)==24+1080*count,'input count/EOF')
    rows=[];ids=set();seen=set();frames=events=mask=banks=largest=0
    for at in range(count):
        words=struct.unpack_from('<270I',raw,24+1080*at)
        ident,op,reset,sm,bm,em,n,a1,a2,amount,mode,r0,r1,bank=words[:14]
        need(1<=ident<=128 and ident not in ids,'unique id');ids.add(ident)
        need(op<=9 and bank<=1 and reset<=1 and (bank in seen or reset),'operation/bank reset');seen.add(bank)
        need(sm<=2 and bm<=4 and em<=5 and not r0 and not r1,'selectors/reserved')
        need(mode in (0x1F80,0x1FA5,0x7F80,0x9FC0),'caller MXCSR')
        need(op not in (0,7,8) or sm==0,'query state')
        need(op in (0,4,5,7,8,9) or bm==0,'unused buffer')
        need(bm!=3 or op in (4,5,9),'state buffer alias')
        need(bm!=4 or op==9,'event buffer alias')
        if op in (4,9):
            need(n<=64 and (bm!=3 or n<=12),'physical audio extent');frames+=n;largest=max(largest,n)
        if op==9:
            need(amount<=48 or amount==4097,'event count')
            need(amount==4097 or em not in (3,5) or amount<=4,'state/query event extent')
            need(amount==4097 or em!=4 or amount<=21,'audio event extent')
            if amount!=4097:events+=amount
        else:need(em==amount==0,'unused events')
        need(op not in (0,4,5,7,8,9) or a1==a2==0,'unused arguments')
        need(op not in (2,6) or n==a1==a2==0,'lifecycle arguments')
        need(op!=3 or n==0,'setter argument')
        data=list(words[14:])
        for start,size in zip(STARTS,SIZES):need(data[start]==LEFT and data[start+size-1]==RIGHT,'input guards')
        rows.append((words[:14],data));mask|=1<<op;banks|=1<<bank
    return rows,[1,156,count,270,533,frames,events,mask,banks,largest]

def step(public):
    """Literal F03 equations on finite exact nonnegative small-token words only."""
    old_on,old_off,on,off,confirm=public[4:9]
    need(all(w in DOMAIN for w in (old_on,old_off,on,off)) and confirm in (0,0x3F800000),'finite source domain')
    next_on=on if confirm else old_on
    next_off=off if confirm and off==next_on else old_off
    finished=next_on!=0 and next_on==next_off
    public[4:6]=[next_on,next_off]
    public[9:13]=[3 if finished else 1,next_on,next_off,0]
    return 0

def literal_self_check():
    one,two,three,seven=0x3F800000,0x40000000,0x40400000,0x40E00000
    controls=((one,0,one),(one,one,0),(one,one,one),(two,one,one),(two,one,one),
              (two,two,0),(two,two,one),(three,three,0),(three,three,one),(seven,one,one),(seven,seven,one))
    states=((one,0),(one,0),(one,one),(two,one),(two,one),(two,one),(two,two),(two,two),(three,three),(seven,three),(seven,seven))
    flags=(1,1,3,1,1,1,3,3,3,1,3)
    public=[MAGIC,11,RATE,FINGERPRINT]+[0]*9
    eligible=[]
    for frame,control in enumerate(controls):
        public[6:9]=control;need(step(public)==0,'literal zero output')
        need(public[4:6]==list(states[frame]) and public[9:13]==[flags[frame],*states[frame],0],'official 11-row literal')
        if public[9:13]==[3,control[0],control[0],0] and control[0]==control[1]!=0:eligible.append(frame)
    need(eligible==[2,6,8,10],'stale frame seven cannot retire token three')

def expected_after(meta,before):
    _,op,_,sm,bm,em,n,a1,a2,count,_,_,_,bank=meta
    after=list(before);start=15*bank;public=list(before[start+1:start+14])
    status=0;positive=False
    header=public[0]==MAGIC and public[3]==FINGERPRINT and 1<=public[1]<=4096 and 0x45FA0000<=public[2]<=0x483B8000
    placed=sm==0
    query_values={0:[1,48,52,4,3,0,1,4096,0,0,8000,192000],7:[1,16,1,0,1,0],8:[1,20,12,4,4096]}
    if op in query_values:
        values=query_values[op]
        if op==7:status=1 if n!=24 else (3 if bm else 0)
        else:status=1 if n<len(values)*4 or bm else 0
        if not status:after[243:243+len(values)]=values
    elif op==1:
        if not placed or n<52 or not 1<=a1<=4096 or not 0x45FA0000<=a2<=0x483B8000:status=1
        else:public=[MAGIC,a1,a2,FINGERPRINT]+[0]*9
    elif op==5:
        if n!=16:status=1
        elif not placed:status=3
        elif not header:status=1
        elif bm:status=3
        else:after[243:247]=public[9:13]
    elif not placed or not header:status=1
    elif op==2:public[4:6]=[0,0];public[9:13]=[0]*4
    elif op==6:public[0]=0
    elif op==3:
        if a1>=3:status=2
        else:public[6+a1]=a2
    elif op in (4,9):
        records=[]
        if n>public[1]:status=2
        elif op==9:
            if count>4096 or (count and (not n or em in (1,2,3,4))):status=4
            else:
                origin=243 if em==5 else 97
                records=[after[origin+i*3:origin+i*3+3] for i in range(count)]
                if any(len(e)!=3 or e[0]>=n or e[1]>=3 for e in records) or any(a[0]>b[0] for a,b in zip(records,records[1:])):status=4
                if bm==4 and count:status=4
        if not status and n and bm:status=3
        if not status and n:
            at=0
            for frame in range(n):
                while at<len(records) and records[at][0]==frame:
                    _,index,word=records[at];public[6+index]=word;at+=1
                after[31+frame]=step(public)
            positive=True
    else:raise ValueError('unsupported operation')
    if not status:after[start+1:start+14]=public
    observer=(0xFFFFFFFF,0,0,0)
    if positive:
        after[243:247]=public[9:13]
        eligible=int(public[9:13]==[3,public[6],public[6],0] and public[6]==public[7]!=0)
        observer=(0,meta[10],meta[10],eligible)
    return status,after,observer

def inspect_check(raw,input_bytes):
    rows,summary=parse_input(input_bytes)
    need(type(raw) is bytes and len(raw)==48,'check extent')
    need(struct.unpack('<8s10I',raw)==(b'C156CHK\0',*summary),'all check summary words')
    return {'status':'C156_PARSE_SUMMARY_MATCH','calls':len(rows),'native_execution':False}

def inspect_stdout(raw,input_bytes):
    literal_self_check();rows,_=parse_input(input_bytes);count=len(rows)
    need(type(raw) is bytes and len(raw)==24+2132*count and len(raw)<=272920,'stdout exact EOF/bound')
    need(struct.unpack_from('<8s4I',raw)==(b'C156OUT\0',1,156,count,533),'stdout identity')
    banks=[[LEFT]+[POISON]*13+[RIGHT] for _ in range(2)]
    statuses={};eligible=[];positive_calls=frames=0;observations=[]
    for number,(meta,data) in enumerate(rows):
        words=struct.unpack_from('<533I',raw,24+2132*number)
        ident,op,reset,sm,bm,em,n,a1,a2,amount,mode,_,_,bank=meta
        if reset:banks[bank]=data[bank*15:bank*15+15]
        before=banks[0]+banks[1]+data[30:]
        need(list(words[21:277])==before,f'case {ident} complete before/peer/copy')
        status,after,observer=expected_after(meta,before)
        echo=(ident,op,status,mode,mode,reset,sm,bm,em,n,a1,a2,amount,0,0,0,bank,*observer)
        need(words[:21]==echo,f'case {ident} complete metadata/status/MXCSR/observer')
        for index,(actual,want) in enumerate(zip(words[277:],after)):
            need(actual==want,f'case {ident} after word {index}: {actual:08x} != {want:08x}')
        if status:need(after==before,f'case {ident} failure atomicity')
        if op in (4,9) and not n:need(after==before and observer[3]==0,f'case {ident} zero is not progress')
        if observer[0]==0:
            positive_calls+=1;frames+=n
            if observer[3]:eligible.append(ident)
            observations.append({'id':ident,'bank':bank,'frames':n,'states':after[bank*15+5:bank*15+7],
                                 'parameters':after[bank*15+7:bank*15+10],'report':after[bank*15+10:bank*15+14],
                                 'raw_eligible':bool(observer[3])})
        banks=[after[:15],after[15:30]];statuses[str(status)]=statuses.get(str(status),0)+1
    return {'schema':'C156-complete-F03-inspection-v1','status':'C156_COMPLETE_FINITE_WORDS_MATCH',
            'calls':count,'positive_calls':positive_calls,'successful_frames':frames,'statuses':statuses,
            'compared_words':count*533,'raw_eligible_record_ids':eligible,'positive_observations':observations,
            'fixture_sha256':hashlib.sha256(input_bytes).hexdigest(),'stdout_sha256':hashlib.sha256(raw).hexdigest(),
            'raw_abi_conformance_only':True,'allocator_retirement_qualified':False,'execution_authority':False}

def bounded(path,maximum):
    with Path(path).open('rb') as f:raw=f.read(maximum+1)
    need(len(raw)<=maximum,'CLI file cap');return raw

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('fixture');parser.add_argument('stdout');parser.add_argument('--check',action='store_true');args=parser.parse_args()
    fixture=bounded(args.fixture,138264);raw=bounded(args.stdout,48 if args.check else 272920)
    print(json.dumps(inspect_check(raw,fixture) if args.check else inspect_stdout(raw,fixture),indent=2))
