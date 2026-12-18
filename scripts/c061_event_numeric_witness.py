"""C061 independent finite EventDyadicCompletion witness and changed COFFs.

This module has no compiler, Plan, encoder, oracle-module, or auditor imports.
The six-frame expected words below are authoritative literal inputs. The
supplementary Fraction model only accepts exactly representable normal f32/+0.
Nothing here loads or executes an image; the caller supplies a raw interpreter.
"""
from fractions import Fraction
from hashlib import sha256
import json

SOURCE_SHA256 = '0c31d3391e52acb40ed6a2c79ed11cf84fa1377e0122bb4ebaeeba29098ed42e'
FINGERPRINT, MAGIC, FP_MODE = 0x00c95cc1, 0x41554401, 0x9fc0
MASK64, ADDRESS_LIMIT, POISON = (1 << 64)-1, 1 << 47, 0xa5a5a5a5
INITIAL = (0x3f000000, 0xbe800000)
PARAMETERS = (0x3e800000, 0x3f000000)
TIMELINE = ((0,0,0x3f000000),(0,0,0x3e800000),(1,0,0x3f000000),
            (2,1,0x3e800000),(3,0,0x3e800000),(4,1,0x3f800000),
            (4,1,0x3f000000),(5,0,0x3f000000))
OUTPUTS = (0x3f400000,0xbe800000,0x3f400000,0x3ea00000,0x3ea00000,0x3e200000)
STATES = ((0,0x3e800000),(0x3f400000,0),(0x3f000000,0x3e400000),
          (0x3ee00000,0x3e000000),(0x3ec00000,0x3e600000),(0x3f380000,0x3e400000))
PARAMS = ((0x3e800000,0x3f000000),(0x3f000000,0x3f000000),(0x3f000000,0x3e800000),
          (0x3e800000,0x3e800000),(0x3e800000,0x3f000000),(0x3f000000,0x3f000000))
REPORTS = ((1,0x3f000000,0xbe800000,0),(3,0,0x3e800000,0),(3,0x3f400000,0,0),
           (1,0x3f000000,0x3e400000,0),(1,0x3ee00000,0x3e000000,0),(3,0x3ec00000,0x3e600000,0))
PARTITIONS = (0,1,0,2,0,1,2,0)
CALLER_MODES = (0x1f80,0x1fbf,0x3fbf,0x7fc0,0xffff)


def need(condition, message):
    if not condition:
        raise ValueError('C061 finite witness: '+message)


def number(word):
    """Decode only +0 or finite normal f32; never invent ABI refusals."""
    need(isinstance(word,int) and 0 <= word <= 0xffffffff, 'raw word domain')
    if word == 0:
        return Fraction(0)
    exponent = (word >> 23) & 255
    need(0 < exponent < 255, 'model domain excludes signed zero/subnormal/nonfinite')
    significand = (1 << 23) | (word & 0x7fffff)
    value = Fraction(significand) * Fraction(2) ** (exponent-150)
    return -value if word >> 31 else value


def word(value):
    """Encode exact normal f32/+0 using integers, refusing any rounding."""
    value = Fraction(value)
    if value == 0:
        return 0
    sign = 0x80000000 if value < 0 else 0
    value = abs(value)
    n,d = value.numerator,value.denominator
    need(d & (d-1) == 0, 'model result is dyadic')
    bits = n.bit_length()
    exponent = bits-1-(d.bit_length()-1)
    need(-126 <= exponent <= 127, 'model result normal range')
    shift = 24-bits
    if shift < 0:
        need(n % (1 << -shift) == 0, 'model result requires rounding')
        significand = n >> -shift
    else:
        significand = n << shift
    need(1 << 23 <= significand < 1 << 24, 'normalized exact significand')
    return sign | ((exponent+127) << 23) | (significand-(1 << 23))


def tick(incoming, parameters):
    left,right = map(number,incoming)
    on,off = map(number,parameters)
    need(not ((left == 0 and off < 0) or (off == 0 and left < 0)),
         'model excludes negative-zero multiplication')
    next_left,next_right = word(right+on),word(left*off)
    output = word(left-right)
    finished = int(number(next_left) >= Fraction(1,2))
    scratch = list(incoming)+list(parameters)+[next_left,next_right,0x3f000000,finished,output]
    report = [1 | (finished << 1),incoming[0],incoming[1],0]
    arithmetic = [('addss',incoming[1],parameters[0],next_left),
                  ('mulss',incoming[0],parameters[1],next_right),
                  ('cmpless',0x3f000000,next_left,0xffffffff if finished else 0),
                  ('subss',incoming[0],incoming[1],output)]
    return [next_left,next_right],report,output,scratch,arithmetic


def run(machine):
    """Check one supplied closed raw machine, returning finite modeled evidence."""
    S,O,Q,R,E = machine.STATE,machine.OUTPUT,machine.QUERY,machine.REPORT,machine.EVENTS
    assertions,frames,publications = 0,0,0
    cases,literal_machine_frames = [],[]
    def check(ok,label):
        nonlocal assertions
        need(ok,label)
        assertions += 1
    def state():
        return machine.words(S,12)
    def external(events):
        return [e for e in events if e[0] == 'write' and e[6] not in ('stack','caller')]
    def compact(events):
        return [(e[2],e[3],e[4]) for e in events]
    domain_refusals = [
        ('negative zero input',lambda: number(0x80000000)),
        ('positive subnormal input',lambda: number(1)),
        ('negative subnormal input',lambda: number(0x80000001)),
        ('positive infinity input',lambda: number(0x7f800000)),
        ('quiet NaN input',lambda: number(0x7fc12345)),
        ('signaling NaN input',lambda: number(0x7f812345)),
        ('subnormal result',lambda: word(Fraction(1,1 << 149))),
        ('inexact result',lambda: word(Fraction((1 << 24)+1,1 << 24))),
        ('negative zero product left',lambda: tick((0,0),(0x3e800000,0xbf000000))),
        ('negative zero product right',lambda: tick((0xbf000000,0),(0x3e800000,0))),
    ]
    for label,operation in domain_refusals:
        refused = False
        try:
            operation()
        except ValueError:
            refused = True
        check(refused,'model-only domain refusal '+label)
    def invoke(label,name,expected,*args,no_reads=False,no_event_reads=False,writes=None,**kwargs):
        before = machine.external_bytes()
        result = machine.call(name,*args,**kwargs)
        check(result == expected,label+' status')
        seen = external(machine.events)
        if expected:
            check(not seen and machine.external_bytes() == before,label+' rejected call has no external stores')
            check(not machine.frame_marks and not machine.mode_events,label+' rejected call bypasses DAG/FP')
        if no_reads:
            check(not [e for e in machine.events if e[0] == 'read' and e[6] not in ('stack','caller')],
                  label+' bad placement rejected before external dereference')
        if no_event_reads:
            check(not [e for e in machine.events if e[0] == 'read' and E <= e[2] < E+49152],
                  label+' event count rejected before any event-list read')
        if writes is not None:
            check(compact(seen) == writes,label+' exact external writes')
        if name == 'aud_process_events':
            incoming = [e for e in machine.events if e[0] == 'read' and e[6] == 'caller']
            check(compact(incoming) == [(machine.STACK+40,8,kwargs.get('event_pointer',0) & MASK64),
                                        (machine.STACK+48,4,kwargs.get('event_count',0) & 0xffffffff)],
                  label+' exact two declared caller argument reads')
        cases.append({'label':label,'function':name,'status':result,'caller_mxcsr':machine.entry_mxcsr,
                      'interpreted_frames':len(machine.frame_marks),'external_stores':len(seen),
                      'trace_sha256':sha256(json.dumps(machine.events,separators=(',',':')).encode()).hexdigest()})
    def prepare(capacity=64,rate=0x473b8000):
        expected = [MAGIC,capacity,rate,FINGERPRINT]+list(INITIAL)+list(PARAMETERS)+[0]*4
        invoke('prepare '+str(capacity)+' '+hex(rate),'aud_prepare',0,S,48,r9=capacity,xmm2=rate,
               writes=[(S+4*i,4,v) for i,v in enumerate(expected)])
        check(state() == expected,'literal complete prepared instance')
    def setter(index,value):
        previous = state()
        invoke('set parameter '+str(index)+' '+hex(value),'aud_set_param',0,S,index,xmm2=value,
               writes=[(S+24+4*index,4,value)])
        previous[6+index] = value
        check(state() == previous,'setter preserves states and last report')
    def process(label,length,events=None,pointer=None,literals=None,retain_literal=False):
        nonlocal frames,publications
        event_call = events is not None
        events = list(events or [])
        pointer = E if pointer is None else pointer
        if events:
            machine.put_words(pointer,[v for row in events for v in row])
        previous = state()
        machine.put_words(O,[POISON]*64)
        kwargs = {'event_pointer':pointer,'event_count':len(events)} if event_call else {}
        invoke(label,'aud_process_events' if event_call else 'aud_process',0,S,0,O,length,**kwargs)
        trace = machine.events
        check(len(machine.frame_marks) == length and len(machine.frame_steps) == length,label+' exact DAG evaluation count')
        if not length:
            check(not external(trace) and not machine.mode_events and not machine.arithmetic_events,
                  label+' zero has no stores/FP/arithmetic')
            check(state() == previous and machine.words(O,64) == [POISON]*64,label+' zero retains complete storage')
            return state(),[]
        context = machine.STACK-(184 if event_call else 152)+(96 if event_call else 64)
        params,incoming = list(previous[6:8]),list(previous[4:6])
        outputs,expected_public = [],[]
        cursor,preceding_output = 0,-1
        first_save = machine.mode_events[0][1] if machine.mode_events else -1
        payload_reads = {}
        for i,e in enumerate(trace):
            if e[0] == 'read' and pointer <= e[2] < pointer+12*len(events) and (e[2]-pointer) % 12 == 8:
                payload_reads.setdefault(e[2],[]).append((i,e))
        if event_call:
            preflight = [e for e in trace if e[0] == 'read' and pointer <= e[2] < pointer+12*len(events)
                         and e[5] < first_save]
            check(compact(preflight) == [item for i,row in enumerate(events) for item in
                  ((pointer+12*i,4,row[0]),(pointer+12*i+4,4,row[1]))],
                  label+' all offsets/indexes validated before first FP save')
        for frame,start in enumerate(machine.frame_marks):
            applied = []
            while cursor < len(events) and events[cursor][0] == frame:
                _,index,value = events[cursor]
                params[index] = value
                applied.append((S+24+4*index,4,value))
                payload = payload_reads.get(pointer+12*cursor+8,[])
                check(len(payload) == 1 and preceding_output < payload[0][0] < start and payload[0][1][3:5] == (4,value),
                      label+' payload read once before corresponding tick')
                cursor += 1
            check(compact([e for e in trace[preceding_output+1:start] if e[0] == 'write' and e[6] == 'state']) == applied,
                  label+' ordered same-frame event stores precede tick')
            expected_public += applied
            next_state,report,output,scratch,arithmetic = tick(incoming,params)
            if literals is not None:
                wanted_state,wanted_params,wanted_report,wanted_output = literals[frame]
                check((tuple(next_state),tuple(params),tuple(report),output) ==
                      (wanted_state,wanted_params,wanted_report,wanted_output),label+' independent model agrees with literal frame '+str(frame))
                next_state,report,output = list(wanted_state),list(wanted_report),wanted_output
            end = next((i for i in range(start,len(trace)) if trace[i][0] == 'write' and trace[i][2] == O+4*frame),None)
            check(end is not None,label+' frame reaches one output')
            body = trace[start:end+1]
            check(compact([e for e in body if e[0] == 'read' and e[6] == 'state']) ==
                  [(S+24,4,params[0]),(S+28,4,params[1])],label+' both volatile parameters reread every tick')
            check(compact([e for e in body if e[0] == 'write' and context+8 <= e[2] < context+44]) ==
                  [(context+8+4*i,4,v) for i,v in enumerate(scratch)],label+' all nine evaluated DAG words')
            actual_arithmetic = [(e[0],e[3],e[4],e[5]) for e in machine.arithmetic_events
                                 if machine.frame_steps[frame] <= e[2] <= body[-1][5]]
            check(actual_arithmetic == arithmetic,label+' exact ordered SSE operands/results')
            captures = [(i,e) for i,e in enumerate(body) if e[0] == 'write' and context+52 <= e[2] < context+68]
            commits = [(i,e) for i,e in enumerate(body) if e[0] == 'write' and context <= e[2] < context+8]
            check(compact([e for _,e in captures]) == [(context+52+4*i,4,v) for i,v in enumerate(report)],
                  label+' four ordered incoming-state completion captures')
            check(compact([e for _,e in commits]) == [(context,4,next_state[0]),(context+4,4,next_state[1])],
                  label+' both simultaneous deferred state results')
            check(max(i for i,_ in captures) < min(i for i,_ in commits) and max(i for i,_ in commits) < len(body)-1,
                  label+' capture then commits then audio')
            check(body[-1][3:5] == (4,output) and all(e[7] == FP_MODE for e in body),label+' exact audio in configured FP scope')
            if retain_literal:
                # Preserve actual raw-machine event values, not the independent
                # expected arrays or tick() outputs. Per-frame private commit
                # is observable here; public states are only published at end.
                literal_machine_frames.append({
                    'frame':frame,'audio_word':body[-1][4],
                    'private_committed_state_words':[e[4] for _,e in commits],
                    'public_parameter_read_words':[e[4] for e in body if e[0] == 'read' and e[6] == 'state'],
                    'private_report_capture_words':[e[4] for _,e in captures],
                    'dag_words':[e[4] for e in body if e[0] == 'write' and context+8 <= e[2] < context+44],
                    'arithmetic_events':[list(e) for e in machine.arithmetic_events
                                         if machine.frame_steps[frame] <= e[2] <= body[-1][5]],
                    'frame_entry_step':machine.frame_steps[frame],'audio_store_step':body[-1][5],
                })
            incoming = next_state
            outputs.append(output)
            preceding_output = end
            frames += 1
        check(cursor == len(events),label+' every supplied event consumed')
        expected_public += [(S+16,4,incoming[0]),(S+20,4,incoming[1])]
        expected_public += [(S+32+4*i,4,v) for i,v in enumerate(report)]
        writes = external(trace)
        check(compact([e for e in writes if e[6] == 'state']) == expected_public,label+' exact parameters then states then report publication')
        check(compact([e for e in writes if e[6] == 'output']) == [(O+4*i,4,v) for i,v in enumerate(outputs)],label+' exact full audio extent')
        check(all(e[6] in ('state','output') for e in writes),label+' no event/query/report/canary writes')
        check([e[0] for e in machine.mode_events] == ['save','load','load'] and
              [e[3] for e in machine.mode_events] == [machine.entry_mxcsr,FP_MODE,machine.entry_mxcsr],
              label+' complete save/configure/caller restore sequence')
        publication = [e for e in writes if e[6] == 'state' and e[2] not in (S+24,S+28)]
        check(trace[preceding_output][5] < machine.mode_events[-1][1] < publication[0][5] and
              all(e[7] == machine.entry_mxcsr for e in publication),label+' audio then caller FP restore then successful publication')
        check(state() == previous[:4]+incoming+params+report,label+' complete final state/parameter/report words')
        check(machine.words(O,64) == outputs+[POISON]*(64-length),label+' exact audio and untouched output tail')
        publications += 1
        return state(),outputs

    invoke('query descriptor','aud_query',0,Q,48,writes=[(Q+4*i,4,v) for i,v in enumerate([1,48,48,4,2,0,1,4096,0,0,8000,192000])])
    invoke('query event ABI','aud_query_events',0,Q,20,writes=[(Q+4*i,4,v) for i,v in enumerate([1,20,12,4,4096])])
    invoke('completion info','aud_completion_info_v1',0,R,24,writes=[(R+4*i,4,v) for i,v in enumerate([1,16,1,0,1,0])])
    prepare()
    literals = tuple(zip(STATES,PARAMS,REPORTS,OUTPUTS))
    whole,whole_audio = process('literal six-frame eight-event timeline',6,TIMELINE,literals=literals,retain_literal=True)
    check(len(literal_machine_frames) == 6,'retain exactly six actual literal-frame observations')
    check(tuple(whole_audio) == OUTPUTS and whole[4:] == list(STATES[-1]+PARAMS[-1]+REPORTS[-1]),'authoritative whole literal result')
    invoke('read last completion','aud_completion_read_v1',0,S,R,16,writes=[(R+4*i,4,v) for i,v in enumerate(REPORTS[-1])])
    check(machine.words(R,4) == list(REPORTS[-1]),'completion reader exact four report words')
    prepare()
    offset,partition_audio = 0,[]
    for index,length in enumerate(PARTITIONS):
        rebased = [(f-offset,p,v) for f,p,v in TIMELINE if offset <= f < offset+length]
        _,audio = process('rebased partition '+str(index),length,rebased,literals=literals[offset:offset+length])
        partition_audio += audio
        check(state()[8:] == ([0]*4 if offset+length == 0 else list(REPORTS[offset+length-1])),
              'partition retains last successful report including zeros')
        offset += length
    check(offset == 6 and state() == whole and partition_audio == whole_audio,'whole versus mixed/zero partition equivalence')
    prepare()
    setter_audio = []
    for frame in range(6):
        for f,p,v in TIMELINE:
            if f == frame:
                setter(p,v)
        _,audio = process('ordinary setter timeline frame '+str(frame),1,literals=literals[frame:frame+1])
        setter_audio += audio
    check(state() == whole and setter_audio == whole_audio,'ordinary setter schedule equals direct event result')
    for mode in CALLER_MODES:
        machine.entry_mxcsr = mode
        prepare()
        process('complete caller mode '+hex(mode),6,TIMELINE,literals=literals)
        process('zero caller mode '+hex(mode),0,[])
    machine.entry_mxcsr = 0x1f80

    # Rejections are deliberately before the expensive positive bound checks.
    invalid = [
        ('query null','aud_query',1,(0,48),{},True),
        ('query size','aud_query',1,(Q,47),{},True),
        ('event query unaligned','aud_query_events',1,(Q+1,20),{},True),
        ('info size','aud_completion_info_v1',1,(R,23),{},True),
        ('info null','aud_completion_info_v1',3,(0,24),{},True),
        ('prepare size','aud_prepare',1,(S,47),{'r9':64,'xmm2':0x473b8000},True),
        ('prepare capacity zero','aud_prepare',1,(S,48),{'r9':0,'xmm2':0x473b8000},True),
        ('prepare capacity overflow','aud_prepare',1,(S,48),{'r9':4097,'xmm2':0x473b8000},True),
        ('prepare rate below','aud_prepare',1,(S,48),{'r9':64,'xmm2':0x45f9ffff},True),
        ('prepare rate above','aud_prepare',1,(S,48),{'r9':64,'xmm2':0x483b8001},True),
    ]
    for label,name,status,args,kwargs,no_reads in invalid:
        invoke(label,name,status,*args,no_reads=no_reads,**kwargs)
    prepare()
    for pointer in (0,S+1,ADDRESS_LIMIT-44,MASK64-15):
        for name,args,kwargs,status in (
            ('aud_prepare',(pointer,48),{'r9':64,'xmm2':0x473b8000},1),
            ('aud_reset',(pointer,),{},1),('aud_release',(pointer,),{},1),
            ('aud_set_param',(pointer,0),{},1),('aud_process',(pointer,0,O,0),{},1),
            ('aud_process_events',(pointer,0,O,0),{'event_pointer':0,'event_count':0},1),
            ('aud_completion_read_v1',(pointer,R,16),{},3)):
            invoke('invalid state placement '+hex(pointer)+' '+name,name,status,*args,no_reads=True,**kwargs)
    for name,kwargs in (('aud_process',{}),('aud_process_events',{'event_pointer':MASK64,'event_count':0})):
        previous = state()
        invoke('successful zero ignores pointers '+name,name,0,S,0,0,0,writes=[],**kwargs)
        check(state() == previous and not machine.frame_marks and not machine.mode_events,'successful zero no body or FP')
    for label,name,status,args,kwargs in [
        ('ordinary capacity','aud_process',2,(S,0,O,65),{}),
        ('ordinary null audio','aud_process',3,(S,0,0,1),{}),
        ('ordinary state alias','aud_process',3,(S,0,S+16,1),{}),
        ('setter third index','aud_set_param',2,(S,2),{}),
        ('reader size','aud_completion_read_v1',1,(S,R,15),{}),
        ('reader state alias','aud_completion_read_v1',3,(S,S,16),{}),
        ('events hard frame bound','aud_process_events',2,(S,0,O,4097),{'event_pointer':E,'event_count':0}),
        ('zero with nonempty events','aud_process_events',4,(S,0,O,0),{'event_pointer':E,'event_count':1}),
        ('event count overflow','aud_process_events',4,(S,0,O,1),{'event_pointer':E,'event_count':4097}),
        ('event null list','aud_process_events',4,(S,0,O,1),{'event_pointer':0,'event_count':1}),
        ('event unaligned list','aud_process_events',4,(S,0,O,1),{'event_pointer':E+1,'event_count':1}),
        ('event state alias','aud_process_events',4,(S,0,O,1),{'event_pointer':S,'event_count':1}),
        ('event output alias','aud_process_events',4,(S,0,E,1),{'event_pointer':E,'event_count':1}),
        ('event extent crossing','aud_process_events',4,(S,0,O,1),{'event_pointer':ADDRESS_LIMIT-8,'event_count':1}),
        ('event wrapping extent','aud_process_events',4,(S,0,O,1),{'event_pointer':MASK64-7,'event_count':1}),
        ('event output unaligned','aud_process_events',3,(S,0,O+1,1),{'event_pointer':E,'event_count':0}),
    ]:
        invoke(label,name,status,*args,no_event_reads=(label == 'event count overflow'),**kwargs)
    for label,events in (
        ('invalid final offset equals frames',[(0,0,0x3f000000),(3,1,0x3f000000)]),
        ('invalid final descending offset',[(1,0,0x3f000000),(0,1,0x3f000000)]),
        ('invalid final parameter index',[(0,0,0x3f000000),(2,2,0x3f000000)]),
        ('invalid final huge index',[(0,0,0x3f000000),(2,0xffffffff,0x3f000000)])):
        machine.put_words(E,[v for row in events for v in row])
        invoke(label,'aud_process_events',4,S,0,O,3,event_pointer=E,event_count=len(events))
    for index in range(4):
        prepare()
        damaged = state()
        damaged[index] = 0
        machine.put_words(S,damaged)
        for name,args,kwargs in [('aud_process_events',(S,0,O,1),{'event_pointer':E,'event_count':0}),
                                 ('aud_reset',(S,),{}),('aud_release',(S,),{}),
                                 ('aud_set_param',(S,0),{}),('aud_completion_read_v1',(S,R,16),{})]:
            invoke('damaged prepared header '+str(index)+' '+name,name,1,*args,**kwargs)

    prepare()
    setter(0,0x3f000000)
    setter(1,0x3f800000)
    ordinary = process('64 exact quarter-unit ordinary frames',64)
    prepare()
    setter(0,0x3f000000)
    setter(1,0x3f800000)
    event = process('64 exact quarter-unit empty-event frames',64,[])
    check(ordinary == event,'64-frame exact-domain ordinary/empty-event equivalence')
    prepare(1)
    maximal = [(0,i & 1,0x3e800000 if i & 1 == 0 else 0x3f000000) for i in range(4096)]
    process('4096 ordered same-frame events and one exact tick',1,maximal,literals=literals[:1])
    prepare()
    process('readonly QUERY alias event storage',1,[(0,0,0x3e800000)],pointer=Q,literals=literals[:1])
    edge = ADDRESS_LIMIT-12
    machine.map('event extent ending at user limit',edge,12,False)
    prepare()
    process('readonly event extent exact upper boundary',1,[(0,0,0x3e800000)],pointer=edge,literals=literals[:1])
    for capacity,rate in ((1,0x45fa0000),(4096,0x483b8000)):
        prepare(capacity,rate)
        process('inclusive preparation bounds '+str(capacity),0,[])
    prepare()
    process('before lifecycle reset',6,TIMELINE,literals=literals)
    previous = state()
    invoke('reset clears report and restores initial states','aud_reset',0,S,
           writes=[(S+16,4,INITIAL[0]),(S+20,4,INITIAL[1])]+[(S+32+4*i,4,0) for i in range(4)])
    check(state() == previous[:4]+list(INITIAL)+previous[6:8]+[0]*4,'reset preserves parameters and clears completion')
    process('after reset',1,[])
    previous = state()
    invoke('release invalidates only magic','aud_release',0,S,writes=[(S,4,0)])
    check(state() == [0]+previous[1:],'release exact public storage')
    return {'schema':1,'scope':'finite exact-normal/+0 event arithmetic interpretation; no native execution',
            'case_count':len(cases),'assertion_count':assertions,'raw_instruction_steps':machine.instruction_steps,
            'unique_instruction_sites':len(machine.visited),'read_sites':sorted(machine.read_sites),'write_sites':sorted(machine.write_sites),
            'capture_before_commit_frames':frames,'ordered_publication_calls':publications,'caller_modes':list(CALLER_MODES),
            'literal_timeline_frames':6,'literal_timeline_events':8,'max_positive_frames':64,'max_positive_event_count':4096,
            'model_only_domain_refusal_count':len(domain_refusals),
            'whole_list_no_store_rejection':True,'zero_no_store_or_fp':True,'readonly_event_memory':True,
            'exact_two_caller_slots':True,'nine_DAG_words_and_SSE_operands':True,'ordinary_setter_and_empty_event_equivalence':True,
            'general_float_domain':False,'native_execution':False,'runtime_evidence':False,
            'literal_machine_frames':literal_machine_frames,'cases':cases}


MUTATION_STAGES = {
    'addition uses subtraction':'semantic',
    'multiplication uses addition':'semantic',
    'audio subtraction uses addition':'semantic',
    'addition reads incoming left instead of right':'semantic',
    'multiplication reads on instead of off parameter':'semantic',
    'audio subtraction operands are reversed':'semantic',
    'completion GE boundary becomes strict GT':'semantic',
    'preflight stops after first record':'semantic',
    'event offset equal to frames is accepted':'semantic',
    'descending event guard is reversed':'semantic',
    'preflight permits third parameter index':'semantic',
    'event count 4097 is accepted':'semantic',
    'application event stride is eight':'semantic',
    'equal-frame event is skipped':'semantic',
    'event index is loaded as payload':'semantic',
    'event cursor skips alternating records':'semantic',
    'event store targets readonly input':'semantic',
    'per-frame on parameter reads off parameter':'semantic',
    'completion captures current on instead of incoming left':'semantic',
    'completion reserved word is nonzero':'semantic',
    'left commit uses next right':'semantic',
    'completion valid bit is missing':'semantic',
    'public flags overwrite on token':'semantic',
    'configured mode restored instead of caller mode':'semantic',
    'report is published before final state':'semantic',
    'private commits precede capture':'semantic',
    'successful zero enters body':'semantic',
    'output stride skips audio words':'semantic',
    'frame loop evaluates an extra tick':'semantic',
    'event context overlaps bookkeeping':'structure',
    'event unwind describes wrong allocation':'structure',
    'fifth argument reads unowned shadow slot':'structure',
    'event return enters unknown opcode':'structure',
    'factory text extent is extended':'structure',
}


def mutations(object_bytes,rows,functions,text,sections):
    """Actual same-length changed COFFs, selected from unique original anchors.

    Root supplies independently decoded original rows and regenerates a fresh
    complete listing for every result. Semantic controls must first pass the
    full COFF/listing/CFG/frame structure gate; no object identity rejection is
    an acceptable semantic result.
    """
    selected_functions = [f for f in functions if f['name'] == 'aud_process_events']
    need(len(selected_functions) == 1,'one original event function for controls')
    function = selected_functions[0]
    body = [r for r in rows if function['begin'] <= r['offset'] < function['end']]
    raw,answer = text['raw'],[]
    code = object_bytes[raw:raw+text['size']]
    def select(encoded):
        chosen = [r for r in body if r['bytes'] == encoded]
        need(len(chosen) == 1,'unique original control anchor '+encoded)
        return chosen[0]
    def following(row):
        chosen = [r for r in body if r['offset'] == row['offset']+row['size']]
        need(len(chosen) == 1,'one adjacent original control instruction')
        return chosen[0]
    def change(label,edits):
        need(label in MUTATION_STAGES and all(label != old for old,_ in answer),'declared unique control label')
        changed = bytearray(object_bytes)
        occupied = set()
        for offset,replacement in edits:
            need(0 <= offset <= len(changed)-len(replacement),'bounded actual COFF edit')
            span = set(range(offset,offset+len(replacement)))
            need(not occupied.intersection(span),'disjoint edits within a control')
            occupied.update(span)
            changed[offset:offset+len(replacement)] = replacement
        need(len(changed) == len(object_bytes) and bytes(changed) != object_bytes,'same-extent actual changed COFF')
        answer.append((label,bytes(changed)))
    def alter(label,row,offset,replacement):
        encoded = bytearray.fromhex(row['bytes'])
        need(0 <= offset <= len(encoded)-len(replacement),'bounded instruction-relative edit')
        encoded[offset:offset+len(replacement)] = replacement
        change(label,[(raw+row['offset'],bytes(encoded))])
    def predicate(label,row,opcode):
        encoded = bytes.fromhex(row['bytes'])
        need(len(encoded) == 6 and encoded[0] == 15 and 0x80 <= encoded[1] <= 0x8f,'closed original near conditional')
        alter(label,row,1,bytes([opcode]))

    alter('addition uses subtraction',select('f30f58c1'),2,b'\x5c')
    alter('multiplication uses addition',select('f30f59c1'),2,b'\x58')
    alter('audio subtraction uses addition',select('f30f5cc1'),2,b'\x58')
    alter('addition reads incoming left instead of right',select('f30f10810c000000'),4,(8).to_bytes(4,'little'))
    alter('multiplication reads on instead of off parameter',select('f30f108914000000'),4,(16).to_bytes(4,'little'))
    sub = select('f30f5cc1')
    inputs = [r for r in body if sub['offset']-16 <= r['offset'] < sub['offset']]
    need([r['bytes'] for r in inputs] == ['f30f108108000000','f30f10890c000000'],'closed original subtraction operand pair')
    change('audio subtraction operands are reversed',[(raw+inputs[0]['offset'],bytes.fromhex('f30f10810c000000')),
                                                     (raw+inputs[1]['offset'],bytes.fromhex('f30f108908000000'))])
    alter('completion GE boundary becomes strict GT',select('f30fc2c102'),4,b'\x01')
    backwards = [r for r in body if r['mnemonic'] == 'jne' and r['operands'][0]['value'] < r['offset']]
    need(len(backwards) == 1,'one original whole-list preflight backedge')
    predicate('preflight stops after first record',backwards[0],0x84)
    predicate('event offset equal to frames is accepted',following(select('4439c8')),0x87)
    predicate('descending event guard is reversed',following(select('3b842450000000')),0x83)
    indexes = [r for r in body if r['bytes'] == '83f802']
    need(len(indexes) == 2,'original preflight/application index guard pair')
    alter('preflight permits third parameter index',indexes[0],2,b'\x03')
    count = following(select('448b942440000000'))
    need(count['bytes'] == '4181fa00100000' and count['mnemonic'] == 'cmp','saved event-count load immediately anchors count limit')
    alter('event count 4097 is accepted',count,3,(4097).to_bytes(4,'little'))
    products = [r for r in body if r['mnemonic'] == 'imul']
    need(len(products) == 2 and all(r['bytes'] == '486bc00c' for r in products),'original two event-stride products')
    alter('application event stride is eight',products[-1],3,b'\x08')
    predicate('equal-frame event is skipped',following(select('4439d8')),0x83)
    alter('event index is loaded as payload',select('458b9108000000'),3,(4).to_bytes(4,'little'))
    increments = [r for r in body if r['bytes'] == '83c001']
    need(len(increments) == 2,'original event/frame cursor increment pair')
    alter('event cursor skips alternating records',increments[0],2,b'\x02')
    change('event store targets readonly input',[(raw+select('4801d0')['offset'],bytes.fromhex('4c01c8'))])
    alter('per-frame on parameter reads off parameter',select('f30f108200000000'),4,(4).to_bytes(4,'little'))
    alter('completion captures current on instead of incoming left',select('8b8108000000'),2,(16).to_bytes(4,'little'))
    alter('completion reserved word is nonzero',select('c7814000000000000000'),6,(1).to_bytes(4,'little'))
    alter('left commit uses next right',select('f30f108118000000'),4,(28).to_bytes(4,'little'))
    alter('completion valid bit is missing',select('83c801'),2,b'\x00')
    alter('public flags overwrite on token',select('41898020000000'),3,(36).to_bytes(4,'little'))
    alter('configured mode restored instead of caller mode',select('0fae912c000000'),3,(48).to_bytes(4,'little'))
    state_load,report_load = select('8b8100000000'),select('8b8134000000')
    need(following(state_load)['bytes'] == '41898010000000' and following(report_load)['bytes'] == '41898020000000',
         'closed equal-sized final state/report publication pairs')
    change('report is published before final state',[(raw+state_load['offset'],code[report_load['offset']:report_load['offset']+13]),
                                                   (raw+report_load['offset'],code[state_load['offset']:state_load['offset']+13])])
    capture,commit,output = select('8b8124000000')['offset'],select('f30f108118000000')['offset'],select('f30f108128000000')['offset']
    need(capture < commit < output and all(not r['mnemonic'].startswith('j') for r in body if capture <= r['offset'] < output),
         'closed branch-free complete capture/deferred-commit span')
    change('private commits precede capture',[(raw+capture,code[commit:output]+code[capture:commit])])
    zeros = [r for r in body if r['bytes'] == '4183f900']
    need(len(zeros) == 2,'original event-list and successful-zero predicates')
    predicate('successful zero enters body',following(zeros[-1]),0x85)
    alter('output stride skips audio words',select('4983c204'),3,b'\x08')
    predicate('frame loop evaluates an extra tick',following(select('3b842418000000')),0x86)
    alter('event context overlaps bookkeeping',select('488d8c2460000000'),4,(64).to_bytes(4,'little'))
    xdata = [s for s in sections if s['name'] == '.xdata']
    need(len(xdata) == 1 and xdata[0]['size'] == 16,'closed two-frame original unwind section')
    need(object_bytes[xdata[0]['raw']+8:xdata[0]['raw']+16] == bytes([1,7,2,0,7,1,23,0]),'original event frame184 unwind')
    change('event unwind describes wrong allocation',[(xdata[0]['raw']+14,(22).to_bytes(2,'little'))])
    alter('fifth argument reads unowned shadow slot',select('4c8b9424e0000000'),4,(216).to_bytes(4,'little'))
    returns = [r for r in body if r['mnemonic'] == 'ret']
    need(len(returns) == 1 and returns[0]['bytes'] == 'c3','one original event return')
    change('event return enters unknown opcode',[(raw+returns[0]['offset'],b'\x06')])
    need(object_bytes[20:28].rstrip(b'\0') == b'.text' and int.from_bytes(object_bytes[36:40],'little') == text['size'],
         'original first COFF section owns exact text extent')
    change('factory text extent is extended',[(36,(text['size']+1).to_bytes(4,'little'))])
    need(set(label for label,_ in answer) == set(MUTATION_STAGES) and len({changed for _,changed in answer}) == len(answer),
         'complete unique declared changed-object inventory')
    return answer
