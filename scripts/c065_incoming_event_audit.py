"""C065 finite IncomingBody raw machine admission. No tools or native execution.

Reuse pinned C058 raw decoder/COFF/storage, never change imported objects.
Own the small-unwind profile, Boolean integer interpreter and mutant selectors.
An independently authored literal witness is loaded only by physical SHA/origin.
"""
from collections import deque
from hashlib import sha256
import importlib
import importlib.util
from pathlib import Path
import sys

ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
EVENT_PATH = ROOT/'scripts/c058_event_machine_audit_02.py'
EVENT_SHA256 = 'b3aab927b19a26eb6db95396af4c1cb754258f15d830a692e23db36afdb8c619'
WITNESS_PATH = ROOT/'scripts/c065_incoming_event_witness.py'
WITNESS_SHA256 = '0b5098271388f581ba75dc56f7a88a85939bedc8bfe4b9b62bab9d35a56ddff5'
SOURCE_SHA256 = '722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980'
WORKLOAD = 'C064/IncomingBody/Native-Legacy-ordinary-events-raw-nonzero-Bool-v1'
TEXT_SIZE = 3555
MASK64 = (1 << 64)-1
MAGIC, FINGERPRINT, FP_MODE = 0x41554401, 12439219, 0x9fc0
EXPORTS = ('aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process',
           'aud_query_events','aud_process_events','aud_completion_info_v1','aud_completion_read_v1')
G64 = ['rax','rcx','rdx','rbx','rsp','rbp','rsi','rdi']+['r'+str(i) for i in range(8,16)]
NV = {'rbx','rbp','rsi','rdi','r12','r13','r14','r15'}
ALLOWED = set(('mov movabs movss movd movzx lea cmp test add sub and or xor shl inc dec imul '
               'je jne jb jae jbe ja jmp setne sete nop stmxcsr ldmxcsr ret').split())


def need(ok,message):
    if not ok: raise ValueError('C065 Incoming machine admission refused: '+message)


class CoverageError(ValueError):
    def __init__(self,diagnostics):
        self.diagnostics=diagnostics
        super().__init__('C065 Incoming machine admission refused: every nonpadding decoded instruction '
                         'must be exercised; missing '+str(diagnostics['missing_instruction_count']))


def normal_module(path,wanted):
    need(sys.dont_write_bytecode,'Python -B required for immutable dependencies')
    need(sha256(path.read_bytes()).hexdigest()==wanted,'physical source pin '+str(path))
    name=path.stem;previous=list(sys.path)
    try:
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve()==path.resolve(),'cached module origin')
        spec=importlib.util.find_spec(name)
        need(spec is not None and spec.origin is not None and Path(spec.origin).resolve()==path.resolve(),
             'normal import lookup origin')
        module=importlib.import_module(name)
        need(Path(module.__file__).resolve()==path.resolve(),'loaded module origin')
        return module
    finally: sys.path[:]=previous


def dependencies():
    base=normal_module(EVENT_PATH,EVENT_SHA256);numeric,hashes=base.dependencies()
    complete={str(EVENT_PATH):EVENT_SHA256}
    complete.update({str(base.DEPENDENCY_ROOT/name):digest for name,digest in hashes.items()})
    return base,numeric,complete

def frames(data,sections,text,functions,relocations,rows,aliases):
    """Closed Incoming two-frame successor; only two declared caller-slot reads."""
    by_at = {row['offset']:row for row in rows}
    runtime = {}
    for ordinal,(name,amount) in enumerate((('aud_process',120),('aud_process_events',152))):
        position = ordinal*12
        rr = relocations[1]
        values = [rr[position+k]['value']+int.from_bytes(data[sections[1]['raw']+position+k:sections[1]['raw']+position+k+4],'little')
                  for k in (0,4,8)]
        begin,end,unwind = values
        need(rr[position]['section'] == rr[position+4]['section'] == 0 and rr[position+8]['section'] == 2,
             'runtime target sections')
        need(functions.get(begin) == name and unwind == ordinal*8, 'runtime function/unwind identity')
        need([rr[position+k]['symbol'] for k in (0,4,8)] ==
             [name,name+'$end','.xdata$'+name], 'exact runtime symbol ownership')
        expected = bytes([1,4,1,0,4,0xe2,0,0]) if ordinal == 0 else bytes([1,7,2,0,7,1,19,0])
        need(data[sections[2]['raw']+unwind:sections[2]['raw']+unwind+8] == expected, 'exact raw Windows unwind allocation')
        runtime[begin] = (end,amount)
    summaries = []
    items = list(functions.items())
    for index,(begin,name) in enumerate(items):
        end = items[index+1][0] if index+1 < len(items) else text['size']
        amount = 120 if name == 'aud_process' else 152 if name == 'aud_process_events' else 0
        need(begin in by_at and (end in by_at or end == text['size']), 'raw function boundaries')
        if amount:
            need(runtime.get(begin) == (end,amount), 'exact complete runtime function range')
            row = by_at[begin]
            need(row['mnemonic'] == 'sub' and row['operands'][0].get('name') == 'rsp'
                 and row['operands'][1].get('value') == amount and row['size'] == (4 if amount == 120 else 7), 'unwind/raw prolog binding')
        queue = deque([(begin,0,False,False)])
        seen,depths,visited,returns = set(),{},set(),0
        while queue:
            at,depth,zf,cf = queue.popleft()
            need(begin <= at < end and at in by_at, 'CFG instruction/function ownership')
            need(at not in depths or depths[at] == depth, 'CFG stack shape merge')
            depths[at] = depth
            state = (at,depth,zf,cf)
            if state in seen: continue
            seen.add(state); visited.add(at)
            row = by_at[at]; m,a = row['mnemonic'],row['operands']
            need(m in ALLOWED, 'finite raw-word ISA: '+m)
            if a and a[0]['kind'] == 'reg' and m not in ('cmp','test') and not m.startswith('j'):
                register = a[0]['name']
                full = aliases.get(register,(None,))[0]
                need(full not in NV and (not register.startswith('xmm') or int(register[3:]) < 6), 'no unsaved nonvolatile register write')
                if register in ('rsp','esp','sp','spl'):
                    need(register == 'rsp' and m in ('add','sub') and a[1]['kind'] == 'imm', 'closed RSP writer')
                    if m == 'sub':
                        need(at == begin and depth == 0 and a[1]['value'] == amount and amount > 0, 'only declared entry allocation')
                        depth += amount
                    else:
                        need(depth == amount and a[1]['value'] == amount and amount > 0
                             and row['offset']+row['size'] in by_at
                             and by_at[row['offset']+row['size']]['mnemonic'] == 'ret', 'exact framed epilog')
                        depth -= amount
            for operand in a:
                if operand['kind'] == 'mem':
                    need(operand['base'] != 'rip', 'no RIP literals/fixups')
                    if operand['base'] == 'rsp' and operand['access'] != 'address':
                        displacement,size = operand['displacement'],operand['width']//8
                        local = operand['index'] is None and 0 <= displacement and displacement+size <= depth
                        caller = (name == 'aud_process_events' and depth == 152 and operand['index'] is None
                                  and operand['access'] == 'read' and (displacement,size) in ((192,8),(200,4)))
                        need(local or caller, 'direct stack/caller-argument ownership')
            if m == 'shl':
                need(len(a) == 2 and a[1]['kind'] == 'imm' and a[1]['value'] in (1,2), 'CFG closed defined SHL counts')
            if m in ('cmp','test','add','sub','and','or','xor','shl'): zf = cf = True
            elif m in ('inc','dec'): zf = True
            elif m == 'imul': zf,cf = False,True
            if m in ('je','jne','jbe','ja','setne','sete'): need(zf, 'CFG use of undefined ZF')
            if m in ('jb','jae','jbe','ja'): need(cf, 'CFG use of undefined CF')
            if m == 'ret':
                need(depth == 0, 'all returns restore entry RSP'); returns += 1; continue
            targets = [a[0]['value']] if m.startswith('j') else []
            if m != 'jmp': targets.append(at+row['size'])
            for target in targets: queue.append((target,depth,zf,cf))
        need(returns > 0 and all(row['offset'] in visited or row['mnemonic'] == 'nop'
             for row in rows if begin <= row['offset'] < end), 'all raw executable instructions CFG reachable')
        summaries.append({'name':name,'begin':begin,'end':end,'frame_bytes':amount,'prolog_size':(4 if amount == 120 else 7) if amount else 0,
                          'xmm_saves':{},'return_count':returns})
    return summaries


def machine_type(base):
    class Machine(base.Machine):
        """Inherited virtual storage; this loop owns every interpreted ISA effect."""
        def __init__(self,rows,functions,aliases):
            # Seed the same bounded storage without invoking C058's Latched DAG
            # operand recognizer. A changed Incoming load must reach semantics.
            self.rows={row['offset']:row for row in rows}
            self.functions={row['name']:row for row in functions};self.aliases=aliases
            self.memory,self.regions={},[]
            for label,begin,size,writable in (('state',self.STATE,48,True),('output',self.OUTPUT,256,True),
                    ('query',self.QUERY,48,True),('report',self.REPORT,24,True),('events',self.EVENTS,49152,False)):
                self.map(label,begin,size,writable)
            self.visited,self.read_sites,self.write_sites=set(),set(),set()
            self.call_count,self.instruction_steps=0,0;self.entry_mxcsr=0x1f80
            self.case_records=[];self.frames={}
            for name in ('aud_process','aud_process_events'):
                function=self.functions[name]
                selected=[row for row in rows if function['begin']<=row['offset']<function['end']
                    and row['mnemonic']=='movss' and row['operands'][0]['kind']=='mem'
                    and row['operands'][0]['base']=='rcx' and row['operands'][0]['index'] is None
                    and row['operands'][0]['displacement']==4]
                need(len(selected)==1,'one private incoming-quiet scratch store per process')
                preceding=[row for row in rows if row['offset']+row['size']==selected[0]['offset']]
                need(len(preceding)==1 and preceding[0]['mnemonic']=='movss','complete raw incoming capture pair')
                self.frames[name]=preceding[0]['offset']

        def call(self,name,rcx=0,rdx=0,r8=0,r9=0,xmm2=0,event_pointer=0,event_count=0):
            need(self.call_count < 512 and self.instruction_steps < 5000000, 'finite whole-campaign call/step bound')
            function = self.functions[name]
            event_pointer &= MASK64
            event_count &= 0xffffffff
            for address in [a for a in self.memory if self.STACK-4096 <= a < self.STACK+64]: del self.memory[address]
            # Only the two declared incoming slots are initialized/readable. The
            # return address and shadow space are outside interpreter memory.
            self.raw(self.STACK+40,8,event_pointer & MASK64)
            self.raw(self.STACK+48,4,event_count & 0xffffffff)
            registers = {r:0x1357000000000000+i*0x10101 for i,r in enumerate(G64)}
            initial_nv = {r:registers[r] for r in NV}
            registers.update(rcx=rcx,rdx=rdx,r8=r8,r9=r9,rsp=self.STACK)
            xmm = {'xmm'+str(i):((i+1)*0x102030405060708090a0b0c0d0e0f)&((1<<128)-1) for i in range(16)}
            initial_xmm = {name:xmm[name] for name in ('xmm'+str(i) for i in range(6,16))}
            xmm['xmm2'] = xmm2 & 0xffffffff
            self.mxcsr = self.entry_mxcsr
            self.events,self.frame_marks,self.mode_events = [],[],[]
            self.frame_steps,self.normalization_events = [],[]
            at,steps,zf,cf = function['begin'],0,None,None
            def rr(operand):
                name = operand['name']
                if name.startswith('xmm'): return xmm[name]
                full,bits,shift = self.aliases[name]
                return registers[full] >> shift & ((1 << bits)-1)
            def wr(operand,value):
                name = operand['name']
                if name.startswith('xmm'): xmm[name] = value & ((1 << 128)-1); return
                full,bits,shift = self.aliases[name]; value &= (1 << bits)-1
                if bits >= 32: registers[full] = value
                else:
                    mask = ((1 << bits)-1) << shift
                    registers[full] = registers[full] & ~mask | value << shift
            def address(operand):
                need(operand['base'] != 'rip', 'no literal address authority')
                return ((registers[operand['base']] if operand['base'] else 0)
                        +(registers[operand['index']] if operand['index'] else 0)*operand['scale']+operand['displacement']) & MASK64
            def domain(where,size,write=False):
                need(0 <= where <= MASK64-size+1, 'nonwrapping effective memory extent')
                if write and name == 'aud_process_events' and event_count:
                    need(where+size <= event_pointer or event_pointer+12*event_count <= where,
                         'active event extent is readonly, including aliased query storage')
                if registers['rsp'] <= where and where+size <= self.STACK: return 'stack'
                if not write and (where,size) in ((self.STACK+40,8),(self.STACK+48,4)) and name == 'aud_process_events': return 'caller'
                for label,begin,length,writable in self.regions:
                    if begin <= where and where+size <= begin+length:
                        need(not write or writable, 'event memory is read-only')
                        return label
                need(False, ('write' if write else 'read')+' outside owned memory at '+hex(at))
            def log(kind,where,size,value,label):
                self.events.append((kind,at,where,size,value,steps,label,self.mxcsr))
            def read(operand):
                if operand['kind'] == 'imm': return operand['value']
                if operand['kind'] == 'reg': return rr(operand)
                size,where = operand['width']//8,address(operand)
                label = domain(where,size)
                need(all(where+i in self.memory for i in range(size)), 'initialized memory read at '+hex(at))
                value = self.raw(where,size); self.read_sites.add(at); log('read',where,size,value,label)
                return value
            def write(operand,value):
                if operand['kind'] == 'reg': wr(operand,value); return
                size,where = operand['width']//8,address(operand)
                label = domain(where,size,True); value &= (1 << (size*8))-1
                self.raw(where,size,value); self.write_sites.add(at); log('write',where,size,value,label)
            def condition(suffix):
                if suffix in ('e','ne','be','a'): need(zf is not None, 'defined ZF at conditional branch')
                if suffix in ('b','ae','be','a'): need(cf is not None, 'defined CF at conditional branch')
                need(suffix in ('e','ne','b','ae','be','a'), 'closed branch condition')
                return {'e':zf,'ne':not zf,'b':cf,'ae':not cf,'be':cf or zf,'a':not cf and not zf}[suffix]
            while True:
                need(function['begin'] <= at < function['end'] and at in self.rows, 'interpreted CFG ownership')
                row = self.rows[at]; m,a = row['mnemonic'],row['operands']
                self.visited.add(at); steps += 1
                need(steps <= 500000 and self.instruction_steps+steps <= 5000000, 'finite instruction bounds')
                if name in self.frames and at == self.frames[name]:
                    self.frame_marks.append(len(self.events)); self.frame_steps.append(steps)
                following = at+row['size']
                if m == 'nop': pass
                elif m in ('mov','movabs','movzx','movd'): write(a[0],read(a[1]) & ((1 << a[0].get('width',32))-1))
                elif m == 'movss':
                    value = read(a[1]) & 0xffffffff
                    if a[0]['kind'] == a[1]['kind'] == 'reg': value |= read(a[0]) & ~0xffffffff
                    write(a[0],value)
                elif m == 'lea': write(a[0],address(a[1]))
                elif m == 'imul':
                    bits = a[0]['width']; mask = (1 << bits)-1
                    left,right = read(a[1]),read(a[2])
                    signed = lambda v: v-(1 << bits) if v & (1 << (bits-1)) else v
                    product = signed(left)*signed(right); value = product & mask
                    write(a[0],value); cf = product != signed(value); zf = None
                elif m in ('cmp','test','add','sub','and','or','xor','shl','inc','dec'):
                    bits = a[0]['width']; mask = (1 << bits)-1
                    left,right = read(a[0]),read(a[1]) if len(a) == 2 else 1
                    if m in ('cmp','sub','dec'):
                        value = (left-right) & mask
                        if m != 'dec': cf = left < right
                    elif m in ('add','inc'):
                        value = (left+right) & mask
                        if m != 'inc': cf = left+right > mask
                    elif m in ('and','test'): value,cf = left & right,False
                    elif m == 'or': value,cf = left | right,False
                    elif m == 'xor': value,cf = left ^ right,False
                    else:
                        count = right & (63 if bits == 64 else 31)
                        need(count in (1,2), 'closed SHL count')
                        value,cf = left << count & mask,bool(left >> (bits-count) & 1)
                    zf = value == 0
                    if m not in ('cmp','test'): write(a[0],value)
                elif m == 'jmp': following = a[0]['value']
                elif m.startswith('j'):
                    if condition(m[1:]): following = a[0]['value']
                elif m in ('setne','sete'):
                    old = read(a[0]); value = int(condition(m[3:]))
                    write(a[0],value); self.normalization_events.append((m,at,steps,old,value,zf))
                elif m == 'stmxcsr':
                    self.mode_events.append(('save',steps,at,self.mxcsr)); write(a[0],self.mxcsr)
                elif m == 'ldmxcsr':
                    self.mxcsr = read(a[0]); need(self.mxcsr <= 0xffff, 'MXCSR reserved bits')
                    self.mode_events.append(('load',steps,at,self.mxcsr))
                elif m == 'ret':
                    need(registers['rsp'] == self.STACK and all(registers[r] == v for r,v in initial_nv.items()), 'RSP/nonvolatile GPR restoration')
                    need(all(xmm[r] == v for r,v in initial_xmm.items()), 'nonvolatile XMM restoration')
                    need(self.mxcsr == self.entry_mxcsr, 'complete caller MXCSR restoration')
                    self.call_count += 1; self.instruction_steps += steps
                    return registers['rax'] & 0xffffffff
                else: need(False, 'unmodeled admitted instruction: '+m)
                at = following
    return Machine


def structure(object_bytes,listing):
    need(type(object_bytes) is bytes and type(listing) is str and len(listing)<=1024*1024,
         'bounded immutable object/listing inputs')
    base,numeric,hashes=dependencies()
    sections,text,function_map,relocations=base.coff(object_bytes)
    need(text['size']==TEXT_SIZE,'closed complete Incoming executable extent')
    code=object_bytes[text['raw']:text['raw']+text['size']]
    decoder=base.decoder_type(numeric)(code);rows=[]
    while decoder.at<len(code):rows.append(decoder.row())
    need(decoder.at==len(code),'complete sequential raw-byte decoding')
    numeric.prior.bind_listing(rows,listing)
    functions=frames(object_bytes,sections,text,function_map,relocations,rows,numeric.ALIASES)
    for name,context,amount in (('aud_process',64,120),('aud_process_events',96,152)):
        function=next(row for row in functions if row['name']==name)
        selected=[row for row in rows if function['begin']<=row['offset']<function['end']
                  and row['mnemonic']=='lea' and row['operands'][0].get('name')=='rcx']
        need(len(selected)==1,'one declared private context base per process')
        operand=selected[0]['operands'][1]
        need(operand['kind']=='mem' and operand['access']=='address' and operand['base']=='rsp'
             and operand['index'] is None and operand['displacement']==context and context+48<=amount,
             'closed complete 48-byte private context inside process frame')
    return base,numeric,hashes,sections,text,rows,functions


def audit(object_bytes,listing):
    base,numeric,hashes,sections,text,rows,functions=structure(object_bytes,listing)
    witness=normal_module(WITNESS_PATH,WITNESS_SHA256)
    machine=machine_type(base)(rows,functions,numeric.ALIASES)
    evidence=witness.run(machine)
    need(type(evidence) is dict,'independent raw-word witness report')
    executable={row['offset'] for row in rows if row['mnemonic']!='nop'}
    missing=executable-machine.visited
    if missing:
        details=[dict(row,function=next(f['name'] for f in functions if f['begin']<=row['offset']<f['end']))
                 for row in rows if row['offset'] in missing]
        raise CoverageError({'schema':1,'stage':'nonpadding_instruction_coverage','admitted':False,
            'decoded_instruction_count':len(rows),'nonpadding_instruction_count':len(executable),
            'missing_instruction_count':len(missing),'missing_instructions':details,
            'visited_instruction_sites':sorted(machine.visited),'interpreted_calls':machine.call_count,
            'interpreted_steps':machine.instruction_steps,'semantic_witness':evidence,
            'native_execution':False,'runtime_evidence':False})
    need(machine.call_count<=512 and machine.instruction_steps<=5000000,'finite whole semantic campaign')
    hashes[str(WITNESS_PATH)]=WITNESS_SHA256
    return {'schema':1,'workload':WORKLOAD,'source_sha256':SOURCE_SHA256,
        'object_sha256':sha256(object_bytes).hexdigest(),'dependencies':hashes,'machine_admitted':True,
        'finite_event_only':True,'finite_incoming_only':True,'finite_raw_word_only':True,'native_execution':False,'runtime_evidence':False,
        'linked_image':False,'full_public_module_authority':False,
        'scope':'finite Incoming raw-word/Bool semantics and complete COFF/listing/CFG/frame ownership',
        'instruction_count':len(rows),'text_file_offset':text['raw'],'text_size':text['size'],
        'interpreted_calls':machine.call_count,'interpreted_steps':machine.instruction_steps,
        'exercised_instruction_sites':len(machine.visited),'read_instruction_sites':len(machine.read_sites),
        'write_instruction_sites':len(machine.write_sites),'rows':rows,'functions':functions,'literals':[],
        'public_layout':{'bytes':44,'quiet_offset':16,'parameter_offset':20,'report_offset':28,
                         'fingerprint':FINGERPRINT,'protected_backing_bytes':48},
        'private_context':{'bytes':48,'saved_mode_offset':24,'mode_offset':28,'report_offset':32,
            'ordinary_frame':120,'ordinary_context_offset':64,'event_frame':152,'event_context_offset':96},
        'semantic_witness':evidence}


# Semantic controls must pass structure first. A CoverageError, decoder/frame
# refusal, or dependency/input failure is never semantic-control credit.
MUTATION_STAGES = {
    'ordinary nonzero import uses zero equality':'semantic',
    'event nonzero import uses zero equality':'semantic',
    'event nonzero import tests only low byte':'semantic',
    'event import omits full-word zero extension':'semantic',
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
    'incoming quiet capture reads current on token':'semantic',
    'completion reserved word is nonzero':'semantic',
    'quiet commits false instead of true':'semantic',
    'completion valid bit is missing':'semantic',
    'public flags overwrite on parameter':'semantic',
    'configured mode restored instead of caller mode':'semantic',
    'report is published before final quiet':'semantic',
    'private quiet commit precedes completion capture':'semantic',
    'successful zero enters body':'semantic',
    'output stride skips audio words':'semantic',
    'frame loop evaluates an extra tick':'semantic',
    'audio output is negative zero':'semantic',
    'query advertises 48-byte state instead of 44':'semantic',
    'event context overlaps bookkeeping':'structure',
    'ordinary small unwind describes wrong allocation':'structure',
    'event large unwind describes wrong allocation':'structure',
    'fifth argument reads unowned shadow slot':'structure',
    'event return enters unknown opcode':'structure',
    'factory text extent is extended':'structure',
}


def mutants(object_bytes,listing):
    """34 same-extent changed COFFs; root retains each freshly decoded listing.

    Anchors are unique independently decoded instructions within their export
    range, not raw substring guesses. Paired reorderings retain all instruction
    bytes and challenge trace order, including cases with unchanged final words.
    """
    _,_,_,sections,text,rows,functions=structure(object_bytes,listing)
    raw=text['raw'];code=object_bytes[raw:raw+text['size']];answer=[]
    event=next(f for f in functions if f['name']=='aud_process_events')
    ordinary=next(f for f in functions if f['name']=='aud_process')
    body=[row for row in rows if event['begin']<=row['offset']<event['end']]
    def select(encoded,function=event):
        chosen=[row for row in rows if function['begin']<=row['offset']<function['end'] and row['bytes']==encoded]
        need(len(chosen)==1,'unique original control anchor '+function['name']+' '+encoded)
        return chosen[0]
    def following(row):
        chosen=[other for other in rows if other['offset']==row['offset']+row['size']]
        need(len(chosen)==1,'one adjacent original control instruction')
        return chosen[0]
    def change(label,edits):
        need(label in MUTATION_STAGES and all(label!=old for old,_ in answer),'declared unique control label')
        changed=bytearray(object_bytes);occupied=set()
        for offset,replacement in edits:
            need(type(replacement) is bytes and 0<=offset<=len(changed)-len(replacement),'bounded actual COFF edit')
            span=set(range(offset,offset+len(replacement)))
            need(not occupied.intersection(span),'disjoint edits in one control');occupied.update(span)
            changed[offset:offset+len(replacement)]=replacement
        need(len(changed)==len(object_bytes) and bytes(changed)!=object_bytes,'same-extent changed COFF')
        answer.append((label,bytes(changed)))
    def alter(label,row,offset,replacement):
        encoded=bytearray.fromhex(row['bytes'])
        need(0<=offset<=len(encoded)-len(replacement),'bounded instruction-relative edit')
        encoded[offset:offset+len(replacement)]=replacement
        change(label,[(raw+row['offset'],bytes(encoded))])
    def predicate(label,row,opcode):
        encoded=bytes.fromhex(row['bytes'])
        need(len(encoded)==6 and encoded[0]==15 and 0x80<=encoded[1]<=0x8f,'closed near conditional')
        alter(label,row,1,bytes([opcode]))

    alter('ordinary nonzero import uses zero equality',select('0f95c0',ordinary),1,b'\x94')
    alter('event nonzero import uses zero equality',select('0f95c0'),1,b'\x94')
    change('event nonzero import tests only low byte',[(raw+select('85c0')['offset'],bytes.fromhex('84c0'))])
    change('event import omits full-word zero extension',[(raw+select('0fb6c0')['offset'],bytes.fromhex('89c090'))])
    backwards=[r for r in body if r['mnemonic']=='jne' and r['operands'][0]['value']<r['offset']]
    need(len(backwards)==1,'one original whole-list preflight backedge')
    predicate('preflight stops after first record',backwards[0],0x84)
    predicate('event offset equal to frames is accepted',following(select('4439c8')),0x87)
    predicate('descending event guard is reversed',following(select('3b842450000000')),0x83)
    indexes=[r for r in body if r['bytes']=='83f802'];need(len(indexes)==2,'preflight/application index guard pair')
    alter('preflight permits third parameter index',indexes[0],2,b'\x03')
    count=following(select('448b942440000000'))
    need(count['bytes']=='4181fa00100000','saved-count load immediately owns count-limit comparison')
    alter('event count 4097 is accepted',count,3,(4097).to_bytes(4,'little'))
    products=[r for r in body if r['mnemonic']=='imul']
    need(len(products)==2 and all(r['bytes']=='486bc00c' for r in products),'two event-stride products')
    alter('application event stride is eight',products[-1],3,b'\x08')
    predicate('equal-frame event is skipped',following(select('4439d8')),0x83)
    alter('event index is loaded as payload',select('458b9108000000'),3,(4).to_bytes(4,'little'))
    increments=[r for r in body if r['bytes']=='83c001'];need(len(increments)==2,'event/frame cursor increments')
    alter('event cursor skips alternating records',increments[0],2,b'\x02')
    change('event store targets readonly input',[(raw+select('4801d0')['offset'],bytes.fromhex('4c01c8'))])
    alter('per-frame on parameter reads off parameter',select('f30f108200000000'),4,(4).to_bytes(4,'little'))
    alter('incoming quiet capture reads current on token',select('f30f108100000000'),3,b'\x82')
    alter('completion reserved word is nonzero',select('c7812c00000000000000'),6,(1).to_bytes(4,'little'))
    alter('quiet commits false instead of true',select('c7811000000001000000'),6,(0).to_bytes(4,'little'))
    alter('completion valid bit is missing',select('83c801'),2,b'\x00')
    alter('public flags overwrite on parameter',select('4189801c000000'),3,(20).to_bytes(4,'little'))
    alter('configured mode restored instead of caller mode',select('0fae9118000000'),3,(28).to_bytes(4,'little'))
    state_load,report_load=select('8b8100000000'),select('8b8120000000')
    need(following(state_load)['bytes']=='41898010000000' and following(report_load)['bytes']=='4189801c000000',
         'complete equal-sized final quiet/report publication pairs')
    change('report is published before final quiet',[(raw+state_load['offset'],code[report_load['offset']:report_load['offset']+13]),
                                                    (raw+report_load['offset'],code[state_load['offset']:state_load['offset']+13])])
    capture,commit,output=select('8b8104000000')['offset'],select('f30f108110000000')['offset'],select('f30f108114000000')['offset']
    need(capture<commit<output and all(not r['mnemonic'].startswith('j') for r in body if capture<=r['offset']<output),
         'closed branch-free capture/commit span')
    change('private quiet commit precedes completion capture',[(raw+capture,code[commit:output]+code[capture:commit])])
    zeros=[r for r in body if r['bytes']=='4183f900'];need(len(zeros)==2,'list/zero frame predicate pair')
    predicate('successful zero enters body',following(zeros[-1]),0x85)
    alter('output stride skips audio words',select('4983c204'),3,b'\x08')
    predicate('frame loop evaluates an extra tick',following(select('3b842418000000')),0x86)
    alter('audio output is negative zero',select('c7811400000000000000'),6,(0x80000000).to_bytes(4,'little'))
    query=next(f for f in functions if f['name']=='aud_query')
    alter('query advertises 48-byte state instead of 44',select('c781080000002c000000',query),6,(48).to_bytes(4,'little'))
    alter('event context overlaps bookkeeping',select('488d8c2460000000'),4,(64).to_bytes(4,'little'))
    xdata=sections[2];need(xdata['name']=='.xdata' and xdata['size']==16,'two owned unwind records')
    need(object_bytes[xdata['raw']:xdata['raw']+16]==bytes.fromhex('0104010004e200000107020007011300'),'original small/large unwind bytes')
    change('ordinary small unwind describes wrong allocation',[(xdata['raw']+5,b'\xd2')])
    change('event large unwind describes wrong allocation',[(xdata['raw']+14,b'\x12\x00')])
    alter('fifth argument reads unowned shadow slot',select('4c8b9424c0000000'),4,(184).to_bytes(4,'little'))
    returns=[r for r in body if r['mnemonic']=='ret'];need(len(returns)==1 and returns[0]['bytes']=='c3','one event return')
    change('event return enters unknown opcode',[(raw+returns[0]['offset'],b'\x06')])
    need(object_bytes[20:28].rstrip(b'\0')==b'.text' and int.from_bytes(object_bytes[36:40],'little')==text['size'],
         'original complete .text extent field')
    change('factory text extent is extended',[(36,(text['size']+1).to_bytes(4,'little'))])
    need(len(answer)==len(MUTATION_STAGES)==34 and {label for label,_ in answer}==set(MUTATION_STAGES),
         'exact reviewed mutation inventory')
    need(len({sha256(data).hexdigest() for _,data in answer})==len(answer),'distinct changed payloads')
    return answer
