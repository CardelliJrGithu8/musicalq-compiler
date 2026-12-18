"""Compare concrete independent C058 records with the admitted raw interpreter.

No oracle-generation/model helper is imported here. This is virtual machine
evidence and never links, loads or executes generated instructions on the CPU.
"""
import hashlib
import json
import c058_event_machine_audit_02 as machine

EXPORTS = ('aud_query','aud_prepare','aud_reset','aud_set_param','aud_process',
    'aud_completion_read_v1','aud_release','aud_completion_info_v1','aud_query_events','aud_process_events')
ARRAYS = (('state',14),('audio',20),('events',26),('query',14))

def need(ok,message):
    if not ok: raise ValueError('C058 independent fixture bridge refused: '+message)

def verify(admission,fixture):
    need(admission.get('machine_admitted') is True and admission.get('runtime_evidence') is False,
         'prior finite raw admission; no inherited runtime authority')
    records,expected = fixture['input_records'],fixture['expected_records']
    need(len(records) == len(expected) == 64,'exact bounded independent fixture')
    cpu = machine.Machine(admission['rows'],admission['functions'])
    bases = {'state':cpu.STATE,'audio':cpu.OUTPUT,'events':cpu.EVENTS,'query':cpu.QUERY}
    # Default output/events domains contain the short host arrays' right guards;
    # the separate physical-extent checks below further restrict every access.
    for name in bases: cpu.map(name+'-left-guard',bases[name]-4,4,False)
    cpu.map('state-right-guard',cpu.STATE+48,4,False)
    cpu.map('query-right-guard',cpu.QUERY+48,4,False)
    extents = [(bases[name]-4,bases[name]+(count-1)*4) for name,count in ARRAYS]
    interiors = [(bases[name],bases[name]+(count-2)*4) for name,count in ARRAYS]
    cases,frames = [],0
    def flatten(): return [value for name,count in ARRAYS for value in cpu.words(bases[name]-4,count)]
    for index,(item,want) in enumerate(zip(records,expected)):
        for name,count in ARRAYS:
            if name != 'state' or item['reset_state']:
                need(len(item['data'][name]) == count,'physical array extent')
                cpu.put_words(bases[name]-4,item['data'][name])
        before = flatten()
        op,sm,bm,em = (item[name] for name in ('op','state_mode','buffer_mode','event_mode'))
        need(0 <= op <= 9 and 0 <= sm <= 2 and 0 <= bm <= 4 and 0 <= em <= 5,'bounded selectors')
        sp = 0 if sm == 1 else cpu.STATE+(sm == 2)
        if bm == 1: bp = 0
        elif bm in (3,4): bp = cpu.STATE if bm == 3 else cpu.EVENTS
        else: bp = (cpu.OUTPUT if op in (4,9) else cpu.QUERY)+(bm == 2)
        if em == 1: ep = 0
        elif em in (3,4,5): ep = {3:cpu.STATE,4:cpu.OUTPUT,5:cpu.QUERY}[em]
        else: ep = cpu.EVENTS+(em == 2)
        a,b,c = (item[name] for name in ('arg0','arg1','arg2'))
        cpu.entry_mxcsr = item['caller_mxcsr']
        if op in (0,7,8): status = cpu.call(EXPORTS[op],bp,a)
        elif op == 1: status = cpu.call(EXPORTS[op],sp,a,r9=b,xmm2=c)
        elif op == 3: status = cpu.call(EXPORTS[op],sp,b,xmm2=c)
        elif op in (4,9):
            status = cpu.call(EXPORTS[op],sp,0,bp,a,event_pointer=ep if op == 9 else 0,
                              event_count=item['event_count'] if op == 9 else 0)
        elif op == 5: status = cpu.call(EXPORTS[op],sp,bp,a)
        else: status = cpu.call(EXPORTS[op],sp)
        for event in cpu.events:
            kind,at,where,size,value,step,domain,mode = event
            if domain in ('stack','caller'): continue
            need(any(begin <= where and where+size <= end for begin,end in extents),
                 f'case{index} external access outside physical host arrays at{at}')
            if kind == 'write':
                need(any(begin <= where and where+size <= end for begin,end in interiors),
                     f'case{index} guard store at{at}')
        header = [item['id'],op,status,item['caller_mxcsr'],cpu.mxcsr,item['reset_state'],sm,bm,em,
                  a,b,c,item['event_count'],0,0,0]
        actual = header+before+flatten()
        need(len(actual) == 164 and actual == want['words'],f'case{index} all164 independent raw words')
        need(len(cpu.frame_marks) == len(want['model_frame_traces']),f'case{index} independently expected frame count')
        frames += len(cpu.frame_marks)
        cases.append({'index':index,'id':item['id'],'op':op,'status':status,'actual_words':actual,
            'interpreted_frames':len(cpu.frame_marks),'event_count':len(cpu.events),
            'trace_sha256':hashlib.sha256(json.dumps(cpu.events,separators=(',',':')).encode()).hexdigest()})
    return {'status':'C058_INDEPENDENT_HOST_FIXTURE_MACHINE_MATCH','case_count':64,'compared_record_words':64*164,
        'interpreted_frames':frames,'instruction_steps':cpu.instruction_steps,'unique_instruction_sites':len(cpu.visited),
        'all_physical_accesses_bounded':True,'guard_stores_absent':True,'case_results':cases,
        'object_sha256':admission['object_sha256'],'input_sha256':fixture['input_sha256'],
        'native_execution':False,'runtime_evidence':False,'generated_cpu_execution':False}
