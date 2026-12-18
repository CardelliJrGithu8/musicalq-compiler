"""Independent exact C060 arithmetic expectations in the unchanged C058 wire.

No compiler/Plan/emitter/reference/auditor/old fixture imports. Construction is
modeling only; root may invoke build once after reviewed source admission.
"""
from fractions import Fraction
from hashlib import sha256
from pathlib import Path
import json
import struct

SOURCE_SHA256 = '0c31d3391e52acb40ed6a2c79ed11cf84fa1377e0122bb4ebaeeba29098ed42e'
ORACLE_SHA256 = '5ba57e0fd3fcdec62979ce2b512624f823c79749e1fa4bbfec63cfb81cd828b8'
IN_MAGIC,OUT_MAGIC,CHECK_MAGIC = b'C058IN\0\0',b'C058OUT\0',b'C058CHK\0'
LEFT,RIGHT,POISON = 0x13579bdf,0x2468ace0,0xa5a5a5a5
MAGIC,FINGERPRINT,RATE = 0x41554401,0x00c95cc1,0x473b8000
INITIAL,CONTROLS = (0x3f000000,0xbe800000),(0x3e800000,0x3f000000)
MODES = (0x1f80,0x1fa5,0x7f80,0x9fc0)
ARRAYS = (('state',14),('audio',20),('events',26),('query',14))
FIELDS = ('id','op','reset_state','state_mode','buffer_mode','event_mode',
          'arg0','arg1','arg2','event_count','caller_mxcsr','reserved0','reserved1')
BASE = {'state':0x200004,'audio':0x300004,'events':0x400004,'query':0x500004}
TIMELINE = ((0,0,0x3f000000),(0,0,0x3e800000),(1,0,0x3f000000),
            (2,1,0x3e800000),(3,0,0x3e800000),(4,1,0x3f800000),
            (4,1,0x3f000000),(5,0,0x3f000000))
OUTPUTS = (0x3f400000,0xbe800000,0x3f400000,0x3ea00000,0x3ea00000,0x3e200000)
STATES = ((0,0x3e800000),(0x3f400000,0),(0x3f000000,0x3e400000),
          (0x3ee00000,0x3e000000),(0x3ec00000,0x3e600000),(0x3f380000,0x3e400000))
PARAMETERS = ((0x3e800000,0x3f000000),(0x3f000000,0x3f000000),(0x3f000000,0x3e800000),
              (0x3e800000,0x3e800000),(0x3e800000,0x3f000000),(0x3f000000,0x3f000000))
REPORTS = ((1,0x3f000000,0xbe800000,0),(3,0,0x3e800000,0),(3,0x3f400000,0,0),
           (1,0x3f000000,0x3e400000,0),(1,0x3ee00000,0x3e000000,0),(3,0x3ec00000,0x3e600000,0))
PARTITIONS = (0,1,0,2,0,1,2,0)
EXPECTED_CALLS,REQUESTED_FRAMES,SUCCESSFUL_FRAMES,DECLARED_EVENTS = 64,57,40,50
EXPECTED_STATUSES = {'0':48,'1':4,'2':1,'3':3,'4':8}
EXPECTED_OPS = {'0':1,'1':9,'2':2,'3':9,'4':10,'5':6,'6':1,'7':1,'8':1,'9':24}


def need(ok,reason):
    if not ok:
        raise ValueError('C062 independent fixture: '+reason)


def _number(raw):
    need(type(raw) is int and 0 <= raw <= 0xffffffff,'raw u32')
    if raw == 0:
        return Fraction(0)
    exponent = raw >> 23 & 255
    need(0 < exponent < 255,'oracle input must be finite normal or positive zero')
    magnitude = Fraction((1 << 23) | (raw & 0x7fffff))*Fraction(2)**(exponent-150)
    return -magnitude if raw >> 31 else magnitude


def _word(value):
    value = Fraction(value)
    if not value:
        return 0
    sign = 0x80000000 if value < 0 else 0
    n,d = abs(value.numerator),value.denominator
    need(d & (d-1) == 0,'dyadic result')
    power = d.bit_length()-1
    while n & 1 == 0:
        n >>= 1
        power -= 1
    bits = n.bit_length()
    exponent = bits-1-power
    need(-126 <= exponent <= 127 and bits <= 24,'exact normal binary32 result without rounding')
    significand = n << (24-bits)
    return sign | ((exponent+127) << 23) | (significand & 0x7fffff)


def _tick(state,frame,applied):
    incoming = state[4:6]
    left,right,on,off = map(_number,incoming+state[6:8])
    need(not ((left == 0 and off < 0) or (off == 0 and left < 0)),
         'negative-zero multiplication outside oracle domain')
    next_left,next_right = _word(right+on),_word(left*off)
    output = _word(left-right)
    report = [1 | (2 if _number(next_left) >= Fraction(1,2) else 0),*incoming,0]
    state[4:6] = [next_left,next_right]
    state[8:12] = report
    return {'frame':frame,'audio':output,'state':state[4:6],
            'parameters':state[6:8],'report':report[:],'applied_events':[list(e) for e in applied]}


def _guarded(count):
    return [LEFT]+[POISON]*(count-2)+[RIGHT]


def _flatten(data):
    return [word for name,_ in ARRAYS for word in data[name]]


def _placed(pointer):
    return pointer >= 65536 and pointer % 4 == 0


def _overlap(a,size,b,other):
    return a < b+other and b < a+size


def _storage(data,pointer,count):
    for name,size in ARRAYS:
        offset = pointer-BASE[name]
        if offset >= 0 and offset % 4 == 0 and offset//4+count <= size-2:
            return data[name],1+offset//4
    raise ValueError('C062 oracle access outside bounded interiors')


def _put(data,pointer,values):
    target,at = _storage(data,pointer,len(values))
    target[at:at+len(values)] = values


def _prepared(state):
    return (state[0] == MAGIC and state[3] == FINGERPRINT and
            1 <= state[1] <= 4096 and 0x45fa0000 <= state[2] <= 0x483b8000)


def _model_call(item,data):
    op,a,b,c = (item[name] for name in ('op','arg0','arg1','arg2'))
    sm,bm,em = (item[name] for name in ('state_mode','buffer_mode','event_mode'))
    sp = 0 if sm == 1 else BASE['state']+(sm == 2)
    normal = BASE['audio' if op in (4,9) else 'query']
    bp = 0 if bm == 1 else normal+1 if bm == 2 else BASE['state'] if bm == 3 else BASE['events'] if bm == 4 else normal
    ep = 0 if em == 1 else BASE['events']+1 if em == 2 else BASE['state'] if em == 3 else BASE['audio'] if em == 4 else BASE['query'] if em == 5 else BASE['events']
    state,traces = data['state'][1:-1],[]
    if op in (0,7,8):
        if op == 7:
            if a != 24:
                return 1,traces
            if not _placed(bp):
                return 3,traces
            values = [1,16,1,0,1,0]
        else:
            if not _placed(bp) or a < (48 if op == 0 else 20):
                return 1,traces
            values = [1,48,48,4,2,0,1,4096,0,0,8000,192000] if op == 0 else [1,20,12,4,4096]
        _put(data,bp,values)
        return 0,traces
    if op == 1:
        if not _placed(sp) or a < 48 or not 1 <= b <= 4096 or not 0x45fa0000 <= c <= 0x483b8000:
            return 1,traces
        data['state'][1:-1] = [MAGIC,b,c,FINGERPRINT,*INITIAL,*CONTROLS,0,0,0,0]
        return 0,traces
    if op == 5:
        if a != 16:
            return 1,traces
        if not _placed(sp):
            return 3,traces
        if not _prepared(state):
            return 1,traces
        if not _placed(bp) or _overlap(bp,16,sp,48):
            return 3,traces
        _put(data,bp,state[8:12])
        return 0,traces
    if not _placed(sp) or not _prepared(state):
        return 1,traces
    if op == 2:
        state[4:6],state[8:12] = list(INITIAL),[0]*4
    elif op == 6:
        state[0] = 0
    elif op == 3:
        if b >= 2:
            return 2,traces
        # Raw setter acceptance is not restricted by the arithmetic oracle.
        state[6+b] = c
    else:
        if a > 4096 or a > state[1]:
            return 2,traces
        events = []
        if op == 9:
            count = item['event_count']
            if count > 4096:
                return 4,traces
            if count:
                if not a or not _placed(ep) or _overlap(ep,count*12,sp,48) or _overlap(ep,count*12,bp,a*4):
                    return 4,traces
                source,at = _storage(data,ep,count*3)
                events = [source[at+3*i:at+3*i+3] for i in range(count)]
                previous = 0
                for frame,index,_ in events:
                    if frame >= a or frame < previous or index >= 2:
                        return 4,traces
                    previous = frame
        if not a:
            return 0,traces
        if not _placed(bp) or _overlap(bp,a*4,sp,48):
            return 3,traces
        cursor = 0
        for frame in range(a):
            begin = cursor
            while cursor < len(events) and events[cursor][0] == frame:
                _,index,value = events[cursor]
                state[6+index] = value
                cursor += 1
            trace = _tick(state,frame,events[begin:cursor])
            _put(data,bp+4*frame,[trace['audio']])
            traces.append(trace)
    data['state'][1:-1] = state
    return 0,traces


def _model_records(records):
    expected,carried = [],None
    for item in records:
        data = {name:list(item['data'][name]) for name,_ in ARRAYS}
        if not item['reset_state']:
            need(carried is not None,'first state must be reset')
            data['state'] = carried[:]
        before = _flatten(data)
        status,traces = _model_call(item,data)
        carried = data['state'][:]
        header = [item['id'],item['op'],status,item['caller_mxcsr'],item['caller_mxcsr'],
                  item['reset_state'],item['state_mode'],item['buffer_mode'],item['event_mode'],
                  item['arg0'],item['arg1'],item['arg2'],item['event_count'],0,0,0]
        words = header+before+_flatten(data)
        need(len(words) == 164,'exact expected output record')
        if status:
            need(before == _flatten(data) and not traces,'every rejected call preserves all arrays')
        expected.append({'id':item['id'],'status':status,'words':words,'model_frame_traces':traces})
    return expected


def _literal(traces,offset):
    for index,frame in enumerate(traces,offset):
        need((frame['audio'],tuple(frame['state']),tuple(frame['parameters']),tuple(frame['report'])) ==
             (OUTPUTS[index],STATES[index],PARAMETERS[index],REPORTS[index]),'frozen C060 literal frame '+str(index))


def construct():
    records,labels,groups = [],[],{}
    def add(label,op,args=(0,0,0),events=(),count=None,sm=0,bm=0,em=0,mode=MODES[0]):
        data = {name:_guarded(size) for name,size in ARRAYS}
        flat_events = [v for event in events for v in event]
        need(len(flat_events) <= 24,'bounded physical event records')
        data['events'][1:1+len(flat_events)] = flat_events
        item = dict(zip(FIELDS,[len(records)+1,op,int(not records),sm,bm,em,*args,
                               len(events) if count is None else count,mode,0,0]))
        item['data'] = data
        need(0 <= item['event_count'] <= 8 or item['event_count'] == 4097,'host count bound')
        need(op not in (4,9) or 0 <= args[0] <= 18,'host frame bound')
        need(mode in MODES and 0 <= sm <= 2 and 0 <= bm <= 4 and 0 <= em <= 5,'host selectors/mode')
        need(all(type(v) is int and 0 <= v <= 0xffffffff for v in [item[n] for n in FIELDS]+_flatten(data)),'raw u32 record fields')
        records.append(item)
        labels.append(label)
        return len(records)-1
    def prepare(label,mode=MODES[0],capacity=18):
        return add(label,1,(48,capacity,RATE),mode=mode)
    add('query descriptor',0,(48,0,0))
    add('query event ABI',8,(20,0,0))
    add('completion info',7,(24,0,0))
    prepare('prepare whole')
    groups['whole'] = add('whole six-frame eight-event timeline',9,(6,0,0),TIMELINE)
    add('read whole last completion',5,(16,0,0))
    prepare('prepare mixed partitions')
    offset,parts = 0,[]
    for index,length in enumerate(PARTITIONS):
        events = [(f-offset,p,v) for f,p,v in TIMELINE if offset <= f < offset+length]
        parts.append((add('partition '+str(index),9,(length,0,0),events),offset))
        offset += length
    groups['partitions'] = parts
    add('read partition last completion',5,(16,0,0))
    prepare('prepare ordinary setter timeline')
    ordinary = []
    for frame in range(6):
        for at,index,value in TIMELINE:
            if at == frame:
                add('setter before frame '+str(frame)+' parameter '+str(index)+' word '+hex(value),3,(0,index,value))
        ordinary.append(add('ordinary timeline frame '+str(frame),4,(1,0,0)))
    groups['ordinary'] = ordinary
    add('read ordinary last completion',5,(16,0,0))
    mode_calls = []
    for mode in MODES[1:]:
        prepare('prepare caller mode '+hex(mode),mode)
        mode_calls.append(add('whole caller mode '+hex(mode),9,(6,0,0),TIMELINE,mode=mode))
    groups['modes'] = mode_calls
    prepare('prepare ordinary empty comparison')
    groups['empty_ordinary'] = add('ordinary empty comparison two frames',4,(2,0,0))
    prepare('prepare event empty comparison')
    groups['empty_events'] = add('events empty comparison two frames',9,(2,0,0))
    add('ordinary zero ignores null audio',4,bm=1)
    add('events zero ignores null audio and list',9,bm=1,em=1)
    add('invalid final offset equals requested frames',9,(3,0,0),((0,0,0x3f000000),(3,1,0x3f000000)))
    add('invalid descending final event',9,(3,0,0),((1,0,0x3f000000),(0,1,0x3f000000)))
    add('invalid final parameter index',9,(3,0,0),((0,0,0x3f000000),(2,2,0x3f000000)))
    add('count4097 sentinel rejects before list access',9,(1,0,0),count=4097)
    add('event output aliases state after empty preflight',9,(1,0,0),bm=3,em=1)
    add('event list aliases state',9,(1,0,0),((0,0,0x3e800000),),em=3)
    add('event list aliases audio',9,(1,0,0),((0,0,0x3e800000),),bm=4)
    add('event list is unaligned',9,(1,0,0),((0,0,0x3e800000),),em=2)
    add('ordinary output aliases state',4,(1,0,0),bm=3)
    add('completion read aliases state',5,(16,0,0),bm=3)
    add('setter third parameter index',3,(0,2,0x3e800000))
    add('event call null state',9,(1,0,0),sm=1)
    add('zero frame call has nonempty list',9,events=((0,0,0x3e800000),))
    groups['reset'] = add('reset restores initial states and clears last report',2)
    add('read cleared completion',5,(16,0,0))
    add('release invalidates only magic',6)
    add('ordinary call after release',4,(1,0,0))
    add('completion read after release',5,(16,0,0))
    add('reset after release',2)
    add('reprepare released instance at capacity one',1,(48,1,RATE),mode=MODES[-1])
    need(len(records) == EXPECTED_CALLS and len(set(labels)) == len(labels),'source-declared unique request count')
    expected = _model_records(records)
    _literal(expected[groups['whole']]['model_frame_traces'],0)
    partition_audio = []
    for index,offset in parts:
        traces = expected[index]['model_frame_traces']
        _literal(traces,offset)
        partition_audio += [f['audio'] for f in traces]
        boundary = offset+len(traces)
        need(expected[index]['words'][99:103] == ([0]*4 if not boundary else list(REPORTS[boundary-1])),
             'partition last report preserved across zero blocks')
    need(tuple(partition_audio) == OUTPUTS,'concatenated partition audio')
    for frame,index in enumerate(ordinary):
        _literal(expected[index]['model_frame_traces'],frame)
    for index in mode_calls:
        _literal(expected[index]['model_frame_traces'],0)
    whole_state = expected[groups['whole']]['words'][90:104]
    need(expected[parts[-1][0]]['words'][90:104] == whole_state and
         expected[ordinary[-1]]['words'][90:104] == whole_state,'whole/partition/ordinary complete final state equivalence')
    need(expected[groups['empty_ordinary']]['words'][90:124] == expected[groups['empty_events']]['words'][90:124],
         'ordinary/empty-events complete state and audio equivalence')
    requested = sum(r['arg0'] for r in records if r['op'] in (4,9))
    events = sum(r['event_count'] for r in records if r['op'] == 9 and r['event_count'] != 4097)
    successful = sum(len(e['model_frame_traces']) for e in expected)
    statuses,ops = {},{}
    for item,wanted in zip(records,expected):
        key = str(wanted['status']);statuses[key] = statuses.get(key,0)+1
        key = str(item['op']);ops[key] = ops.get(key,0)+1
    need((requested,successful,events) == (REQUESTED_FRAMES,SUCCESSFUL_FRAMES,DECLARED_EVENTS),'source-declared frame/event totals')
    need(statuses == EXPECTED_STATUSES and ops == EXPECTED_OPS,'source-declared status/operation inventory')
    raw = encode_input(records)
    return {'schema':'C058-event-fixture-v1','wire_schema':'C058-wire-v1','profile_id':0,
            'semantic_profile':'C062-EventDyadicCompletion-exact-normal-positive-zero',
            'source_sha256':SOURCE_SHA256,'independent_C060_oracle_sha256':ORACLE_SHA256,
            'fingerprint':FINGERPRINT,'input_records':records,'expected_records':expected,'case_labels':labels,
            'expected_calls':len(records),'requested_frames':requested,'expected_frames':successful,
            'declared_events_excluding_sentinel':events,'expected_check_words':[1,0,len(records),87,164,requested,events,1023],
            'input_sha256':sha256(raw).hexdigest(),'input_bytes':len(raw),'expected_stdout_bytes':24+656*len(records),
            'statuses':statuses,'operation_counts':ops,'caller_modes':list(MODES),
            'native_execution':False,'runtime_evidence':False,'model_only':True,
            'limits':'Finite exact arithmetic model and literal expectations; no native execution origin or image authority.'}


def encode_input(records):
    need(1 <= len(records) <= 64,'input call bound')
    raw = struct.pack('<8s4I',IN_MAGIC,1,0,len(records),87)
    for item in records:
        values = [item[n] for n in FIELDS]+_flatten(item['data'])
        need(len(values) == 87,'exact input record')
        raw += struct.pack('<87I',*values)
    return raw


def expected_stdout(fixture):
    return struct.pack('<8s4I',OUT_MAGIC,1,0,fixture['expected_calls'],164)+b''.join(
        struct.pack('<164I',*record['words']) for record in fixture['expected_records'])


def build(destination):
    """Create one fresh exclusive package. Root must retain partial failures."""
    fixture = construct()
    raw,output = encode_input(fixture['input_records']),expected_stdout(fixture)
    check = struct.pack('<8s8I',CHECK_MAGIC,*fixture['expected_check_words'])
    need(len(raw) == 22296 and len(output) == 42008 and len(check) == 40,'source-declared package extents')
    directory = Path(destination).absolute()
    directory.mkdir(parents=True,exist_ok=False)
    payloads = {'cases.json':(json.dumps(fixture,indent=2)+'\n').encode('utf-8'),
                'event-arithmetic.bin':raw,'expected-stdout.bin':output,'expected-check.bin':check}
    paths,hashes = {},{}
    for name,data in payloads.items():
        path = directory/name
        with path.open('xb') as target:
            target.write(data)
        paths[name] = str(path)
        hashes[name] = sha256(data).hexdigest()
    return {'schema':'C062-numeric-fixture-package-v1','directory':str(directory),'paths':paths,'sha256':hashes,
            'calls':EXPECTED_CALLS,'requested_frames':REQUESTED_FRAMES,'successful_frames':SUCCESSFUL_FRAMES,
            'declared_events_excluding_sentinel':DECLARED_EVENTS,'input_bytes':len(raw),'stdout_bytes':len(output),
            'check_bytes':len(check),'expected_check_words':fixture['expected_check_words'],
            'statuses':fixture['statuses'],'operation_counts':fixture['operation_counts'],
            'native_execution':False,'runtime_evidence':False}


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination',type=Path)
    args = parser.parse_args()
    print(json.dumps(build(args.destination),indent=2))
