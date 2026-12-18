"""Finite raw Native Legacy event-completion admission for C057 LatchedBody.

Pure file/byte interpretation: no tool, compiler, loader or executable memory.
The frozen decoder is imported by verified file origin when audit is requested;
no imported module, function, class or constant is replaced or patched.
"""
from collections import deque
from hashlib import sha256
import importlib
import importlib.util
import json
from pathlib import Path
import struct
import sys

DEPENDENCY_ROOT = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts')
DEPENDENCIES = {
    'c037_frame_audit.py': '0c58d94919e7510b474efb0317edbd6f2669abf4e857e02835adae6a77d189e5',
    'c038_stack_alias_audit.py': '507fa6510a84e21037484dc00ca6d2b4e829e3e4ab8446ea265cf172630a8fc1',
    'c039_instruction_bindings.py': '3f25d7341c3a60524a3e42d60b77dcaade53fe38fe447ee52a19d7c2f5d376e7',
    'c054_numeric_audit.py': '6da9ef86a115faffc3e68bb0d3552a75153bb78896cf640dfe2aaf72f460399c',
    'c056_numeric_audit.py': '6583f50826c0a470d3669883e60da416053bfd19fc2807c657f52f603c035bfc',
}
SOURCE_SHA256 = 'd52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411'
WORKLOAD = 'C057/LatchedBody/Native-Legacy-ordinary-events-raw-words-v1'
EXPORTS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param',
           'aud_process', 'aud_query_events', 'aud_process_events',
           'aud_completion_info_v1', 'aud_completion_read_v1')
MASK64 = (1 << 64)-1
MAGIC, FINGERPRINT, FP_MODE, ADDRESS_LIMIT = 0x41554401, 0x00c9882a, 0x9fc0, 0x800000000000
G64 = ['rax','rcx','rdx','rbx','rsp','rbp','rsi','rdi']+['r'+str(i) for i in range(8,16)]
NV = {'rbx','rbp','rsi','rdi','r12','r13','r14','r15'}
ALLOWED = set(('mov movabs movss movd movzx lea cmp test add sub and or xor shl inc dec imul '
               'je jne jb jae jbe ja jmp nop stmxcsr ldmxcsr ret').split())


def need(ok, message):
    if not ok:
        raise ValueError('C058 event machine admission refused: '+message)


def dependencies():
    """Normal imports with pre-execution origin/hash checks, never monkeypatches."""
    need(sys.dont_write_bytecode, 'Python -B required to preserve frozen dependency directories')
    actual = {name: sha256((DEPENDENCY_ROOT/name).read_bytes()).hexdigest() for name in DEPENDENCIES}
    need(actual == DEPENDENCIES, 'immutable dependency SHA closure')
    previous_path = list(sys.path)
    try:
        sys.path.insert(0, str(DEPENDENCY_ROOT))
        for name in DEPENDENCIES:
            module_name = name[:-3]
            expected = (DEPENDENCY_ROOT/name).resolve()
            if module_name in sys.modules:
                need(Path(sys.modules[module_name].__file__).resolve() == expected,
                     'existing dependency has wrong file origin: '+module_name)
            spec = importlib.util.find_spec(module_name)
            need(spec is not None and Path(spec.origin).resolve() == expected,
                 'dependency lookup origin: '+module_name)
            module = importlib.import_module(module_name)
            need(Path(module.__file__).resolve() == expected, 'loaded dependency origin')
        return sys.modules['c056_numeric_audit'], actual
    finally:
        sys.path[:] = previous_path


def decoder_type(prior):
    class Decoder(prior.Decoder):
        """Add only signed IMUL r,r,imm8, with exact raw ModRM/width binding."""
        def row(self):
            start = self.at
            cursor = start
            rex = self.code[cursor] if cursor < len(self.code) and 0x40 <= self.code[cursor] <= 0x4f else 0
            cursor += bool(rex)
            if cursor < len(self.code) and self.code[cursor] == 0x6b:
                self.at = cursor+1
                self.rex = rex
                width = 64 if rex & 8 else 32
                _, destination, source = self.modrm(width)
                need(source['kind'] == 'reg', 'closed IMUL register source')
                immediate = self.integer(1, True) & ((1 << width)-1)
                return {'offset':start, 'size':self.at-start, 'bytes':self.code[start:self.at].hex(),
                        'mnemonic':'imul', 'operands':[destination, source,
                            {'kind':'imm','value':immediate,'width':width}]}
            return super().row()
    return Decoder


def coff(data):
    """Closed deterministic three-section Native COFF; no literal/import scope."""
    need(type(data) is bytes and 140 <= len(data) <= 262144, 'bounded immutable COFF bytes')
    def part(at, size):
        need(0 <= at <= len(data) and 0 <= size <= len(data)-at, 'COFF extent')
        return data[at:at+size]
    def u16(at): return int.from_bytes(part(at,2),'little')
    def u32(at): return int.from_bytes(part(at,4),'little')
    machine,count,stamp,sym_at,sym_count,optional,flags = struct.unpack('<HHIIIHH',part(0,20))
    need((machine,count,stamp,optional,flags) == (0x8664,3,0,0,0), 'exact original COFF header')
    need(sym_at >= 140 and 10 <= sym_count <= 64, 'bounded symbol table')
    part(sym_at,18*sym_count)
    strings = sym_at+18*sym_count
    string_size = u32(strings)
    need(string_size >= 4 and strings+string_size == len(data), 'complete owned string table/EOF')
    def name(raw):
        if raw[:4] == b'\0'*4:
            offset = int.from_bytes(raw[4:],'little')
            need(4 <= offset < string_size, 'long symbol name offset')
            tail = part(strings+offset,string_size-offset)
            need(b'\0' in tail, 'long symbol terminator')
            raw = tail.split(b'\0',1)[0]
        else:
            raw = raw.split(b'\0',1)[0]
        try: return raw.decode('ascii')
        except UnicodeError: raise ValueError('C058 event machine admission refused: ASCII COFF name')
    sections,extents = [],[(0,140),(sym_at,len(data))]
    for index,expected in enumerate(('.text','.pdata','.xdata')):
        at = 20+index*40
        size,raw,rel,rc = u32(at+16),u32(at+20),u32(at+24),u16(at+32)
        characteristics = u32(at+36)
        need(name(part(at,8)) == expected and u32(at+8) == u32(at+12) == u32(at+28) == u16(at+34) == 0,
             'closed section header')
        need(characteristics == (0x60500020 if index == 0 else 0x40300040), 'section permission/alignment policy')
        need(size > 0 and raw >= 140, 'nonempty owned section')
        part(raw,size); extents.append((raw,raw+size))
        need(rc == (6 if index == 1 else 0), 'relocation counts')
        if rc:
            part(rel,rc*10); extents.append((rel,rel+rc*10))
        else:
            need(rel == 0, 'no unowned relocation pointer')
        sections.append({'name':expected,'size':size,'raw':raw,'rel':rel,'rc':rc,
                         'flags':characteristics,'index':index})
    for index,(a,b) in enumerate(extents):
        for c,d in extents[index+1:]: need(b <= c or d <= a, 'nonoverlapping COFF ownership')
    owned = set()
    for a,b in extents: owned.update(range(a,b))
    need(all(byte == 0 for index,byte in enumerate(data) if index not in owned), 'inert COFF alignment gaps')
    symbols,functions = {},{}
    for index in range(sym_count):
        at = sym_at+18*index
        n,value,section = name(part(at,8)),u32(at+8),int.from_bytes(part(at+12,2),'little',signed=True)
        ty,storage,aux = u16(at+14),data[at+16],data[at+17]
        need(1 <= section <= 3 and aux == 0 and value <= sections[section-1]['size'], 'defined nonaux symbol')
        symbols[index] = {'name':n,'value':value,'section':section}
        if storage == 2:
            need(ty == 0x20 and section == 1 and n in EXPORTS and value not in functions
                 and n not in functions.values(), 'ten unique external function symbols')
            functions[value] = n
        else:
            need(storage == 3 and ty == 0 and
                 n in ('aud_process$end','aud_process_events$end','.xdata$aud_process','.xdata$aud_process_events'),
                 'closed static runtime symbol')
    functions = dict(sorted(functions.items()))
    need(tuple(functions.values()) == EXPORTS and min(functions) == 0 and sym_count == 14,
         'complete ordered ten-function partition and four runtime labels')
    relocations = {0:{},1:{},2:{}}
    pdata = sections[1]
    need(pdata['size'] == 24 and sections[2]['size'] == 16, 'two runtime/unwind records')
    for index in range(6):
        at = pdata['rel']+10*index
        site,symbol,kind = struct.unpack('<IIH',part(at,10))
        need(site in (0,4,8,12,16,20) and site not in relocations[1] and symbol in symbols and kind == 3,
             'unique runtime ADDR32NB field')
        target = symbols[symbol]
        relocations[1][site] = {'section':target['section']-1,'value':target['value'],
                                'symbol':target['name'],'kind':kind}
    return sections,sections[0],functions,relocations


def frames(data,sections,text,functions,relocations,rows,aliases):
    """Closed successor of C054 frame/CFG checks with two owned caller reads."""
    by_at = {row['offset']:row for row in rows}
    runtime = {}
    for ordinal,(name,amount) in enumerate((('aud_process',136),('aud_process_events',168))):
        position = ordinal*12
        rr = relocations[1]
        values = [rr[position+k]['value']+int.from_bytes(data[sections[1]['raw']+position+k:sections[1]['raw']+position+k+4],'little')
                  for k in (0,4,8)]
        begin,end,unwind = values
        need(rr[position]['section'] == rr[position+4]['section'] == 0 and rr[position+8]['section'] == 2,
             'runtime target sections')
        need(functions.get(begin) == name and unwind == ordinal*8, 'runtime function/unwind identity')
        expected = bytes([1,7,2,0,7,1,amount//8,0])
        need(data[sections[2]['raw']+unwind:sections[2]['raw']+unwind+8] == expected, 'exact raw Windows unwind allocation')
        runtime[begin] = (end,amount)
    summaries = []
    items = list(functions.items())
    for index,(begin,name) in enumerate(items):
        end = items[index+1][0] if index+1 < len(items) else text['size']
        amount = 136 if name == 'aud_process' else 168 if name == 'aud_process_events' else 0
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
                        caller = (name == 'aud_process_events' and depth == 168 and operand['index'] is None
                                  and operand['access'] == 'read' and (displacement,size) in ((208,8),(216,4)))
                        need(local or caller, 'direct stack/caller-argument ownership')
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


class Machine:
    """Integer/raw-word interpreter over explicit virtual memory domains only."""
    STATE,OUTPUT,QUERY,REPORT,EVENTS,STACK = 0x200000,0x300000,0x400000,0x500000,0x600000,0x800008
    def __init__(self,rows,functions,aliases=None):
        self.rows = {row['offset']:row for row in rows}
        self.functions = {row['name']:row for row in functions}
        self.aliases = dependencies()[0].ALIASES if aliases is None else aliases
        self.memory,self.regions = {},[]
        for name,begin,size,writable in (('state',self.STATE,48,True),('output',self.OUTPUT,256,True),
                ('query',self.QUERY,48,True),('report',self.REPORT,24,True),('events',self.EVENTS,49152,False)):
            self.map(name,begin,size,writable)
        self.visited,self.read_sites,self.write_sites = set(),set(),set()
        self.call_count,self.instruction_steps = 0,0
        self.entry_mxcsr = 0x1f80
        self.case_records = []
        self.frames = {}
        for name in ('aud_process','aud_process_events'):
            function = self.functions[name]
            selected = [row for row in rows if function['begin'] <= row['offset'] < function['end']
                        and row['mnemonic'] == 'movss' and row['operands'][0].get('name') == 'xmm0'
                        and row['operands'][1]['kind'] == 'mem' and row['operands'][1]['base'] == 'rcx'
                        and row['operands'][1]['displacement'] == 0]
            need(len(selected) == 1, 'one raw DAG entry per process')
            self.frames[name] = selected[0]['offset']
    def map(self,name,begin,size,writable):
        need(0 <= begin < begin+size <= MASK64 and
             all(begin+size <= start or start+length <= begin for _,start,length,_ in self.regions), 'disjoint virtual memory domains')
        self.regions.append((name,begin,size,writable))
        for offset in range(size): self.memory[begin+offset] = 0xa5
    def raw(self,address,size,value=None):
        if value is None: return int.from_bytes(bytes(self.memory[address+i] for i in range(size)),'little')
        for i,byte in enumerate(int(value).to_bytes(size,'little')): self.memory[address+i] = byte
    def words(self,address,count): return [self.raw(address+i*4,4) for i in range(count)]
    def put_words(self,address,words):
        for i,value in enumerate(words): self.raw(address+i*4,4,value)
    def external_bytes(self):
        return {address:value for address,value in self.memory.items() if not self.STACK-4096 <= address < self.STACK+64}
    def call(self,name,rcx=0,rdx=0,r8=0,r9=0,xmm2=0,event_pointer=0,event_count=0):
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
            if name in self.frames and at == self.frames[name]: self.frame_marks.append(len(self.events))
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


def semantic_witness(rows,functions,aliases):
    """Independent literal LatchedBody map, raw u32 operations, finite inputs."""
    machine = Machine(rows,functions,aliases)
    S,O,Q,R,E = machine.STATE,machine.OUTPUT,machine.QUERY,machine.REPORT,machine.EVENTS
    assertions,ordered_frames,publications = 0,0,0
    def check(ok,label):
        nonlocal assertions
        need(ok,'finite raw-word witness: '+label); assertions += 1
    def state(): return machine.words(S,12)
    def external(events): return [event for event in events if event[0] == 'write' and event[6] not in ('stack','caller')]
    def compact(events): return [(event[2],event[3],event[4]) for event in events]
    def invoke(label,name,expected,*args,no_reads=False,writes=None,**kwargs):
        before = machine.external_bytes()
        result = machine.call(name,*args,**kwargs)
        check(result == expected,label+' status')
        writes_seen = external(machine.events)
        if expected != 0:
            check(not writes_seen and machine.external_bytes() == before,label+' no rejected external write events')
            check(not machine.frame_marks and not machine.mode_events,label+' rejection bypasses body/FP')
        if no_reads:
            check(not [event for event in machine.events if event[0] == 'read' and event[6] not in ('stack','caller')],
                  label+' placement rejected before dereference')
        if writes is not None: check(compact(writes_seen) == writes,label+' exact external writes')
        if name == 'aud_process_events':
            caller = [event for event in machine.events if event[0] == 'read' and event[6] == 'caller']
            check(compact(caller) == [(machine.STACK+40,8,kwargs.get('event_pointer',0) & MASK64),
                                      (machine.STACK+48,4,kwargs.get('event_count',0) & 0xffffffff)],label+' exact two incoming argument reads')
        digest = sha256(json.dumps(machine.events,separators=(',',':')).encode()).hexdigest()
        machine.case_records.append({'label':label,'function':name,'status':result,'caller_mxcsr':machine.entry_mxcsr,
                                     'interpreted_frames':len(machine.frame_marks),'external_stores':len(writes_seen),
                                     'trace_sha256':digest})
        return result
    def prepare(capacity=64,rate=0x473b8000):
        expected = [MAGIC,capacity,rate,FINGERPRINT,0,0,0,0,0,0,0,0]
        invoke('prepare-'+str(capacity)+'-'+hex(rate),'aud_prepare',0,S,48,r9=capacity,xmm2=rate,
               writes=[(S+4*i,4,value) for i,value in enumerate(expected)])
        check(state() == expected,'literal complete prepared instance')
    def set_params(values):
        for index,value in enumerate(values):
            previous = state()
            invoke('set-param-'+str(index)+'-'+hex(value),'aud_set_param',0,S,index,xmm2=value,
                   writes=[(S+24+4*index,4,value)])
            expected = list(previous); expected[6+index] = value
            check(state() == expected,'raw parameter replacement preserves state/report')
    def process(label,length,events=None,event_pointer=None):
        nonlocal ordered_frames,publications
        is_event = events is not None
        events = list(events or [])
        pointer = E if event_pointer is None else event_pointer
        need(not events or is_event,'event invocation selection')
        if is_event and events:
            machine.put_words(pointer,[word for row in events for word in row])
        previous = state()
        machine.put_words(O,[0xa5a5a5a5]*64)
        name = 'aud_process_events' if is_event else 'aud_process'
        kwargs = {'event_pointer':pointer,'event_count':len(events)} if is_event else {}
        invoke(label,name,0,S,0,O,length,**kwargs)
        trace = machine.events
        check(len(machine.frame_marks) == length,label+' exactly requested DAG evaluations')
        if not length:
            check(not external(trace) and not machine.mode_events,label+' zero emits no external writes/FP activity')
            check(state() == previous and machine.words(O,64) == [0xa5a5a5a5]*64,label+' zero retains complete storage')
            return state(),machine.words(O,64)
        frame_bytes = 168 if is_event else 136
        context = machine.STACK-frame_bytes+(96 if is_event else 64)
        params,incoming,report = list(previous[6:8]),list(previous[4:6]),list(previous[8:12])
        expected_public,outputs,preceding_output = [],[], -1
        event_cursor = 0
        payload_reads = {}
        for clock,event in enumerate(trace):
            if event[0] == 'read' and pointer <= event[2] < pointer+12*len(events) and (event[2]-pointer)%12 == 8:
                payload_reads.setdefault(event[2],[]).append((clock,event))
        first_mode_save = machine.mode_events[0][1] if machine.mode_events else -1
        if is_event:
            prefix = [event for event in trace if event[0] == 'read' and pointer <= event[2] < pointer+12*len(events)
                      and event[5] < first_mode_save]
            # Validation reads offset then index for every complete record.
            wanted = [item for i,row in enumerate(events) for item in
                      ((pointer+12*i,4,row[0]),(pointer+12*i+4,4,row[1]))]
            check(compact(prefix) == wanted,label+' complete ordered list validated before FP/mutation')
        for frame_index,start in enumerate(machine.frame_marks):
            applied = []
            while event_cursor < len(events) and events[event_cursor][0] == frame_index:
                _,index,value = events[event_cursor]
                params[index] = value
                applied.append((S+24+4*index,4,value))
                # The payload must be read from this actual readonly record,
                # after preflight and before that frame's DAG entry.
                payload = payload_reads.get(pointer+12*event_cursor+8,[])
                check(len(payload) == 1 and preceding_output < payload[0][0] < start
                      and payload[0][1][3:5] == (4,value),label+' raw event payload read once before frame')
                event_cursor += 1
            before_frame = [event for event in trace[preceding_output+1:start]
                            if event[0] == 'write' and event[6] == 'state']
            check(compact(before_frame) == applied,label+' same-frame ordered event writes precede evaluation')
            expected_public += applied
            end = next((index for index in range(start,len(trace))
                        if trace[index][0] == 'write' and trace[index][2] == O+frame_index*4),None)
            check(end is not None,label+' one frame output reached')
            body = trace[start:end+1]
            reads = [event for event in body if event[0] == 'read' and event[6] == 'state']
            check(compact(reads) == [(S+24,4,params[0]),(S+28,4,params[1])],label+' both per-frame raw volatile parameter reads')
            scratch = [event for event in body if event[0] == 'write' and context+8 <= event[2] < context+32]
            check(compact(scratch) == [(context+8+4*i,4,value) for i,value in enumerate(incoming+params+[1,0])],
                  label+' six source-bound evaluated DAG words')
            report = [3,incoming[0],incoming[1],0]
            captures = [(index,event) for index,event in enumerate(body)
                        if event[0] == 'write' and context+40 <= event[2] < context+56]
            check(compact([event for _,event in captures]) == [(context+40+4*i,4,value) for i,value in enumerate(report)],
                  label+' exactly four ordered raw report captures')
            commits = [(index,event) for index,event in enumerate(body)
                       if event[0] == 'write' and context <= event[2] < context+8]
            check(compact([event for _,event in commits]) == [(context,4,params[0]),(context+4,4,params[1])],
                  label+' both deferred commits use current parameters')
            check(max(index for index,_ in captures) < min(index for index,_ in commits)
                  and max(index for index,_ in commits) < len(body)-1,label+' capture before commits before output')
            check(body[-1][3:5] == (4,0) and all(event[7] == FP_MODE for event in body),label+' positive-zero audio in configured FP scope')
            incoming = list(params); outputs.append(0); preceding_output = end; ordered_frames += 1
        check(event_cursor == len(events),label+' every immutable input event consumed')
        expected_public += [(S+16,4,incoming[0]),(S+20,4,incoming[1])]
        expected_public += [(S+32+4*i,4,value) for i,value in enumerate(report)]
        writes = external(trace)
        check(compact([event for event in writes if event[6] == 'state']) == expected_public,
              label+' exact public parameter then state/report writes')
        check(compact([event for event in writes if event[6] == 'output']) == [(O+4*i,4,0) for i in range(length)],
              label+' exact complete audio extent')
        check(all(event[6] in ('state','output') for event in writes),label+' no query/event/canary writes during processing')
        loads = [event for event in machine.mode_events if event[0] == 'load']
        check([event[3] for event in machine.mode_events] == [machine.entry_mxcsr,FP_MODE,machine.entry_mxcsr]
              and len(loads) == 2,label+' save/set/complete caller-mode restoration')
        publication = [event for event in writes if event[6] == 'state' and event[2] not in (S+24,S+28)]
        check(trace[preceding_output][5] < loads[-1][1] < publication[0][5]
              and all(event[7] == machine.entry_mxcsr for event in publication),label+' final output then FP restore then publication')
        expected_state = previous[:4]+incoming+params+report
        check(state() == expected_state,label+' complete final raw public state')
        check(machine.words(O,64) == outputs+[0xa5a5a5a5]*(64-length),label+' exact output/tail raw words')
        publications += 1
        return state(),machine.words(O,64)

    invoke('query','aud_query',0,Q,48,writes=[(Q+4*i,4,value) for i,value in enumerate([1,48,48,4,2,0,1,4096,0,0,8000,192000])])
    invoke('query-events','aud_query_events',0,Q,20,writes=[(Q+4*i,4,value) for i,value in enumerate([1,20,12,4,4096])])
    invoke('completion-info','aud_completion_info_v1',0,R,24,writes=[(R+4*i,4,value) for i,value in enumerate([1,16,1,0,1,0])])
    prepare()
    timeline = [(0,0,0x3f800000),(0,0,0x80000000),(0,1,0x7f812345),
                (1,1,0xffc54321),(2,0,0x40000000),(2,1,0x7fc12345)]
    whole,_ = process('literal-first-same-last-three-frame-timeline',3,timeline)
    check(whole[4:] == [0x40000000,0x7fc12345,0x40000000,0x7fc12345,3,0x80000000,0xffc54321,0],
          'literal independent final timeline state/report')
    process('one-frame-empty-followup-observes-last-frame-tokens',1,[])
    check(state()[8:] == [3,0x40000000,0x7fc12345,0],'literal following-frame raw token lag')
    invoke('read-completion','aud_completion_read_v1',0,S,R,16,
           writes=[(R+4*i,4,value) for i,value in enumerate(state()[8:])])
    check(machine.words(R,4) == state()[8:],'completion read returns exact public report')
    prepare()
    for label,length,events in [('partition-first',1,[row for row in timeline if row[0] == 0]),
                                ('partition-zero',0,[]),
                                ('partition-rest',2,[(f-1,i,v) for f,i,v in timeline if f >= 1])]:
        process(label,length,events)
    check(state() == whole,'whole versus rebased mixed/zero partition equivalence')
    for length in (0,1,2,3,8,64):
        prepare(); set_params([0x80000000,0x7f812345])
        ordinary = process('ordinary-empty-comparison-'+str(length),length)
        prepare(); set_params([0x80000000,0x7f812345])
        event = process('events-empty-comparison-'+str(length),length,[])
        check(ordinary == event,'empty event and ordinary whole-storage equivalence '+str(length))
    for mode in (0x1f80,0x1fbf,0x3fbf,0x7fc0,0xffff):
        machine.entry_mxcsr = mode
        prepare(); process('full-caller-mode-'+hex(mode),3,timeline)
        process('zero-full-caller-mode-'+hex(mode),0,[])
    machine.entry_mxcsr = 0x1f80
    # One positive count-limit boundary; no Cartesian replay of old campaigns.
    prepare(1)
    maximal = [(0,i & 1,(0x80000000+i) & 0xffffffff) for i in range(4096)]
    process('4096-ordered-same-frame-records',1,maximal)
    check(state()[4:8] == [0x80000ffe,0x80000fff,0x80000ffe,0x80000fff],'literal count-limit final words')
    edge = ADDRESS_LIMIT-12
    machine.map('events-at-address-limit',edge,12,False)
    prepare(); process('readonly-event-extent-ends-exactly-at-user-limit',1,[(0,0,0x7fc12345)],edge)
    for capacity,rate in ((1,0x45fa0000),(4096,0x483b8000)):
        prepare(capacity,rate); process('capacity-rate-inclusive-boundary-'+str(capacity),0,[])

    invalid = [
        ('query-null','aud_query',1,(0,48),{},True),
        ('query-unaligned','aud_query',1,(Q+1,48),{},True),
        ('query-too-short','aud_query',1,(Q,47),{},True),
        ('query-events-null','aud_query_events',1,(0,20),{},True),
        ('query-events-too-short','aud_query_events',1,(Q,19),{},True),
        ('info-size','aud_completion_info_v1',1,(R,23),{},True),
        ('info-null','aud_completion_info_v1',3,(0,24),{},True),
        ('prepare-size','aud_prepare',1,(S,47),{'r9':64,'xmm2':0x473b8000},True),
        ('prepare-zero-capacity','aud_prepare',1,(S,48),{'r9':0,'xmm2':0x473b8000},True),
        ('prepare-over-capacity','aud_prepare',1,(S,48),{'r9':4097,'xmm2':0x473b8000},True),
        ('prepare-nan-rate','aud_prepare',1,(S,48),{'r9':64,'xmm2':0x7fc12345},True),
        ('prepare-zero-rate','aud_prepare',1,(S,48),{'r9':64,'xmm2':0},True),
        ('prepare-rate-below-minimum','aud_prepare',1,(S,48),{'r9':64,'xmm2':0x45f9ffff},True),
        ('prepare-rate-above-maximum','aud_prepare',1,(S,48),{'r9':64,'xmm2':0x483b8001},True),
    ]
    for label,name,status,args,kwargs,no_reads in invalid: invoke(label,name,status,*args,no_reads=no_reads,**kwargs)
    prepare()
    for pointer in (0,S+1,ADDRESS_LIMIT-44,ADDRESS_LIMIT,MASK64-15):
        for name,args,kwargs,status in (
            ('aud_prepare',(pointer,48),{'r9':64,'xmm2':0x473b8000},1),
            ('aud_reset',(pointer,),{},1),('aud_release',(pointer,),{},1),
            ('aud_set_param',(pointer,0),{},1),('aud_process',(pointer,0,O,0),{},1),
            ('aud_process_events',(pointer,0,O,0),{'event_pointer':0,'event_count':0},1),
            ('aud_completion_read_v1',(pointer,R,16),{},3),
        ):
            invoke('state-placement-'+hex(pointer)+'-'+name,name,status,*args,no_reads=True,**kwargs)
    for name,kwargs in (('aud_process',{}),('aud_process_events',{'event_pointer':MASK64,'event_count':0})):
        before = state()
        invoke('zero-ignores-output-and-empty-list-pointer-'+name,name,0,S,0,0,0,writes=[],**kwargs)
        check(state() == before and not machine.frame_marks and not machine.mode_events,
              'zero retains full state/report without output/list/FP access')
    for label,name,status,args,kwargs in [
        ('ordinary-capacity','aud_process',2,(S,0,O,65),{}),
        ('ordinary-hard-frames','aud_process',2,(S,0,O,4097),{}),
        ('ordinary-null-output','aud_process',3,(S,0,0,1),{}),
        ('ordinary-unaligned-output','aud_process',3,(S,0,O+1,1),{}),
        ('ordinary-output-alias-state','aud_process',3,(S,0,S,1),{}),
        ('setter-index','aud_set_param',2,(S,2),{}),
        ('reader-size','aud_completion_read_v1',1,(S,R,15),{}),
        ('reader-null','aud_completion_read_v1',3,(S,0,16),{}),
        ('reader-state-alias','aud_completion_read_v1',3,(S,S,16),{}),
        ('events-frame-capacity','aud_process_events',2,(S,0,O,65),{'event_pointer':E,'event_count':0}),
        ('events-hard-frames','aud_process_events',2,(S,0,O,4097),{'event_pointer':E,'event_count':0}),
        ('events-zero-with-list','aud_process_events',4,(S,0,O,0),{'event_pointer':E,'event_count':1}),
        ('events-count-over-limit','aud_process_events',4,(S,0,O,1),{'event_pointer':E,'event_count':4097}),
        ('events-null-list','aud_process_events',4,(S,0,O,1),{'event_pointer':0,'event_count':1}),
        ('events-unaligned-list','aud_process_events',4,(S,0,O,1),{'event_pointer':E+1,'event_count':1}),
        ('events-list-alias-state','aud_process_events',4,(S,0,O,1),{'event_pointer':S,'event_count':1}),
        ('events-list-alias-output','aud_process_events',4,(S,0,E,1),{'event_pointer':E,'event_count':1}),
        ('events-list-extent-crosses-limit','aud_process_events',4,(S,0,O,1),{'event_pointer':ADDRESS_LIMIT-8,'event_count':1}),
        ('events-list-at-limit','aud_process_events',4,(S,0,O,1),{'event_pointer':ADDRESS_LIMIT,'event_count':1}),
        ('events-null-output-empty-list','aud_process_events',3,(S,0,0,1),{'event_pointer':0,'event_count':0}),
        ('events-output-extent-crosses-limit','aud_process_events',3,(S,0,ADDRESS_LIMIT-4,2),{'event_pointer':0,'event_count':0}),
        ('events-output-alias-state-empty-list','aud_process_events',3,(S,0,S+16,1),{'event_pointer':0,'event_count':0}),
    ]: invoke(label,name,status,*args,**kwargs)
    for label,events in (
        ('invalid-tail-offset-equal-frames',[(0,0,0x3f800000),(3,1,0x40000000)]),
        ('invalid-tail-offset-over-frames',[(0,0,0x3f800000),(4,1,0x40000000)]),
        ('invalid-tail-descending',[(1,0,0x3f800000),(0,1,0x40000000)]),
        ('invalid-tail-index',[(0,0,0x3f800000),(2,2,0x40000000)]),
        ('invalid-tail-huge-index',[(0,0,0x3f800000),(2,0xffffffff,0x40000000)]),
    ):
        machine.put_words(E,[word for row in events for word in row])
        invoke(label,'aud_process_events',4,S,0,O,3,event_pointer=E,event_count=len(events))
    for index in range(4):
        prepare(); damaged = state(); damaged[index] = 0; machine.put_words(S,damaged)
        for name,args,kwargs in [('aud_process',(S,0,O,1),{}),
                ('aud_process_events',(S,0,O,1),{'event_pointer':E,'event_count':0}),
                ('aud_reset',(S,),{}),('aud_release',(S,),{}),('aud_set_param',(S,0),{}),
                ('aud_completion_read_v1',(S,R,16),{})]:
            invoke('header-'+str(index)+'-'+name,name,1,*args,**kwargs)
    prepare(); set_params([0x7f812345,0x80000000]); process('before-reset',2,[])
    previous = state()
    wanted = [(S+16,4,0),(S+20,4,0)]+[(S+32+4*i,4,0) for i in range(4)]
    invoke('reset','aud_reset',0,S,writes=wanted)
    check(state() == previous[:4]+[0,0]+previous[6:8]+[0,0,0,0],'reset preserves parameters and clears state/report')
    process('after-reset',1,[])
    previous = state(); invoke('release','aud_release',0,S,writes=[(S,4,0)])
    check(state() == [0]+previous[1:],'release only invalidates magic')
    return {'case_count':machine.call_count,'assertion_count':assertions,'raw_instruction_steps':machine.instruction_steps,
            'unique_instruction_sites':len(machine.visited),'read_sites':sorted(machine.read_sites),'write_sites':sorted(machine.write_sites),
            'capture_before_commit_frames':ordered_frames,'ordered_publication_calls':publications,
            'caller_modes':[0x1f80,0x1fbf,0x3fbf,0x7fc0,0xffff],
            'per_frame_ordered_events_before_evaluation':True,'per_frame_raw_parameter_reads':True,
            'private_capture_before_commit_output':True,'public_fp_then_state_then_report':True,
            'whole_list_rejection_without_external_stores':True,'zero_no_external_stores_or_fp':True,
            'readonly_event_memory':True,'exact_two_caller_argument_slots':True,
            'empty_events_ordinary_equivalence':True,'max_positive_event_count':4096,'max_positive_frames':64,
            'finite_raw_word_domain':True,'general_float_domain':False,'native_execution':False,
            'cases':machine.case_records}


def structure(object_bytes,listing):
    prior,hashes = dependencies()
    sections,text,function_map,relocations = coff(object_bytes)
    code = object_bytes[text['raw']:text['raw']+text['size']]
    decoder = decoder_type(prior)(code); rows = []
    while decoder.at < len(code): rows.append(decoder.row())
    need(decoder.at == len(code), 'complete sequential raw-byte decoding')
    prior.prior.bind_listing(rows,listing)
    functions = frames(object_bytes,sections,text,function_map,relocations,rows,prior.ALIASES)
    return prior,hashes,sections,text,rows,functions


def audit(object_bytes,listing):
    prior,hashes,sections,text,rows,functions = structure(object_bytes,listing)
    witness = semantic_witness(rows,functions,prior.ALIASES)
    return {'schema':1,'workload':WORKLOAD,'source_sha256':SOURCE_SHA256,
            'object_sha256':sha256(object_bytes).hexdigest(),'dependencies':hashes,
            'dependency_root':str(DEPENDENCY_ROOT),'machine_admitted':True,'finite_event_only':True,
            'native_execution':False,'runtime_evidence':False,'linked_image':False,'general_float_domain':False,
            'scope':'finite LatchedBody raw-word ordinary/event semantics and complete COFF/listing/CFG/frame ownership',
            'instruction_count':len(rows),'text_file_offset':text['raw'],'text_size':text['size'],
            'rows':rows,'functions':functions,'literals':[],
            'private_context':{'bytes':56,'saved_mode_offset':32,'mode_offset':36,'report_offset':40,
                               'ordinary_frame':136,'ordinary_context_offset':64,'event_frame':168,'event_context_offset':96},
            'semantic_witness':witness}


def mutants(object_bytes,listing):
    """Twenty-six changed COFFs; root must independently regenerate listings.

    Controls are never linked/loaded/executed. Selection decodes the original
    object but does not replay the positive semantic witness. Each tuple is
    (descriptive_label, immutable_changed_object_bytes).
    """
    _,_,sections,text,rows,functions = structure(object_bytes,listing)
    process = next(function for function in functions if function['name'] == 'aud_process_events')
    body = [row for row in rows if process['begin'] <= row['offset'] < process['end']]
    raw = text['raw']; answer = []
    def select(code):
        selected = [row for row in body if row['bytes'] == code]
        need(len(selected) == 1, 'unique original raw control selector: '+code)
        return selected[0]
    def next_row(row):
        return next(candidate for candidate in body if candidate['offset'] == row['offset']+row['size'])
    def change(label,edits):
        changed = bytearray(object_bytes)
        for offset,replacement in edits:
            need(0 <= offset <= len(changed)-len(replacement), 'bounded mutant edit')
            changed[offset:offset+len(replacement)] = replacement
        need(len(changed) == len(object_bytes) and bytes(changed) != object_bytes, 'extent-preserving actual changed COFF')
        answer.append((label,bytes(changed)))
    def alter(label,row,offset,replacement):
        code = bytearray.fromhex(row['bytes'])
        need(0 <= offset <= len(code)-len(replacement), 'instruction-relative control extent')
        code[offset:offset+len(replacement)] = replacement
        change(label,[(raw+row['offset'],bytes(code))])
    def predicate(label,row,opcode):
        code = bytearray.fromhex(row['bytes'])
        need(len(code) == 6 and code[0] == 0x0f and 0x80 <= code[1] <= 0x8f, 'closed near conditional mutant')
        alter(label,row,1,bytes([opcode]))

    backward = [row for row in body if row['mnemonic'] == 'jne' and row['operands'][0]['value'] < row['offset']]
    need(len(backward) == 1, 'one whole-list preflight backedge')
    predicate('preflight-stops-after-first-record',backward[0],0x84)
    predicate('offset-equal-to-frames-is-accepted',next_row(select('4439c8')),0x87)
    predicate('descending-list-guard-is-reversed',next_row(select('3b842450000000')),0x83)
    index_compares = [row for row in body if row['bytes'] == '83f802']
    need(len(index_compares) == 2, 'preflight and application index guards')
    alter('preflight-allows-third-parameter-index',index_compares[0],2,b'\x03')
    count = next_row(select('448b942440000000'))
    need(count['bytes'] == '4181fa00100000' and count['mnemonic'] == 'cmp',
         'event-count limit immediately follows the unique saved-count load')
    alter('event-count-4097-is-accepted',count,3,(4097).to_bytes(4,'little'))
    products = [row for row in body if row['mnemonic'] == 'imul']
    need(len(products) == 2 and all(row['bytes'] == '486bc00c' for row in products), 'two closed record-stride products')
    alter('application-record-stride-eight',products[-1],3,b'\x08')
    predicate('equal-frame-event-is-skipped',next_row(select('4439d8')),0x83)
    alter('event-index-loaded-as-token-payload',select('458b9108000000'),3,(4).to_bytes(4,'little'))
    increments = [row for row in body if row['bytes'] == '83c001']
    need(len(increments) == 2, 'event and frame cursor increments')
    alter('event-cursor-skips-alternating-records',increments[0],2,b'\x02')
    # R9 still owns this immutable event record; replacing RDX with R9 makes
    # the machine try to overwrite the readonly record, even for equal data.
    event_destination = select('4801d0')
    change('event-parameter-store-targets-readonly-list',[(raw+event_destination['offset'],bytes.fromhex('4c01c8'))])
    parameter_read = select('f30f108200000000')
    change('one-per-frame-volatile-read-is-erased',[(raw+parameter_read['offset'],b'\x90'*parameter_read['size'])])
    alter('capture-current-on-parameter-instead-of-incoming-token',select('8b8108000000'),2,(16).to_bytes(4,'little'))
    alter('completion-root-is-false',select('c7811800000001000000'),6,(0).to_bytes(4,'little'))
    alter('private-reserved-report-word-is-nonzero',select('c7813400000000000000'),6,(1).to_bytes(4,'little'))
    alter('on-state-commits-off-parameter',select('f30f108110000000'),4,(20).to_bytes(4,'little'))
    alter('public-flags-overwrite-on-token-field',select('41898020000000'),3,(36).to_bytes(4,'little'))
    alter('restore-configured-mode-instead-of-caller',select('0fae9120000000'),3,(36).to_bytes(4,'little'))
    state_load = select('8b8100000000')
    report_load = select('8b8128000000')
    code = object_bytes[raw:raw+text['size']]
    state_pair = code[state_load['offset']:state_load['offset']+13]
    report_pair = code[report_load['offset']:report_load['offset']+13]
    need(next_row(state_load)['bytes'] == '41898010000000' and next_row(report_load)['bytes'] == '41898020000000',
         'complete equal-size state/report load-store pairs')
    change('final-report-published-before-final-state',[(raw+state_load['offset'],report_pair),(raw+report_load['offset'],state_pair)])
    capture = select('8b8118000000')['offset']
    commits = select('f30f108110000000')['offset']
    output_load = select('f30f10811c000000')['offset']
    need(capture < commits < output_load and all(not row['mnemonic'].startswith('j')
         for row in body if capture <= row['offset'] < output_load), 'branch-free capture/commit span')
    change('private-commits-precede-complete-capture',[(raw+capture,code[commits:output_load]+code[capture:commits])])
    alter('completion-valid-bit-is-missing',select('83c801'),2,b'\x00')
    zero_tests = [row for row in body if row['bytes'] == '4183f900']
    need(len(zero_tests) == 2, 'zero/list and successful-zero branches')
    predicate('successful-zero-enters-body',next_row(zero_tests[-1]),0x85)
    alter('output-stride-skips-audio-words',select('4983c204'),3,b'\x08')
    predicate('frame-loop-evaluates-one-extra-sample',next_row(select('3b842418000000')),0x86)
    alter('event-private-context-overlaps-bookkeeping',select('488d8c2460000000'),4,(64).to_bytes(4,'little'))
    change('event-unwind-describes-wrong-allocation',[(sections[2]['raw']+14,(20).to_bytes(2,'little'))])
    alter('fifth-argument-reads-unowned-shadow-slot',select('4c8b9424d0000000'),4,(200).to_bytes(4,'little'))
    need(len(answer) == 26 and len({label for label,_ in answer}) == len(answer)
         and len({changed for _,changed in answer}) == len(answer), 'unique finite control inventory')
    return answer
