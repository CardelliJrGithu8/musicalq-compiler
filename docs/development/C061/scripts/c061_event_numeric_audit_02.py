"""C061 finite raw event arithmetic admission; no tools or generated execution.

Pinned C058/C056 infrastructure is imported normally after origin/hash checks.
This successor owns its frame/CFG policy and numeric interpreter. Independent
literal witnesses and changed-object specifications live in a separately
authored pinned module. No imported module, class, function or constant changes.
"""
from collections import deque
from hashlib import sha256
import importlib
import importlib.util
from pathlib import Path
import sys

ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
EVENT_PATH = ROOT / 'scripts/c058_event_machine_audit_02.py'
EVENT_SHA256 = 'b3aab927b19a26eb6db95396af4c1cb754258f15d830a692e23db36afdb8c619'
WITNESS_PATH = ROOT / 'docs/development/C061/scripts/c061_event_numeric_witness_02.py'
WITNESS_SHA256 = 'eb29470b6bb0611c7d3bdcbe247bf2a41229e6b4876d15268571ef09a0adacdd'
SOURCE_SHA256 = '0c31d3391e52acb40ed6a2c79ed11cf84fa1377e0122bb4ebaeeba29098ed42e'
WORKLOAD = 'C060/EventDyadicCompletion/Native-Legacy-ordinary-events-exact-dyadic-v1'
TEXT_SIZE = 3897
EXPORTS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param',
           'aud_process', 'aud_query_events', 'aud_process_events',
           'aud_completion_info_v1', 'aud_completion_read_v1')
MASK64 = (1 << 64)-1
MAGIC, FINGERPRINT, FP_MODE = 0x41554401, 0x00c95cc1, 0x9fc0
G64 = ['rax','rcx','rdx','rbx','rsp','rbp','rsi','rdi']+['r'+str(i) for i in range(8,16)]
NV = {'rbx','rbp','rsi','rdi','r12','r13','r14','r15'}
ALLOWED = set(('mov movabs movss movd movzx lea cmp test add sub and or xor shl inc dec imul '
               'je jne jb jae jbe ja jmp nop stmxcsr ldmxcsr ret '
               'addss mulss subss cmpless cmpltss').split())
# Exact independent mutation inventory; labels retain their reviewed spelling.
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


def need(ok, message):
    if not ok:
        raise ValueError('C061 event numeric admission refused: '+message)


class CoverageError(ValueError):
    """Keep the complete reached-witness evidence when coverage is refused."""
    def __init__(self, diagnostics):
        self.diagnostics = diagnostics
        sites = ', '.join(hex(row['offset'])+' '+row['function']
                          for row in diagnostics['missing_instructions'])
        super().__init__('C061 event numeric admission refused: every nonpadding decoded '
                         'instruction exercised by finite witness; missing ['+sites+']')


def normal_module(path, wanted):
    """Check physical identity and normal import origin before execution."""
    need(sys.dont_write_bytecode, 'Python -B required for immutable dependencies')
    need(sha256(path.read_bytes()).hexdigest() == wanted, 'physical source pin '+str(path))
    name = path.stem
    previous = list(sys.path)
    try:
        sys.path.insert(0, str(path.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve() == path.resolve(), 'cached module origin')
        spec = importlib.util.find_spec(name)
        need(spec is not None and spec.origin is not None
             and Path(spec.origin).resolve() == path.resolve(), 'normal import lookup origin')
        module = importlib.import_module(name)
        need(Path(module.__file__).resolve() == path.resolve(), 'loaded module origin')
        return module
    finally:
        sys.path[:] = previous


def dependencies():
    base = normal_module(EVENT_PATH, EVENT_SHA256)
    numeric, hashes = base.dependencies()
    complete = {str(EVENT_PATH):EVENT_SHA256}
    complete.update({str(base.DEPENDENCY_ROOT/name):digest for name,digest in hashes.items()})
    return base, numeric, complete

def frames(data,sections,text,functions,relocations,rows,aliases):
    """Closed two-frame numeric successor; only two declared caller-slot reads."""
    by_at = {row['offset']:row for row in rows}
    runtime = {}
    for ordinal,(name,amount) in enumerate((('aud_process',152),('aud_process_events',184))):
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
        expected = bytes([1,7,2,0,7,1,amount//8,0])
        need(data[sections[2]['raw']+unwind:sections[2]['raw']+unwind+8] == expected, 'exact raw Windows unwind allocation')
        runtime[begin] = (end,amount)
    summaries = []
    items = list(functions.items())
    for index,(begin,name) in enumerate(items):
        end = items[index+1][0] if index+1 < len(items) else text['size']
        amount = 152 if name == 'aud_process' else 184 if name == 'aud_process_events' else 0
        need(begin in by_at and (end in by_at or end == text['size']), 'raw function boundaries')
        if amount:
            need(runtime.get(begin) == (end,amount), 'exact complete runtime function range')
            row = by_at[begin]
            need(row['mnemonic'] == 'sub' and row['operands'][0].get('name') == 'rsp'
                 and row['operands'][1].get('value') == amount and row['size'] == 7, 'unwind/raw prolog binding')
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
                        caller = (name == 'aud_process_events' and depth == 184 and operand['index'] is None
                                  and operand['access'] == 'read' and (displacement,size) in ((224,8),(232,4)))
                        need(local or caller, 'direct stack/caller-argument ownership')
            if m in ('addss','mulss','subss','cmpless','cmpltss'):
                need(len(a) == 2 and all(op['kind'] == 'reg' and op['width'] == 128
                     and op['name'].startswith('xmm') for op in a), 'closed scalar register operands')
            if m == 'shl':
                need(len(a) == 2 and a[1]['kind'] == 'imm' and a[1]['value'] in (1,2), 'CFG closed defined SHL counts')
            if m in ('cmp','test','add','sub','and','or','xor','shl'): zf = cf = True
            elif m in ('inc','dec'): zf = True
            elif m == 'imul': zf,cf = False,True
            if m in ('je','jne','jbe','ja'): need(zf, 'CFG use of undefined ZF')
            if m in ('jb','jae','jbe','ja'): need(cf, 'CFG use of undefined CF')
            if m == 'ret':
                need(depth == 0, 'all returns restore entry RSP'); returns += 1; continue
            targets = [a[0]['value']] if m.startswith('j') else []
            if m != 'jmp': targets.append(at+row['size'])
            for target in targets: queue.append((target,depth,zf,cf))
        need(returns > 0 and all(row['offset'] in visited or row['mnemonic'] == 'nop'
             for row in rows if begin <= row['offset'] < end), 'all raw executable instructions CFG reachable')
        summaries.append({'name':name,'begin':begin,'end':end,'frame_bytes':amount,'prolog_size':7 if amount else 0,
                          'xmm_saves':{},'return_count':returns})
    return summaries


def machine_type(base, numeric):
    class Machine(base.Machine):
        """Reuse frozen storage helpers; own every instruction execution step."""
        def call(self,name,rcx=0,rdx=0,r8=0,r9=0,xmm2=0,event_pointer=0,event_count=0):
            need(self.call_count < 512 and self.instruction_steps < 5000000,
                 'finite whole-campaign call/step budget before each call')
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
            self.frame_steps,self.arithmetic_events = [],[]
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
                need(steps <= 500000, 'finite per-call instruction bound')
                need(self.instruction_steps+steps <= 5000000, 'finite whole-campaign instruction bound')
                if name in self.frames and at == self.frames[name]:
                    self.frame_marks.append(len(self.events));self.frame_steps.append(steps)
                following = at+row['size']
                if m == 'nop': pass
                elif m in ('mov','movabs','movzx','movd'): write(a[0],read(a[1]) & ((1 << a[0].get('width',32))-1))
                elif m == 'movss':
                    value = read(a[1]) & 0xffffffff
                    if a[0]['kind'] == a[1]['kind'] == 'reg': value |= read(a[0]) & ~0xffffffff
                    write(a[0],value)
                elif m in ('addss','mulss','subss','cmpless','cmpltss'):
                    need(self.mxcsr == FP_MODE, 'scalar arithmetic inside configured FP scope')
                    left_word,right_word = read(a[0]) & 0xffffffff,read(a[1]) & 0xffffffff
                    left,right = numeric.f32(left_word),numeric.f32(right_word)
                    if m in ('cmpless','cmpltss'):
                        result = left <= right if row['predicate'] == 2 else left < right
                        value = 0xffffffff if result else 0
                    else:
                        # Fraction has no signed zero. Refuse this domain boundary
                        # before multiplication can erase an IEEE negative-zero sign.
                        if m == 'mulss' and (left == 0 or right == 0):
                            need(not ((left_word ^ right_word) >> 31), 'negative-zero product outside finite arithmetic domain')
                        value = numeric.word32(left+right if m == 'addss' else
                                               left*right if m == 'mulss' else left-right)
                    self.arithmetic_events.append((m,at,steps,left_word,right_word,value))
                    # Legacy scalar SSE preserves bits127:32 and EFLAGS. CMPSS
                    # produces a full low-word mask; integer normalization is separate.
                    write(a[0],(read(a[0]) & ~0xffffffff) | value)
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


def structure(object_bytes, listing):
    """Complete raw structure only, deliberately excluding finite semantics."""
    need(type(object_bytes) is bytes and type(listing) is str
         and len(listing) <= 1024*1024, 'bounded immutable object/listing inputs')
    base, numeric, hashes = dependencies()
    sections, text, function_map, relocations = base.coff(object_bytes)
    need(text['size'] == TEXT_SIZE, 'closed C060 complete executable extent')
    code = object_bytes[text['raw']:text['raw']+text['size']]
    decoder = base.decoder_type(numeric)(code)
    rows = []
    while decoder.at < len(code):
        rows.append(decoder.row())
    need(decoder.at == len(code), 'complete sequential raw-byte decoding')
    numeric.prior.bind_listing(rows, listing)
    functions = frames(object_bytes,sections,text,function_map,relocations,rows,numeric.ALIASES)
    for name, context, amount in (('aud_process',64,152),('aud_process_events',96,184)):
        function = next(item for item in functions if item['name'] == name)
        selected = [row for row in rows if function['begin'] <= row['offset'] < function['end']
                    and row['mnemonic'] == 'lea' and row['operands'][0].get('name') == 'rcx']
        need(len(selected) == 1, 'one declared private context base per process')
        operand = selected[0]['operands'][1]
        need(operand['kind'] == 'mem' and operand['access'] == 'address'
             and operand['base'] == 'rsp' and operand['index'] is None
             and operand['displacement'] == context and context+68 <= amount,
             'closed complete 68-byte private context inside process frame')
    return base,numeric,hashes,sections,text,rows,functions


def audit(object_bytes, listing):
    base,numeric,hashes,sections,text,rows,functions = structure(object_bytes,listing)
    witness = normal_module(WITNESS_PATH,WITNESS_SHA256)
    machine = machine_type(base,numeric)(rows,functions,numeric.ALIASES)
    evidence = witness.run(machine)
    need(type(evidence) is dict, 'independent literal witness report')
    executable = {row['offset'] for row in rows if row['mnemonic'] != 'nop'}
    missing = executable-machine.visited
    if missing:
        details = []
        for row in rows:
            if row['offset'] in missing:
                owner = next(function['name'] for function in functions
                             if function['begin'] <= row['offset'] < function['end'])
                details.append(dict(row, function=owner))
        raise CoverageError({'schema':1,'stage':'nonpadding_instruction_coverage',
            'admitted':False,'decoded_instruction_count':len(rows),
            'nonpadding_instruction_count':len(executable),'missing_instruction_count':len(missing),
            'missing_instructions':details,'visited_instruction_sites':sorted(machine.visited),
            'interpreted_calls':machine.call_count,'interpreted_steps':machine.instruction_steps,
            'semantic_witness':evidence,'native_execution':False,'runtime_evidence':False})
    need(machine.call_count <= 512 and machine.instruction_steps <= 5000000,
         'bounded whole finite semantic campaign')
    hashes = dict(hashes, **{str(WITNESS_PATH):WITNESS_SHA256})
    return {'schema':1,'workload':WORKLOAD,'source_sha256':SOURCE_SHA256,
            'object_sha256':sha256(object_bytes).hexdigest(),'dependencies':hashes,
            'machine_admitted':True,'finite_event_only':True,'finite_numeric_only':True,
            'native_execution':False,'runtime_evidence':False,'linked_image':False,
            'general_float_domain':False,'full_public_module_authority':False,
            'scope':'finite exact-dyadic ordinary/event instruction semantics with complete COFF/listing/CFG/frame ownership',
            'instruction_count':len(rows),'text_file_offset':text['raw'],'text_size':text['size'],
            'interpreted_calls':machine.call_count,'interpreted_steps':machine.instruction_steps,
            'exercised_instruction_sites':len(machine.visited),
            'read_instruction_sites':len(machine.read_sites),'write_instruction_sites':len(machine.write_sites),
            'rows':rows,'functions':functions,'literals':[],
            'private_context':{'bytes':68,'saved_mode_offset':44,'mode_offset':48,'report_offset':52,
                               'ordinary_frame':152,'ordinary_context_offset':64,
                               'event_frame':184,'event_context_offset':96},
            'semantic_witness':evidence}


def mutants(object_bytes, listing):
    """Only construct changed immutable COFFs; root regenerates every listing."""
    _,_,_,sections,text,rows,functions = structure(object_bytes,listing)
    witness = normal_module(WITNESS_PATH,WITNESS_SHA256)
    need(witness.MUTATION_STAGES == MUTATION_STAGES, 'reviewed independent mutation stage inventory')
    answer = witness.mutations(object_bytes,rows,functions,text,sections)
    need(type(answer) is list and 1 <= len(answer) <= 64, 'bounded changed-object inventory')
    need({label for label,_ in answer} == set(MUTATION_STAGES)
         and len(answer) == len(MUTATION_STAGES), 'exact unique reviewed mutation labels')
    need(all(stage in ('semantic','structure') for stage in MUTATION_STAGES.values()), 'closed mutation stage names')
    need(all(type(label) is str and type(changed) is bytes and len(changed) == len(object_bytes)
             and changed != object_bytes for label,changed in answer), 'actual same-size changed COFF payloads')
    need(len({sha256(changed).hexdigest() for _,changed in answer}) == len(answer), 'distinct changed payloads')
    return answer

